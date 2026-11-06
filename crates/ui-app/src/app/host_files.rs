//! File navigation belongs to the AppView that owns the source SessionPanel.
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

use gpui_kit::{App, Context, Entity, EntityId, Window};
use octarium_domain::{SessionId, workspace::WorkspaceFileId};
use octarium_ui_files::{FilePanel, FilesChange, FilesEvent, FilesSurface};
use octarium_ui_framework::{CloseRequest, CloseResolution, PanelRegistration};

use super::AppView;
use crate::hosting::SelectedFeatures;

type SessionCreationSink =
    Rc<dyn Fn(Option<String>, octarium_ui_sessions::NewSessionCompletion, &mut Window, &mut App)>;

pub(crate) struct FileHosting {
    identity: Arc<()>,
    bound: HashMap<SessionId, EntityId>,
    panels: HashMap<WorkspaceFileId, Entity<FilePanel>>,
    preview_bound: HashMap<WorkspaceFileId, EntityId>,
    events: Rc<RefCell<Vec<FilesEvent>>>,
    closes: Vec<(CloseRequest, PanelRegistration, Entity<FilePanel>)>,
    error: Option<String>,
    restoring: std::collections::HashSet<octarium_ui_framework::PanelKey>,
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
            preview_bound: HashMap::new(),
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
        let key = octarium_ui_files::host::file_key(self.dock.registry().scope(), file)?;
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
        let registration = octarium_ui_files::host::file_registration(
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

impl<R: Send + 'static, T: octarium_ui_terminal::runtime::TerminalRuntime> AppView<R, T> {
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
            let images = features.files.image_loader(workspace_root.clone(), cx);
            let new_weak = weak.clone();
            let new_owner = owner.clone();
            let new_id = captured.clone();
            panel.update(cx, |panel, cx| {
                panel.set_file_image_loader(images);
                let create: SessionCreationSink = Rc::new(move |agent, done, window, cx| {
                    if window.window_handle() != host_window {
                        window.defer(cx, move |window,cx| done(Err("Session belongs to another window".into()),window,cx));
                        return;
                    }
                    let weak = new_weak.clone(); let owner = new_owner.clone(); let source = new_id.clone();
                    let done = Rc::new(std::cell::RefCell::new(Some(done)));
                    let completion = done.clone();
                    window.defer(cx, move |window, cx| {
                        let result = weak.update(cx, |root, cx| {
                            if root.closing || root.switching { return Err("Workspace is closing or switching; session was not created".into()); }
                            let features = root.selected.as_ref().ok_or("Workspace is unavailable")?;
                            if !owner.upgrade().is_some_and(|owner| Arc::ptr_eq(&owner, &features.file_host.identity)) { return Err("Workspace owner changed; session was not created".into()); }
                            if features.sessions.panel(&source).is_none_or(|panel| panel.entity_id() != entity) { return Err("Source session was replaced".into()); }
                            if features.sessions.read().observe_resource(&source, cx, |r| matches!(r.close_phase(), octarium_ui_sessions::ClosePhase::Open)) != Some(true) { return Err("Source session is closing".into()); }
                            let key = octarium_ui_sessions::session_key(features.dock.registry().scope(), &source)?;
                            let registration = features.registrations.get(&key).ok_or("Source session is no longer registered")?;
                            if !features.dock.is_mounted(registration,cx) { return Err("Source session is no longer mounted".into()); }
                            let area = features.dock.mount().downcast::<gpui_kit::component::dock::DockArea>().map_err(|_| "Session dock is unavailable")?;
                            let target = area.read(cx).layout(gpui_kit::component::dock::DockPlacement::Center).and_then(|tree| tree.find_panel_node(entity.into())).ok_or("Source session group is retired")?;
                            root.native_create_at.ok_or("Session creation is unavailable")?(root,target,agent.map(|agent| octarium_api::commands::SessionInitialState { agent: Some(agent), ..Default::default() }),(source.clone(), entity),Box::new(move |result, window, cx| { if let Some(done) = completion.borrow_mut().take() { done(result, window, cx); } }),window,cx)
                        }).unwrap_or_else(|_| Err("Session window is unavailable".into()));
                        if let Err(error) = result && let Some(done) = done.borrow_mut().take() { done(Err(error),window,cx); }
                    });
                });
                let ordinary = create.clone();
                panel.set_new_session_sink(Rc::new(move |done, window, cx| ordinary(None, done, window, cx)));
                panel.set_new_agent_session_sink(Rc::new(move |agent, done, window, cx| create(Some(agent), done, window, cx)));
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
                        let Ok(key) = octarium_ui_sessions::session_key(
                            features.dock.registry().scope(),
                            &captured,
                        ) else {
                            return false;
                        };
                        if read.observe_resource(&captured, cx, |resource| {
                            matches!(resource.close_phase(), octarium_ui_sessions::ClosePhase::Open)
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

        // Bind each retained editor once. The callback revalidates its exact Dock owner.
        for (file, panel) in &features.file_host.panels {
            if features.file_host.preview_bound.get(file) == Some(&panel.entity_id()) {
                continue;
            }
            features
                .file_host
                .preview_bound
                .insert(file.clone(), panel.entity_id());
            let weak = cx.weak_entity();
            let owner = Arc::downgrade(&features.file_host.identity);
            let source = file.clone();
            let entity = panel.entity_id();
            let host_window = window.window_handle();
            let images = features.files.image_loader(
                source
                    .as_path()
                    .parent()
                    .unwrap_or(std::path::Path::new(""))
                    .to_owned(),
                cx,
            );
            panel.read(cx).editor().clone().update(cx, |editor, cx| {
                editor.set_file_open_host(
                    octarium_ui_files::editor::FileOpenHost {
                        anchor: None,
                        images,
                        label: "Open file".into(),
                        open: Arc::new(move |target, window, cx| {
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
                                if !owner.upgrade().is_some_and(|owner| {
                                    Arc::ptr_eq(&owner, &features.file_host.identity)
                                }) {
                                    return false;
                                }
                                let Some(panel) = features.file_host.panels.get(&source) else {
                                    return false;
                                };
                                if panel.entity_id() != entity || !panel.read(cx).is_current(cx) {
                                    return false;
                                }
                                let Ok(key) = octarium_ui_files::host::file_key(
                                    features.dock.registry().scope(),
                                    &source,
                                ) else {
                                    return false;
                                };
                                if !features
                                    .registrations
                                    .get(&key)
                                    .is_some_and(|r| features.dock.is_mounted(r, cx))
                                    || features
                                        .file_host
                                        .closes
                                        .iter()
                                        .any(|(_, r, _)| r.key() == &key)
                                {
                                    return false;
                                }
                                let path = source
                                    .as_path()
                                    .parent()
                                    .unwrap_or(std::path::Path::new(""))
                                    .join(&target.path);
                                let file = if path.is_absolute() {
                                    WorkspaceFileId::from_absolute_path(path)
                                } else if let Some((root, _)) = &features.syntax_binding {
                                    WorkspaceFileId::from_absolute_path(root.join(path))
                                } else {
                                    WorkspaceFileId::new(path.to_string_lossy().as_ref())
                                };
                                let Ok(file) = file else {
                                    return false;
                                };
                                features.files.open(file, window, cx);
                                true
                            })
                            .unwrap_or(false)
                        }),
                    },
                    cx,
                );
            });
        }

        for (request, registration, panel) in std::mem::take(&mut features.file_host.closes) {
            if !features.dock.is_close_current(&request, cx) {
                panel.update(cx, |panel, cx| {
                    panel.resolve_close(
                        octarium_ui_files::client::FileIntent::CloseCancel,
                        window,
                        cx,
                    )
                });
                continue;
            }
            let state = panel.read(cx).close_state(cx);
            let resolution = state
                .as_ref()
                .map(octarium_ui_files::host::file_close_resolution)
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
                self.dock_close_removed = true;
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
            if let FilesChange::GitCommitOpen(request) = &event.change {
                let result = (|| {
                    features.files.validate_commit_request(request, cx)?;
                    let key = octarium_ui_files::git::host::commit_key(
                        features.dock.registry().scope(),
                        request.oid(),
                    )?;
                    if let Some(registration) = features.registrations.get(&key) {
                        features.dock.open(registration.clone(), window, cx)?;
                    } else {
                        if features.commit_pages.len() >= 8 {
                            let locale = crate::hosting::preference_locale(
                                self.settings.read(cx).preferences(),
                                self.system_locale.as_ref(),
                            );
                            return Err(octarium_i18n::I18n::new(locale)
                                .tr(octarium_i18n::message::MessageId::GitCommitTabLimit, &[]));
                        }
                        let page =
                            features
                                .files
                                .commit_page(request.as_ref().clone(), window, cx)?;
                        let registration =
                            page.registration(features.dock.registry().scope(), cx)?;
                        features.dock.open(registration.clone(), window, cx)?;
                        features.registrations.insert(key.clone(), registration);
                        features.commit_pages.insert(key, page);
                    }
                    Ok::<_, String>(())
                })();
                if let Err(error) = result {
                    self.shell.update(cx, |shell, cx| {
                        shell.show_notice(octarium_ui_shell::NoticeKind::Error, error, cx)
                    });
                }
                continue;
            }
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
                    let message = octarium_i18n::I18n::new(locale).tr(
                        octarium_i18n::message::MessageId::FileOutsideWorkspace,
                        &[(
                            "path",
                            octarium_i18n::message::UiValue::Text(file.to_string()),
                        )],
                    );
                    self.shell.update(cx, |shell, cx| {
                        shell.show_notice(octarium_ui_shell::NoticeKind::Info, message, cx)
                    });
                }
                Ok(()) => {}
                Err(error) => self.shell.update(cx, |shell, cx| {
                    shell.show_notice(octarium_ui_shell::NoticeKind::Error, error, cx)
                }),
            }
        }
        let error = features.files.error(cx);
        if error != features.file_host.error {
            if let Some(error) = &error {
                self.shell.update(cx, |shell, cx| {
                    shell.show_notice(octarium_ui_shell::NoticeKind::Error, error.clone(), cx)
                });
            }
            features.file_host.error = error;
        }
    }
}
