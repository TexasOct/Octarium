use crate::ui::app::AppView;

use gpui_kit::{Context, Window};

use crate::domain::workspace::{ProjectId, WorkspaceId};

#[derive(Clone, PartialEq, Eq, Debug)]
pub(in crate::ui) enum RenameTarget {
    Project(ProjectId),
    Workspace(WorkspaceId),
}

pub(in crate::ui) struct RowRename {
    pub(in crate::ui) target: RenameTarget,
    pub(in crate::ui) input: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pub(in crate::ui) error: Option<UiText>,
    pub(in crate::ui) _enter: gpui_kit::Subscription,
}

use crate::ui::sessions::controller::{
    WorkspaceCommitOutcome, WorkspacePrepareOutcome, WorkspaceReleaseProgress,
    WorkspaceValidateOutcome,
};
use crate::ui::sessions::resource::WorkspaceSwitchPrepare;

use crate::domain::SessionId;
use crate::i18n::message::UiText;
#[cfg(test)]
use crate::i18n::message::{MessageId, UiValue};
#[cfg(test)]
use crate::ui::workspace::restore::prepare_workspace_mount;
use crate::workspaces::mount::WorkspaceMount;
use crate::workspaces::switch::WorkspaceSwitchPhase;
use std::time::Instant;

impl AppView {
    pub(in crate::ui) fn request_workspace_switch(
        &mut self,
        id: WorkspaceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.request_retained_workspace(id, window, cx);
    }

    #[cfg(test)]
    pub(in crate::ui) fn prepare_test_workspace_teardown(
        &mut self,
        id: WorkspaceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace_switch_committing() {
            self.shell
                .push_banner(self.locale.i18n.tr(MessageId::WorkspaceWaitForClose, &[]));
            cx.notify();
            return;
        }
        if let Some(state) = self.workspace.workspace_switch_state.as_ref() {
            if state
                .target_mount
                .as_ref()
                .is_some_and(|mount| mount.workspace_id == id)
                && !state.capture_started
            {
                if self.file_ui.workspace_switch_close_requested {
                    self.continue_workspace_switch(window, cx);
                } else {
                    self.confirm_workspace_switch(window, cx);
                }
            } else {
                self.shell.push_banner(
                    self.locale
                        .i18n
                        .tr(MessageId::WorkspaceFinishOrCancelFirst, &[]),
                );
                cx.notify();
            }
            return;
        }
        // A late startup load must not replace a user-initiated selection.
        self.saved.startup_metadata_request = None;
        if self.saved.metadata.active_workspace.as_ref() == Some(&id)
            && self.workspace.workspace_root.is_some()
        {
            return;
        }
        let Some(workset) = self.saved.metadata.workspaces.get(&id) else {
            self.shell
                .push_banner(self.locale.i18n.tr(MessageId::WorkspaceUnregistered, &[]));
            cx.notify();
            return;
        };
        if !self
            .saved
            .metadata
            .projects
            .contains_key(&workset.project_id)
        {
            self.shell
                .push_banner(self.locale.i18n.tr(MessageId::WorkspaceMissingProject, &[]));
            cx.notify();
            return;
        }
        let (workset, project) = crate::workspaces::service::registered_target(
            &id,
            &self.saved.metadata.workspaces,
            &self.saved.metadata.projects,
        )
        .expect("registered target checked above");
        let workset = workset.clone();
        let project = project.clone();
        self.cancel_workspace_switch(window, cx);
        let root = project.id.as_path().to_path_buf();
        let target = workset.id.clone();
        let snapshot = self.saved.metadata.snapshots.get(&target).cloned();
        let generation = self.workspace.workspace_switch_generation.wrapping_add(1);
        self.workspace.workspace_switch_generation = generation;
        let weak = cx.weak_entity();
        cx.spawn_in(window, async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let service =
                        crate::files::WorkspaceService::for_workspace(root, target.clone())
                            .map_err(|error| error.to_string())?;
                    let mount = prepare_workspace_mount(service, snapshot.as_ref())?;
                    if mount.workspace_id != target {
                        return Err("prepared workspace identity changed".to_owned());
                    }
                    Ok::<_, String>(mount)
                })
                .await;
            let _ = weak.update_in(cx, |view, window, cx| {
                if view.workspace.workspace_switch_generation != generation
                    || view.is_closing()
                    || !view.saved.metadata.workspaces.contains_key(&workset.id)
                {
                    return;
                }
                match result {
                    Ok(mount) => {
                        let id = mount.workspace_id.clone();
                        if view.saved.metadata.active_workspace.as_ref() == Some(&id)
                            && view.workspace.workspace_root.is_none()
                        {
                            view.workspace.workspace_root = Some(mount.canonical_root.clone());
                            view.apply_workspace_panel_preferences(&id);
                            view.workspace.session_root = Some(
                                std::env::var_os("MINIPI_SESSION_DIR")
                                    .map(std::path::PathBuf::from)
                                    .or_else(|| {
                                        crate::pi::history::index::default_session_root(
                                            &mount.canonical_root,
                                        )
                                    })
                                    .unwrap_or_else(|| mount.canonical_root.join(".pi-sessions")),
                            );
                            let surface = crate::ui::workspace::files::mount_files_surface(
                                mount.resolver,
                                &view.saved.metadata,
                                window,
                                cx,
                            );
                            let copy_locale = view.locale.resolved_locale();
                            let translator = std::rc::Rc::new(std::cell::RefCell::new(
                                crate::i18n::I18n::new(copy_locale),
                            ));
                            let copy: crate::ui::files::FilesCopy = std::rc::Rc::new(move |text| {
                                crate::ui::files::copy::translate(
                                    &mut translator.borrow_mut(),
                                    text,
                                )
                            });
                            surface.update(cx, |surface, cx| surface.set_copy(copy, cx));
                            view.install_files_surface(surface, window, cx);
                            let mut dock =
                                crate::ui::workspace::dock::WorkspaceDock::new(window, cx);
                            if let Some(snapshot) = view.saved.metadata.snapshots.get(&id)
                                && let Err(error) = dock.load(snapshot.dock.clone(), window, cx)
                            {
                                view.shell.push_banner(format!(
                                    "Could not restore workspace layout: {error}"
                                ));
                            }
                            view.workspace.workspace_dock = Some(dock);
                            let mut controller =
                                crate::ui::sessions::controller::SessionController::new(
                                    crate::pi::runtime::RuntimeSupervisor::new(
                                        crate::pi::runtime::RuntimeSupervisor::default_pi_path(),
                                    ),
                                    view.workspace
                                        .session_root
                                        .clone()
                                        .expect("selected workset root"),
                                );
                            let wake = std::sync::Arc::clone(&view.background.session_wake);
                            controller.set_worker_wake(std::sync::Arc::new(move || wake.send()));
                            view.session_ui.sessions =
                                Some(std::rc::Rc::new(std::cell::RefCell::new(controller)));
                            view.restore_workspace_drafts(window, cx);
                            view.restore_workspace_tabs(mount.tabs, window, cx);
                            view.start_catalog_load();
                            cx.notify();
                            return;
                        }
                        view.workspace.pending_workspace_switch =
                            Some((id, mount.resolver.clone()));
                        view.workspace.workspace_switch_state = Some(WorkspaceSwitchState {
                            token: generation,
                            phase: WorkspaceSwitchPhase::Preparing,
                            target_mount: Some(mount),
                            sessions: Vec::new(),
                            decision: None,
                            outgoing: None,
                            captured: Vec::new(),
                            capture_started: false,
                        });
                        view.confirm_workspace_switch(window, cx);
                    }
                    Err(error) => view.shell.push_banner(view.locale.i18n.tr(
                        MessageId::WorkspaceUnavailableReason,
                        &[("reason", UiValue::Text(error))],
                    )),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui) fn workspace_switch_committing(&self) -> bool {
        self.workspace
            .workspace_teardown
            .as_ref()
            .is_some_and(|state| state.committed)
            || self
                .workspace
                .workspace_switch_state
                .as_ref()
                .is_some_and(|state| state.phase == WorkspaceSwitchPhase::Committing)
    }

    pub(in crate::ui) fn cancel_workspace_switch(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace.workspace_teardown.is_some() {
            self.cancel_retained_workspace_removal(cx);
            return;
        }
        if self.workspace_switch_committing() {
            return;
        }
        if let Some(state) = self.workspace.workspace_switch_state.take()
            && let Some(controller) = self.session_ui.sessions.clone()
        {
            for (id, _, _) in state.sessions {
                controller
                    .borrow_mut()
                    .cancel_workspace_switch(&id, state.token, cx);
            }
        }
        let _ = window;
        self.file_ui.workspace_switch_close_requested = false;
        self.file_ui.closing_file_id = None;
        self.workspace.pending_workspace_switch = None;
        self.workspace.pending_project_removal = None;
        self.workspace.workspace_switch_generation =
            self.workspace.workspace_switch_generation.wrapping_add(1);
        self.shell.clear_banner();
        cx.notify();
    }

    pub(in crate::ui) fn confirm_workspace_switch(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_closing()
            || (self.workspace.pending_workspace_switch.is_none()
                && self.workspace.pending_project_removal.is_none())
            || self.workspace_switch_committing()
            || self.file_ui.workspace_switch_close_requested
        {
            return;
        }
        if let Err(error) = self.prepare_switch_sessions(cx) {
            self.shell.push_banner(error);
            cx.notify();
            return;
        }
        self.file_ui.workspace_switch_close_requested = true;
        self.continue_workspace_switch(window, cx);
    }

    fn capture_switch_drafts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.workspace.workspace_switch_state.as_mut() else {
            return;
        };
        if state.capture_started {
            return;
        }
        state.capture_started = true;
        let drafts = match self
            .file_ui
            .files_surface
            .as_ref()
            .map(|surface| surface.read(cx).snapshot_drafts(cx))
            .transpose()
        {
            Ok(drafts) => drafts.unwrap_or_default(),
            Err(error) => {
                state.capture_started = false;
                self.shell.push_banner(format!(
                    "Could not capture editor drafts: {error}. Retry the switch."
                ));
                cx.notify();
                return;
            }
        };
        state.captured = self
            .file_ui
            .files_surface
            .as_ref()
            .map(|surface| surface.read(cx).editor_revisions(cx))
            .unwrap_or_default();
        let token = state.token;
        let store = self.saved.draft_store.clone();
        let weak = cx.weak_entity();
        cx.spawn_in(window, async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    for draft in &drafts {
                        store.save(draft).map_err(|error| error.to_string())?;
                    }
                    Ok::<_, String>(())
                })
                .await;
            let _ = weak.update_in(cx, |view, window, cx| {
                let Some(state) = view
                    .workspace
                    .workspace_switch_state
                    .as_mut()
                    .filter(|state| state.token == token)
                else {
                    return;
                };
                match result {
                    Ok(()) => {
                        if let Some(surface) = view.file_ui.files_surface.as_ref()
                            && let Err(error) =
                                surface.read(cx).validate_draft_capture(&state.captured, cx)
                        {
                            state.capture_started = false;
                            view.shell.push_banner(error);
                        } else {
                            state.capture_started = false;
                            view.commit_prepared_workspace_switch(window, cx);
                        }
                    }
                    Err(error) => {
                        state.capture_started = false;
                        view.shell.push_banner(format!(
                            "Could not persist workspace drafts: {error}. Retry the switch."
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn prepare_switch_sessions(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        let token = self
            .workspace
            .workspace_switch_state
            .as_ref()
            .ok_or("Workspace target is no longer pending")?
            .token;
        let Some(controller) = self.session_ui.sessions.clone() else {
            return Ok(());
        };
        let mut ids = controller.borrow().open_ids();
        ids.sort_by(|left, right| left.0.cmp(&right.0));
        let mut prepared = Vec::new();
        for id in ids {
            let outcome = controller
                .borrow_mut()
                .prepare_workspace_switch(&id, token, cx);
            match outcome {
                WorkspacePrepareOutcome::Prepared(WorkspaceSwitchPrepare::Ready { generation }) => {
                    prepared.push((id, generation, true))
                }
                WorkspacePrepareOutcome::Prepared(WorkspaceSwitchPrepare::NeedsDecision {
                    generation,
                }) => prepared.push((id, generation, false)),
                outcome => {
                    for (prepared_id, _, _) in &prepared {
                        controller
                            .borrow_mut()
                            .cancel_workspace_switch(prepared_id, token, cx);
                    }
                    return Err(format!("Could not prepare session resources: {outcome:?}"));
                }
            }
        }
        if let Some(state) = self.workspace.workspace_switch_state.as_mut() {
            state.sessions = prepared;
        }
        Ok(())
    }

    pub(in crate::ui) fn continue_workspace_switch(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.file_ui.workspace_switch_close_requested || self.file_ui.closing_file_id.is_some()
        {
            return;
        }
        let Some((token, sessions, decision)) = self
            .workspace
            .workspace_switch_state
            .as_ref()
            .map(|state| (state.token, state.sessions.clone(), state.decision.clone()))
        else {
            return;
        };
        if decision.is_some() {
            return;
        }
        if let Some((id, _, _)) = sessions.iter().find(|(_, _, approved)| !approved) {
            self.workspace
                .workspace_switch_state
                .as_mut()
                .unwrap()
                .decision = Some(id.clone());
            cx.notify();
            return;
        }
        let _ = token;
        self.capture_switch_drafts(window, cx);
    }

    pub(in crate::ui) fn approve_switch_session(
        &mut self,
        id: &SessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((token, generation)) =
            self.workspace
                .workspace_switch_state
                .as_ref()
                .and_then(|state| {
                    state
                        .sessions
                        .iter()
                        .find(|(candidate, _, _)| candidate == id)
                        .map(|(_, generation, _)| (state.token, *generation))
                })
        else {
            return;
        };
        if self
            .workspace
            .workspace_switch_state
            .as_ref()
            .unwrap()
            .decision
            .as_ref()
            != Some(id)
        {
            return;
        }
        let Some(controller) = self.session_ui.sessions.clone() else {
            return;
        };
        let outcome = controller
            .borrow_mut()
            .approve_workspace_switch(id, token, generation, cx);
        match outcome {
            WorkspacePrepareOutcome::Prepared(WorkspaceSwitchPrepare::Ready { .. }) => {
                let state = self.workspace.workspace_switch_state.as_mut().unwrap();
                if let Some((_, _, approved)) = state
                    .sessions
                    .iter_mut()
                    .find(|(candidate, _, _)| candidate == id)
                {
                    *approved = true;
                }
                state.decision = None;
                self.continue_workspace_switch(window, cx);
            }
            outcome => {
                self.shell
                    .push_banner(format!("Session approval changed: {outcome:?}"));
                cx.notify();
            }
        }
    }

    pub(in crate::ui) fn apply_workspace_panel_preferences(&mut self, id: &WorkspaceId) {
        if let Some(snapshot) = self.saved.metadata.snapshots.get(id) {
            self.shell.shell_panels.session_visible = snapshot.navigator_visible;
            self.shell.shell_panels.session_width = snapshot.navigator_width;
            self.shell.shell_panels.workspace_visible = snapshot.files_panel_visible;
            self.shell.shell_panels.workspace_width = snapshot.files_panel_width;
        }
    }

    fn commit_prepared_workspace_switch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.pending_workspace_switch.is_none()
            && self.workspace.pending_project_removal.is_none()
        {
            return;
        }
        if self.is_closing() {
            return;
        }
        if let Some(surface) = self.file_ui.files_surface.as_ref()
            && let Err(error) = surface.read(cx).validate_draft_capture(
                &self
                    .workspace
                    .workspace_switch_state
                    .as_ref()
                    .unwrap()
                    .captured,
                cx,
            )
        {
            self.shell.push_banner(error);
            cx.notify();
            return;
        }
        if let Err(error) = self.preflight_switch_sessions(cx) {
            self.shell.push_banner(error);
            cx.notify();
            return;
        }
        let mut outgoing = self.saved.metadata.clone();
        if let Err(error) = self.capture_selected_workspace_snapshot(&mut outgoing, cx) {
            self.shell
                .push_banner(format!("Could not snapshot the current workspace: {error}"));
            cx.notify();
            return;
        }
        if let Err(error) = outgoing.validate() {
            self.shell
                .push_banner(format!("Could not validate workspace state: {error}"));
            cx.notify();
            return;
        }
        if self.saved.persistence.is_none() {
            self.shell
                .push_banner("GUI metadata persistence is unavailable; workspace unchanged".into());
            cx.notify();
            return;
        }
        if let Err(error) = self
            .saved
            .persistence
            .as_mut()
            .unwrap()
            .schedule(outgoing.clone())
        {
            self.shell
                .push_banner(format!("Could not save outgoing workspace state: {error}"));
            cx.notify();
            return;
        }
        if let Err(error) = self.preflight_switch_sessions(cx) {
            self.shell.push_banner(format!(
                "Session state changed after the outgoing snapshot was scheduled; no resources were closed: {error}"
            ));
            cx.notify();
            return;
        }
        let state = self.workspace.workspace_switch_state.as_mut().unwrap();
        state.outgoing = Some(outgoing);
        state.phase = WorkspaceSwitchPhase::Committing;
        self.file_ui.closing_file_id = None;
        self.file_ui.workspace_switch_close_requested = false;
        if let Some(surface) = self.file_ui.files_surface.as_ref() {
            let captured = self
                .workspace
                .workspace_switch_state
                .as_ref()
                .unwrap()
                .captured
                .clone();
            if let Err(error) = surface.update(cx, |surface, cx| {
                surface.release_captured_drafts(&captured, window, cx)
            }) {
                self.shell
                    .push_banner(format!("File teardown failed after draft capture: {error}"));
                cx.notify();
                return;
            }
        }
        if let Some(controller) = self.session_ui.sessions.clone() {
            let prepared = self
                .workspace
                .workspace_switch_state
                .as_ref()
                .unwrap()
                .sessions
                .clone();
            let token = self
                .workspace
                .workspace_switch_state
                .as_ref()
                .unwrap()
                .token;
            for (session, generation, approved) in &prepared {
                if !approved
                    || controller.borrow().validate_workspace_switch(
                        session,
                        token,
                        *generation,
                        cx,
                    ) != WorkspaceValidateOutcome::Ready
                {
                    self.shell.push_banner("Session state changed after file teardown began. Some file resources may be released; the old workspace remains selected.".into());
                    cx.notify();
                    return;
                }
            }
            for (session, generation, _) in prepared {
                let outcome = controller.borrow_mut().commit_workspace_switch(
                    &session,
                    token,
                    generation,
                    Instant::now(),
                    cx,
                );
                match outcome {
                    WorkspaceCommitOutcome::Released
                    | WorkspaceCommitOutcome::StopScheduled { .. } => {}
                    outcome => {
                        self.shell.push_banner(format!(
                            "Outgoing teardown is partial ({outcome:?}); some sessions may already be released. The current workspace remains selected."
                        ));
                        cx.notify();
                        return;
                    }
                }
            }
        }
        self.advance_workspace_switch_commit(window, cx);
    }

    fn preflight_switch_sessions(&self, cx: &mut Context<Self>) -> Result<(), String> {
        let Some(state) = self.workspace.workspace_switch_state.as_ref() else {
            return Err("Workspace preparation was lost".into());
        };
        let Some(controller) = self.session_ui.sessions.as_ref() else {
            return if state.sessions.is_empty() {
                Ok(())
            } else {
                Err("Session controller disappeared".into())
            };
        };
        let current = controller.borrow().open_ids();
        if current.len() != state.sessions.len()
            || state
                .sessions
                .iter()
                .any(|(id, _, _)| !current.contains(id))
        {
            return Err("Session list changed during preparation; cancel and retry".into());
        }
        if let Some(controller) = self.session_ui.sessions.clone() {
            let sessions = state.sessions.clone();
            let token = state.token;
            for (id, generation, approved) in sessions {
                if !approved
                    || controller
                        .borrow()
                        .validate_workspace_switch(&id, token, generation, cx)
                        != WorkspaceValidateOutcome::Ready
                {
                    return Err(format!(
                        "Session {id:?} changed during preparation; cancel and retry"
                    ));
                }
            }
        }
        Ok(())
    }

    pub(in crate::ui) fn advance_workspace_switch_commit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.workspace.workspace_switch_state.as_ref() else {
            return;
        };
        if state.phase != WorkspaceSwitchPhase::Committing {
            return;
        }
        if let Some(controller) = self.session_ui.sessions.clone() {
            let prepared = state.sessions.clone();
            for (session, generation, _) in prepared {
                match controller
                    .borrow()
                    .workspace_release_progress(&session, generation, cx)
                {
                    WorkspaceReleaseProgress::Released => {}
                    WorkspaceReleaseProgress::Stopping { .. }
                    | WorkspaceReleaseProgress::RetiringStart => return,
                    failure => {
                        self.shell.push_banner(format!(
                            "Outgoing teardown is partial ({failure:?}); some sessions may already be released. The current workspace remains selected."
                        ));
                        cx.notify();
                        return;
                    }
                }
            }
        }
        let Some(state) = self.workspace.workspace_switch_state.as_ref() else {
            return;
        };
        let mount = state.target_mount.clone();
        let mut candidate = state.outgoing.as_ref().unwrap().clone();
        let removal = self.workspace.pending_project_removal.clone();
        let target = mount.as_ref().map(|mount| mount.workspace_id.clone());
        if let Err(error) = candidate
            .select_workspace(target.clone())
            .map_err(|error| error.to_string())
            .and_then(|_| {
                if let Some(project) = removal.as_ref() {
                    candidate
                        .remove_project_with_workspaces(project)
                        .map_err(|error| error.to_string())
                } else {
                    Ok(())
                }
            })
            .and_then(|_| candidate.validate().map_err(|error| error.to_string()))
            .and_then(|_| {
                self.schedule_client_workspace_navigation(&candidate)?;
                self.saved
                    .persistence
                    .as_mut()
                    .ok_or_else(|| "GUI metadata persistence is unavailable".to_string())?
                    .schedule(candidate.clone())
                    .map(|_| ())
            })
        {
            self.shell.push_banner(format!(
                "Outgoing resources were released, but workspace selection was not saved: {error}. The outgoing workspace remains selected."
            ));
            cx.notify();
            return;
        }
        self.saved.metadata = candidate;
        self.shell.clear_banner();
        self.file_ui.files_surface = None;
        self.file_ui._files_expansion_subscription = None;
        self.file_ui._files_panel_open_subscription = None;
        self.file_ui._files_surface_observer = None;
        self.workspace.workspace_dock = None;
        self.session_ui.sessions = None;
        self.session_ui.catalog = crate::domain::SessionCatalog::default();
        self.session_ui.unowned_sessions.clear();
        self.session_ui.bound_panels.clear();
        self.workspace.restore_pending_sessions.clear();
        if mount.is_none() {
            self.workspace.workspace_root = None;
            self.workspace.session_root = None;
            self.workspace.pending_workspace_switch = None;
            self.workspace.pending_project_removal = None;
            self.workspace.workspace_switch_state = None;
            cx.notify();
            return;
        }
        let mount = mount.unwrap();
        let id = mount.workspace_id;
        let root = mount.canonical_root;
        let service = mount.resolver;
        let tabs = mount.tabs;
        self.workspace.workspace_root = Some(root.clone());
        self.workspace.session_root = Some(
            std::env::var_os("MINIPI_SESSION_DIR")
                .map(std::path::PathBuf::from)
                .or_else(|| crate::pi::history::index::default_session_root(&root))
                .unwrap_or_else(|| root.join(".pi-sessions")),
        );
        self.apply_workspace_panel_preferences(&id);
        let surface = crate::ui::workspace::files::mount_files_surface(
            service,
            &self.saved.metadata,
            window,
            cx,
        );
        let copy_locale = self.locale.resolved_locale();
        let translator =
            std::rc::Rc::new(std::cell::RefCell::new(crate::i18n::I18n::new(copy_locale)));
        let copy: crate::ui::files::FilesCopy = std::rc::Rc::new(move |text| {
            crate::ui::files::copy::translate(&mut translator.borrow_mut(), text)
        });
        surface.update(cx, |surface, cx| surface.set_copy(copy, cx));
        self.install_files_surface(surface, window, cx);
        let mut dock = crate::ui::workspace::dock::WorkspaceDock::new(window, cx);
        if let Some(snapshot) = self.saved.metadata.snapshots.get(&id)
            && let Err(error) = dock.load(snapshot.dock.clone(), window, cx)
        {
            self.shell
                .push_banner(format!("Could not restore workspace layout: {error}"));
        }
        self.workspace.workspace_dock = Some(dock);
        self.session_ui.sessions = self.catalog_source().and_then(|(handle, key)| {
            let wake = std::sync::Arc::clone(&self.background.session_wake);
            match crate::ui::sessions::controller::SessionController::from_backend(
                handle,
                key,
                self.workspace
                    .session_root
                    .clone()
                    .expect("selected workset root"),
                Some(std::sync::Arc::new(move || wake.send())),
            ) {
                Ok(controller) => Some(std::rc::Rc::new(std::cell::RefCell::new(controller))),
                Err(error) => {
                    self.shell.push_banner(error.to_string());
                    None
                }
            }
        });
        self.workspace.pending_workspace_switch = None;
        self.workspace.workspace_switch_state = None;
        self.restore_workspace_drafts(window, cx);
        self.restore_workspace_tabs(tabs, window, cx);
        self.start_catalog_load();
        cx.notify();
    }
}

pub(in crate::ui) struct WorkspaceSwitchState {
    pub(in crate::ui) token: u64,
    pub(in crate::ui) phase: WorkspaceSwitchPhase,
    pub(in crate::ui) target_mount: Option<WorkspaceMount<crate::files::WorkspaceService>>,
    pub(in crate::ui) sessions: Vec<(crate::domain::SessionId, Option<u64>, bool)>,
    pub(in crate::ui) decision: Option<crate::domain::SessionId>,
    pub(in crate::ui) outgoing: Option<crate::persistence::UiStateV3>,
    pub(in crate::ui) captured: Vec<(crate::domain::workspace::WorkspaceFileId, u64)>,
    pub(in crate::ui) capture_started: bool,
}

/// Retained workspace state owned by this UI feature.
pub(in crate::ui) struct WorkspaceUiState {
    pub(in crate::ui) workspace_teardown: Option<super::teardown::WorkspaceTeardown>,
    pub(in crate::ui) removal_file_dialog: Option<super::teardown::FileRemovalDialog>,
    pub(in crate::ui) residents:
        std::collections::HashMap<minipi_api::WorkspaceKey, super::residency::ResidentWorkspace>,
    pub(in crate::ui) acquire_tokens: std::collections::HashMap<
        minipi_api::WorkspaceKey,
        minipi_backend::app::WorkspaceAcquireToken,
    >,
    pub(in crate::ui) selection_pending: bool,
    pub(in crate::ui) selection_cancellation: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    pub(in crate::ui) selection_deadline: Option<Instant>,
    pub(in crate::ui) catalog_pending: bool,
    /// The selected workspace root, or `None` while nothing is selected. Session
    /// discovery and creation are gated on this being present.
    pub(in crate::ui) workspace_root: Option<std::path::PathBuf>,
    pub(in crate::ui) session_root: Option<std::path::PathBuf>,
    pub(in crate::ui) workspace_switch_generation: u64,
    pub(in crate::ui) pending_workspace_switch: Option<(
        crate::domain::workspace::WorkspaceId,
        crate::files::WorkspaceService,
    )>,
    pub(in crate::ui) workspace_switch_state: Option<WorkspaceSwitchState>,
    pub(in crate::ui) restore_pending_sessions: Vec<crate::domain::SessionId>,
    pub(in crate::ui) workspace_dock: Option<crate::ui::workspace::dock::WorkspaceDock>,
    pub(in crate::ui) rename: Option<RowRename>,
    /// Confirmed project removal waits for the complete resource-release protocol.
    pub(in crate::ui) pending_project_removal: Option<ProjectId>,
}
