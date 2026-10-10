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

/// Consumes the persistence coordinator and waits for its one bounded final flush.
///
/// This runs on a background task. The worker owns every encode, `write`,
/// `flush`, `sync_all`, and atomic replace.
pub(in crate::ui) fn finalize_persisted_snapshot(
    persistence: PersistenceCoordinator,
    deadline: Instant,
) -> CloseFlushOutcome {
    let metadata = match persistence.finalize(deadline.saturating_duration_since(Instant::now())) {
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

/// Consumes the client-preference coordinator and waits for its one bounded
/// final flush.
///
/// This is the close-boundary writer for appearance/theme/locale in the
/// activated `client-state-v4.json`. Like the metadata flush it runs on a
/// background task, so the encode, write, `sync_all` and atomic replace stay
/// off the UI thread. `Ok(())` is reported even when no split pair was adopted,
/// because then there is no client document to flush.
pub(in crate::ui) fn finalize_client_preferences(
    preferences: Option<ClientPreferenceCoordinator>,
    deadline: Instant,
) -> Result<(), String> {
    let Some(preferences) = preferences else {
        return Ok(());
    };
    match preferences.finalize(deadline.saturating_duration_since(Instant::now())) {
        ClientPreferenceFinalizeOutcome::Persisted { .. } => Ok(()),
        ClientPreferenceFinalizeOutcome::Failed { error } => Err(error),
        ClientPreferenceFinalizeOutcome::TimedOut => Err(format!(
            "timed out after {} seconds waiting for client preference shutdown",
            CLOSE_FLUSH_TIMEOUT.as_secs()
        )),
    }
}

fn finalize_close_writers(
    timeout: Duration,
    preferences: impl FnOnce(Instant) -> Result<(), String>,
    metadata: impl FnOnce(Instant) -> CloseFlushOutcome,
) -> CloseFlushOutcome {
    let deadline = Instant::now() + timeout;
    let preference_result = preferences(deadline);
    let mut outcome = metadata(deadline);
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

impl AppView {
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
        self.workspace.workspace_switch_generation =
            self.workspace.workspace_switch_generation.wrapping_add(1);
        self.workspace.pending_workspace_switch = None;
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
        if let Err(error) = self.capture_selected_workspace_snapshot(&mut captured, cx) {
            self.shell
                .push_banner(format!("Could not snapshot the workspace: {error}"));
        } else {
            self.saved.metadata = captured;
        }
        let Some(controller) = self.session_ui.sessions.clone() else {
            self.begin_close_persistence(window, cx);
            return;
        };
        // A product close can leave a retained resource outside the current
        // catalog ordering, so close every open identity before persistence.
        // The controller, not the discovery catalog, owns every open tab.
        // Include controller-only restored resources in native shutdown.
        let mut ids = controller.borrow().open_ids();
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
        controller: &Rc<RefCell<SessionController<RuntimeSupervisor>>>,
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
                controller.borrow().resource(id).is_some_and(|resource| {
                    matches!(
                        resource.read_with(cx, |resource, _| resource.close_phase()),
                        sessions::resource::ClosePhase::Open
                    )
                })
            })
            .cloned()
            .collect();
        unopened.sort_by(|a, b| a.0.cmp(&b.0));
        if let Some(id) = unopened.into_iter().next()
            && controller
                .borrow_mut()
                .request_close(&id, Instant::now(), cx)
                == Some(SessionCloseRequest::AwaitDecision)
            && let SessionShutdown::Stopping { decision, .. } = &mut self.shutdown.session_shutdown
        {
            *decision = Some(id);
        }
    }

    /// A controller removes a resource only after its matching generation's
    /// stop acknowledgement. No timeout can be mistaken for a stopped process.
    pub(in crate::ui) fn advance_session_shutdown(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(controller) = self.session_ui.sessions.clone() else {
            return;
        };
        let SessionShutdown::Stopping {
            pending, decision, ..
        } = &mut self.shutdown.session_shutdown
        else {
            return;
        };
        pending.retain(|id| controller.borrow().is_open(id));
        let mut undecided: Vec<_> = pending
            .iter()
            .filter(|id| {
                controller.borrow().resource(id).is_some_and(|resource| {
                    matches!(
                        resource.read_with(cx, |resource, _| resource.close_phase()),
                        sessions::resource::ClosePhase::Decision { .. }
                    )
                })
            })
            .cloned()
            .collect();
        undecided.sort_by(|a, b| a.0.cmp(&b.0));
        *decision = undecided.into_iter().next();
        if self.shutdown.native_close_cancelled {
            // Cancelled decisions are Open again; wait only for generations
            // whose stop was already issued. Never request another close.
            pending.retain(|id| {
                controller.borrow().resource(id).is_some_and(|resource| {
                    matches!(
                        resource.read_with(cx, |resource, _| resource.close_phase()),
                        sessions::resource::ClosePhase::Stopping { .. }
                            | sessions::resource::ClosePhase::ForceStopping { .. }
                    )
                })
            });
            if pending.is_empty() {
                self.shutdown.session_shutdown = SessionShutdown::Idle;
                self.file_ui.file_close_requested = false;
                self.shutdown.native_close_cancelled = false;
                cx.notify();
            }
            return;
        }
        if decision.is_none() {
            self.request_next_native_session_close(&controller, cx);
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
        pending.retain(|id| controller.borrow().is_open(id));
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
        let Some(controller) = self.session_ui.sessions.clone() else {
            return;
        };
        if !controller.borrow().is_open(id) {
            return;
        }
        let native = matches!(&self.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(pending), .. } if pending == id);
        if confirm {
            if let Err(error) =
                controller
                    .borrow_mut()
                    .confirm_stop_and_close(id, Instant::now(), cx)
            {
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
            self.shell.clear_banner();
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
            if controller
                .borrow_mut()
                .request_close(id, Instant::now(), cx)
                == Some(SessionCloseRequest::AwaitDecision)
            {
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
        self.shutdown.close_flush = CloseFlush::Running;
        let finalize = cx.background_executor().spawn(async move {
            finalize_close_writers(
                CLOSE_FLUSH_TIMEOUT,
                |deadline| finalize_client_preferences(client_preferences, deadline),
                |deadline| finalize_persisted_snapshot(persistence, deadline),
            )
        });
        cx.spawn_in(window, async move |this, cx| {
            let outcome = finalize.await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.finish_close_persistence(outcome, window, cx);
            });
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
        if let Some(mut host) = self.saved.backend_host.take()
            && let Err(error) = host.shutdown(minipi_backend::app::BACKEND_SHUTDOWN_TIMEOUT)
        {
            eprintln!("Could not stop the local backend before closing: {error}");
            self.shell
                .push_banner(format!("Could not stop the local backend: {error}"));
        }
        cx.notify();
        self.schedule_window_removal(window, cx);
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
pub(in crate::ui) struct ShutdownState {
    pub(in crate::ui) close_flush: CloseFlush,
    pub(in crate::ui) session_shutdown: SessionShutdown,
    /// Once the native close stage has begun, a session Cancel withdraws a
    /// decision but does not resurrect a runtime whose stop was already sent.
    pub(in crate::ui) native_close_cancelled: bool,
    /// Explicit product-close decisions are distinct from native shutdown.
    pub(in crate::ui) product_close_decision: Option<crate::domain::SessionId>,
    pub(in crate::ui) closing_sessions: std::collections::HashSet<crate::domain::SessionId>,
    pub(in crate::ui) window_remove_scheduled: bool,
}

#[cfg(test)]
mod persistence_deadline_tests {
    use super::{CloseFlushOutcome, finalize_close_writers};
    use std::cell::Cell;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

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
