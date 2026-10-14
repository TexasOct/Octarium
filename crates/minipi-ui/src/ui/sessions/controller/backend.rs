use super::{
    Arc, Duration, Path, RuntimeCommandError, RuntimeEvent, RuntimeStatus, RuntimeStopOutcome,
    RuntimeSupervisor, SessionId, Value, thread,
};
#[cfg(test)]
use super::{Mutex, VecDeque};
#[cfg(test)]
use crate::pi::runtime::EventReadyWake;
/// The transport surface the controller needs from one `SessionId`'s runtime.
///
/// [`RuntimeSupervisor`] is the production implementation and the only shared
/// process owner. Tests inject a deterministic fake so command delivery,
/// response projection, and the Stop/End lifecycle can be asserted without
/// spawning Pi. Every method except `status` requires `&mut self`, which is why
/// the controller always holds it behind a `Mutex` and `try_lock`s it from the
/// UI thread.
pub(in crate::ui) trait SessionRuntime: Send {
    #[cfg(test)]
    fn test_pending_events(&self) -> usize {
        0
    }
    /// Attach a nonblocking wake for events enqueued after an empty poll.
    #[cfg(test)]
    fn set_event_ready_wake(&mut self, _wake: Option<EventReadyWake>) {}

    fn status(&self, session_id: &SessionId) -> RuntimeStatus;

    fn start(
        &mut self,
        session_id: SessionId,
        workspace: &Path,
        session_root: &Path,
        session_file: Option<&Path>,
    ) -> anyhow::Result<u64>;

    fn start_selected(
        &mut self,
        session_id: SessionId,
        workspace: &Path,
        session_root: &Path,
        session_file: Option<&Path>,
        _selection: &crate::pi::history::saved::RecordedSelection,
    ) -> anyhow::Result<u64> {
        self.start(session_id, workspace, session_root, session_file)
    }

    fn send_command(
        &mut self,
        session_id: &SessionId,
        command: Value,
    ) -> Result<String, RuntimeCommandError>;

    fn extension_response(
        &mut self,
        session_id: &SessionId,
        request_id: &str,
        value: Value,
    ) -> anyhow::Result<()>;

    /// Blocking, bounded shutdown. Callers must run this on a worker.
    fn stop(&mut self, session_id: &SessionId, timeout: Duration) -> RuntimeStopOutcome;

    /// Drain already-normalized runtime events. Never called on the UI thread.
    fn poll(&mut self) -> Vec<RuntimeEvent>;
}

impl SessionRuntime for RuntimeSupervisor {
    fn start_selected(
        &mut self,
        session_id: SessionId,
        workspace: &Path,
        session_root: &Path,
        session_file: Option<&Path>,
        selection: &crate::pi::history::saved::RecordedSelection,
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
    #[cfg(test)]
    fn set_event_ready_wake(&mut self, wake: Option<EventReadyWake>) {
        RuntimeSupervisor::set_event_ready_wake(self, wake);
    }

    fn status(&self, session_id: &SessionId) -> RuntimeStatus {
        RuntimeSupervisor::status(self, session_id)
    }

    fn start(
        &mut self,
        session_id: SessionId,
        workspace: &Path,
        session_root: &Path,
        session_file: Option<&Path>,
    ) -> anyhow::Result<u64> {
        RuntimeSupervisor::start(self, session_id, workspace, session_root, session_file)
    }

    fn send_command(
        &mut self,
        session_id: &SessionId,
        command: Value,
    ) -> Result<String, RuntimeCommandError> {
        RuntimeSupervisor::send_command(self, session_id, command)
    }

    fn extension_response(
        &mut self,
        session_id: &SessionId,
        request_id: &str,
        value: Value,
    ) -> anyhow::Result<()> {
        RuntimeSupervisor::extension_response(self, session_id, request_id, value)
    }

    fn stop(&mut self, session_id: &SessionId, timeout: Duration) -> RuntimeStopOutcome {
        RuntimeSupervisor::stop(self, session_id, timeout)
    }

    fn poll(&mut self) -> Vec<RuntimeEvent> {
        RuntimeSupervisor::poll(self)
    }
}

/// A unit of background work. Production runs it on its own OS thread; tests
/// inject a queue so the worker path is deterministic.
pub(super) type WorkerJob = Box<dyn FnOnce() + Send + 'static>;

/// Off-thread job runner for runtime polling and bounded shutdown.
#[derive(Clone)]
pub(super) struct WorkerSpawner(Arc<dyn Fn(WorkerJob) + Send + Sync>);

impl WorkerSpawner {
    pub(super) fn threaded() -> Self {
        Self(Arc::new(|job| {
            let _ = thread::spawn(job);
        }))
    }

    #[cfg(test)]
    pub(super) fn queued(queue: Arc<Mutex<VecDeque<WorkerJob>>>) -> Self {
        Self(Arc::new(move |job| {
            queue.lock().expect("worker job queue").push_back(job);
        }))
    }

    pub(super) fn spawn(&self, job: WorkerJob) {
        (self.0)(job);
    }
}
