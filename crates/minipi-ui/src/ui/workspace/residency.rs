//! Foreground selection does not participate in execution teardown.
use crate::domain::workspace::WorkspaceId;
use crate::ui::app::AppView;
use gpui_kit::{Context, Window};
use minipi_api::WorkspaceKey;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

pub(in crate::ui) struct ResidentWorkspace {
    pub(in crate::ui) root: Option<std::path::PathBuf>,
    pub(in crate::ui) session_root: Option<std::path::PathBuf>,
    pub(in crate::ui) dock: Option<super::dock::WorkspaceDock>,
    pub(in crate::ui) pending_sessions: Vec<crate::domain::SessionId>,
    pub(in crate::ui) sessions: crate::ui::sessions::catalog::SessionUiState,
    pub(in crate::ui) files: super::files::FileUiState,
    pub(in crate::ui) subagents: super::subagents::SubagentUiState,
    pub(in crate::ui) preferences: crate::ui::shell::layout::ShellPanelPreferences,
    pub(in crate::ui) catalog_generation: u64,
    pub(in crate::ui) catalog_pending: bool,
}

impl AppView {
    pub(in crate::ui) fn workspace_controller(
        &self,
        key: &WorkspaceKey,
    ) -> Option<Rc<RefCell<crate::ui::sessions::controller::SessionController>>> {
        if self.selected_workspace_key().as_ref() == Some(key) {
            self.session_ui.sessions.clone()
        } else {
            self.workspace.residents.get(key)?.sessions.sessions.clone()
        }
    }

    pub(in crate::ui) fn resident_session_owners(
        &self,
    ) -> Vec<(
        WorkspaceKey,
        Rc<RefCell<crate::ui::sessions::controller::SessionController>>,
    )> {
        let mut owners: Vec<_> = self
            .workspace
            .residents
            .iter()
            .filter_map(|(key, resident)| {
                resident
                    .sessions
                    .sessions
                    .clone()
                    .map(|controller| (key.clone(), controller))
            })
            .collect();
        if let Some(key) = self.selected_workspace_key()
            && let Some(controller) = self.session_ui.sessions.clone()
        {
            owners.push((key, controller));
        }
        owners.sort_by(|(a, _), (b, _)| a.workspace.as_str().cmp(b.workspace.as_str()));
        owners
    }

    pub(in crate::ui) fn show_resident_for_teardown(&mut self, key: &WorkspaceKey) -> bool {
        if self.selected_workspace_key().as_ref() == Some(key) {
            return true;
        }
        if !self.workspace.residents.contains_key(key) {
            return false;
        }
        self.retain_selected_workspace();
        self.saved.metadata.active_workspace = Some(key.workspace.clone());
        self.restore_resident(key)
    }

    pub(in crate::ui) fn next_hidden_file_decision(
        &self,
        cx: &gpui_kit::App,
    ) -> Option<WorkspaceKey> {
        self.workspace.residents.iter().find_map(|(key, resident)| {
            resident
                .files
                .files_surface
                .as_ref()
                .filter(|surface| !Self::files_requiring_close(surface, cx).is_empty())
                .map(|_| key.clone())
        })
    }

    pub(in crate::ui) fn capture_all_workspace_snapshots(
        &mut self,
        candidate: &mut crate::persistence::UiStateV3,
        cx: &gpui_kit::App,
    ) -> Result<(), String> {
        self.capture_selected_workspace_snapshot(candidate, cx)?;
        let original = self.selected_workspace_key();
        let original_selection = self.saved.metadata.active_workspace.clone();
        let keys: Vec<_> = self.workspace.residents.keys().cloned().collect();
        for key in keys {
            self.show_resident_for_teardown(&key);
            let result = self.capture_selected_workspace_snapshot(candidate, cx);
            self.retain_selected_workspace();
            self.saved.metadata.active_workspace = original_selection.clone();
            if let Some(original) = &original {
                self.restore_resident(original);
            }
            result?;
        }
        Ok(())
    }

    pub(in crate::ui) fn decide_scoped_session_close(
        &mut self,
        workspace: &WorkspaceKey,
        id: &crate::domain::SessionId,
        intent: &crate::ui::sessions::controller::CloseIntentKey,
        confirm: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(controller) = self.workspace_controller(workspace) else {
            return false;
        };
        if controller.borrow().backend_close_key(id).as_ref() != Some(intent) {
            return false;
        }
        if confirm {
            if self.shutdown.session_owners.get(id) == Some(workspace) {
                match self.hold_native_owner_admission(cx) {
                    Ok(None) => {
                        self.defer_native_close(workspace, id, intent, None);
                        cx.notify();
                        return false;
                    }
                    Err(reason) => {
                        self.shell.push_banner(reason);
                        cx.notify();
                        return false;
                    }
                    Ok(Some(_)) => {}
                }
            }
            if let Err(error) =
                controller
                    .borrow_mut()
                    .commit_close_intent(intent, Instant::now(), cx)
            {
                self.shell.push_banner(format!(
                    "Could not close session in {}: {error:?}",
                    workspace.workspace
                ));
                cx.notify();
                return false;
            }
        } else {
            controller.borrow_mut().cancel_close_intent(intent, cx);
            if self.shutdown.session_owners.get(id) == Some(workspace) {
                self.cancel_native_session_owners(cx);
            }
        }
        self.shutdown.product_close_decision = None;
        self.advance_session_shutdown(window, cx);
        cx.notify();
        true
    }
    pub(in crate::ui) fn selected_workspace_key(&self) -> Option<WorkspaceKey> {
        self.saved.backend_owner.as_ref()?;
        let owner = self.saved.owner_identity.as_ref()?;
        Some(WorkspaceKey {
            backend: owner.backend_id.clone(),
            workspace: self.saved.metadata.active_workspace.clone()?,
        })
    }

    pub(in crate::ui) fn retain_selected_workspace(&mut self) {
        let Some(key) = self.selected_workspace_key() else {
            return;
        };
        if let Some(controller) = self.session_ui.sessions.as_ref() {
            controller.borrow_mut().suspend_backend_observations();
        }
        let empty_sessions = crate::ui::sessions::catalog::SessionUiState {
            catalog: Default::default(),
            unowned_sessions: Vec::new(),
            sessions: None,
            bound_panels: Default::default(),
            rename_input: self.session_ui.rename_input.clone(),
        };
        let empty_files = super::files::FileUiState {
            files_surface: None,
            _files_expansion_subscription: None,
            _files_panel_open_subscription: None,
            _files_surface_observer: None,
            file_close_requested: false,
            workspace_switch_close_requested: false,
            closing_file_id: None,
            pending_close_focus: None,
        };
        let resident = ResidentWorkspace {
            root: self.workspace.workspace_root.take(),
            session_root: self.workspace.session_root.take(),
            dock: self.workspace.workspace_dock.take(),
            pending_sessions: std::mem::take(&mut self.workspace.restore_pending_sessions),
            sessions: std::mem::replace(&mut self.session_ui, empty_sessions),
            files: std::mem::replace(&mut self.file_ui, empty_files),
            subagents: std::mem::take(&mut self.subagent_ui),
            preferences: self.shell.shell_panels,
            catalog_generation: self.background.catalog_generation,
            catalog_pending: self.workspace.catalog_pending,
        };
        self.workspace.residents.insert(key, resident);
    }

    pub(in crate::ui) fn restore_resident(&mut self, key: &WorkspaceKey) -> bool {
        let Some(resident) = self.workspace.residents.remove(key) else {
            return false;
        };
        self.workspace.workspace_root = resident.root;
        self.workspace.session_root = resident.session_root;
        self.workspace.workspace_dock = resident.dock;
        self.workspace.restore_pending_sessions = resident.pending_sessions;
        self.session_ui = resident.sessions;
        self.file_ui = resident.files;
        self.subagent_ui = resident.subagents;
        self.shell.shell_panels = resident.preferences;
        self.background.catalog_generation = resident.catalog_generation;
        self.workspace.catalog_pending = resident.catalog_pending;
        true
    }

    pub(in crate::ui) fn initial_workspace_ready(&self) -> bool {
        self.saved.metadata_ready
            && !self.workspace.selection_pending
            && !self.workspace.catalog_pending
            && self.workspace.restore_pending_sessions.is_empty()
            && self
                .session_ui
                .sessions
                .as_ref()
                .is_none_or(|controller| controller.borrow().initial_sessions_ready())
    }

    // No visible control; retain None semantics for restoration and teardown coverage.
    #[allow(dead_code)]
    pub(in crate::ui) fn clear_workspace_selection(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_closing()
            || self.workspace_switch_committing()
            || self.workspace.workspace_teardown.is_some()
        {
            return;
        }
        let Some(generation) = self.workspace.workspace_switch_generation.checked_add(1) else {
            return;
        };
        let drafts = match self
            .file_ui
            .files_surface
            .as_ref()
            .map(|surface| surface.read(cx).snapshot_drafts(cx))
            .transpose()
        {
            Ok(drafts) => drafts.unwrap_or_default(),
            Err(error) => {
                self.shell.push_banner(format!(
                    "Could not capture retained workspace drafts: {error}"
                ));
                cx.notify();
                return;
            }
        };
        let mut candidate = self.saved.metadata.clone();
        if let Err(error) = self
            .capture_selected_workspace_snapshot(&mut candidate, cx)
            .and_then(|_| {
                candidate
                    .select_workspace(None)
                    .map_err(|error| error.to_string())
            })
        {
            self.shell.push_banner(error);
            cx.notify();
            return;
        }
        self.workspace.workspace_switch_generation = generation;
        if let Some(cancelled) = self.workspace.selection_cancellation.take() {
            cancelled.store(true, std::sync::atomic::Ordering::Release);
        }
        self.workspace.selection_pending = false;
        self.retain_selected_workspace();
        self.saved.metadata = candidate.clone();
        self.workspace.catalog_pending = false;
        if let Err(error) = self
            .schedule_retained_workspace_snapshots(&candidate)
            .and_then(|_| self.schedule_client_workspace_navigation(&candidate))
            .and_then(|_| self.schedule_snapshot())
        {
            self.show_settings_save_error(error);
        }
        self.persist_retained_file_drafts(drafts, window, cx);
        cx.notify();
    }

    pub(in crate::ui) fn request_retained_workspace(
        &mut self,
        id: WorkspaceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_closing()
            || self.workspace_switch_committing()
            || self.workspace.workspace_teardown.is_some()
        {
            return;
        }
        let Some(generation) = self.workspace.workspace_switch_generation.checked_add(1) else {
            self.shell
                .push_banner("Workspace selection identity exhausted".into());
            return;
        };
        // Even a same-target click supersedes a pending asynchronous selection.
        self.workspace.workspace_switch_generation = generation;
        if let Some(cancelled) = self.workspace.selection_cancellation.take() {
            cancelled.store(true, std::sync::atomic::Ordering::Release);
        }
        self.workspace.selection_pending = false;
        if self.saved.metadata.active_workspace.as_ref() == Some(&id)
            && self.workspace.workspace_root.is_some()
        {
            cx.notify();
            return;
        }
        let Some((workset, project)) = crate::workspaces::service::registered_target(
            &id,
            &self.saved.metadata.workspaces,
            &self.saved.metadata.projects,
        ) else {
            self.shell.push_banner("Workspace is not registered".into());
            cx.notify();
            return;
        };
        let Some(owner) = self.saved.backend_owner.clone() else {
            self.shell
                .push_banner("Backend workspace owner is unavailable".into());
            cx.notify();
            return;
        };
        let key = WorkspaceKey {
            backend: self
                .saved
                .owner_identity
                .as_ref()
                .expect("published owner identity")
                .backend_id
                .clone(),
            workspace: workset.id.clone(),
        };
        if self.workspace.residents.contains_key(&key) {
            self.publish_retained_workspace(key, None, window, cx);
            return;
        }
        self.workspace.selection_pending = true;
        let deadline = Instant::now() + Duration::from_secs(5);
        self.workspace.selection_deadline = Some(deadline);
        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.workspace.selection_cancellation = Some(cancelled.clone());
        let root = project.id.as_path().to_path_buf();
        let snapshot = self.saved.metadata.snapshots.get(&id).cloned();
        let weak = cx.weak_entity();
        cx.spawn_in(window, async move |_, cx| {
            let executor = cx.background_executor().clone();
            let timers = executor.clone();
            let result = executor
                .spawn(async move {
                    let token = loop {
                        if cancelled.load(std::sync::atomic::Ordering::Acquire) {
                            return Err("Workspace acquisition cancelled before admission".into());
                        }
                        if Instant::now() >= deadline {
                            return Err("Workspace acquisition timed out before admission".into());
                        }
                        let attempt = match owner.try_lock() {
                            Ok(mut owner) => {
                                if cancelled.load(std::sync::atomic::Ordering::Acquire) {
                                    return Err(
                                        "Workspace acquisition cancelled before admission".into()
                                    );
                                }
                                if Instant::now() >= deadline {
                                    return Err(
                                        "Workspace acquisition timed out before admission".into()
                                    );
                                }
                                owner
                                    .try_acquire_workspace(key.clone())
                                    .map_err(|error| error.to_string())?
                            }
                            Err(std::sync::TryLockError::WouldBlock) => None,
                            Err(std::sync::TryLockError::Poisoned(_)) => {
                                return Err("Backend owner lock failed".into());
                            }
                        };
                        if let Some(token) = attempt {
                            break token;
                        }
                        timers.timer(Duration::from_millis(2)).await;
                    };
                    let handle = loop {
                        if Instant::now() >= deadline {
                            return Err("Workspace acquisition timed out".into());
                        }
                        let poll = match owner.try_lock() {
                            Ok(mut owner) => owner
                                .poll_workspace(&token)
                                .map_err(|error| error.to_string())?,
                            Err(std::sync::TryLockError::WouldBlock) => {
                                minipi_backend::app::WorkspaceAcquirePoll::Pending
                            }
                            Err(std::sync::TryLockError::Poisoned(_)) => {
                                return Err("Backend owner lock failed".into());
                            }
                        };
                        match poll {
                            minipi_backend::app::WorkspaceAcquirePoll::Ready { handle, .. } => {
                                break handle;
                            }
                            minipi_backend::app::WorkspaceAcquirePoll::Failed(error) => {
                                return Err(error.to_string());
                            }
                            minipi_backend::app::WorkspaceAcquirePoll::Pending => {
                                if Instant::now() >= deadline {
                                    return Err("Workspace acquisition timed out".into());
                                }
                                timers.timer(Duration::from_millis(2)).await;
                            }
                        }
                    };
                    let service =
                        crate::files::WorkspaceService::for_workspace(root, key.workspace.clone())
                            .map_err(|error| error.to_string())?;
                    let mount =
                        super::restore::prepare_workspace_mount(service, snapshot.as_ref())?;
                    Ok::<_, String>((key, token, handle, mount))
                })
                .await;
            let _ = weak.update_in(cx, |view, window, cx| {
                if view.workspace.workspace_switch_generation != generation || view.is_closing() {
                    return;
                }
                view.workspace.selection_pending = false;
                match result {
                    Ok((key, token, handle, mount))
                        if view.saved.metadata.workspaces.contains_key(&key.workspace) =>
                    {
                        view.workspace.acquire_tokens.insert(key.clone(), token);
                        view.publish_retained_workspace(key, Some((handle, mount)), window, cx);
                    }
                    Ok(_) => {}
                    Err(error) => view
                        .shell
                        .push_banner(format!("Workspace unavailable: {error}")),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn publish_retained_workspace(
        &mut self,
        key: WorkspaceKey,
        fresh: Option<(
            minipi_api::BackendHandle,
            crate::workspaces::mount::WorkspaceMount<crate::files::WorkspaceService>,
        )>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut candidate = self.saved.metadata.clone();
        let drafts = match self
            .file_ui
            .files_surface
            .as_ref()
            .map(|surface| surface.read(cx).snapshot_drafts(cx))
            .transpose()
        {
            Ok(drafts) => drafts.unwrap_or_default(),
            Err(error) => {
                self.shell
                    .push_banner(format!("Could not capture workspace drafts: {error}"));
                return;
            }
        };
        if let Err(error) = self
            .capture_selected_workspace_snapshot(&mut candidate, cx)
            .and_then(|_| {
                candidate
                    .select_workspace(Some(key.workspace.clone()))
                    .map_err(|error| error.to_string())
            })
        {
            self.shell.push_banner(error);
            return;
        }
        let controller = if let Some((handle, mount)) = fresh.as_ref() {
            let root = self
                .saved
                .session_root_override
                .clone()
                .or_else(|| crate::pi::history::index::default_session_root(&mount.canonical_root))
                .unwrap_or_else(|| mount.canonical_root.join(".pi-sessions"));
            let wake = Arc::clone(&self.background.session_wake);
            match crate::ui::sessions::controller::SessionController::from_backend(
                handle.clone(),
                key.clone(),
                root.clone(),
                Some(Arc::new(move || wake.send())),
            ) {
                Ok(controller) => Some((Rc::new(RefCell::new(controller)), root)),
                Err(error) => {
                    self.shell.push_banner(error.to_string());
                    return;
                }
            }
        } else {
            None
        };
        self.retain_selected_workspace();
        self.saved.metadata = candidate.clone();
        if !self.restore_resident(&key)
            && let Some((_, mount)) = fresh
        {
            self.workspace.workspace_root = Some(mount.canonical_root);
            let (controller, root) = controller.expect("fresh backend projection");
            self.workspace.session_root = Some(root);
            self.session_ui.sessions = Some(controller);
            self.apply_workspace_panel_preferences(&key.workspace);
            let surface =
                super::files::mount_files_surface(mount.resolver, &self.saved.metadata, window, cx);
            self.install_files_surface(surface, window, cx);
            let mut dock = super::dock::WorkspaceDock::new(window, cx);
            if let Some(snapshot) = self.saved.metadata.snapshots.get(&key.workspace)
                && let Err(error) = dock.load(snapshot.dock.clone(), window, cx)
            {
                self.shell
                    .push_banner(format!("Could not restore workspace layout: {error}"));
            }
            self.workspace.workspace_dock = Some(dock);
            self.restore_workspace_drafts(window, cx);
            self.restore_workspace_tabs(mount.tabs, window, cx);
            self.start_catalog_load();
        }
        if let Err(error) = self
            .schedule_retained_workspace_snapshots(&candidate)
            .and_then(|_| self.schedule_client_workspace_navigation(&candidate))
            .and_then(|_| self.schedule_snapshot())
        {
            self.show_settings_save_error(error);
        }
        self.apply_locale_to_retained(window, cx);
        self.drain_session_updates(window, cx);
        // A retained dock keeps its active tab, while navigator clicks move focus.
        // Restore terminal input through the same route used when mounting it.
        if let Some(dock) = self.workspace.workspace_dock.as_ref()
            && let Some((id, _)) = dock
                .terminal_slots(cx)
                .into_iter()
                .find(|(_, active)| *active)
        {
            dock.select(
                &crate::domain::workspace::WorkspaceTabKey::terminal(id),
                window,
                cx,
            );
        }
        self.persist_retained_file_drafts(drafts, window, cx);
        cx.notify();
    }

    fn persist_retained_file_drafts(
        &self,
        drafts: Vec<crate::persistence::FileDraft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let store = self.saved.draft_store.clone();
        let weak = cx.weak_entity();
        cx.spawn_in(window, async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    for draft in drafts {
                        store.save(&draft).map_err(|error| error.to_string())?;
                    }
                    Ok::<_, String>(())
                })
                .await;
            let _ = weak.update_in(cx, |view, _, cx| {
                if let Err(error) = result {
                    view.shell.push_banner(format!(
                        "Could not persist retained workspace drafts: {error}"
                    ));
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
