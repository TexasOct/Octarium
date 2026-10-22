//! File navigation belongs to the AppView that owns the source SessionPanel.
use super::AppView;
use crate::hosting::SelectedFeatures;
use gpui_kit::{App, Context, Entity, EntityId, Window};
use minipi_domain::{SessionId, workspace::WorkspaceFileId};
use minipi_files_ui::{FilePanel, FilesChange, FilesEvent, FilesSurface};
use minipi_ui_framework::{CloseRequest, CloseResolution, PanelRegistration};
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

pub(crate) struct FileHosting {
    identity: Arc<()>,
    bound: HashMap<SessionId, EntityId>,
    panels: HashMap<WorkspaceFileId, Entity<FilePanel>>,
    events: Rc<RefCell<Vec<FilesEvent>>>,
    closes: Vec<(CloseRequest, PanelRegistration, Entity<FilePanel>)>,
    error: Option<String>,
    restoring: std::collections::HashSet<minipi_ui_framework::PanelKey>,
}

impl FileHosting {
    pub(crate) fn new(files: &FilesSurface, cx: &mut App) -> Self {
        let events = Rc::new(RefCell::new(Vec::new()));
        let queue = events.clone();
        files.set_event_sink(
            Some(Rc::new(move |event, _, _| queue.borrow_mut().push(event))),
            cx,
        );
        Self {
            identity: Arc::new(()),
            bound: HashMap::new(),
            panels: HashMap::new(),
            events,
            closes: Vec::new(),
            error: None,
            restoring: Default::default(),
        }
    }
}

impl SelectedFeatures {
    fn file_registration(
        &mut self,
        file: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<PanelRegistration, String> {
        let key = minipi_files_ui::host::file_key(self.dock.registry().scope(), file)?;
        if self
            .file_host
            .closes
            .iter()
            .any(|(_, registration, _)| registration.key() == &key)
        {
            return Err("File is still closing".into());
        }
        if let Some(panel) = self.file_host.panels.get(file)
            && panel.read(cx).is_current(cx)
            && let Some(registration) = self.registrations.get(&key)
        {
            return Ok(registration.clone());
        }
        let panel = FilePanel::new(self.files.clone(), file.clone(), window, cx)?;
        let registration = minipi_files_ui::host::file_registration(
            key.scope(),
            panel.clone(),
            self.close_label(),
            cx,
        )?;
        self.file_host.panels.insert(file.clone(), panel);
        self.registrations.insert(key, registration.clone());
        Ok(registration)
    }

    pub(crate) fn request_file_close(
        &mut self,
        request: CloseRequest,
        registration: PanelRegistration,
        window: &mut Window,
        cx: &mut App,
    ) {
        let panel = self
            .file_host
            .panels
            .values()
            .find(|panel| panel.read(cx).file().to_string() == registration.key().id())
            .cloned();
        let Some(panel) = panel else {
            self.dock
                .resolve_close(&request, CloseResolution::Refused, window, cx);
            return;
        };
        panel.update(cx, |panel, cx| panel.request_close(window, cx));
        self.file_host.closes.push((request, registration, panel));
    }
}

impl<R: Send + 'static, T: minipi_terminal_ui::runtime::TerminalRuntime> AppView<R, T> {
    pub(super) fn poll_file_hosting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(features) = self.selected.as_mut() else {
            return;
        };
        let targets = {
            let Ok(read) = features.sessions.try_read() else {
                return;
            };
            read.open_ids()
                .into_iter()
                .filter_map(|id| {
                    let panel = read.panel(&id)?.clone();
                    let root =
                        read.observe_resource(&id, cx, |r| r.summary().workspace_root.clone())?;
                    Some((id, panel, root))
                })
                .collect::<Vec<_>>()
        };
        features.file_host.bound.retain(|id, entity| {
            targets
                .iter()
                .any(|(current, panel, _)| id == current && *entity == panel.entity_id())
        });
        for (id, panel, workspace_root) in targets {
            let entity = panel.entity_id();
            if features.file_host.bound.get(&id) == Some(&entity) {
                continue;
            }
            let weak = cx.weak_entity();
            let owner = Arc::downgrade(&features.file_host.identity);
            let host_window = window.window_handle();
            let captured = id.clone();
            panel.update(cx, |panel, cx| {
                panel.set_file_open_sink(Arc::new(move |target, window, cx| {
                    if window.window_handle() != host_window {
                        return false;
                    }
                    weak.update(cx, |root, cx| {
                        if root.closing || root.switching {
                            return false;
                        }
                        let Some(features) = root.selected.as_ref() else {
                            return false;
                        };
                        if !owner
                            .upgrade()
                            .is_some_and(|owner| Arc::ptr_eq(&owner, &features.file_host.identity))
                        {
                            return false;
                        }
                        let Ok(read) = features.sessions.try_read() else {
                            return false;
                        };
                        if read
                            .panel(&captured)
                            .is_none_or(|panel| panel.entity_id() != entity)
                            || read
                                .observe_resource(&captured, cx, |r| {
                                    r.summary().workspace_root.clone()
                                })
                                .as_ref()
                                != Some(&workspace_root)
                        {
                            return false;
                        }
                        let Ok(key) = minipi_sessions_ui::session_key(
                            features.dock.registry().scope(),
                            &captured,
                        ) else {
                            return false;
                        };
                        if read.observe_resource(&captured, cx, |resource| {
                            matches!(resource.close_phase(), minipi_sessions_ui::ClosePhase::Open)
                        }) != Some(true)
                        {
                            return false;
                        }
                        if !features
                            .registrations
                            .get(&key)
                            .is_some_and(|r| features.dock.is_mounted(r, cx))
                        {
                            return false;
                        }
                        drop(read);
                        let path = workspace_root.join(&target.path);
                        let Ok(file) = WorkspaceFileId::from_absolute_path(path) else {
                            return false;
                        };
                        features.files.open(file, window, cx);
                        true
                    })
                    .unwrap_or(false)
                }));
                cx.notify();
            });
            features.file_host.bound.insert(id, entity);
        }

        for (request, registration, panel) in std::mem::take(&mut features.file_host.closes) {
            if !features.dock.is_close_current(&request, cx) {
                panel.update(cx, |panel, cx| {
                    panel.resolve_close(
                        minipi_files_ui::client::FileIntent::CloseCancel,
                        window,
                        cx,
                    )
                });
                continue;
            }
            let state = panel.read(cx).close_state(cx);
            let resolution = state
                .as_ref()
                .map(minipi_files_ui::host::file_close_resolution)
                .unwrap_or(CloseResolution::Pending);
            if resolution == CloseResolution::Pending {
                features
                    .file_host
                    .closes
                    .push((request, registration, panel));
            } else if features
                .dock
                .resolve_close(&request, resolution, window, cx)
                && resolution == CloseResolution::Accepted
            {
                features.registrations.remove(registration.key());
                features.file_host.panels.remove(panel.read(cx).file());
            }
        }
        if self.closing {
            return;
        }

        let requests = std::mem::take(&mut *features.restores.lock().expect("restore queue"));
        for request in requests {
            if !features.dock.is_restore_current(&request, cx) {
                features.file_host.restoring.remove(request.key());
                continue;
            }
            if request.key().kind().as_str() != "file"
                || !features.dock.can_complete_restore(&request, cx)
            {
                features
                    .restores
                    .lock()
                    .expect("restore queue")
                    .push(request);
                continue;
            }
            let path = std::path::Path::new(request.key().id());
            let file = if path.is_absolute() {
                WorkspaceFileId::from_absolute_path(path)
            } else {
                WorkspaceFileId::new(path)
            };
            let result = file.map_err(|e| e.to_string()).and_then(|file| {
                if features.files.panel(&file, cx).is_none() {
                    if features.file_host.restoring.insert(request.key().clone()) {
                        features.files.restore_file(file.clone(), window, cx);
                    }
                    if let Some(error) = features.files.open_error(&file, cx) {
                        return Err(error);
                    }
                    return Ok(None);
                }
                features.file_registration(&file, window, cx).map(Some)
            });
            match result {
                Ok(Some(registration)) => {
                    features.file_host.restoring.remove(request.key());
                    let _ = features
                        .dock
                        .complete_restore(&request, registration, window, cx);
                }
                Ok(None) => features
                    .restores
                    .lock()
                    .expect("restore queue")
                    .push(request),
                Err(error) => {
                    features.file_host.restoring.remove(request.key());
                    features.dock.fail_restore(&request, error, cx);
                }
            }
        }
        let events = std::mem::take(&mut *features.file_host.events.borrow_mut());
        for event in events {
            let FilesChange::Selected(Some(file)) = event.change else {
                continue;
            };
            if !event.explicit || features.files.resource_identity(&file, cx) != event.resource {
                continue;
            }
            match features
                .file_registration(&file, window, cx)
                .and_then(|r| features.dock.open(r, window, cx).map(|_| ()))
            {
                Ok(()) if file.as_path().is_absolute() => {
                    let locale = crate::hosting::preference_locale(
                        self.settings.read(cx).preferences(),
                        self.system_locale.as_ref(),
                    );
                    let message = minipi_i18n::I18n::new(locale).tr(
                        minipi_i18n::message::MessageId::FileOutsideWorkspace,
                        &[(
                            "path",
                            minipi_i18n::message::UiValue::Text(file.to_string()),
                        )],
                    );
                    self.shell.update(cx, |shell, cx| {
                        shell.show_notice(minipi_shell_ui::NoticeKind::Info, message, cx)
                    });
                }
                Ok(()) => {}
                Err(error) => self.shell.update(cx, |shell, cx| {
                    shell.show_notice(minipi_shell_ui::NoticeKind::Error, error, cx)
                }),
            }
        }
        let error = features.files.error(cx);
        if error != features.file_host.error {
            if let Some(error) = &error {
                self.shell.update(cx, |shell, cx| {
                    shell.show_notice(minipi_shell_ui::NoticeKind::Error, error.clone(), cx)
                });
            }
            features.file_host.error = error;
        }
    }
}
