//! Backend-owned session execution authority.
//!
//! The desktop view used to own the process driver: it scheduled start workers,
//! poll workers and bounded stops from a GPUI controller and held the process
//! reservation tokens beside the entity. This module moves that authority to a
//! headless service so a disappearing panel cannot orphan process work.
//!
//! The service is transport-independent and GPUI-free. It keeps one
//! [`SessionRuntimeHost`] per open session for accepted-command receipts and
//! start reservations, and it owns the scheduling seam that used to live in the
//! UI controller:
//!
//! - start reservation, completion matching and bounded retry;
//! - poll scheduling with an empty-poll wake and burst delivery;
//! - exact-generation stop scheduling and acknowledgement;
//! - the idle-release grace predicate.
//!
//! Runtime access is behind [`RuntimeAdapter`]. Production uses the Pi
//! [`RuntimeSupervisor`]; tests inject a deterministic fake. `RuntimeSupervisor`
//! remains the single low-level process owner underneath this service.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError, TryLockError};
use std::time::{Duration, Instant};

use crate::domain::{SessionId, SessionSummary};
use crate::pi::history::saved::RecordedSelection;
use crate::pi::runtime::{
    EventReadyWake, RuntimeCommandError, RuntimeEvent, RuntimeEventKind, RuntimeStatus,
    RuntimeStopOutcome, RuntimeSupervisor,
};
use minipi_api::identity::{RuntimeLease, ServiceId, SessionKey, WorkspaceKey};

use super::resource::ComposerMode;
use super::runtime::host::{DeferredIntent, PendingCommand, PromptReceipt, SessionRuntimeHost};

mod adapter;
#[cfg(test)]
mod tests;

pub use adapter::{RuntimeAdapter, WorkerJob, WorkerSpawner};

/// Upper bound for one off-thread graceful stop before the runtime forces a kill.
pub const STOP_TIMEOUT: Duration = Duration::from_millis(750);
/// A start worker may be delayed by filesystem I/O or another session's stop.
pub const START_TIMEOUT: Duration = Duration::from_secs(10);
/// Maximum events moved from a retained poll batch per drain.
pub const EVENT_QUOTA: usize = 64;
/// Reserve lifecycle progress independently of a busy event stream.
pub const LIFECYCLE_QUOTA: usize = 2;
/// Retry only unsent work. The shell's idle tick is 80 ms.
pub const MAX_START_RETRIES: u8 = 120;

/// Why a session execution request was refused.
///
/// Mirrors the shipped controller feedback so the client keeps its typed
/// refusals after the authority moves. It is intentionally not the API
/// `BackendError`: the API maps these at the `LocalBackend` boundary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExecutionFeedback {
    /// No session with this identity is retained by this service.
    NotOpen,
    /// A start request is already in flight for this identity.
    Starting,
    /// The runtime is stopping; new commands must not reach the old process.
    Stopping,
    /// Another thread holds the runtime mutex. Callers must not block a frame.
    Busy,
    /// The runtime command queue is full; nothing was delivered.
    Backpressure,
    /// The runtime's process worker is gone.
    Disconnected,
    /// The process could not be started.
    StartFailed(String),
}

impl From<RuntimeCommandError> for ExecutionFeedback {
    fn from(error: RuntimeCommandError) -> Self {
        match error {
            RuntimeCommandError::NotRunning { .. } => Self::Starting,
            RuntimeCommandError::Stopping { .. } => Self::Stopping,
            RuntimeCommandError::Backpressure { .. } => Self::Backpressure,
            RuntimeCommandError::Disconnected { .. } => Self::Disconnected,
            RuntimeCommandError::InvalidCommand => {
                Self::StartFailed(String::from("invalid runtime command"))
            }
        }
    }
}

/// Whether a command may be delivered now or the start is still pending.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionReady {
    /// A generation is attached; commands may be delivered.
    Attached,
    /// A start request is scheduled or already in flight.
    Starting,
}

/// One completed off-thread runtime start request.
#[derive(Debug)]
pub struct StartOutcome {
    pub session_id: SessionId,
    pub token: u64,
    /// The supervisor generation, or the reason the start failed.
    pub result: Result<u64, String>,
}

/// A closed session's start may still create a process on its worker. Keep the
/// identity reserved across close/reopen until that exact generation is reaped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetiringStart {
    Pending(u64),
    Stopping(u64),
}

/// Result of one bounded service drain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrainResult {
    /// Events moved into the projection queue in this call.
    pub processed: usize,
    /// Events still queued for projection or retained in a poll batch.
    pub deferred: usize,
    /// A runtime poll is in flight; its batch arrives on a later drain.
    pub poll_scheduled: bool,
    /// Deferred intake, projection or lifecycle work still needs another call.
    pub needs_frame: bool,
}

/// One idle-release observation: the service has scheduled a stop for this
/// generation and now reports it so the client can retag the tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdleRelease {
    pub session_id: SessionId,
    pub generation: u64,
}

/// Outcome of routing one drained event through the service.
#[derive(Clone, Debug, PartialEq)]
pub enum RoutedExecutionEvent {
    /// Event belongs to the attached generation and should be projected.
    ///
    /// Boxed because a normalized [`RuntimeEvent`] is far larger than the other
    /// variants; this keeps the routing result cheap to return from every call.
    Delivered(Box<RuntimeEvent>),
    /// The runtime exited; ownership for this generation is released.
    Released {
        session_id: SessionId,
        generation: u64,
    },
    /// Stale generation, unknown session, or a foreign event.
    Rejected,
}

/// Retained execution state for one open session identity.
struct OwnedSession {
    host: SessionRuntimeHost<ExecutionFeedback>,
    /// Workspace identity this session is scoped to.
    workspace: WorkspaceKey,
    /// Runtime generation this service currently owns.
    generation: Option<u64>,
    /// Workspace root captured at open time for the start argv.
    workspace_root: PathBuf,
    /// Pi session file captured at open time, if the session has one.
    session_file: Option<PathBuf>,
    /// Whether the conversation reducer currently reports active work.
    has_active_work: bool,
    /// False once a close decision or release removed the tab.
    close_open: bool,
}

/// Headless owner of start, poll and stop scheduling for open sessions.
///
/// `A` is the runtime backend: [`RuntimeSupervisor`] in production, a
/// deterministic fake in tests.
pub struct RuntimeService<A = RuntimeSupervisor> {
    service: ServiceId,
    sessions: HashMap<SessionId, OwnedSession>,
    runtime: Arc<Mutex<A>>,
    session_root: PathBuf,
    events: VecDeque<RuntimeEvent>,
    /// One worker batch, retained without copying the whole batch in one frame.
    poll_batch: VecDeque<RuntimeEvent>,
    poll_tx: Sender<(u64, Vec<RuntimeEvent>)>,
    poll_rx: Receiver<(u64, Vec<RuntimeEvent>)>,
    poll_in_flight: bool,
    /// Producer enqueue notifications are counted independently of frame tokens.
    event_wake_epoch: Arc<AtomicU64>,
    stop_tx: Sender<RuntimeStopOutcome>,
    stop_rx: Receiver<RuntimeStopOutcome>,
    deferred_stops: VecDeque<RuntimeStopOutcome>,
    start_tx: Sender<StartOutcome>,
    start_rx: Receiver<StartOutcome>,
    deferred_starts: VecDeque<StartOutcome>,
    /// Monotonically increasing start-request token, matched by identity.
    next_start_token: u64,
    retiring_starts: HashMap<SessionId, RetiringStart>,
    workers: WorkerSpawner,
    worker_wake: Option<Arc<dyn Fn() + Send + Sync>>,
    event_ready_wake: Arc<Mutex<Option<EventReadyWake>>>,
}

impl RuntimeService<RuntimeSupervisor> {
    /// Production constructor. `session_root` is the Pi session directory used
    /// for sessions this service starts itself.
    pub fn new(service: ServiceId, supervisor: RuntimeSupervisor, session_root: PathBuf) -> Self {
        Self::with_runtime(service, supervisor, WorkerSpawner::threaded(), session_root)
    }
}

impl<A: RuntimeAdapter + 'static> RuntimeService<A> {
    /// Deterministic construction for the headless harness.
    pub fn with_runtime(
        service: ServiceId,
        runtime: A,
        workers: WorkerSpawner,
        session_root: PathBuf,
    ) -> Self {
        let (poll_tx, poll_rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel();
        let (start_tx, start_rx) = mpsc::channel();
        Self {
            service,
            sessions: HashMap::new(),
            runtime: Arc::new(Mutex::new(runtime)),
            session_root,
            events: VecDeque::new(),
            poll_batch: VecDeque::new(),
            poll_tx,
            poll_rx,
            poll_in_flight: false,
            event_wake_epoch: Arc::new(AtomicU64::new(0)),
            stop_tx,
            stop_rx,
            deferred_stops: VecDeque::new(),
            start_tx,
            start_rx,
            deferred_starts: VecDeque::new(),
            next_start_token: 0,
            retiring_starts: HashMap::new(),
            workers,
            worker_wake: None,
            event_ready_wake: Arc::new(Mutex::new(None)),
        }
    }

    /// Installs a coalescing wake for completed workers and newly enqueued
    /// runtime events. The callback must only schedule a later service drain;
    /// it runs on a worker thread and must never touch a UI entity.
    pub fn set_worker_wake(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        self.worker_wake = Some(Arc::clone(&wake));
        *self
            .event_ready_wake
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(wake);
        let weak_wake = Arc::downgrade(&self.event_ready_wake);
        let weak_epoch = Arc::downgrade(&self.event_wake_epoch);
        let event_wake: EventReadyWake = Arc::new(move || {
            let (Some(slot), Some(epoch)) = (weak_wake.upgrade(), weak_epoch.upgrade()) else {
                return;
            };
            // Record an enqueue even if its capacity-one frame token is already
            // pending, so a later empty poll can schedule a replacement.
            epoch.fetch_add(1, Ordering::SeqCst);
            let wake = slot.lock().unwrap_or_else(PoisonError::into_inner).clone();
            if let Some(wake) = wake {
                wake();
            }
        });
        if let Ok(mut runtime) = self.runtime.try_lock() {
            runtime.set_event_ready_wake(Some(event_wake));
            return;
        }
        // A stop or start currently holds the runtime lock. Install the wake on
        // a worker instead of stalling the caller.
        let runtime = Arc::clone(&self.runtime);
        let weak_wake = Arc::downgrade(&self.event_ready_wake);
        self.workers.spawn(Box::new(move || {
            let Ok(mut runtime) = runtime.lock() else {
                return;
            };
            if weak_wake.upgrade().is_none() {
                runtime.set_event_ready_wake(None);
                return;
            }
            runtime.set_event_ready_wake(Some(event_wake));
        }));
    }

    /// Retains a session identity for execution without starting Pi. Reopening
    /// an identity keeps its prior execution state.
    pub fn open(&mut self, workspace: WorkspaceKey, summary: SessionSummary) {
        let id = summary.id.clone();
        self.sessions.entry(id).or_insert_with(|| OwnedSession {
            host: SessionRuntimeHost::default(),
            workspace,
            generation: None,
            workspace_root: summary.workspace_root.clone(),
            session_file: summary.session_file.clone(),
            has_active_work: false,
            close_open: true,
        });
    }

    /// Service identity this runtime is scoped to.
    pub fn service_id(&self) -> &ServiceId {
        &self.service
    }

    /// Exact generation receipt for this session, scoped by backend/service and
    /// workspace. `None` when no generation is attached.
    pub fn lease(&self, id: &SessionId) -> Option<RuntimeLease> {
        let owned = self.sessions.get(id)?;
        let generation = owned.generation?;
        Some(RuntimeLease {
            service: self.service.clone(),
            session: SessionKey {
                workspace: owned.workspace.clone(),
                session: id.clone(),
            },
            generation,
        })
    }

    /// Revalidates a caller-supplied lease against the owned generation. A stale
    /// service epoch, workspace or generation cannot satisfy a release receipt.
    pub fn validate_lease(&self, lease: &RuntimeLease) -> Result<(), minipi_api::BackendError> {
        let current = self.lease(&lease.session.session).ok_or_else(|| {
            minipi_api::BackendError::new(
                minipi_api::ErrorCode::NotRunning,
                "no generation is attached for this session",
            )
        })?;
        lease.validate_current(&current)
    }

    /// True while a session with this identity is retained.
    pub fn is_open(&self, id: &SessionId) -> bool {
        self.sessions.contains_key(id)
    }

    /// Generation currently attached to this identity, if any.
    pub fn generation(&self, id: &SessionId) -> Option<u64> {
        self.sessions.get(id).and_then(|owned| owned.generation)
    }

    /// True while a start worker is outstanding for this identity.
    pub fn is_starting(&self, id: &SessionId) -> bool {
        self.sessions
            .get(id)
            .is_some_and(|owned| owned.host.start_token.is_some())
    }

    /// Accepted-command receipt for a correlated request id, if still pending.
    pub fn correlate(&mut self, id: &SessionId, request_id: &str) -> Option<PendingCommand> {
        self.sessions
            .get_mut(id)
            .and_then(|owned| owned.host.correlate(request_id))
    }

    /// Records a transport-accepted command against this identity.
    pub fn accept_command(
        &mut self,
        id: &SessionId,
        request_id: String,
        kind: String,
        cursor: bool,
    ) {
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.host.accepted(request_id, kind, cursor);
        }
    }

    /// Delivers one command through the bounded runtime seam and registers its
    /// receipt only after the runtime accepted it.
    ///
    /// A full or disconnected command queue is a typed refusal with no pending
    /// entry and no effect on any draft; the caller may defer and retry. This is
    /// the local queue-admission/uncertain-outcome seam: acceptance means the
    /// command reached Pi, not that the agent settled.
    pub fn send_command(
        &mut self,
        id: &SessionId,
        command: serde_json::Value,
    ) -> Result<String, ExecutionFeedback> {
        let kind = command
            .get("type")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("unknown")
            .to_owned();
        let cursor = kind == "get_entries" && command.get("since").is_some();
        if !self.sessions.contains_key(id) {
            return Err(ExecutionFeedback::NotOpen);
        }
        let result = match self.runtime.try_lock() {
            Ok(mut runtime) => runtime.send_command(id, command).map_err(Into::into),
            Err(TryLockError::WouldBlock) => Err(ExecutionFeedback::Busy),
            Err(TryLockError::Poisoned(_)) => Err(ExecutionFeedback::Disconnected),
        };
        let Some(owned) = self.sessions.get_mut(id) else {
            return Err(ExecutionFeedback::NotOpen);
        };
        match result {
            Ok(request_id) => {
                owned.host.accepted(request_id.clone(), kind, cursor);
                Ok(request_id)
            }
            Err(error) => {
                owned.host.last_feedback = Some(error.clone());
                Err(error)
            }
        }
    }

    /// Deferred prompt intent, if the session holds one.
    pub fn deferred_prompt(&self, id: &SessionId) -> Option<PromptReceipt> {
        let pending = self.sessions.get(id)?.host.pending_prompt.as_ref()?;
        let DeferredIntent::Prompt { text, queue, mode } = &pending.intent;
        Some(PromptReceipt {
            version: pending.version,
            text: text.clone(),
            queue: *queue,
            mode: *mode,
            request_id: None,
        })
    }

    /// Defers an unsent prompt until a generation attaches. Identical resubmits
    /// reuse the pending version; a changed submission bumps it.
    pub fn defer_prompt(&mut self, id: &SessionId, text: String, queue: bool, mode: ComposerMode) {
        if let Some(owned) = self.sessions.get_mut(id) {
            owned
                .host
                .defer(DeferredIntent::Prompt { text, queue, mode });
        }
    }

    /// Records whether the conversation reducer reports active work. Idle
    /// release is suppressed while it holds.
    pub fn set_active_work(&mut self, id: &SessionId, active: bool) {
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.has_active_work = active;
            if active {
                owned.host.idle_since = None;
            }
        }
    }

    /// Invalidates event delivery for this generation until its stop ack or
    /// exit, matching the shipped identity-mismatch quarantine.
    pub fn quarantine(&mut self, id: &SessionId, generation: u64) {
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.host.quarantine(generation);
        }
    }

    fn lock_runtime_ui(&self) -> Result<std::sync::MutexGuard<'_, A>, ExecutionFeedback> {
        self.runtime.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => ExecutionFeedback::Busy,
            TryLockError::Poisoned(_) => ExecutionFeedback::Disconnected,
        })
    }

    /// Requests the session's runtime start without doing filesystem or process
    /// work on the caller's thread. Success covers both a newly scheduled start
    /// and an already-attached generation.
    ///
    /// `selection` is the recorded model/thinking context captured at the point
    /// the first prompt is actually sent. It is threaded into the start argv so
    /// the session is never started from an earlier, unselected state.
    pub fn ensure_runtime(
        &mut self,
        id: &SessionId,
        selection: RecordedSelection,
    ) -> Result<ExecutionReady, ExecutionFeedback> {
        let Some(owned) = self.sessions.get(id) else {
            return Err(ExecutionFeedback::NotOpen);
        };
        if owned.host.quarantined.is_some() || self.retiring_starts.contains_key(id) {
            return Err(ExecutionFeedback::Stopping);
        }
        if !owned.close_open {
            return Err(ExecutionFeedback::Stopping);
        }
        if owned.generation.is_some() {
            return Ok(ExecutionReady::Attached);
        }
        if owned.host.start_token.is_some() {
            // A duplicate request during startup must not spawn a second process.
            return Ok(ExecutionReady::Starting);
        }

        // Read only the runtime status on the caller's thread, through try_lock.
        // An already-running process is attached instead of restarted; all
        // potentially blocking start work stays on a worker. A contended lock
        // arms a bounded retry instead of stalling the caller's thread.
        let generation = match self.lock_runtime_ui().map(|runtime| runtime.status(id)) {
            Ok(status) => status,
            Err(ExecutionFeedback::Busy) => {
                if let Some(owned) = self.sessions.get_mut(id) {
                    owned.host.start_retry.get_or_insert(0);
                }
                return Err(ExecutionFeedback::Busy);
            }
            Err(error) => return Err(error),
        };
        let generation = match generation {
            RuntimeStatus::Running { generation } => Some(generation),
            RuntimeStatus::Stopping { .. } => return Err(ExecutionFeedback::Stopping),
            RuntimeStatus::NotRunning => None,
        };
        if let Some(generation) = generation {
            self.attach_started_runtime(id, generation)?;
            return Ok(ExecutionReady::Attached);
        }

        self.next_start_token = self.next_start_token.wrapping_add(1).max(1);
        let token = self.next_start_token;
        let workspace_root = PathBuf::from(&self.sessions[id].workspace_root);
        let session_file = self.sessions[id].session_file.clone();
        let session_root = self.session_root.clone();
        let runtime = Arc::clone(&self.runtime);
        let tx = self.start_tx.clone();
        let wake = self.worker_wake.clone();
        let start_session_id = id.clone();
        let Some(owned) = self.sessions.get_mut(id) else {
            return Err(ExecutionFeedback::NotOpen);
        };
        if !owned
            .host
            .reserve_start(token, Instant::now() + START_TIMEOUT)
        {
            return Err(ExecutionFeedback::Stopping);
        }
        // A fresh start clears the previous retry count; only a contended
        // supervisor re-arms it.
        owned.host.start_retry = None;
        self.workers.spawn(Box::new(move || {
            let result = std::fs::create_dir_all(&session_root)
                .map_err(|error| error.to_string())
                .and_then(|()| {
                    let mut runtime = runtime
                        .lock()
                        .map_err(|_| "runtime supervisor lock is poisoned".to_owned())?;
                    match runtime.status(&start_session_id) {
                        RuntimeStatus::Running { generation } => Ok(generation),
                        RuntimeStatus::Stopping { .. } => Err("runtime is stopping".to_owned()),
                        RuntimeStatus::NotRunning => runtime
                            .start_selected(
                                start_session_id.clone(),
                                &workspace_root,
                                &session_root,
                                session_file.as_deref(),
                                &selection,
                            )
                            .map_err(|error| error.to_string()),
                    }
                });
            if tx
                .send(StartOutcome {
                    session_id: start_session_id,
                    token,
                    result,
                })
                .is_ok()
                && let Some(wake) = wake
            {
                // Even an empty completion needs one wake: its token may have
                // been consumed before the result arrived.
                wake();
            }
        }));
        Ok(ExecutionReady::Starting)
    }

    /// Attaches a worker-accepted generation after matching its token against
    /// the still-open identity. This is the single attach point per generation.
    pub fn attach_started_runtime(
        &mut self,
        id: &SessionId,
        generation: u64,
    ) -> Result<(), ExecutionFeedback> {
        let Some(owned) = self.sessions.get_mut(id) else {
            return Err(ExecutionFeedback::NotOpen);
        };
        if !owned.close_open {
            return Err(ExecutionFeedback::Stopping);
        }
        if let Some(token) = owned.host.start_token {
            owned.host.finish_start(token);
        }
        owned.host.start_retry = None;
        owned.host.idle_since = None;
        owned.host.idle_release_generation = None;
        owned.generation = Some(generation);
        // A first prompt (or rename intent) held while the start was in flight is
        // delivered exactly once now that a generation is attached. Delivery is
        // best-effort: a refusal leaves the intent in place and records feedback
        // rather than dropping it or fabricating an accepted receipt.
        self.flush_deferred_prompt(id);
        Ok(())
    }

    /// Delivers the currently-deferred prompt intent through the bounded runtime
    /// seam, if one is pending. On acceptance the intent is cleared and the
    /// matching receipt is recorded; on a transient refusal the intent is kept
    /// for a later retry, and a hard refusal records feedback and clears it so a
    /// failed command is never automatically replayed.
    pub fn flush_deferred_prompt(&mut self, id: &SessionId) {
        let Some((text, queue, mode)) = self.deferred_prompt_intent(id) else {
            return;
        };
        let mut command = serde_json::json!({"type": "prompt", "message": text.trim()});
        if queue {
            command["streamingBehavior"] = serde_json::Value::String(
                match mode {
                    ComposerMode::Steer => "steer",
                    ComposerMode::FollowUp => "followUp",
                }
                .to_owned(),
            );
        }
        let version = self
            .deferred_prompt(id)
            .map(|receipt| receipt.version)
            .unwrap_or(0);
        match self.send_command(id, command) {
            Ok(request_id) => {
                if let Some(owned) = self.sessions.get_mut(id) {
                    owned.host.pending_prompt = None;
                    owned.host.last_prompt_delivery = Some(PromptReceipt {
                        version,
                        text,
                        queue,
                        mode,
                        request_id: Some(request_id),
                    });
                }
            }
            Err(ExecutionFeedback::Busy | ExecutionFeedback::Starting) => {
                // Keep the intent; the caller retries on a later drain.
            }
            Err(error) => {
                if let Some(owned) = self.sessions.get_mut(id) {
                    owned.host.pending_prompt = None;
                    owned.host.last_feedback = Some(error);
                }
            }
        }
    }

    /// The pending deferred prompt's text, queue flag and composer mode.
    fn deferred_prompt_intent(&self, id: &SessionId) -> Option<(String, bool, ComposerMode)> {
        let pending = self.sessions.get(id)?.host.pending_prompt.as_ref()?;
        let DeferredIntent::Prompt { text, queue, mode } = &pending.intent;
        Some((text.clone(), *queue, *mode))
    }

    /// Releases ownership for exactly one generation; returns true when that
    /// generation was the attached one.
    pub fn note_exited(&mut self, id: &SessionId, generation: u64) -> bool {
        let Some(owned) = self.sessions.get_mut(id) else {
            return false;
        };
        if owned.generation != Some(generation) {
            return false;
        }
        owned.generation = None;
        owned.has_active_work = false;
        owned.host.pending.clear();
        owned.host.idle_release_generation = None;
        owned.host.abort_after_clear = None;
        owned.host.recovering_history = false;
        true
    }

    /// Schedules one runtime poll on a worker.
    ///
    /// `RuntimeSupervisor::poll` can drain an arbitrarily long producer queue,
    /// so it never runs on a UI frame. Returns true when a job was scheduled,
    /// false while a poll is in flight or an event batch is still retained.
    pub fn request_poll(&mut self) -> bool {
        if self.poll_in_flight || !self.poll_batch.is_empty() || !self.events.is_empty() {
            return false;
        }
        self.poll_in_flight = true;
        let runtime = Arc::clone(&self.runtime);
        let tx = self.poll_tx.clone();
        let wake = self.worker_wake.clone();
        let polled_epoch = self.event_wake_epoch.load(Ordering::SeqCst);
        self.workers.spawn(Box::new(move || {
            let events = match runtime.lock() {
                Ok(mut runtime) => runtime.poll(),
                Err(_) => Vec::new(),
            };
            if tx.send((polled_epoch, events)).is_ok()
                && let Some(wake) = wake
            {
                // Even an empty completion needs one frame: its producer token
                // may have been consumed before the result arrived.
                wake();
            }
        }));
        true
    }

    /// Number of events waiting for a later drain.
    pub fn queued_events(&self) -> usize {
        self.events.len() + self.poll_batch.len()
    }

    /// Claims at most one poll batch. An empty result clears in-flight. A
    /// producer notification newer than the poll's start epoch requires
    /// another poll even when this batch was empty.
    pub fn receive_poll_batch(&mut self) -> Option<bool> {
        if !self.poll_batch.is_empty() || !self.events.is_empty() {
            return None;
        }
        let Ok((polled_epoch, batch)) = self.poll_rx.try_recv() else {
            return None;
        };
        self.poll_in_flight = false;
        let enqueue_since_poll = self.event_wake_epoch.load(Ordering::SeqCst) != polled_epoch;
        self.poll_batch = batch.into();
        Some(enqueue_since_poll)
    }

    /// Lifecycle completions get their own quota before event intake so a long
    /// poll batch cannot delay a matching stop/start acknowledgement.
    pub fn receive_lifecycle(&mut self, budget: Duration) -> bool {
        let started = Instant::now();
        let mut ready = false;
        while self.deferred_stops.len() <= LIFECYCLE_QUOTA {
            let Ok(outcome) = self.stop_rx.try_recv() else {
                break;
            };
            self.deferred_stops.push_back(outcome);
        }
        while self.deferred_starts.len() <= LIFECYCLE_QUOTA {
            let Ok(outcome) = self.start_rx.try_recv() else {
                break;
            };
            self.deferred_starts.push_back(outcome);
        }
        for count in 0..LIFECYCLE_QUOTA {
            if count > 0 && started.elapsed() >= budget {
                break;
            }
            let Some(outcome) = self.deferred_stops.pop_front() else {
                break;
            };
            ready = true;
            self.apply_stop_outcome(outcome);
        }
        for count in 0..LIFECYCLE_QUOTA {
            if count > 0 && started.elapsed() >= budget {
                break;
            }
            let Some(outcome) = self.deferred_starts.pop_front() else {
                break;
            };
            ready = true;
            self.apply_start_outcome(outcome);
        }
        ready
    }

    /// Drains one bounded window: lifecycle completions, then one poll batch,
    /// then a bounded move of that batch into the projection queue.
    ///
    /// `processed` is how many events moved into the projection queue this call;
    /// `deferred` is how much remains in the retained poll batch. The client
    /// reads the queue with [`RuntimeService::take_events`].
    pub fn drain(&mut self, budget: Duration) -> DrainResult {
        let started = Instant::now();
        let lifecycle_ready = self.receive_lifecycle(budget);
        let received_poll = self.receive_poll_batch();
        let mut moved = 0;
        while moved < EVENT_QUOTA && !self.poll_batch.is_empty() {
            if moved > 0 && started.elapsed() >= budget {
                break;
            }
            self.events
                .push_back(self.poll_batch.pop_front().expect("non-empty above"));
            moved += 1;
        }
        if self.queued_events() == 0 && (received_poll != Some(false) || moved > 0) {
            // Poll only once the queue is drained, so a slow budget applies
            // backpressure to the runtime instead of growing this queue.
            self.request_poll();
        }
        let deferred = self.poll_batch.len();
        DrainResult {
            processed: moved,
            deferred,
            poll_scheduled: self.poll_in_flight,
            needs_frame: deferred > 0
                || lifecycle_ready
                || !self.deferred_stops.is_empty()
                || !self.deferred_starts.is_empty()
                || (received_poll.is_some() && moved > 0),
        }
    }

    /// Takes every queued event for the caller to route through
    /// [`RuntimeService::route_event`].
    pub fn take_events(&mut self) -> Vec<RuntimeEvent> {
        self.events.drain(..).collect()
    }

    /// Routes one drained event to the owning session, folding an exit into the
    /// service so ownership for that generation is released exactly once.
    pub fn route_event(&mut self, event: RuntimeEvent) -> RoutedExecutionEvent {
        if let RuntimeEventKind::Exited { .. } = event.kind {
            if self.note_exited(&event.session_id, event.generation) {
                return RoutedExecutionEvent::Released {
                    session_id: event.session_id,
                    generation: event.generation,
                };
            }
            return RoutedExecutionEvent::Rejected;
        }
        let Some(owned) = self.sessions.get(&event.session_id) else {
            return RoutedExecutionEvent::Rejected;
        };
        if owned.generation != Some(event.generation) {
            return RoutedExecutionEvent::Rejected;
        }
        RoutedExecutionEvent::Delivered(Box::new(event))
    }

    /// Schedules a bounded, off-thread stop of exactly one generation.
    ///
    /// A live process for a different generation makes this a no-op: a late
    /// close worker must never stop or report on a replacement runtime. When no
    /// process is registered the matching generation is reported stopped, so a
    /// resource still owning the generation can be released.
    pub fn stop_generation(&self, id: SessionId, generation: u64) {
        let runtime = Arc::clone(&self.runtime);
        let tx = self.stop_tx.clone();
        let wake = self.worker_wake.clone();
        self.workers.spawn(Box::new(move || {
            let outcome = match runtime.lock() {
                Ok(mut runtime) => match runtime.status(&id) {
                    RuntimeStatus::Running { generation: live }
                    | RuntimeStatus::Stopping { generation: live }
                        if live != generation =>
                    {
                        return;
                    }
                    RuntimeStatus::NotRunning => RuntimeStopOutcome::Stopped {
                        session_id: id.clone(),
                        generation,
                        code: None,
                    },
                    RuntimeStatus::Running { .. } | RuntimeStatus::Stopping { .. } => {
                        runtime.stop(&id, STOP_TIMEOUT)
                    }
                },
                Err(_) => return,
            };
            if outcome.session_id() != &id {
                return;
            }
            if tx.send(outcome).is_ok()
                && let Some(wake) = &wake
            {
                wake();
            }
        }));
    }

    /// Applies a stop acknowledgement only to the matching owned generation.
    /// Returns true when the acknowledgement matched and released ownership.
    pub fn apply_stop_outcome(&mut self, outcome: RuntimeStopOutcome) -> bool {
        let id = outcome.session_id().clone();
        match outcome {
            RuntimeStopOutcome::Stopped { generation, .. }
            | RuntimeStopOutcome::Forced { generation, .. } => {
                if self.retiring_starts.get(&id) == Some(&RetiringStart::Stopping(generation)) {
                    // The exact closed generation is reaped: drop the tombstone.
                    self.retiring_starts.remove(&id);
                    self.sessions.remove(&id);
                    return true;
                }
                let Some(owned) = self.sessions.get_mut(&id) else {
                    return false;
                };
                if owned.generation != Some(generation) {
                    return false;
                }
                owned.generation = None;
                owned.has_active_work = false;
                owned.host.quarantined = None;
                owned.host.pending.clear();
                owned.host.idle_release_generation = None;
                owned.host.idle_since = None;
                owned.host.abort_after_clear = None;
                owned.host.recovering_history = false;
                true
            }
            RuntimeStopOutcome::TimedOut { generation, .. } => {
                if self.retiring_starts.get(&id) == Some(&RetiringStart::Stopping(generation)) {
                    self.stop_generation(id, generation);
                    return false;
                }
                let still_owned = self
                    .sessions
                    .get(&id)
                    .is_some_and(|owned| owned.generation == Some(generation));
                if still_owned {
                    // A timeout retains the supervisor's stopping reservation
                    // and our release marker; retry the same generation.
                    self.stop_generation(id, generation);
                }
                false
            }
            RuntimeStopOutcome::NotRunning { .. } => false,
        }
    }

    /// Resolves one asynchronous start result. Stale successful starts are
    /// stopped on a worker, never attached or left running without an owner.
    pub fn apply_start_outcome(&mut self, outcome: StartOutcome) {
        let id = outcome.session_id;
        let retiring =
            self.retiring_starts.get(&id).copied() == Some(RetiringStart::Pending(outcome.token));
        let matches_request = self
            .sessions
            .get(&id)
            .is_some_and(|owned| owned.host.start_token == Some(outcome.token));
        let eligible = matches_request
            && !retiring
            && self.sessions.get(&id).is_some_and(|owned| {
                owned.host.quarantined.is_none() && owned.close_open && owned.generation.is_none()
            });
        if let Some(owned) = self.sessions.get_mut(&id)
            && matches_request
        {
            owned.host.finish_start(outcome.token);
        }
        match outcome.result {
            Ok(generation) if eligible => {
                if self.attach_started_runtime(&id, generation).is_err() {
                    self.retiring_starts
                        .insert(id.clone(), RetiringStart::Stopping(generation));
                    self.stop_generation(id, generation);
                }
            }
            Ok(generation)
                if !retiring
                    && self
                        .sessions
                        .get(&id)
                        .is_some_and(|owned| owned.generation == Some(generation)) => {}
            Ok(generation) => {
                // A superseded or post-close start created a process nobody
                // owns. Stop exactly that generation.
                let replacement_attached = self
                    .sessions
                    .get(&id)
                    .is_some_and(|owned| owned.generation.is_some());
                if !replacement_attached && (retiring || matches_request) {
                    self.retiring_starts
                        .insert(id.clone(), RetiringStart::Stopping(generation));
                } else if replacement_attached && retiring {
                    self.retiring_starts.remove(&id);
                }
                self.stop_generation(id, generation);
            }
            Err(message) if matches_request => self.fail_start(&id, message),
            Err(_) => {
                if retiring {
                    self.retiring_starts.remove(&id);
                }
            }
        }
    }

    fn fail_start(&mut self, id: &SessionId, message: String) {
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.host.last_feedback = Some(ExecutionFeedback::StartFailed(message));
            owned.host.pending_prompt = None;
            owned.host.pending_settings = None;
            owned.host.pending_settings_deadline = None;
            owned.host.start_retry = None;
            owned.generation = None;
        }
    }

    /// Last refusal recorded for this session, cleared by a successful send.
    pub fn last_feedback(&self, id: &SessionId) -> Option<&ExecutionFeedback> {
        self.sessions.get(id)?.host.last_feedback.as_ref()
    }

    /// Expires stalled starts, then retries unsent user intents that were not
    /// accepted. Bounded by [`MAX_START_RETRIES`]; opening reads defer retries.
    pub fn tick_startups(&mut self, now: Instant) {
        let expired: Vec<_> = self
            .sessions
            .iter()
            .filter_map(|(id, owned)| {
                owned
                    .host
                    .start_deadline
                    .is_some_and(|deadline| now >= deadline)
                    .then_some(id.clone())
            })
            .collect();
        for id in expired {
            let Some(owned) = self.sessions.get_mut(&id) else {
                continue;
            };
            let token = owned.host.start_token.take().expect("deadline has token");
            let attached = owned.generation.is_some();
            owned.host.start_deadline = None;
            owned.host.start_retry = None;
            if attached {
                // The already-running attachment is authoritative.
                continue;
            }
            // These intents were never accepted. Do not automatically replay.
            owned.host.pending_prompt = None;
            owned.host.pending_settings = None;
            owned.host.pending_settings_deadline = None;
            self.retiring_starts
                .insert(id.clone(), RetiringStart::Pending(token));
            self.fail_start(&id, "Pi session startup timed out".to_owned());
        }
        let ids: Vec<_> = self.sessions.keys().cloned().collect();
        for id in ids {
            let Some(owned) = self.sessions.get(&id) else {
                continue;
            };
            if !owned.close_open {
                continue;
            }
            if let Some(attempts) = self
                .sessions
                .get(&id)
                .and_then(|owned| owned.host.start_retry)
            {
                if attempts >= MAX_START_RETRIES {
                    self.sessions
                        .get_mut(&id)
                        .expect("session open")
                        .host
                        .start_retry = None;
                    self.fail_start(&id, "Pi session startup remained busy".into());
                } else {
                    // Retries only re-arm the same unsent start; there is no new
                    // selection, so reuse the recorded default.
                    match self.ensure_runtime(&id, RecordedSelection::default()) {
                        Ok(_) => {
                            self.sessions
                                .get_mut(&id)
                                .expect("session open")
                                .host
                                .start_retry = None;
                        }
                        Err(ExecutionFeedback::Busy) => {
                            self.sessions
                                .get_mut(&id)
                                .expect("session open")
                                .host
                                .start_retry = Some(attempts + 1);
                        }
                        Err(_) => {
                            self.sessions
                                .get_mut(&id)
                                .expect("session open")
                                .host
                                .start_retry = None;
                        }
                    }
                }
            }
        }
    }

    /// Releases attached runtimes that have remained settled and idle for at
    /// least `grace`. Resources remain open; only their process attachment is
    /// detached. A contended shared runtime mutex defers work to a later tick
    /// without losing the original idle timestamp.
    pub fn tick_idle(&mut self, now: Instant, grace: Duration) -> Vec<IdleRelease> {
        let mut candidates = Vec::new();
        for (id, owned) in &mut self.sessions {
            let idle = !owned.has_active_work
                && owned.close_open
                && owned.generation.is_some()
                && owned.host.pending_settings.is_none()
                && !owned.host.pending.values().any(|p| {
                    matches!(
                        p.kind.as_str(),
                        "set_model"
                            | "set_thinking_level"
                            | "get_available_models"
                            | "get_available_thinking_levels"
                    )
                });
            if !idle {
                owned.host.idle_since = None;
                continue;
            }
            let generation = owned.generation.expect("idle requires a generation");
            // A later quiet tick must not reuse an earlier settlement timestamp.
            let since = owned.host.idle_since.get_or_insert(now);
            if now.saturating_duration_since(*since) >= grace
                && owned.host.idle_release_generation.is_none()
            {
                candidates.push((id.clone(), generation));
            }
        }
        let mut releases = Vec::new();
        for (id, generation) in candidates {
            // Never block on the runtime mutex: leave the idle timer and retry
            // this generation on the next tick.
            if self.runtime.try_lock().is_err() {
                continue;
            }
            let still_matches = self.sessions.get(&id).is_some_and(|owned| {
                owned.generation == Some(generation)
                    && !owned.has_active_work
                    && owned.close_open
                    && owned.host.idle_release_generation.is_none()
            });
            if !still_matches {
                continue;
            }
            if let Some(owned) = self.sessions.get_mut(&id) {
                owned.host.idle_release_generation = Some(generation);
            }
            self.stop_generation(id.clone(), generation);
            releases.push(IdleRelease {
                session_id: id,
                generation,
            });
        }
        releases
    }

    /// Marks a session closed and schedules the exact-generation stop. The
    /// identity stays reserved until the matching generation is reaped, so a
    /// new tab cannot adopt a process started for the removed resource.
    pub fn close_session(&mut self, id: &SessionId, generation: Option<u64>) {
        let Some(owned) = self.sessions.get_mut(id) else {
            return;
        };
        owned.close_open = false;
        if let Some(token) = owned.host.start_token {
            // A start is still in flight; retain the reservation keyed by token
            // until its outcome is known.
            self.retiring_starts
                .insert(id.clone(), RetiringStart::Pending(token));
        }
        match generation {
            Some(generation) => {
                self.retiring_starts
                    .insert(id.clone(), RetiringStart::Stopping(generation));
                self.stop_generation(id.clone(), generation);
            }
            None => {
                // No live process owns the remaining work: release the tab.
                if !self.retiring_starts.contains_key(id) {
                    self.sessions.remove(id);
                }
            }
        }
    }

    /// Clears an idle-release marker once its matching generation is observed
    /// released. The panel and conversation remain retained.
    pub fn finish_idle_release(&mut self, id: &SessionId, generation: u64) {
        if let Some(owned) = self.sessions.get_mut(id)
            && owned.host.idle_release_generation == Some(generation)
        {
            owned.host.idle_release_generation = None;
            owned.host.idle_since = None;
            owned.host.abort_after_clear = None;
            owned.host.recovering_history = false;
        }
    }
}
