//! The runtime surface the service needs from one `SessionId`'s process owner.
//!
//! [`RuntimeSupervisor`] is the production implementation and the only shared
//! process owner. Tests inject a deterministic fake so command delivery, poll
//! batching, and the stop/start lifecycle can be asserted without spawning Pi.
//! Every method except `status` requires `&mut self`, which is why the service
//! holds the runtime behind a `Mutex` and `try_lock`s it on a UI thread.
//!
//! This seam moved here from the desktop controller so the process driver is
//! owned by the backend rather than by a view entity.

use std::{path::Path, sync::Arc, thread, time::Duration};

use crate::{
    domain::SessionId,
    pi::{
        history::saved::RecordedSelection,
        protocol::ExtensionUiResponse,
        runtime::{
            EventReadyWake, RuntimeCommandError, RuntimeEvent, RuntimeStatus, RuntimeStopOutcome,
            RuntimeSupervisor,
        },
    },
};

/// One session's runtime transport.
pub trait RuntimeAdapter: Send {
    fn set_logger(&mut self, _logger: Option<minipi_logging::Logger>) {}
    /// Canonical logical logging identity consumed by a matching process start.
    /// Not runtime admission, authority, or a mutable lookup for old events.
    fn bind_session_identity(&mut self, _id: &SessionId, _context: minipi_logging::LogContext) {}
    /// Optional producer custody reservation. Admission alone is never drain
    /// evidence; unsupported adapters keep the conservative false barrier.
    fn reserve_queue_response_custody(&mut self, _id: &SessionId, _generation: u64) -> bool {
        false
    }
    fn queue_responses_drained(&self, _id: &SessionId, _generation: u64) -> bool {
        false
    }
    fn release_queue_response_custody(&mut self, _id: &SessionId, _generation: u64) {}
    /// Attach a nonblocking wake for events enqueued after an empty poll.
    fn set_event_ready_wake(&mut self, _wake: Option<EventReadyWake>) {}

    fn status(&self, session_id: &SessionId) -> RuntimeStatus;

    /// Start a session, capturing the recorded model/thinking selection used
    /// for the first prompt.
    fn start_selected(
        &mut self,
        session_id: SessionId,
        workspace: &Path,
        session_root: &Path,
        session_file: Option<&Path>,
        selection: &RecordedSelection,
    ) -> anyhow::Result<u64>;

    fn send_command(
        &mut self,
        session_id: &SessionId,
        command: serde_json::Value,
    ) -> Result<String, RuntimeCommandError>;

    /// Dedicated delivery without an ordinary request receipt.
    fn extension_response_typed(
        &mut self,
        session_id: &SessionId,
        response: ExtensionUiResponse,
    ) -> Result<(), RuntimeCommandError>;

    /// Blocking, bounded shutdown. Callers must run this on a worker.
    fn stop(&mut self, session_id: &SessionId, timeout: Duration) -> RuntimeStopOutcome;

    /// Drain already-normalized runtime events. Never called on a UI thread.
    fn poll(&mut self) -> Vec<RuntimeEvent>;
}

impl RuntimeAdapter for RuntimeSupervisor {
    fn set_logger(&mut self, logger: Option<minipi_logging::Logger>) {
        RuntimeSupervisor::set_logger(self, logger);
    }
    fn bind_session_identity(&mut self, id: &SessionId, context: minipi_logging::LogContext) {
        RuntimeSupervisor::bind_session_identity(self, id, context);
    }
    fn reserve_queue_response_custody(&mut self, id: &SessionId, generation: u64) -> bool {
        RuntimeSupervisor::reserve_queue_response_custody(self, id, generation)
    }

    fn queue_responses_drained(&self, id: &SessionId, generation: u64) -> bool {
        RuntimeSupervisor::queue_responses_drained(self, id, generation)
    }

    fn release_queue_response_custody(&mut self, id: &SessionId, generation: u64) {
        RuntimeSupervisor::release_queue_response_custody(self, id, generation);
    }

    fn set_event_ready_wake(&mut self, wake: Option<EventReadyWake>) {
        RuntimeSupervisor::set_event_ready_wake(self, wake);
    }

    fn status(&self, session_id: &SessionId) -> RuntimeStatus {
        RuntimeSupervisor::status(self, session_id)
    }

    fn start_selected(
        &mut self,
        session_id: SessionId,
        workspace: &Path,
        session_root: &Path,
        session_file: Option<&Path>,
        selection: &RecordedSelection,
    ) -> anyhow::Result<u64> {
        RuntimeSupervisor::start_selected(
            self,
            session_id,
            workspace,
            session_root,
            session_file,
            selection,
        )
    }

    fn send_command(
        &mut self,
        session_id: &SessionId,
        command: serde_json::Value,
    ) -> Result<String, RuntimeCommandError> {
        RuntimeSupervisor::send_command(self, session_id, command)
    }

    fn stop(&mut self, session_id: &SessionId, timeout: Duration) -> RuntimeStopOutcome {
        RuntimeSupervisor::stop(self, session_id, timeout)
    }

    fn extension_response_typed(
        &mut self,
        session_id: &SessionId,
        response: ExtensionUiResponse,
    ) -> Result<(), RuntimeCommandError> {
        RuntimeSupervisor::extension_response_typed(self, session_id, response).map_err(|error| {
            error
                .downcast_ref::<RuntimeCommandError>()
                .cloned()
                .unwrap_or(RuntimeCommandError::InvalidCommand)
        })
    }

    fn poll(&mut self) -> Vec<RuntimeEvent> {
        RuntimeSupervisor::poll(self)
    }
}

/// A unit of background work. Production runs it on its own OS thread; tests
/// inject a queue so the worker path is deterministic.
pub type WorkerJob = Box<dyn FnOnce() + Send + 'static>;

/// Off-thread job runner for runtime polling and bounded shutdown.
#[derive(Clone)]
pub struct WorkerSpawner(Arc<dyn Fn(WorkerJob) + Send + Sync>);

impl WorkerSpawner {
    /// Selects an executor for owned jobs, such as a thread pool or bounded queue.
    pub fn new(spawn: impl Fn(WorkerJob) + Send + Sync + 'static) -> Self {
        Self(Arc::new(spawn))
    }
    pub fn threaded() -> Self {
        Self(Arc::new(|job| {
            let _ = thread::spawn(job);
        }))
    }

    #[cfg(test)]
    pub fn queued(queue: Arc<std::sync::Mutex<std::collections::VecDeque<WorkerJob>>>) -> Self {
        Self(Arc::new(move |job| {
            queue.lock().expect("worker job queue").push_back(job);
        }))
    }

    pub fn spawn(&self, job: WorkerJob) {
        (self.0)(job);
    }
}
