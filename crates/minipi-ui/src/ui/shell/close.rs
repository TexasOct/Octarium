use crate::ui::app::AppView;
use crate::ui::sessions;
use crate::ui::shell::background::SESSION_SHUTDOWN_TIMEOUT;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::domain::SessionId;
use crate::persistence::{
    ClientPreferenceCoordinator, ClientPreferenceFinalizeOutcome, PersistenceCoordinator,
    PersistenceFinalizeOutcome,
};
use crate::pi::runtime::RuntimeSupervisor;

use gpui_kit::{Context, Window};

use crate::ui::sessions::controller::SessionController;
use crate::ui::sessions::resource::CloseRequest as SessionCloseRequest;

/// Upper bound for the final persisted-snapshot flush.
pub(in crate::ui) const CLOSE_FLUSH_TIMEOUT: Duration = Duration::from_secs(2);

/// Reported when the close boundary cannot schedule or flush its final snapshot
/// because the persistence worker is already gone.
pub(in crate::ui) const CLOSE_PERSISTENCE_UNAVAILABLE: &str = "persistence worker is unavailable";

pub(in crate::ui) struct NativeAdmissionHold {
    token: minipi_backend::app::OwnerAdmissionToken,
    owner: std::sync::Arc<std::sync::Mutex<minipi_backend::app::LocalBackendOwner>>,
    executor: gpui_kit::BackgroundExecutor,
}

impl Drop for NativeAdmissionHold {
    fn drop(&mut self) {
        if let Ok(mut owner) = self.owner.try_lock() {
            owner.cancel_shutdown_admission(&self.token);
            return;
        }
        let owner = self.owner.clone();
        let token = self.token.clone();
        let executor = self.executor.clone();
        self.executor
            .spawn(async move {
                loop {
                    match owner.try_lock() {
                        Ok(mut owner) => {
                            owner.cancel_shutdown_admission(&token);
                            return;
                        }
                        Err(std::sync::TryLockError::WouldBlock) => {}
                        Err(std::sync::TryLockError::Poisoned(_)) => return,
                    }
                    executor.timer(Duration::from_millis(2)).await;
                }
            })
            .detach();
    }
}

pub(in crate::ui) struct PendingNativeClose {
    workspace: minipi_api::WorkspaceKey,
    id: SessionId,
    intent: crate::ui::sessions::controller::CloseIntentKey,
    controller: Rc<RefCell<SessionController>>,
    resource: gpui_kit::EntityId,
    prepared: Option<crate::ui::sessions::controller::CloseDecisionStatus>,
    deadline: Instant,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::ui) enum SessionShutdown {
    #[default]
    Idle,
    Stopping {
        pending: HashSet<SessionId>,
        decision: Option<SessionId>,
        deadline: Instant,
        timed_out: bool,
    },
}

/// Outcome of the bounded metadata flush performed on the native close path.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::ui) enum CloseFlushOutcome {
    /// The latest scheduled snapshot is on disk at this revision. The close path
    /// schedules one explicit final snapshot before flushing, so a successful
    /// close flush reports the revision of that close boundary.
    Persisted { revision: u64 },
    /// Every bounded attempt failed; the window still closes and the reason is
    /// reported through the shell banner.
    Failed { reason: String },
}

/// Close-path state for the final metadata flush.
///
/// `Running` and the settled variant are what make repeated native close
/// requests and reentrant callbacks harmless: a second request never starts a
/// second flush, and a late completion never queues a second window removal or
/// overwrites settled close state.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(in crate::ui) enum CloseFlush {
    #[default]
    Idle,
    Running,
    Settled(CloseFlushOutcome),
}

impl CloseFlush {
    pub(in crate::ui) fn is_running(&self) -> bool {
        matches!(self, Self::Running)
    }
}

fn metadata_outcome(outcome: PersistenceFinalizeOutcome) -> CloseFlushOutcome {
    let metadata = match outcome {
        PersistenceFinalizeOutcome::Persisted { revision } => Ok(revision),
        PersistenceFinalizeOutcome::Failed { error } => Err(error),
        PersistenceFinalizeOutcome::TimedOut => Err(format!(
            "timed out after {} seconds waiting for GUI metadata shutdown",
            CLOSE_FLUSH_TIMEOUT.as_secs()
        )),
    };
    match metadata {
        Ok(revision) => CloseFlushOutcome::Persisted { revision },
        Err(reason) => CloseFlushOutcome::Failed { reason },
    }
}

fn preference_outcome(outcome: ClientPreferenceFinalizeOutcome) -> Result<(), String> {
    match outcome {
        ClientPreferenceFinalizeOutcome::Persisted { .. } => Ok(()),
        ClientPreferenceFinalizeOutcome::Failed { error } => Err(error),
        ClientPreferenceFinalizeOutcome::TimedOut => Err(format!(
            "timed out after {} seconds waiting for client preference shutdown",
            CLOSE_FLUSH_TIMEOUT.as_secs()
        )),
    }
}

#[cfg(test)]
fn finalize_close_writers(
    timeout: Duration,
    preferences: impl FnOnce(Instant) -> Result<(), String>,
    metadata: impl FnOnce(Instant) -> CloseFlushOutcome,
) -> CloseFlushOutcome {
    let deadline = Instant::now() + timeout;
    let preference_result = preferences(deadline);
    combine_writer_outcomes(preference_result, metadata(deadline))
}

fn combine_writer_outcomes(
    preference_result: Result<(), String>,
    mut outcome: CloseFlushOutcome,
) -> CloseFlushOutcome {
    if let Err(mut reason) = preference_result {
        if let CloseFlushOutcome::Failed {
            reason: metadata_reason,
        } = outcome
        {
            reason.push_str("; ");
            reason.push_str(&metadata_reason);
        }
        outcome = CloseFlushOutcome::Failed { reason };
    }
    outcome
}

/// Terminal delivery is independent of retirement. This detached application
/// task captures a real executor owner (the scheduler callback itself is Weak).
/// Failed delivery or window removal cannot abandon either original writer.
/// Cleanup can continue while the application is alive; process exit is a
/// separate boundary under the unchanged platform quit policy.
fn retire_close_writers(
    executor: gpui_kit::BackgroundExecutor,
    preferences: Option<ClientPreferenceCoordinator>,
    persistence: PersistenceCoordinator,
    deadline: Instant,
) -> std::sync::mpsc::Receiver<CloseFlushOutcome> {
    let mut preferences = preferences.map(|writer| writer.begin_finalization(deadline));
    let mut metadata = persistence.begin_finalization(deadline);
    spawn_writer_retirement(executor, move || {
        let preference = match preferences.as_mut() {
            Some(writer) => writer.poll().map(preference_outcome),
            None => Some(Ok(())),
        };
        let snapshot = metadata.poll().map(metadata_outcome);
        let outcome = preference
            .zip(snapshot)
            .map(|(preference, snapshot)| combine_writer_outcomes(preference, snapshot));
        let retired = metadata.retirement_complete()
            && preferences
                .as_ref()
                .is_none_or(|writer| writer.retirement_complete());
        (outcome, retired)
    })
}

fn spawn_writer_retirement(
    executor: gpui_kit::BackgroundExecutor,
    mut poll: impl FnMut() -> (Option<CloseFlushOutcome>, bool) + Send + 'static,
) -> std::sync::mpsc::Receiver<CloseFlushOutcome> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let owned_executor = executor.clone();
    executor
        .spawn(async move {
            let mut delivery = Some(sender);
            loop {
                let (outcome, retired) = poll();
                if let Some(outcome) = outcome
                    && let Some(sender) = delivery.take()
                {
                    let _ = sender.send(outcome);
                }
                if retired && delivery.is_none() {
                    break;
                }
                owned_executor.timer(Duration::from_millis(2)).await;
            }
        })
        .detach();
    receiver
}

impl AppView {
    pub(in crate::ui) fn ensure_finalization_deadline(&mut self) -> Instant {
        let deadline = *self
            .shutdown
            .finalization_deadline
            .get_or_insert_with(|| Instant::now() + SESSION_SHUTDOWN_TIMEOUT + CLOSE_FLUSH_TIMEOUT);
        if let SessionShutdown::Stopping {
            deadline: session_deadline,
            ..
        } = &mut self.shutdown.session_shutdown
        {
            *session_deadline = deadline;
        }
        deadline
    }
    pub(in crate::ui) fn cancel_native_session_owners(&mut self, cx: &mut Context<Self>) {
        for (id, key) in &self.shutdown.session_owners {
            if let Some(controller) = self.workspace_controller(key) {
                controller.borrow_mut().withdraw_native_preparation(id, cx);
            }
        }
        self.shutdown.pending_native_close = None;
        // Drop either reclaims synchronously through try access or hands the
        // exact hold to application-owned cleanup; GPUI never waits for it.
        self.shutdown.owner_admission = None;
        self.shutdown.native_close_cancelled = true;
    }

    pub(in crate::ui) fn hold_native_owner_admission(
        &mut self,
        cx: &Context<Self>,
    ) -> Result<Option<Instant>, String> {
        let deadline = self.ensure_finalization_deadline();
        if Instant::now() >= deadline {
            return Err("Application finalization deadline exceeded".into());
        }
        if self.shutdown.owner_admission.is_none()
            && let Some(owner) = &self.saved.backend_owner
        {
            let token = match owner.try_lock() {
                Ok(mut owner) => owner
                    .hold_shutdown_admission(deadline)
                    .map_err(|error| error.to_string())?,
                Err(std::sync::TryLockError::WouldBlock) => return Ok(None),
                Err(std::sync::TryLockError::Poisoned(_)) => {
                    return Err("Backend owner lock failed".into());
                }
            };
            self.shutdown.owner_admission = Some(NativeAdmissionHold {
                token,
                owner: owner.clone(),
                executor: cx.background_executor().clone(),
            });
        }
        Ok(Some(deadline))
    }

    pub(in crate::ui) fn defer_native_close(
        &mut self,
        workspace: &minipi_api::WorkspaceKey,
        id: &SessionId,
        intent: &crate::ui::sessions::controller::CloseIntentKey,
        prepared: Option<&crate::ui::sessions::controller::CloseDecisionStatus>,
    ) {
        if self.shutdown.pending_native_close.is_some() {
            return;
        }
        let Some(controller) = self.workspace_controller(workspace) else {
            return;
        };
        let Some(resource) = controller
            .borrow()
            .resource(id)
            .map(|resource| resource.entity_id())
        else {
            return;
        };
        let deadline = self.ensure_finalization_deadline();
        self.shutdown.pending_native_close = Some(PendingNativeClose {
            workspace: workspace.clone(),
            id: id.clone(),
            intent: intent.clone(),
            controller,
            resource,
            prepared: prepared.cloned(),
            deadline,
        });
    }

    pub(in crate::ui) fn advance_native_admission(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(pending) = self.shutdown.pending_native_close.as_ref() else {
            return false;
        };
        let valid = !self.shutdown.native_close_cancelled
            && self.shutdown.finalization_deadline == Some(pending.deadline)
            && self
                .workspace_controller(&pending.workspace)
                .is_some_and(|controller| Rc::ptr_eq(&controller, &pending.controller))
            && pending
                .controller
                .borrow()
                .resource(&pending.id)
                .is_some_and(|resource| resource.entity_id() == pending.resource)
            && pending
                .controller
                .borrow()
                .backend_close_key(&pending.id)
                .as_ref()
                == Some(&pending.intent);
        if !valid {
            self.shutdown.pending_native_close = None;
            return true;
        }
        match self.hold_native_owner_admission(cx) {
            Ok(None) => return false,
            Err(reason) => {
                self.shutdown.pending_native_close = None;
                self.shell.push_banner(reason);
                return true;
            }
            Ok(Some(_)) => {}
        }
        let pending = self.shutdown.pending_native_close.take().unwrap();
        let outcome = match &pending.prepared {
            Some(crate::ui::sessions::controller::CloseDecisionStatus::Prepared {
                token,
                lease,
            }) => pending.controller.borrow_mut().commit_prepared_close(
                &pending.intent,
                token,
                lease,
                Instant::now(),
                cx,
            ),
            _ => pending.controller.borrow_mut().commit_close_intent(
                &pending.intent,
                Instant::now(),
                cx,
            ),
        };
        if let Err(error) = outcome
            && error != crate::ui::sessions::controller::CommandFeedback::Busy
        {
            self.shell
                .push_banner(format!("Could not close original session: {error:?}"));
        }
        true
    }

    /// Route native close through dirty-file and session decisions before final persistence.
    pub(in crate::ui) fn request_window_close(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.workspace_switch_committing() {
            self.shell
                .push_banner("Wait for the outgoing workspace to finish closing".into());
            cx.notify();
            return false;
        }
        self.cancel_workspace_switch(window, cx);
        let Some(generation) = self.workspace.workspace_switch_generation.checked_add(1) else {
            self.shell
                .push_banner("Workspace selection identity exhausted".into());
            cx.notify();
            return false;
        };
        self.workspace.workspace_switch_generation = generation;
        self.workspace.pending_workspace_switch = None;
        if let Some(cancelled) = self.workspace.selection_cancellation.take() {
            cancelled.store(true, std::sync::atomic::Ordering::Release);
        }
        self.workspace.selection_pending = false;
        if self.file_ui.file_close_requested
            || !matches!(self.shutdown.session_shutdown, SessionShutdown::Idle)
            || self.shutdown.window_remove_scheduled
            || !matches!(self.shutdown.close_flush, CloseFlush::Idle)
        {
            return false;
        }

        if self.saved.startup_metadata_request.is_some() {
            // Startup metadata never restores editor text today. We still wait
            // for mount so a future restored-resource implementation cannot be
            // skipped by closing during startup.
            self.file_ui.file_close_requested = true;
            self.file_ui.closing_file_id = None;
            return false;
        }

        self.shutdown.foreground_before_close = self.selected_workspace_key();
        if let Some(key) = self.next_hidden_file_decision(cx) {
            self.show_resident_for_teardown(&key);
        }

        let Some(surface) = self.file_ui.files_surface.clone() else {
            self.file_ui.file_close_requested = true;
            self.begin_session_shutdown(window, cx);
            return false;
        };
        let unresolved = Self::files_requiring_close(&surface, cx);
        self.file_ui.file_close_requested = true;
        if let Some(file_id) = unresolved.into_iter().next() {
            self.request_file_close(surface, file_id, window, cx);
        } else {
            // File decisions are complete, but FilesSurface::teardown is
            // irreversible. Keep the tree/editor alive until sessions are
            // confirmed stopped; Cancel must leave the workspace usable.
            self.begin_session_shutdown(window, cx);
        }
        false
    }

    pub(in crate::ui) fn defer_file_close_progress(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            if let Some(view) = view.upgrade() {
                view.update(cx, |view, cx| {
                    view.continue_file_close(window, cx);
                });
            }
        });
    }

    pub(in crate::ui) fn continue_file_close(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.file_ui.file_close_requested
            || self.file_ui.closing_file_id.is_some()
            || self.shutdown.window_remove_scheduled
            || self.shutdown.close_flush.is_running()
        {
            return;
        }
        let Some(surface) = self.file_ui.files_surface.clone() else {
            self.begin_session_shutdown(window, cx);
            return;
        };
        if let Some(file_id) = Self::files_requiring_close(&surface, cx).into_iter().next() {
            self.request_file_close(surface, file_id, window, cx);
            return;
        }
        if let Some(key) = self.next_hidden_file_decision(cx) {
            self.file_ui.file_close_requested = false;
            self.show_resident_for_teardown(&key);
            self.file_ui.file_close_requested = true;
            self.continue_file_close(window, cx);
            return;
        }
        self.begin_session_shutdown(window, cx);
    }

    /// Enters the session stage only after file teardown has succeeded. A
    /// pending decision is left for the user; no active runtime is stopped
    /// until Stop and Close is explicitly confirmed.
    pub(in crate::ui) fn begin_session_shutdown(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.shutdown.session_shutdown, SessionShutdown::Idle) {
            return;
        }
        // Capture the dock and per-session state while the resources are still
        // alive: native close releases every session before the final snapshot
        // is scheduled, so a later capture could no longer read their drafts or
        // selection.
        let mut captured = self.saved.metadata.clone();
        if let Err(error) = self.capture_all_workspace_snapshots(&mut captured, cx) {
            self.shell
                .push_banner(format!("Could not snapshot the workspace: {error}"));
        } else {
            self.saved.metadata = captured;
        }
        let owners = self.resident_session_owners();
        let Some(controller) = owners.first().map(|(_, controller)| controller.clone()) else {
            self.begin_close_persistence(window, cx);
            return;
        };
        // A product close can leave a retained resource outside the current
        // catalog ordering, so close every open identity before persistence.
        // The controller, not the discovery catalog, owns every open tab.
        // Include controller-only restored resources in native shutdown.
        self.shutdown.session_owners.clear();
        let mut ids = Vec::new();
        for (key, controller) in owners {
            for id in controller.borrow().open_ids() {
                self.shutdown.session_owners.insert(id.clone(), key.clone());
                ids.push(id);
            }
        }
        ids.sort_by(|a, b| a.0.cmp(&b.0));
        ids.dedup();
        self.shutdown.closing_sessions.extend(ids.iter().cloned());
        self.shutdown.native_close_cancelled = false;
        // Freeze session interaction before calling request_close on any member.
        self.shutdown.session_shutdown = SessionShutdown::Stopping {
            pending: ids.iter().cloned().collect(),
            decision: None,
            deadline: Instant::now() + SESSION_SHUTDOWN_TIMEOUT,
            timed_out: false,
        };
        // Request one close at a time. This guarantees that a later session is
        // untouched if the user cancels the first active close decision.
        self.request_next_native_session_close(&controller, cx);
        self.advance_session_shutdown(window, cx);
    }

    pub(in crate::ui) fn request_next_native_session_close(
        &mut self,
        _controller: &Rc<RefCell<SessionController<RuntimeSupervisor>>>,
        cx: &mut Context<Self>,
    ) {
        let SessionShutdown::Stopping {
            pending, decision, ..
        } = &self.shutdown.session_shutdown
        else {
            return;
        };
        if decision.is_some() {
            return;
        }
        let mut unopened: Vec<_> = pending
            .iter()
            .filter(|id| {
                self.shutdown
                    .session_owners
                    .get(*id)
                    .and_then(|key| self.workspace_controller(key))
                    .is_some_and(|controller| {
                        controller.borrow().resource(id).is_some_and(|resource| {
                            matches!(
                                resource.read_with(cx, |resource, _| resource.close_phase()),
                                sessions::resource::ClosePhase::Open
                            )
                        })
                    })
            })
            .cloned()
            .collect();
        unopened.sort_by(|a, b| a.0.cmp(&b.0));
        if let Some(id) = unopened.into_iter().next()
            && let Some(controller) = self
                .shutdown
                .session_owners
                .get(&id)
                .and_then(|key| self.workspace_controller(key))
        {
            if controller
                .borrow()
                .resource(&id)
                .is_some_and(|resource| !resource.read(cx).has_active_work())
            {
                self.ensure_finalization_deadline();
            }
            if controller.borrow_mut().request_close_until(
                &id,
                Instant::now(),
                self.shutdown.finalization_deadline,
                cx,
            ) == Some(SessionCloseRequest::AwaitDecision)
                && let SessionShutdown::Stopping { decision, .. } =
                    &mut self.shutdown.session_shutdown
            {
                *decision = Some(id);
            }
        }
    }

    /// A controller removes a resource only after its matching generation's
    /// stop acknowledgement. No timeout can be mistaken for a stopped process.
    pub(in crate::ui) fn advance_session_shutdown(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let controllers: std::collections::HashMap<_, _> = self
            .shutdown
            .session_owners
            .iter()
            .filter_map(|(id, key)| {
                self.workspace_controller(key)
                    .map(|controller| (id.clone(), controller))
            })
            .collect();
        let SessionShutdown::Stopping {
            pending, decision, ..
        } = &mut self.shutdown.session_shutdown
        else {
            return;
        };
        pending.retain(|id| {
            controllers
                .get(id)
                .is_some_and(|controller| controller.borrow().is_open(id))
        });
        let mut undecided: Vec<_> = pending
            .iter()
            .filter(|id| {
                controllers.get(*id).is_some_and(|controller| {
                    controller.borrow().resource(id).is_some_and(|resource| {
                        matches!(
                            resource.read_with(cx, |resource, _| resource.close_phase()),
                            sessions::resource::ClosePhase::Decision { .. }
                        )
                    })
                })
            })
            .cloned()
            .collect();
        undecided.sort_by(|a, b| a.0.cmp(&b.0));
        *decision = undecided.into_iter().next();
        if self.shutdown.native_close_cancelled {
            // Keep the original owner while its uncommitted preparation is
            // asynchronously cancelled, as well as any already admitted stop.
            // Dropping that owner early would strand closing_sessions markers.
            pending.retain(|id| {
                controllers.get(id).is_some_and(|controller| {
                    let controller = controller.borrow();
                    controller.backend_close_key(id).is_some()
                        || controller.resource(id).is_some_and(|resource| {
                            matches!(
                                resource.read_with(cx, |resource, _| resource.close_phase()),
                                sessions::resource::ClosePhase::Stopping { .. }
                                    | sessions::resource::ClosePhase::ForceStopping { .. }
                            )
                        })
                })
            });
            if pending.is_empty() {
                for (id, controller) in &controllers {
                    if controller.borrow().resource(id).is_some_and(|resource| {
                        matches!(
                            resource.read(cx).close_phase(),
                            sessions::resource::ClosePhase::Open
                        )
                    }) {
                        self.shutdown.closing_sessions.remove(id);
                    }
                }
                self.shutdown.session_shutdown = SessionShutdown::Idle;
                self.shutdown.session_owners.clear();
                self.file_ui.file_close_requested = false;
                self.shutdown.native_close_cancelled = false;
                self.shutdown.finalization_deadline = None;
                if let Some(key) = self.shutdown.foreground_before_close.take() {
                    self.show_resident_for_teardown(&key);
                }
                cx.notify();
            }
            return;
        }
        if decision.is_none()
            && let Some(controller) = controllers.values().next()
        {
            self.request_next_native_session_close(controller, cx);
        }
        let SessionShutdown::Stopping {
            pending,
            decision,
            deadline,
            timed_out,
        } = &mut self.shutdown.session_shutdown
        else {
            return;
        };
        pending.retain(|id| {
            controllers
                .get(id)
                .is_some_and(|controller| controller.borrow().is_open(id))
        });
        if pending.is_empty() {
            self.finish_session_shutdown(window, cx);
        } else if !*timed_out && decision.is_none() && Instant::now() >= *deadline {
            *timed_out = true;
            self.shell.push_banner(
                "Pi sessions did not stop within the close deadline; the window remains open"
                    .into(),
            );
            cx.notify();
        }
    }

    /// Final file teardown is deliberately last: a cancelled session close
    /// leaves the navigator and remaining editors usable. If a new file
    /// decision appeared while sessions were stopping, return to the file
    /// stage rather than dropping it or flushing an inconsistent snapshot.
    pub(in crate::ui) fn finish_session_shutdown(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let surfaces: Vec<_> = self
            .workspace
            .residents
            .values()
            .filter_map(|resident| resident.files.files_surface.clone())
            .collect();
        for surface in surfaces {
            if surface
                .update(cx, |surface, cx| surface.teardown(window, cx))
                .is_err()
            {
                self.shell.push_banner("A hidden workspace still has unresolved editor decisions; shutdown remains pending".into());
                cx.notify();
                return;
            }
        }
        if let Some(surface) = self.file_ui.files_surface.clone() {
            match surface.update(cx, |surface, cx| surface.teardown(window, cx)) {
                Ok(()) => {}
                Err(unresolved) => {
                    self.shutdown.session_shutdown = SessionShutdown::Idle;
                    if let Some(file_id) = unresolved.into_iter().next() {
                        self.request_file_close(surface, file_id, window, cx);
                    }
                    return;
                }
            }
        }
        self.begin_close_persistence(window, cx);
    }

    pub(in crate::ui) fn decide_session_close(
        &mut self,
        id: &SessionId,
        confirm: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(key) = self.removal_decision()
            && &key.session == id
        {
            self.decide_workspace_removal(&key, confirm, cx);
            return;
        }
        if self
            .workspace
            .workspace_switch_state
            .as_ref()
            .and_then(|state| state.decision.as_ref())
            == Some(id)
        {
            if !confirm {
                self.cancel_workspace_switch(window, cx);
                return;
            }
            self.approve_switch_session(id, window, cx);
            return;
        }
        let scoped = self
            .shutdown
            .session_owners
            .get(id)
            .cloned()
            .or_else(|| self.selected_workspace_key())
            .and_then(|workspace| {
                let intent = self
                    .workspace_controller(&workspace)?
                    .borrow()
                    .backend_close_key(id)?;
                Some((workspace, intent))
            });
        if let Some((workspace, intent)) = scoped {
            self.decide_scoped_session_close(&workspace, id, &intent, confirm, window, cx);
            return;
        }
        let Some(controller) = self.session_ui.sessions.clone() else {
            return;
        };
        if !controller.borrow().is_open(id) {
            return;
        }
        let native = matches!(&self.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(pending), .. } if pending == id);
        if confirm {
            let outcome = controller
                .borrow_mut()
                .confirm_stop_and_close(id, Instant::now(), cx);
            if let Err(error) = outcome {
                self.session_feedback(id, error, cx);
                return;
            }
        } else if native {
            // Cancel leaves active decisions and their runtimes unchanged.
            // Idle generations already stopping still wait for matching stop
            // acknowledgements; they cannot be made open again. The native
            // close is cancelled and never starts persistence afterward.
            let pending = match &self.shutdown.session_shutdown {
                SessionShutdown::Stopping { pending, .. } => pending.clone(),
                SessionShutdown::Idle => HashSet::new(),
            };
            for pending_id in pending {
                controller.borrow_mut().cancel_close(&pending_id, cx);
            }
            self.shutdown.native_close_cancelled = true;
            self.shutdown.closing_sessions.retain(|id| {
                controller.borrow().resource(id).is_some_and(|resource| {
                    !matches!(
                        resource.read_with(cx, |resource, _| resource.close_phase()),
                        sessions::resource::ClosePhase::Open
                    )
                })
            });
        } else {
            controller.borrow_mut().cancel_close(id, cx);
            self.shutdown.closing_sessions.remove(id);
        }
        self.shutdown.product_close_decision = None;
        if native {
            self.advance_session_shutdown(window, cx);
        }
        cx.notify();
    }

    /// Product tab close goes through the controller, not SessionPanel's
    /// directive-only request_close. Dock integration can call the same bridge.
    pub(in crate::ui) fn request_session_close(&mut self, id: &SessionId, cx: &mut Context<Self>) {
        if self.is_closing() || self.workspace.workspace_switch_state.is_some() {
            return;
        }
        let Some(controller) = self.session_ui.sessions.clone() else {
            return;
        };
        if controller.borrow().is_open(id) {
            self.shutdown.closing_sessions.insert(id.clone());
            let resource = controller.borrow().resource(id).unwrap().entity_id();
            let binding = controller.borrow().opening_binding(id, cx);
            let workspace = self.selected_workspace_key();
            let decision = controller
                .borrow_mut()
                .request_close(id, Instant::now(), cx);
            if !self.shutdown.product_closes.iter().any(|target| {
                target.workspace == workspace
                    && target.id == *id
                    && target.resource == resource
                    && Rc::ptr_eq(&target.controller, &controller)
            }) {
                self.shutdown.product_closes.push(ProductCloseTarget {
                    workspace,
                    id: id.clone(),
                    resource,
                    binding,
                    intent: controller.borrow().backend_close_key(id),
                    controller: controller.clone(),
                });
            }
            if decision == Some(SessionCloseRequest::AwaitDecision) {
                self.shutdown.product_close_decision = Some(id.clone());
            }
        }
        cx.notify();
    }

    /// Starts the final, bounded metadata flush that runs after dirty-file
    /// teardown and confirmed session release, before `Window::remove_window`.
    ///
    /// The coordinator owns the only handle to the persistence worker, so the
    /// close path takes ownership of it and moves it to a background task. The
    /// window is removed only after that task reports back, which keeps the
    /// encode, write, `sync_all`, and atomic replace off the UI thread while
    /// still guaranteeing the latest scheduled snapshot reaches disk before
    /// removal.
    ///
    /// The last write boundary is an explicit snapshot scheduled here, not
    /// whatever a debounced update happened to leave pending. A failure to
    /// schedule or flush that snapshot is reported through
    /// `CloseFlushOutcome::Failed`; the window still closes.
    pub(in crate::ui) fn begin_close_persistence(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.shutdown.close_flush, CloseFlush::Idle) {
            return;
        }
        if self.defer_close_for_terminals(window, cx) {
            return;
        }
        match self.hold_native_owner_admission(cx) {
            Ok(None) => return,
            Err(reason) => {
                self.shutdown.close_flush =
                    CloseFlush::Settled(CloseFlushOutcome::Failed { reason });
                cx.notify();
                return;
            }
            Ok(Some(_)) => {}
        }
        // Schedule the explicit close-boundary snapshot before taking the
        // coordinator. Persisted mutations are already rejected while closing,
        // so this revision is the last write boundary and the flush below
        // commits exactly this state instead of whatever happened to be
        // pending. A failure here is reported, never treated as success.
        let mut final_state = self.saved.metadata.clone();
        if let Err(reason) = self
            .capture_selected_workspace_snapshot(&mut final_state, cx)
            .and_then(|_| {
                self.saved.metadata = final_state;
                self.schedule_client_preferences()?;
                if self.workspace_layout_uses_activated_store() {
                    self.schedule_client_workspace_snapshot(&self.saved.metadata.clone())?;
                }
                self.schedule_final_close_snapshot()
            })
        {
            self.settle_close_persistence(CloseFlushOutcome::Failed { reason }, window, cx);
            return;
        }
        let persistence = self
            .saved
            .persistence
            .take()
            .expect("a scheduled final snapshot implies the coordinator is present");
        // Both writers share one deadline. Each consumes its coordinator even
        // if the remaining budget is zero, so Drop cannot extend the wait.
        let client_preferences = self.saved.client_preferences.take();
        let deadline = self.ensure_finalization_deadline();
        self.shutdown.close_flush = CloseFlush::Running;
        let executor = cx.background_executor().clone();
        let outcome =
            retire_close_writers(executor.clone(), client_preferences, persistence, deadline);
        cx.spawn(async move |this, cx| {
            loop {
                match outcome.try_recv() {
                    Ok(outcome) => {
                        let _ = this.update_in(cx, |view, window, cx| {
                            view.finish_close_persistence(outcome, window, cx);
                        });
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        executor.timer(Duration::from_millis(2)).await;
                    }
                }
            }
        })
        .detach();
    }

    /// Schedules the explicit snapshot that the close flush commits.
    ///
    /// `AppView::new` installs the coordinator and `begin_close_persistence` is
    /// the only code that takes it, so its `Idle` guard makes the unavailable
    /// branch unreachable in production. It still reports a real failure rather
    /// than a fabricated revision-`0` success if a later change breaks that
    /// invariant.
    pub(in crate::ui) fn schedule_final_close_snapshot(&mut self) -> Result<(), String> {
        let Some(persistence) = self.saved.persistence.as_mut() else {
            return Err(CLOSE_PERSISTENCE_UNAVAILABLE.to_owned());
        };
        persistence
            .schedule(self.saved.metadata.clone())
            .map(|_| ())
    }

    /// Records the outcome of the final flush and queues window removal.
    ///
    /// A late or duplicated completion is ignored so settled close state stands
    /// and the window is removed exactly once.
    pub(in crate::ui) fn finish_close_persistence(
        &mut self,
        outcome: CloseFlushOutcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.shutdown.close_flush.is_running() {
            return;
        }
        self.settle_close_persistence(outcome, window, cx);
    }

    /// Settles the close flush, surfaces a failure, and queues the single
    /// window removal.
    pub(in crate::ui) fn settle_close_persistence(
        &mut self,
        outcome: CloseFlushOutcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let CloseFlushOutcome::Failed { reason } = &outcome {
            // The window still closes. The last complete snapshot on disk stays
            // the source of truth, and the reason is surfaced like any other
            // save failure.
            eprintln!("Could not save GUI metadata before closing: {reason}");
            self.shell
                .push_banner(format!("Could not save GUI metadata: {reason}"));
        }
        self.shutdown.close_flush = CloseFlush::Settled(outcome);
        // Stop the desktop-owned backend worker within the bounded finalization
        // deadline, then drain any accepted work. A timeout is reported, never
        // hidden; the worker observes the stop flag and exits on its own.
        if let Some(owner) = self.saved.backend_owner.clone() {
            let deadline = *self.shutdown.finalization_deadline.get_or_insert_with(|| {
                Instant::now() + SESSION_SHUTDOWN_TIMEOUT + CLOSE_FLUSH_TIMEOUT
            });
            let weak = cx.weak_entity();
            cx.spawn_in(window, async move |_, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        owner
                            .lock()
                            .map_err(|_| "Backend owner lock failed".to_owned())?
                            .begin_shutdown_until(deadline)
                            .map_err(|error| error.to_string())?;
                        loop {
                            let poll = owner
                                .lock()
                                .map_err(|_| "Backend owner lock failed".to_owned())?
                                .poll_shutdown()
                                .map_err(|error| error.to_string())?;
                            match poll {
                                minipi_backend::app::OwnerShutdownPoll::Complete => {
                                    return Ok::<_, String>(());
                                }
                                minipi_backend::app::OwnerShutdownPoll::Failed(error) => {
                                    return Err(error.to_string());
                                }
                                minipi_backend::app::OwnerShutdownPoll::Pending => {
                                    std::thread::sleep(Duration::from_millis(2))
                                }
                            }
                        }
                    })
                    .await;
                let _ = weak.update_in(cx, |view, window, cx| match result {
                    Ok(()) => view.schedule_window_removal(window, cx),
                    Err(reason) => {
                        view.shutdown.close_flush =
                            CloseFlush::Settled(CloseFlushOutcome::Failed {
                                reason: reason.clone(),
                            });
                        view.shell.push_banner(format!(
                            "Could not retire all backend workspaces: {reason}"
                        ));
                        cx.notify();
                    }
                });
            })
            .detach();
        } else {
            cx.notify();
            self.schedule_window_removal(window, cx);
        }
    }

    pub(in crate::ui) fn schedule_window_removal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.shutdown.window_remove_scheduled {
            return;
        }
        self.shutdown.window_remove_scheduled = true;
        window.defer(cx, |window, _| window.remove_window());
    }
}

/// Retained shutdown state owned by this UI feature.
#[derive(Clone)]
pub(in crate::ui) struct ProductCloseTarget {
    pub(in crate::ui) workspace: Option<minipi_api::WorkspaceKey>,
    pub(in crate::ui) id: SessionId,
    pub(in crate::ui) controller: Rc<RefCell<SessionController>>,
    pub(in crate::ui) resource: gpui_kit::EntityId,
    pub(in crate::ui) binding: Option<(u64, Option<minipi_api::identity::RuntimeLease>)>,
    pub(in crate::ui) intent: Option<crate::ui::sessions::controller::CloseIntentKey>,
}

pub(in crate::ui) struct ShutdownState {
    pub(in crate::ui) product_closes: Vec<ProductCloseTarget>,
    pub(in crate::ui) session_owners:
        std::collections::HashMap<SessionId, minipi_api::WorkspaceKey>,
    pub(in crate::ui) foreground_before_close: Option<minipi_api::WorkspaceKey>,
    pub(in crate::ui) finalization_deadline: Option<Instant>,
    pub(in crate::ui) owner_admission: Option<NativeAdmissionHold>,
    pub(in crate::ui) pending_native_close: Option<PendingNativeClose>,
    pub(in crate::ui) close_flush: CloseFlush,
    pub(in crate::ui) session_shutdown: SessionShutdown,
    /// Once the native close stage has begun, a session Cancel withdraws a
    /// decision but does not resurrect a runtime whose stop was already sent.
    pub(in crate::ui) native_close_cancelled: bool,
    /// Explicit product-close decisions are distinct from native shutdown.
    pub(in crate::ui) product_close_decision: Option<crate::domain::SessionId>,
    pub(in crate::ui) session_close_dialog: Option<super::notices::SessionCloseDialog>,
    pub(in crate::ui) closing_sessions: std::collections::HashSet<crate::domain::SessionId>,
    pub(in crate::ui) window_remove_scheduled: bool,
}

#[cfg(test)]
mod persistence_deadline_tests {
    use super::{CloseFlushOutcome, finalize_close_writers, spawn_writer_retirement};
    use std::cell::Cell;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    struct RetirementWindow;

    impl gpui_kit::Render for RetirementWindow {
        fn render(
            &mut self,
            _: &mut gpui_kit::Window,
            _: &mut gpui_kit::Context<Self>,
        ) -> impl gpui_kit::IntoElement {
            gpui_kit::div()
        }
    }

    #[gpui_kit::test]
    fn detached_cleanup_joins_both_real_threads_after_window_and_delivery_disappear(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        for drop_delivery in [false, true] {
            let (root, visual) = cx.add_window_view(|_, _| RetirementWindow);
            let weak = root.downgrade();
            let executor = visual.background_executor.clone();
            let mut releases = Vec::new();
            let mut workers = Vec::new();
            for _ in 0..2 {
                let (release, held) = mpsc::channel();
                let (reply, acknowledgement) = mpsc::channel();
                workers.push(Some(std::thread::spawn(move || {
                    reply.send(()).unwrap();
                    held.recv().unwrap();
                })));
                acknowledgement
                    .recv_timeout(Duration::from_secs(1))
                    .unwrap();
                releases.push(release);
            }
            let (joined, proof) = mpsc::channel();
            let mut joined = Some(joined);
            let outcome = spawn_writer_retirement(executor.clone(), move || {
                for worker in &mut workers {
                    if worker
                        .as_ref()
                        .is_some_and(std::thread::JoinHandle::is_finished)
                    {
                        worker.take().unwrap().join().unwrap();
                    }
                }
                let retired = workers.iter().all(Option::is_none);
                if retired && let Some(joined) = joined.take() {
                    joined.send(()).unwrap();
                }
                (
                    Some(CloseFlushOutcome::Failed {
                        reason: "original deadline expired".into(),
                    }),
                    retired,
                )
            });
            // Removal follows the same policy as a failed native close. Its
            // weak delivery target is gone while both actual threads remain held.
            visual.update(|window, _| window.remove_window());
            drop(root);
            visual.run_until_parked();
            assert!(weak.upgrade().is_none());
            if !drop_delivery {
                assert_eq!(
                    outcome.try_recv().unwrap(),
                    CloseFlushOutcome::Failed {
                        reason: "original deadline expired".into()
                    }
                );
                assert!(
                    matches!(outcome.try_recv(), Err(mpsc::TryRecvError::Disconnected)),
                    "terminal delivery closes after exactly one outcome while cleanup remains owned"
                );
            }
            drop(outcome);
            assert!(matches!(proof.try_recv(), Err(mpsc::TryRecvError::Empty)));
            // The application's remaining executor owner runs cleanup. No
            // view task or returned Task handle owns either original thread.
            drop(executor);
            for release in releases {
                release.send(()).unwrap();
            }
            let deadline = Instant::now() + Duration::from_secs(1);
            loop {
                visual
                    .background_executor
                    .advance_clock(Duration::from_millis(2));
                visual.run_until_parked();
                if proof.try_recv().is_ok() {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "detached task did not physically join both originals"
                );
                std::thread::yield_now();
            }
        }
    }

    #[test]
    fn two_blocked_writers_share_one_total_deadline_and_report_both_failures() {
        let (_sender, receiver) = mpsc::channel::<()>();
        let first_deadline = Cell::new(None);
        let started = Instant::now();
        let result = finalize_close_writers(
            Duration::from_millis(40),
            |deadline| {
                first_deadline.set(Some(deadline));
                assert!(
                    receiver
                        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                        .is_err()
                );
                Err("client timed out".into())
            },
            |deadline| {
                assert_eq!(Some(deadline), first_deadline.get());
                assert_eq!(
                    deadline.saturating_duration_since(Instant::now()),
                    Duration::ZERO
                );
                assert!(
                    receiver
                        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                        .is_err()
                );
                CloseFlushOutcome::Failed {
                    reason: "metadata timed out".into(),
                }
            },
        );
        assert_eq!(
            result,
            CloseFlushOutcome::Failed {
                reason: "client timed out; metadata timed out".into()
            }
        );
        assert!(started.elapsed() < Duration::from_millis(200));
    }
}
