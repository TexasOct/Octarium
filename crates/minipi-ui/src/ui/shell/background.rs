use crate::ui::app::AppView;
use crate::ui::shell::close::SessionShutdown;
use std::future::poll_fn;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::task::{Poll, Waker};
use std::thread;
use std::time::{Duration, Instant};

use crate::domain::SessionSummary;
use crate::persistence::{PersistenceCoordinator, PersistenceEvent};
use crate::pi::history::index::discover_sessions;
use gpui_kit::{Context, Window};

/// The controller stops each idle attached runtime on a worker and reports a
/// generation-bearing acknowledgement on a later drain. This bounds how long the
/// shell waits for those acknowledgements before it proceeds with its own
/// bounded metadata flush and reports the failure.
pub(in crate::ui) const SESSION_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);
pub(in crate::ui) const IDLE_RUNTIME_GRACE: Duration = Duration::from_secs(5);

/// A worker posts at most one pending wake. The background executor waits for
/// it without occupying a thread, then the foreground schedules a GPUI frame.
pub(in crate::ui) struct SessionFrameWake {
    sender: SyncSender<()>,
    waiter: Arc<Mutex<Option<Waker>>>,
    // GPUI's headless scheduler refuses a runnable enqueued from an OS
    // worker. Tests forward only wake tokens already posted by a worker.
    #[cfg(test)]
    scheduler_thread: thread::ThreadId,
    #[cfg(test)]
    worker_wake_pending: std::sync::atomic::AtomicBool,
}

impl SessionFrameWake {
    /// Headless GPUI cannot enqueue a foreground task from an OS thread, so a
    /// test may hand one worker-posted wake to the test scheduler. A full slot
    /// still counts as a pending wake: the channel token the slot already holds
    /// reports the same coalesced wake.
    #[cfg(test)]
    pub(in crate::ui) fn deliver_worker_wake(&self) -> bool {
        if !self
            .worker_wake_pending
            .swap(false, std::sync::atomic::Ordering::AcqRel)
        {
            return false;
        }
        if let Some(waiter) = self.waiter.lock().unwrap().take() {
            waiter.wake();
        }
        true
    }

    pub(in crate::ui) fn send(&self) {
        #[cfg(test)]
        if thread::current().id() != self.scheduler_thread {
            self.worker_wake_pending
                .store(true, std::sync::atomic::Ordering::Release);
        }
        match self.sender.try_send(()) {
            Ok(()) => {
                #[cfg(test)]
                if thread::current().id() != self.scheduler_thread {
                    return;
                }
                if let Some(waiter) = self.waiter.lock().unwrap().take() {
                    waiter.wake();
                }
            }
            Err(TrySendError::Full(()) | TrySendError::Disconnected(())) => {}
        }
    }
}

pub(in crate::ui) struct SessionFrameReceiver {
    receiver: Receiver<()>,
    waiter: Arc<Mutex<Option<Waker>>>,
}

impl SessionFrameReceiver {
    pub(in crate::ui) async fn recv(&mut self) -> bool {
        poll_fn(move |cx| {
            match self.receiver.try_recv() {
                Ok(()) => return Poll::Ready(true),
                Err(TryRecvError::Disconnected) => return Poll::Ready(false),
                Err(TryRecvError::Empty) => {}
            }
            // Register first, then check again: a worker may send while the
            // receiver is being parked. The channel token is never lost.
            *self.waiter.lock().unwrap() = Some(cx.waker().clone());
            match self.receiver.try_recv() {
                Ok(()) => {
                    self.waiter.lock().unwrap().take();
                    Poll::Ready(true)
                }
                Err(TryRecvError::Disconnected) => Poll::Ready(false),
                Err(TryRecvError::Empty) => Poll::Pending,
            }
        })
        .await
    }
}

pub(in crate::ui) fn session_frame_channel() -> (Arc<SessionFrameWake>, SessionFrameReceiver) {
    let (sender, receiver) = mpsc::sync_channel(1);
    let waiter = Arc::new(Mutex::new(None));
    (
        Arc::new(SessionFrameWake {
            sender,
            waiter: Arc::clone(&waiter),
            #[cfg(test)]
            scheduler_thread: thread::current().id(),
            #[cfg(test)]
            worker_wake_pending: std::sync::atomic::AtomicBool::new(false),
        }),
        SessionFrameReceiver { receiver, waiter },
    )
}

pub(in crate::ui) enum BackgroundEvent {
    TypedSessions(crate::ui::sessions::controller::TypedCatalogOutcome),
    Sessions(
        Option<crate::domain::workspace::WorkspaceId>,
        u64,
        Result<Vec<SessionSummary>, String>,
    ),
}

/// Session stage of the native window close.
impl AppView {
    /// The genuine current host agreement, also checked at result publication.
    pub(in crate::ui) fn catalog_source(
        &self,
    ) -> Option<(minipi_api::BackendHandle, minipi_api::WorkspaceKey)> {
        let host = self.saved.backend_host.as_ref()?;
        let workspace = self.saved.metadata.active_workspace.as_ref()?;
        let workset = self.saved.metadata.workspaces.get(workspace)?;
        let project = self.saved.metadata.projects.get(&workset.project_id)?;
        if self.workspace.workspace_root.as_deref() != Some(project.id.as_path()) {
            return None;
        }
        let binding = host.binding();
        let key = host.workspace()?;
        let service = host.service_id()?;
        let handle = host.handle()?;
        (key.workspace == *workspace
            && key.backend == *host.backend_id()
            && binding.workspace() == Some(key)
            && binding.service() == Some(&service)
            && handle.identity() == service)
            .then(|| (handle, key.clone()))
    }

    fn catalog_scope_matches(
        &self,
        workspace: &minipi_api::WorkspaceKey,
        service: &minipi_api::ServiceId,
    ) -> bool {
        self.catalog_source()
            .is_some_and(|(handle, key)| &key == workspace && handle.identity() == *service)
    }

    fn detach_stale_catalog(&mut self) {
        if let Some(controller) = self.session_ui.sessions.as_ref() {
            let stale = controller
                .borrow()
                .typed_client_scope()
                .is_some_and(|(key, service)| !self.catalog_scope_matches(key, service));
            if stale {
                controller.borrow_mut().detach_typed_client();
            }
        }
    }

    pub(in crate::ui) fn start_catalog_load(&mut self) {
        self.detach_stale_catalog();
        if self.saved.metadata.active_workspace.is_none() {
            return;
        }
        // Session discovery is workspace-scoped. With no selected workspace
        // there is nothing to discover against, and the process current
        // directory is never promoted into an active workspace.
        let (Some(workspace), Some(session_root)) = (
            self.workspace.workspace_root.clone(),
            self.workspace.session_root.clone(),
        ) else {
            return;
        };
        let Some(catalog_generation) = self.background.catalog_generation.checked_add(1) else {
            self.shell
                .push_banner("Could not load Pi sessions: catalog generation exhausted".into());
            return;
        };
        if let Some(controller) = self.session_ui.sessions.as_ref() {
            if controller.borrow().typed_client_scope().is_some() {
                match controller
                    .borrow_mut()
                    .discover_typed_catalog(catalog_generation)
                {
                    Ok(()) => self.background.catalog_generation = catalog_generation,
                    Err(error) => self
                        .shell
                        .push_banner(format!("Could not load Pi sessions: {error}")),
                }
                return;
            }
            // A compatible host whose registration failed cannot start a second
            // discovery path. The startup consumer reports the binding error.
            if self.catalog_source().is_some() {
                return;
            }
        }
        self.background.catalog_generation = catalog_generation;
        let tx = self.background.background_tx.clone();
        let workspace_id = self.saved.metadata.active_workspace.clone();
        thread::spawn(move || {
            let result =
                discover_sessions(&workspace, &session_root).map_err(|error| error.to_string());
            let _ = tx.send(BackgroundEvent::Sessions(
                workspace_id,
                catalog_generation,
                result,
            ));
        });
    }

    /// Drains the controller's sole runtime event path. The legacy AppView
    /// supervisor poller and `apply_runtime_event` response dispatcher have
    /// been removed; history replay, response correlation, failures, queue
    /// clearing/abort, direct bash projection, extension responses, generation
    /// validation, exit state, and session conversation updates all go through
    /// `SessionController::drain`.
    pub(in crate::ui) fn schedule_session_frame(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.background.frame_drain_scheduled {
            return;
        }
        self.background.frame_drain_scheduled = true;
        let weak = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = weak.update(cx, |view, cx| {
                // Clear before draining so a result with deferred events can
                // request exactly one more frame. Never hold a controller
                // RefCell borrow across this GPUI callback.
                view.background.frame_drain_scheduled = false;
                if view.drain_session_updates(window, cx) {
                    cx.notify();
                }
            });
        });
    }

    /// Intakes the controller once; the controller owns startup timeout/intent
    /// ticking inside `drain`. A frame does not run the shell's slow work.
    pub(in crate::ui) fn drain_session_updates(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.detach_stale_catalog();
        let Some(controller) = self.session_ui.sessions.clone() else {
            return false;
        };
        // `drain` keeps exactly one poll in flight: it requests one when the
        // queue empties and no worker result is outstanding. A frame therefore
        // never needs to call `request_poll` itself, and an empty worker result
        // cannot schedule another frame.
        let result = controller.borrow_mut().drain(cx);
        if result.needs_frame {
            self.schedule_session_frame(window, cx);
        }
        // The mounted panel observes its resource directly. Only a changed
        // catalog row needs a shell redraw; token updates never notify the
        // files pane or rebuild unrelated session content.
        let outcome = controller.borrow_mut().poll_typed_catalog();
        let mut changed = outcome.is_some();
        if let Some(outcome) = outcome {
            self.apply_background_event(BackgroundEvent::TypedSessions(outcome), window, cx);
        }
        for id in controller.borrow().open_ids() {
            let Some(summary) = self.summary_for(&id, cx) else {
                continue;
            };
            if self.session_ui.catalog.sessions.get(&id) != Some(&summary) {
                self.session_ui.catalog.sessions.insert(id, summary);
                changed = true;
            }
        }
        // Closed resources are removed only after their controller has
        // acknowledged the matching generation. Borrow after the drain ends.
        let removed: Vec<_> = self
            .shutdown
            .closing_sessions
            .iter()
            .filter(|id| !controller.borrow().is_open(id))
            .cloned()
            .collect();
        let layout_changed = !removed.is_empty();
        for id in removed {
            self.shutdown.closing_sessions.remove(&id);
            if let Some(dock) = self.workspace.workspace_dock.as_mut() {
                dock.remove(
                    &crate::domain::workspace::WorkspaceTabKey::session(id.clone()),
                    window,
                    cx,
                );
            }
            self.remove_session_catalog(&id, window, cx);
            changed = true;
        }
        if layout_changed && !self.is_closing() && !self.workspace_switch_committing() {
            self.persist_workspace_tab_layout(cx);
        }
        if matches!(
            self.shutdown.session_shutdown,
            SessionShutdown::Stopping { .. }
        ) {
            self.advance_session_shutdown(window, cx);
        }
        if self.workspace_switch_committing() {
            self.advance_workspace_switch_commit(window, cx);
        }
        changed
    }

    pub(in crate::ui) fn poll_updates(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut changed = self.poll_client_preference_events();
        while let Some(event) = self
            .saved
            .persistence
            .as_ref()
            .and_then(PersistenceCoordinator::try_recv)
        {
            if let PersistenceEvent::Failed { error, .. } = event {
                self.shell
                    .push_banner(format!("Could not save GUI metadata: {error}"));
                changed = true;
            }
        }
        while let Ok(event) = self.background.background_rx.try_recv() {
            changed = true;
            self.apply_background_event(event, window, cx);
        }
        if let Some(controller) = self.session_ui.sessions.clone() {
            // The maintenance tick still probes a quiet runtime when no frame
            // or worker wake arrives, alongside idle and persistence work.
            changed |= self.drain_session_updates(window, cx);
            if !self.is_closing() && self.workspace.workspace_switch_state.is_none() {
                controller
                    .borrow_mut()
                    .tick_idle(Instant::now(), IDLE_RUNTIME_GRACE, cx);
            }
        } else if matches!(
            self.shutdown.session_shutdown,
            SessionShutdown::Stopping { .. }
        ) {
            self.advance_session_shutdown(window, cx);
        }
        changed
    }

    pub(in crate::ui) fn apply_background_event(
        &mut self,
        event: BackgroundEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            BackgroundEvent::TypedSessions(outcome) => {
                if outcome.generation != self.background.catalog_generation
                    || !self.catalog_scope_matches(&outcome.workspace, &outcome.service)
                    || outcome.service.validate_request(&outcome.request).is_err()
                    || outcome.request.sequence == 0
                    || !self.session_ui.sessions.as_ref().is_some_and(|controller| {
                        controller.borrow().typed_client_scope()
                            == Some((&outcome.workspace, &outcome.service))
                    })
                {
                    return;
                }
                let result = outcome
                    .result
                    .and_then(|records| {
                        if records.iter().any(|record| {
                            record.key.workspace != outcome.workspace
                                || record.key.session != record.summary.id
                        }) {
                            return Err(minipi_api::BackendError::new(
                                minipi_api::ErrorCode::InvalidInput,
                                "catalog record disagrees with current scope",
                            ));
                        }
                        Ok(records.into_iter().map(|record| record.summary).collect())
                    })
                    .map_err(|error| error.to_string());
                self.apply_background_event(
                    BackgroundEvent::Sessions(
                        Some(outcome.workspace.workspace),
                        outcome.generation,
                        result,
                    ),
                    window,
                    cx,
                );
            }
            BackgroundEvent::Sessions(workspace_id, generation, Ok(sessions)) => {
                if generation != self.background.catalog_generation
                    || self.saved.metadata.active_workspace != workspace_id
                {
                    return;
                }
                if self.workspace.workspace_root.is_none() {
                    return;
                }
                let owned = workspace_id
                    .as_ref()
                    .and_then(|id| self.saved.metadata.workspaces.get(id));
                let mut unowned = Vec::new();
                let sessions: Vec<_> = sessions
                    .into_iter()
                    .filter(|session| {
                        if owned.is_some_and(|workset| workset.session_ids.contains(&session.id)) {
                            true
                        } else {
                            if self.saved.metadata.session_owner(&session.id).is_none() {
                                unowned.push(session.clone());
                            }
                            false
                        }
                    })
                    .collect();
                self.session_ui.unowned_sessions = unowned;
                self.session_ui.catalog.merge_discovered(sessions);
                let restore = std::mem::take(&mut self.workspace.restore_pending_sessions);
                for id in restore {
                    if self.saved.metadata.session_owner(&id) != workspace_id.as_ref() {
                        continue;
                    }
                    if let Some(summary) = self.session_ui.catalog.sessions.get(&id).cloned()
                        && let Some(controller) = self.session_ui.sessions.as_ref()
                    {
                        controller.borrow_mut().open_retained(summary, window, cx);
                        self.apply_restored_session_state(&id, cx);
                        self.bind_session_panel(&id, window, cx);
                    }
                }
                // Discovery updates membership presentation only; opening a
                // closed tab requires an explicit user action.
            }
            BackgroundEvent::Sessions(workspace_id, generation, Err(error)) => {
                if generation != self.background.catalog_generation
                    || self.saved.metadata.active_workspace != workspace_id
                {
                    return;
                }
                self.shell
                    .push_banner(format!("Could not load Pi sessions: {error}"));
            }
        }
    }
}

/// Retained background state owned by this UI feature.
pub(in crate::ui) struct BackgroundState {
    /// Workers only send a nonblocking token; the view task requests the frame.
    pub(in crate::ui) session_wake: std::sync::Arc<SessionFrameWake>,
    pub(in crate::ui) frame_drain_scheduled: bool,
    pub(in crate::ui) catalog_generation: u64,
    pub(in crate::ui) background_tx: std::sync::mpsc::Sender<BackgroundEvent>,
    pub(in crate::ui) background_rx: std::sync::mpsc::Receiver<BackgroundEvent>,
}

#[cfg(test)]
mod tests {
    use super::session_frame_channel;
    #[test]
    fn channel_tokens_collapse_even_without_a_waiting_view() {
        let (wake, receiver) = session_frame_channel();
        for _ in 0..128 {
            wake.send();
        }
        assert_eq!(receiver.receiver.try_recv(), Ok(()));
        assert_eq!(
            receiver.receiver.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        );
    }
}
