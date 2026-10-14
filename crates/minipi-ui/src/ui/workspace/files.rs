use crate::ui::app::AppView;

use crate::files::WorkspaceService;
use crate::persistence::{PersistenceCoordinator, UiStateV3};
use crate::ui::files::{CloseRequest, FilesExpansionChanged, FilesPanelOpened, FilesSurface};

use gpui_kit::{App, AppContext as _, Context, Entity, Window};

use crate::domain::workspace::{WorkspaceFileId, WorkspaceTabKey};
use crate::workspaces::dock::RestoredTabDescriptor;

pub(in crate::ui) fn mount_files_surface<T: 'static>(
    service: WorkspaceService,
    metadata: &UiStateV3,
    window: &mut Window,
    cx: &mut Context<T>,
) -> Entity<FilesSurface> {
    let workspace_id = service
        .workspace_id()
        .expect("canonical workspace identity");
    let expanded_paths = metadata
        .snapshots
        .get(&workspace_id)
        .map(|snapshot| snapshot.expanded_paths.clone())
        .unwrap_or_default();
    let root_label = service
        .root()
        .file_name()
        .unwrap_or(service.root().as_os_str())
        .to_string_lossy()
        .into_owned();
    cx.new(|cx| {
        let mut surface = FilesSurface::new(service, root_label, expanded_paths, window, cx)
            .expect("canonical workspace has a valid Files surface");
        let copy = std::rc::Rc::new(std::cell::RefCell::new(crate::i18n::I18n::new(
            crate::domain::settings::locale::SupportedLocale::EnUs,
        )));
        surface.set_copy(
            std::rc::Rc::new(move |text| {
                crate::ui::files::copy::translate(&mut copy.borrow_mut(), text)
            }),
            cx,
        );
        surface
    })
}

pub(in crate::ui) fn schedule_files_expansion(
    metadata: &mut UiStateV3,
    persistence: &mut PersistenceCoordinator,
    paths: Vec<WorkspaceFileId>,
) -> Result<bool, String> {
    let workspace_id = metadata
        .active_workspace
        .as_ref()
        .ok_or_else(|| "no active workspace".to_owned())?;
    let snapshot = metadata
        .snapshots
        .get_mut(workspace_id)
        .ok_or_else(|| "active workspace snapshot is unavailable".to_owned())?;
    if snapshot.expanded_paths == paths {
        return Ok(false);
    }
    snapshot.expanded_paths = paths;
    persistence.schedule(metadata.clone())?;
    Ok(true)
}

impl AppView {
    pub(in crate::ui) fn session_file_open_sink(
        &self,
        id: &crate::domain::SessionId,
        panel_id: gpui_kit::EntityId,
        cx: &Context<Self>,
    ) -> Option<crate::ui::sessions::panel::FileOpenSink> {
        let origin = self.saved.metadata.active_workspace.clone()?;
        let root = self.workspace.workspace_root.clone()?;
        let surface = self.file_ui.files_surface.as_ref()?.downgrade();
        let session = id.clone();
        let owner = cx.weak_entity();
        Some(std::sync::Arc::new(
            move |target: &crate::ui::sessions::panel::FileTarget, window, cx| {
                owner
                    .update(cx, |view, cx| {
                        if view.workspace_switch_committing()
                            || view.shutdown.closing_sessions.contains(&session)
                            || view.saved.metadata.active_workspace.as_ref() != Some(&origin)
                            || view.saved.metadata.session_owner(&session) != Some(&origin)
                            || view.session_ui.sessions.as_ref().and_then(|controller| {
                                controller
                                    .borrow()
                                    .panel(&session)
                                    .map(|panel| panel.entity_id())
                            }) != Some(panel_id)
                        {
                            return false;
                        }
                        let Some(surface) = surface.upgrade() else {
                            return false;
                        };
                        if view
                            .file_ui
                            .files_surface
                            .as_ref()
                            .is_none_or(|mounted| mounted.entity_id() != surface.entity_id())
                        {
                            return false;
                        }
                        let relative = if target.path.is_absolute() {
                            target.path.strip_prefix(&root).ok()
                        } else {
                            Some(target.path.as_path())
                        };
                        let file = relative.and_then(|path| WorkspaceFileId::new(path).ok());
                        let Some(file) = file else {
                            view.shell.push_banner(crate::ui::files::copy::translate(
                                &mut view.locale.i18n,
                                crate::ui::files::copy::FilesText::CannotOpen {
                                    path: target.original.clone(),
                                    error: crate::files::WorkspaceError::Denied,
                                },
                            ));
                            cx.notify();
                            return false;
                        };
                        // The retained editor resolves containment/canonical identity
                        // off the UI thread; location metadata does not change the path.
                        surface.update(cx, |surface, cx| surface.open_file(&file, window, cx)) != 0
                    })
                    .unwrap_or(false)
            },
        ))
    }
    pub(in crate::ui) fn restore_workspace_drafts(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.saved.metadata.active_workspace.clone() else {
            return;
        };
        let Some(surface) = self.file_ui.files_surface.clone() else {
            return;
        };
        let weak = cx.weak_entity();
        let load_id = id.clone();
        let store = self.saved.draft_store.clone();
        surface.update(cx, |surface, cx| surface.set_draft_store(store.clone(), cx));
        cx.spawn_in(window, async move |_, cx| {
            let (drafts, errors) = cx
                .background_executor()
                .spawn(async move { store.load_workspace(&load_id) })
                .await;
            let _ =
                weak.update_in(cx, |view, window, cx| {
                    let retained =
                        view.file_ui
                            .files_surface
                            .as_ref()
                            .is_some_and(|current| current.entity_id() == surface.entity_id())
                            || view.workspace.residents.iter().any(|(key, resident)| {
                                key.workspace == id
                                    && resident.files.files_surface.as_ref().is_some_and(
                                        |current| current.entity_id() == surface.entity_id(),
                                    )
                            });
                    if !retained {
                        return;
                    }
                    if !errors.is_empty() {
                        view.shell.push_banner(format!(
                            "Some workspace drafts could not be restored: {}",
                            errors.join("; ")
                        ));
                    }
                    surface.update(cx, |surface, cx| surface.restore_drafts(drafts, window, cx));
                    cx.notify();
                });
        })
        .detach();
    }

    /// Seeds a freshly opened session from the workspace snapshot: name, the
    /// unsubmitted prompt draft, and the dormant model/thinking selection.
    pub(in crate::ui) fn apply_restored_session_state(
        &mut self,
        id: &crate::domain::SessionId,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = self.saved.metadata.active_workspace.clone() else {
            return;
        };
        let Some(record) = self
            .saved
            .metadata
            .snapshots
            .get(&workspace)
            .and_then(|snapshot| snapshot.sessions.get(id))
            .cloned()
        else {
            return;
        };
        let Some(resource) = self.session_resource(id) else {
            return;
        };
        resource.update(cx, |resource, cx| {
            if resource.summary().name.is_none()
                && let Some(name) = record.name.clone()
            {
                resource.set_name(Some(name));
            }
            if resource.drafts().prompt.is_empty() && !record.prompt_draft.is_empty() {
                resource.drafts_mut().prompt = record.prompt_draft.clone();
            }
            if resource.settings.local.is_none()
                && (record.model.is_some() || record.thinking_level.is_some())
            {
                resource.settings.local = Some(crate::pi::protocol::SelectionSnapshot {
                    session_id: resource.session_id().0.clone(),
                    model: record
                        .model
                        .as_ref()
                        .map(|model| crate::pi::protocol::AvailableModel {
                            provider: model.provider.clone(),
                            id: model.id.clone(),
                            name: model.name.clone(),
                            reasoning: model.reasoning,
                            metadata: Default::default(),
                        }),
                    thinking_level: record.thinking_level.clone(),
                    is_streaming: None,
                    is_compacting: None,
                    session_name: None,
                    session_file: None,
                });
                resource.settings.local_explicit = true;
            }
            cx.notify();
        });
    }

    pub(in crate::ui) fn restore_workspace_tabs(
        &mut self,
        tabs: Vec<RestoredTabDescriptor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let owner = self.saved.metadata.active_workspace.clone();
        for tab in tabs {
            match tab {
                RestoredTabDescriptor::Available(WorkspaceTabKey::Session { session_id }) => {
                    if self.saved.metadata.session_owner(&session_id) != owner.as_ref() {
                        self.shell
                            .push_banner(format!("Refused a foreign session tab: {session_id:?}"));
                        continue;
                    }
                    if let Some(summary) = self.restored_session_summary(&session_id, false, cx) {
                        if let Some(controller) = self.session_ui.sessions.as_ref() {
                            controller.borrow_mut().open_retained(summary, window, cx);
                            self.apply_restored_session_state(&session_id, cx);
                            self.bind_restored_session_panel(&session_id, window, cx);
                        }
                    } else {
                        self.workspace.restore_pending_sessions.push(session_id);
                    }
                }
                RestoredTabDescriptor::Available(WorkspaceTabKey::File { path }) => {
                    if let Some(surface) = self.file_ui.files_surface.as_ref() {
                        let file_id = path.clone();
                        let _ = surface
                            .update(cx, |surface, cx| surface.restore_file(&file_id, window, cx));
                    }
                }
                RestoredTabDescriptor::Available(WorkspaceTabKey::Terminal { terminal_id }) => {
                    self.restore_terminal_panel(terminal_id, window, cx);
                }
                RestoredTabDescriptor::Available(
                    WorkspaceTabKey::Subagents { session_id }
                    | WorkspaceTabKey::Agent { session_id, .. },
                ) => {
                    if self.saved.metadata.session_owner(&session_id) != owner.as_ref() {
                        continue;
                    }
                    if let Some(summary) = self.restored_session_summary(&session_id, false, cx) {
                        if let Some(controller) = self.session_ui.sessions.as_ref() {
                            controller.borrow_mut().open_retained(summary, window, cx);
                            self.apply_restored_session_state(&session_id, cx);
                        }
                        self.reconcile_subagents(window, cx);
                        self.restore_subagent_panel(&session_id, window, cx);
                    } else if !self
                        .workspace
                        .restore_pending_sessions
                        .contains(&session_id)
                    {
                        self.workspace.restore_pending_sessions.push(session_id);
                    }
                }
                RestoredTabDescriptor::Unavailable(_) => {}
            }
        }
        self.prune_subagent_slots(window, cx);
    }

    /// Known saved paths restore immediately. Pathless and legacy provisional
    /// slots wait for scoped discovery so newer history wins over a stale snapshot.
    pub(in crate::ui) fn restored_session_summary(
        &mut self,
        id: &crate::domain::SessionId,
        scoped_catalog_complete: bool,
        cx: &gpui_kit::App,
    ) -> Option<crate::domain::SessionSummary> {
        if let Some(summary) = self.summary_for(id, cx) {
            return Some(summary);
        }
        let owner = self.saved.metadata.active_workspace.as_ref()?;
        if self.saved.metadata.session_owner(id) != Some(owner) {
            return None;
        }
        let key = crate::domain::workspace::WorkspaceTabKey::session(id.clone());
        if !self.workspace.workspace_dock.as_ref()?.has_saved_slot(&key)
            && !self
                .workspace
                .workspace_dock
                .as_ref()?
                .has_saved_slot(&WorkspaceTabKey::subagents(id.clone()))
            && self
                .workspace
                .workspace_dock
                .as_ref()?
                .saved_agent_keys(id)
                .is_empty()
        {
            return None;
        }
        let record = self.saved.metadata.snapshots.get(owner)?.sessions.get(id)?;
        let session_file = match &record.history {
            crate::workspaces::dock::SessionHistoryState::Saved(path) => Some(path.clone()),
            crate::workspaces::dock::SessionHistoryState::Pathless if scoped_catalog_complete => {
                None
            }
            crate::workspaces::dock::SessionHistoryState::Unknown
                if scoped_catalog_complete && legacy_provisional_session(id) =>
            {
                None
            }
            crate::workspaces::dock::SessionHistoryState::Unknown
            | crate::workspaces::dock::SessionHistoryState::Pathless => return None,
        };
        let summary = crate::domain::SessionSummary {
            id: id.clone(),
            session_file,
            workspace_root: self.workspace.workspace_root.clone()?,
            name: record.name.clone(),
            name_display: None,
            first_message: None,
            last_activity: 0,
            runtime_state: crate::domain::RuntimeState::Dormant,
            unread_activity: false,
        };
        self.session_ui.catalog.insert_new(summary.clone());
        Some(summary)
    }

    pub(in crate::ui) fn install_files_surface(
        &mut self,
        surface: Entity<FilesSurface>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let expansion_subscription =
            cx.subscribe(&surface, |view, emitter, _: &FilesExpansionChanged, cx| {
                if view
                    .file_ui
                    .files_surface
                    .as_ref()
                    .is_some_and(|mounted| mounted.entity_id() == emitter.entity_id())
                {
                    view.persist_files_expansion(&emitter, cx);
                }
            });
        let view_weak = cx.weak_entity();
        let panel_open_subscription =
            cx.subscribe(&surface, move |_, emitter, event: &FilesPanelOpened, cx| {
                let weak = view_weak.clone();
                let surface = emitter.clone();
                let file_id = event.file_id.clone();
                let explicit = event.explicit;
                cx.spawn(async move |_window, cx| {
                    let _ =
                        weak.update_in(cx, |view, window, cx| {
                            view.open_file_panel(&surface, &file_id, window, cx);
                            if explicit
                                && !view.workspace_switch_committing()
                                && view.file_ui.files_surface.as_ref().is_some_and(|mounted| {
                                    mounted.entity_id() == surface.entity_id()
                                })
                                && let Some(dock) = view.workspace.workspace_dock.as_ref()
                            {
                                dock.select(
                                    &crate::domain::workspace::WorkspaceTabKey::file(file_id),
                                    window,
                                    cx,
                                );
                            }
                        });
                })
                .detach();
            });
        let surface_observer = cx.observe_in(&surface, window, |view, emitter, window, cx| {
            if view
                .file_ui
                .files_surface
                .as_ref()
                .is_some_and(|mounted| mounted.entity_id() == emitter.entity_id())
            {
                view.handle_files_surface_changed(&emitter, window, cx);
            }
        });
        self.file_ui.files_surface = Some(surface);
        self.bind_file_syntax(window, cx);
        self.file_ui._files_expansion_subscription = Some(expansion_subscription);
        self.file_ui._files_panel_open_subscription = Some(panel_open_subscription);
        self.file_ui._files_surface_observer = Some(surface_observer);
    }

    /// Native close order: resolve file Save/Discard/Cancel, then stop every
    /// retained session via the controller, then flush metadata, then remove
    /// the window. File Cancel cannot enter the session stage.
    ///
    /// This returns `false` whenever the shell still owes work, including the
    /// final flush, because a native close would bypass both.
    pub(in crate::ui) fn files_requiring_close(
        surface: &Entity<FilesSurface>,
        cx: &App,
    ) -> Vec<WorkspaceFileId> {
        let mut files = surface.read(cx).pending_close_files(cx);
        for file_id in surface.read(cx).files_needing_decision(cx) {
            if !files.contains(&file_id) {
                files.push(file_id);
            }
        }
        files
    }

    pub(in crate::ui) fn open_file_panel(
        &mut self,
        surface: &Entity<FilesSurface>,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace_switch_committing() {
            return;
        }
        if self
            .file_ui
            .files_surface
            .as_ref()
            .is_none_or(|mounted| mounted.entity_id() != surface.entity_id())
        {
            if let Some(resident) = self.workspace.residents.values_mut().find(|resident| {
                resident
                    .files
                    .files_surface
                    .as_ref()
                    .is_some_and(|current| current.entity_id() == surface.entity_id())
            }) && let Some(dock) = resident.dock.as_mut()
                && let Some(panel) = surface.read(cx).panel(file_id)
            {
                let key = WorkspaceTabKey::file(file_id.clone());
                if !dock.is_registered(&key) {
                    dock.add_file(key, panel, window, cx);
                }
            }
            return;
        }
        let Some(panel) = surface.read(cx).panel(file_id) else {
            return;
        };
        let key = crate::domain::workspace::WorkspaceTabKey::file(file_id.clone());
        let Some(dock) = self.workspace.workspace_dock.as_mut() else {
            return;
        };
        if dock.is_registered(&key) {
            dock.select(&key, window, cx);
            return;
        }
        let saved_slot = dock.has_saved_slot(&key);
        let _ = dock.add_file(key.clone(), panel, window, cx);
        if !saved_slot {
            dock.select(&key, window, cx);
        }
        cx.notify();
    }

    pub(in crate::ui) fn request_file_close(
        &mut self,
        surface: Entity<FilesSurface>,
        file_id: WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if (!self.file_ui.file_close_requested && !self.file_ui.workspace_switch_close_requested)
            || self.file_ui.closing_file_id.is_some()
        {
            return;
        }
        self.file_ui.closing_file_id = Some(file_id.clone());
        let result = surface.update(cx, |surface, cx| {
            surface.request_close(&file_id, window, cx)
        });
        self.focus_close_file_panel(&surface, &file_id, window, cx);
        if result == CloseRequest::Ready {
            self.file_ui.closing_file_id = None;
            self.defer_file_close_progress(window, cx);
        }
        cx.notify();
    }

    pub(in crate::ui) fn focus_close_file_panel(
        &mut self,
        surface: &Entity<FilesSurface>,
        file_id: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = surface.update(cx, |surface, cx| {
            surface.close_pending_panel(file_id, window, cx)
        }) else {
            return;
        };
        let key = crate::domain::workspace::WorkspaceTabKey::file(file_id.clone());
        if let Some(dock) = self.workspace.workspace_dock.as_mut() {
            if !dock.is_registered(&key) {
                dock.add_file(key.clone(), panel, window, cx);
            }
            dock.select(&key, window, cx);
        }
    }

    pub(in crate::ui) fn handle_files_surface_changed(
        &mut self,
        surface: &Entity<FilesSurface>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.remove_closed_file_tabs(surface, window, cx);
        if (!self.file_ui.file_close_requested && !self.file_ui.workspace_switch_close_requested)
            || self.shutdown.window_remove_scheduled
        {
            return;
        }
        let Some(file_id) = self.file_ui.closing_file_id.clone() else {
            self.defer_file_close_progress(window, cx);
            return;
        };
        if surface.read(cx).is_open(&file_id, cx) {
            if surface.read(cx).has_pending_close_decision(&file_id, cx) {
                self.focus_close_file_panel(surface, &file_id, window, cx);
                return;
            }
            // The target remains open but no longer has a pending close. This
            // is Cancel, including Cancel from conflict and recreate prompts.
            self.file_ui.file_close_requested = false;
            self.file_ui.workspace_switch_close_requested = false;
            self.workspace.pending_workspace_switch = None;
            self.file_ui.closing_file_id = None;
            self.file_ui.pending_close_focus = None;
            cx.notify();
            return;
        }
        let key = crate::domain::workspace::WorkspaceTabKey::file(file_id.clone());
        if let Some(dock) = self.workspace.workspace_dock.as_mut() {
            dock.remove(&key, window, cx);
        }
        self.file_ui.closing_file_id = None;
        self.file_ui.pending_close_focus = None;
        self.defer_file_close_progress(window, cx);
    }

    pub(super) fn remove_closed_file_tabs(
        &mut self,
        surface: &Entity<FilesSurface>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keys = self
            .workspace
            .workspace_dock
            .as_ref()
            .map(|dock| dock.file_keys())
            .unwrap_or_default();
        let mut changed = false;
        for key in keys {
            let WorkspaceTabKey::File { ref path } = key else {
                continue;
            };
            if !surface.read(cx).is_open(path, cx)
                && let Some(dock) = self.workspace.workspace_dock.as_mut()
            {
                changed |= dock.remove(&key, window, cx);
            }
        }
        if changed && !self.is_closing() && !self.workspace_switch_committing() {
            self.persist_workspace_tab_layout(cx);
            cx.notify();
        }
    }
    pub(in crate::ui) fn persist_files_expansion(
        &mut self,
        surface: &Entity<FilesSurface>,
        cx: &mut Context<Self>,
    ) {
        if self.reject_persisted_mutation_while_closing(cx) {
            return;
        }
        let paths = surface.read(cx).expanded_paths(cx);
        let Some(persistence) = self.saved.persistence.as_mut() else {
            self.shell.push_banner(
                "Could not save GUI metadata: persistence coordinator is unavailable".into(),
            );
            cx.notify();
            return;
        };
        if let Err(error) = schedule_files_expansion(&mut self.saved.metadata, persistence, paths) {
            self.shell
                .push_banner(format!("Could not save GUI metadata: {error}"));
            cx.notify();
        }
    }
}

fn legacy_provisional_session(id: &crate::domain::SessionId) -> bool {
    let Some(suffix) = id.0.strip_prefix("minipi-") else {
        return false;
    };
    let fields: Vec<_> = suffix.split('-').collect();
    fields.len() == 3
        && fields
            .iter()
            .all(|field| !field.is_empty() && field.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// Retained file ui state owned by this UI feature.
pub(in crate::ui) struct FileUiState {
    pub(in crate::ui) files_surface: Option<gpui_kit::Entity<crate::ui::files::FilesSurface>>,
    pub(in crate::ui) _files_expansion_subscription: Option<gpui_kit::Subscription>,
    pub(in crate::ui) _files_panel_open_subscription: Option<gpui_kit::Subscription>,
    pub(in crate::ui) _files_surface_observer: Option<gpui_kit::Subscription>,
    pub(in crate::ui) file_close_requested: bool,
    pub(in crate::ui) workspace_switch_close_requested: bool,
    pub(in crate::ui) closing_file_id: Option<crate::domain::workspace::WorkspaceFileId>,
    pub(in crate::ui) pending_close_focus: Option<crate::domain::workspace::WorkspaceFileId>,
}
