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
//! Runtime access is behind [`RuntimeAdapter`] (the neutral `AgentRuntimeHost`).
//! Desktop supplies a registered implementation; tests inject deterministic hosts.

use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError, TryLockError,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};

use octarium_agent_protocol::{HistoryAnchor, PromptDelivery, RecordedSelection, SessionIntent};
use octarium_api::{
    BackendError, ErrorCode,
    identity::{RuntimeLease, ServiceId, SessionKey, WorkspaceKey},
};

use super::{
    resource::ComposerMode,
    runtime::host::{DeferredIntent, PendingCommand, PromptReceipt, SessionRuntimeHost},
};
use crate::{
    agents::SessionAgentDirectory,
    domain::{SessionId, SessionSummary},
    runtime::{
        EventReadyWake, RuntimeCommandError, RuntimeEvent, RuntimeEventKind, RuntimeStatus,
        RuntimeStopOutcome,
    },
};

mod adapter;
#[cfg(test)]
mod tests;

pub use adapter::{RuntimeAdapter, WorkerJob, WorkerSpawner};

/// Captured-byte decoder policy. Construction never invokes this callback.
pub type HistoryPreviewReader = Arc<
    dyn Fn(&Path, &SessionId, &[u8]) -> Result<octarium_agent_protocol::SavedHistory, String>
        + Send
        + Sync,
>;

#[derive(Clone)]
pub struct HistoryPreviewPolicy {
    pub max_bytes: u64,
    pub reader: Option<HistoryPreviewReader>,
}

impl Default for HistoryPreviewPolicy {
    fn default() -> Self {
        Self {
            max_bytes: octarium_store::files::DEFAULT_HISTORY_PREVIEW_BYTES,
            reader: None,
        }
    }
}

impl HistoryPreviewPolicy {
    pub fn with_max_bytes(mut self, max_bytes: u64) -> Self {
        self.max_bytes = max_bytes;
        self
    }

    /// The decoder receives only captured source data and expected identity.
    pub fn new(max_bytes: u64, reader: HistoryPreviewReader) -> Self {
        Self {
            max_bytes,
            reader: Some(reader),
        }
    }
}

/// Absolute budget for an exact-generation stop and its acknowledgement.
pub const STOP_TIMEOUT: Duration = Duration::from_secs(10);
/// Absolute cold-start budget, including worker scheduling, filesystem/SDK
/// discovery and the adapter handshake. Keep this outside adapters' own budgets;
/// timeout still retires the original worker and stops any late generation.
pub const START_TIMEOUT: Duration = Duration::from_secs(60);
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
    /// The captured implementation does not support this operation.
    Unsupported {
        capability: octarium_agent_protocol::Capability,
    },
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
            RuntimeCommandError::Unsupported { capability } => Self::Unsupported { capability },
            RuntimeCommandError::InvalidCommand | RuntimeCommandError::Rejected { .. } => {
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

#[derive(Clone, Debug)]
pub enum PromptFailure {
    Feedback(ExecutionFeedback),
    Input(octarium_domain::session::prompt::PromptInputError),
    StaleGeneration,
    DeadlineExceeded,
}

/// One completed off-thread runtime start request.
#[derive(Debug)]
pub struct StartOutcome {
    pub session_id: SessionId,
    pub token: u64,
    /// The supervisor generation, or the reason the start failed.
    pub result: Result<octarium_agent_protocol::AgentStartResult, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartAttemptFailure {
    Failed(String),
    Refused(ExecutionFeedback),
    Retired,
}

/// Startup intent identity is distinct from a worker reservation token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartAttemptObservation {
    started: Instant,
    logged: bool,
    phase: &'static str,
    reason: &'static str,
    pub identity: u64,
    pub worker_token: Option<u64>,
    pub terminal: Option<Result<u64, StartAttemptFailure>>,
}

struct StartDelivery {
    outcome: StartOutcome,
    phase: &'static str,
    reason: &'static str,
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
        observation: octarium_agent_protocol::AgentObservation,
        code: Option<i32>,
        session_id: SessionId,
        generation: u64,
    },
    /// Stale generation, unknown session, or a foreign event.
    Rejected,
}

/// Retained execution state for one open session identity.
struct OwnedSession {
    host: SessionRuntimeHost<ExecutionFeedback>,
    start_attempt: Option<StartAttemptObservation>,
    prompt_ready: Option<u64>,
    /// Derived admission fact, never a second settings/configuration owner.
    prompt_input: Option<(u64, octarium_domain::session::prompt::PromptInputPolicy)>,
    prompt_settings_ready: Option<u64>,
    /// Shared generation-local denial works even while a poll owns the runtime.
    queue_dispatch_gate: Option<(u64, octarium_agent_protocol::QueueDispatchGate)>,
    startup_selection: Option<RecordedSelection>,
    delivered_prompt_lease: Option<RuntimeLease>,
    prompt_failure: Option<(u64, PromptFailure)>,
    /// Workspace identity this session is scoped to.
    workspace: WorkspaceKey,
    /// Runtime generation this service currently owns.
    generation: Option<u64>,
    /// Workspace root captured at open time for the start argv.
    workspace_root: PathBuf,
    /// Captured implementation handle, forwarded unchanged at launch.
    native: Option<octarium_agent_protocol::NativeSessionRef>,
    native_identity: Option<octarium_agent_protocol::NativeSessionIdentity>,
    /// Whether the conversation reducer currently reports active work.
    has_active_work: bool,
    /// False once a close decision or release removed the tab.
    close_open: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseCapture {
    open: bool,
    generation: Option<u64>,
    start: Option<u64>,
    retiring: Option<RetiringStart>,
    status: RuntimeStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseOwnership {
    open: bool,
    generation: Option<u64>,
    start: Option<u64>,
    retiring: Option<RetiringStart>,
}

pub enum CommandAttemptError {
    MutexWouldBlock,
    Refused(ExecutionFeedback),
}
impl From<ExecutionFeedback> for CommandAttemptError {
    fn from(error: ExecutionFeedback) -> Self {
        Self::Refused(error)
    }
}

pub enum InspectionAttemptError {
    MutexWouldBlock,
    Refused(BackendError),
}

impl From<BackendError> for InspectionAttemptError {
    fn from(error: BackendError) -> Self {
        Self::Refused(error)
    }
}

pub enum CaptureAttemptError {
    MutexWouldBlock,
    Refused(BackendError),
}

impl From<BackendError> for CaptureAttemptError {
    fn from(error: BackendError) -> Self {
        Self::Refused(error)
    }
}

struct StopOperation {
    outcome: &'static str,
    started: Instant,
    logged: bool,
    deadline: Instant,
    result: Option<Result<(), BackendError>>,
    absent: Option<BackendError>,
    unsubmitted: bool,
    #[cfg_attr(not(test), allow(dead_code))]
    #[cfg(any(test, feature = "test-support"))]
    execution: Arc<AtomicU64>,
}

/// Facts about the original exact-stop owner. 0=queued, 1=entered, 2=returned.
#[cfg_attr(not(test), allow(dead_code))]
#[cfg(any(test, feature = "test-support"))]
#[derive(Clone, Debug)]
pub struct TestStopObservation {
    pub lease: RuntimeLease,
    pub deadline: Instant,
    pub submitted: bool,
    pub execution_stage: u64,
    pub result: Option<Result<(), BackendError>>,
    pub owns_generation: bool,
}

struct StopDelivery {
    id: SessionId,
    generation: u64,
    result: Result<RuntimeStopOutcome, BackendError>,
}

#[derive(Default)]
struct ProducerState {
    next: u64,
    running: std::collections::HashSet<u64>,
    unclaimed: std::collections::HashSet<u64>,
    broken: bool,
}
struct ProducerResult<T> {
    id: u64,
    value: T,
}
struct ProducerGuard {
    id: u64,
    state: Arc<Mutex<ProducerState>>,
    submitted: bool,
}
impl Drop for ProducerGuard {
    fn drop(&mut self) {
        if let Ok(mut state) = self.state.lock()
            && (!state.running.remove(&self.id) || !self.submitted || std::thread::panicking())
        {
            state.broken = true;
        }
    }
}
fn producer_lock_error<T>(error: TryLockError<T>) -> BackendError {
    match error {
        TryLockError::WouldBlock => {
            BackendError::new(ErrorCode::Busy, "producer accounting is busy")
        }
        TryLockError::Poisoned(_) => {
            BackendError::new(ErrorCode::WorkerFailed, "producer accounting is poisoned")
        }
    }
}

/// Headless owner of start, poll and stop scheduling for open sessions.
///
/// `A` is the captured agent host; the service does not select an implementation.
struct DetachedQueueReceipts {
    operation: octarium_api::RequestId,
    lease: RuntimeLease,
    pending: HashMap<String, PendingCommand>,
    /// Canonical typed evidence only: status, queued disposition and ordered
    /// clear captions. No retained clone of arbitrary raw envelope/object trees.
    captured: HashMap<String, Box<[u8]>>,
}

pub struct RuntimeService<A> {
    logger: Option<octarium_logging::Logger>,
    last_diagnostic_generation: u64,
    service: ServiceId,
    permission_consumer: octarium_domain::session::permission::PermissionConsumer,
    prompt_delivery_paused: bool,
    sessions: HashMap<SessionId, OwnedSession>,
    /// Exact receipts detached from expired observers. This is the sole receipt-ID
    /// table for these receipts and survives ordinary host/epoch cleanup.
    queue_physical: Vec<DetachedQueueReceipts>,
    queue_owners: Vec<(octarium_api::RequestId, RuntimeLease, Instant)>,
    queue_custody_releases: Vec<RuntimeLease>,
    queue_pinned_owners: Vec<(octarium_api::RequestId, RuntimeLease)>,
    /// Original transaction authority, retained across detached late receipts.
    /// The owned token never borrows the supervisor or a replacement generation.
    queue_dispatch_holds: Vec<(
        octarium_api::RequestId,
        RuntimeLease,
        octarium_agent_protocol::QueueDispatchHold,
    )>,
    runtime: Arc<Mutex<A>>,
    session_root: PathBuf,
    events: VecDeque<RuntimeEvent>,
    /// One worker batch, retained without copying the whole batch in one frame.
    poll_batch: VecDeque<RuntimeEvent>,
    poll_tx: Sender<ProducerResult<(u64, Vec<RuntimeEvent>)>>,
    poll_rx: Receiver<ProducerResult<(u64, Vec<RuntimeEvent>)>>,
    poll_in_flight: bool,
    /// A claimed poll must leave one maintenance turn after its guard finishes
    /// before drain schedules another producer over the completion barrier.
    poll_maintenance: Option<u64>,
    #[cfg_attr(not(test), allow(dead_code))]
    #[cfg(any(test, feature = "test-support"))]
    poll_after_submit: Option<Arc<dyn Fn() + Send + Sync>>,
    /// Producer enqueue notifications are counted independently of frame tokens.
    event_wake_epoch: Arc<AtomicU64>,
    drained_event_epoch: u64,
    event_wake_exhausted: Arc<std::sync::atomic::AtomicBool>,
    stop_tx: Sender<ProducerResult<StopDelivery>>,
    stop_rx: Receiver<ProducerResult<StopDelivery>>,
    deferred_stops: VecDeque<StopDelivery>,
    unsubmitted_stops: VecDeque<(SessionId, u64)>,
    stops: HashMap<(SessionId, u64), StopOperation>,
    stop_order: VecDeque<(SessionId, u64)>,
    #[cfg_attr(not(test), allow(dead_code))]
    #[cfg(any(test, feature = "test-support"))]
    test_stop_dispatch: Option<(RuntimeLease, std::sync::mpsc::SyncSender<WorkerJob>)>,
    start_tx: Sender<ProducerResult<StartDelivery>>,
    start_rx: Receiver<ProducerResult<StartDelivery>>,
    deferred_starts: VecDeque<StartDelivery>,
    /// Monotonically increasing start-request token, matched by identity.
    next_start_token: u64,
    next_start_attempt: u64,
    retiring_starts: HashMap<SessionId, RetiringStart>,
    workers: WorkerSpawner,
    opening_executor: WorkerSpawner,
    history_preview_policy: HistoryPreviewPolicy,
    agent_catalog: Arc<dyn octarium_agent_protocol::AgentCatalog>,
    agent_profile: Option<Arc<dyn octarium_agent_protocol::AgentProfile>>,
    agents: Option<Arc<dyn SessionAgentDirectory>>,
    discovery_executor: Option<WorkerSpawner>,
    worker_wake: Option<Arc<dyn Fn() + Send + Sync>>,
    event_ready_wake: Arc<Mutex<Option<EventReadyWake>>>,
    producers: Arc<Mutex<ProducerState>>,
    retiring: bool,
    setup_tx: Sender<ProducerResult<()>>,
    setup_rx: Receiver<ProducerResult<()>>,
}

pub enum InspectionTransport {
    Session(SessionIntent),
    DiscoverSubagents,
    Subagent(octarium_agent_protocol::SubagentAction),
}
impl From<SessionIntent> for InspectionTransport {
    fn from(intent: SessionIntent) -> Self {
        Self::Session(intent)
    }
}
impl From<octarium_agent_protocol::SubagentAction> for InspectionTransport {
    fn from(action: octarium_agent_protocol::SubagentAction) -> Self {
        Self::Subagent(action)
    }
}
impl<A: RuntimeAdapter + 'static> RuntimeService<A> {
    pub fn with_logger(mut self, logger: Option<octarium_logging::Logger>) -> Self {
        self.logger = logger;
        self
    }
    #[cfg_attr(not(test), allow(dead_code))]
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_test_logger(&mut self, logger: octarium_logging::Logger) {
        self.logger = Some(logger);
    }
    pub fn logger(&self) -> Option<&octarium_logging::Logger> {
        self.logger.as_ref()
    }
    fn log_diagnostic_snapshot(&mut self) {
        let Some(logger) = &self.logger else {
            return;
        };
        let observation = logger.diagnostic_observation();
        let Some(status) = observation.active() else {
            return;
        };
        if observation.generation() == self.last_diagnostic_generation
            || !status
                .scopes()
                .contains(&octarium_logging::DiagnosticScope::Sessions)
        {
            return;
        }
        self.last_diagnostic_generation = observation.generation();
        if !logger.diagnostic_is_current(&observation) {
            return;
        }
        logger.emit(
            &crate::instrumentation::SESSION_OWNER_SNAPSHOT,
            &observation.with_context(crate::instrumentation::service_context(
                logger,
                &self.service,
                None,
                None,
            )),
            |f| {
                f.unsigned("session_count", self.sessions.len() as u64);
                f.unsigned(
                    "pending_start_count",
                    self.sessions
                        .values()
                        .filter(|s| s.host.start_token.is_some())
                        .count() as u64,
                );
                f.unsigned(
                    "pending_stop_count",
                    self.stops.values().filter(|s| s.result.is_none()).count() as u64,
                );
                f.unsigned(
                    "pending_command_count",
                    self.sessions
                        .values()
                        .map(|s| s.host.pending.len() as u64)
                        .sum(),
                );
                f.label("capture_boundary", "next_owner_pump_before_routing");
            },
        );
        for (id, owned) in &self.sessions {
            if !logger.diagnostic_is_current(&observation) {
                break;
            }
            logger.emit(
                &crate::instrumentation::SESSION_QUEUE_SNAPSHOT,
                &observation.with_context(crate::instrumentation::service_context(
                    logger,
                    &self.service,
                    None,
                    None,
                )),
                |f| {
                    if let Some(reference) =
                        logger.reference(octarium_logging::IdentityKind::Session, None, &id.0)
                    {
                        f.reference("session_ref", &reference);
                    }
                    if let Some(generation) = owned.generation {
                        f.unsigned("generation", generation);
                    }
                    f.unsigned("pending_command_count", owned.host.pending.len() as u64);
                    f.label(
                        "queue_phase",
                        if owned.host.queue_control_deadline.is_some() {
                            "controlling"
                        } else if owned.host.pending_prompt.is_some() {
                            "unsent"
                        } else {
                            "idle"
                        },
                    );
                },
            );
        }
    }
    fn log_lifecycle(&mut self) {
        use crate::instrumentation as log;
        for (id, owned) in &mut self.sessions {
            if let Some(attempt) = &mut owned.start_attempt
                && !attempt.logged
                && let Some(result) = &attempt.terminal
            {
                attempt.logged = true;
                if let Some(logger) = &self.logger {
                    let spec = match result {
                        Ok(_) => &log::START_COMPLETED,
                        Err(StartAttemptFailure::Retired) => &log::DISPOSITION,
                        Err(_) => &log::START_FAILED,
                    };
                    let context = log::start_context(
                        logger,
                        &self.service,
                        &owned.workspace,
                        &id.0,
                        attempt.identity,
                    );
                    logger.emit(spec, &context, |f| {
                        if spec.name() == "runtime.request.disposition" {
                            f.label("phase", "adoption");
                            f.label("effect", "uncertain");
                        }
                        if spec.name() != "runtime.request.disposition" {
                            f.label(
                                "phase",
                                if result.is_ok() {
                                    "adoption"
                                } else {
                                    attempt.phase
                                },
                            );
                        }
                        f.label(
                            "reason",
                            if result.is_ok() {
                                "none"
                            } else if matches!(result, Err(StartAttemptFailure::Retired)) {
                                "superseded"
                            } else if matches!(
                                result,
                                Err(StartAttemptFailure::Refused(ExecutionFeedback::Stopping))
                            ) {
                                "stopping"
                            } else if matches!(
                                result,
                                Err(StartAttemptFailure::Refused(
                                    ExecutionFeedback::Disconnected
                                ))
                            ) {
                                "worker_failed"
                            } else {
                                attempt.reason
                            },
                        );
                        f.unsigned(
                            "duration_ms",
                            attempt.started.elapsed().as_millis().min(u64::MAX as u128) as u64,
                        );
                    });
                }
            }
        }
        for ((id, generation), stop) in &mut self.stops {
            if !stop.logged
                && let Some(result) = &stop.result
            {
                stop.logged = true;
                if let Some(logger) = &self.logger {
                    logger.emit(
                        if result.is_ok() {
                            &log::STOP_COMPLETED
                        } else {
                            &log::STOP_FAILED
                        },
                        &log::service_context(logger, &self.service, None, Some(&id.0))
                            .with_generation(*generation),
                        |f| {
                            f.label("outcome", stop.outcome);
                            f.label(
                                "reason",
                                result.as_ref().err().map(log::reason).unwrap_or("none"),
                            );
                            f.unsigned(
                                "duration_ms",
                                stop.started.elapsed().as_millis().min(u64::MAX as u128) as u64,
                            );
                        },
                    );
                }
            }
        }
    }
    pub fn begin_retirement(&mut self) {
        self.retiring = true;
        for owned in self.sessions.values() {
            if let Some((_, gate)) = &owned.queue_dispatch_gate {
                gate.set_authority(None, false);
            }
        }
    }

    pub fn retirement_started(&self) -> bool {
        self.retiring
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_producer_sequence(&mut self, next: u64) {
        let mut state = self
            .producers
            .try_lock()
            .expect("isolated producer accounting");
        assert!(!state.broken && state.running.is_empty() && state.unclaimed.is_empty());
        assert!(next >= state.next);
        state.next = next;
    }
    #[cfg_attr(not(test), allow(dead_code))]
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_unowned_poll(&self) -> Result<(), BackendError> {
        self.poll_tx
            .send(ProducerResult {
                id: 0,
                value: (0, Vec::new()),
            })
            .map_err(|_| BackendError::new(ErrorCode::Closed, "poll result receiver closed"))
    }

    pub fn retirement_ready(&self) -> Result<bool, BackendError> {
        let producers = self.producers.try_lock().map_err(producer_lock_error)?;
        if !producers.running.is_empty() {
            return Ok(false);
        }
        if self.runtime.is_poisoned() || self.event_wake_exhausted.load(Ordering::SeqCst) {
            return Err(BackendError::new(
                ErrorCode::WorkerFailed,
                "runtime wake or supervisor accounting failed",
            ));
        }
        if producers.broken {
            return Err(BackendError::new(
                ErrorCode::WorkerFailed,
                "runtime producer accounting failed",
            ));
        }
        if !producers.unclaimed.is_empty()
            || !self.queue_physical.is_empty()
            || self.poll_in_flight
            || self.event_wake_epoch.load(Ordering::SeqCst) != self.drained_event_epoch
            || !self.poll_batch.is_empty()
            || !self.events.is_empty()
            || !self.deferred_starts.is_empty()
            || !self.deferred_stops.is_empty()
            || !self.retiring_starts.is_empty()
            || self.stops.values().any(|stop| stop.result.is_none())
        {
            return Ok(false);
        }
        Ok(self.sessions.values().all(|owned| {
            owned.host.start_token.is_none()
                && owned.host.start_retry.is_none()
                && owned.host.pending_prompt.is_none()
                && owned.host.pending_settings.is_none()
                && owned.host.pending.is_empty()
                && owned.host.queue_control_deadline.is_none()
        }))
    }

    fn producer(&self) -> Result<ProducerGuard, BackendError> {
        let mut state = self.producers.try_lock().map_err(producer_lock_error)?;
        let Some(id) = state.next.checked_add(1) else {
            state.broken = true;
            return Err(BackendError::new(
                ErrorCode::Closed,
                "runtime producer identity exhausted",
            ));
        };
        state.next = id;
        state.running.insert(id);
        state.unclaimed.insert(id);
        Ok(ProducerGuard {
            id,
            state: Arc::clone(&self.producers),
            submitted: false,
        })
    }
    pub fn retirement_producers_running(&self) -> Result<bool, BackendError> {
        Ok(!self
            .producers
            .try_lock()
            .map_err(producer_lock_error)?
            .running
            .is_empty())
    }

    fn claim_producer(&self, id: u64) -> bool {
        let Ok(mut state) = self.producers.lock() else {
            return false;
        };
        state.unclaimed.remove(&id)
    }
    /// Deterministic construction for the headless harness.
    pub fn with_catalog_runtime(
        service: ServiceId,
        runtime: A,
        workers: WorkerSpawner,
        session_root: PathBuf,
        catalog: Arc<dyn octarium_agent_protocol::AgentCatalog>,
    ) -> Self {
        let (poll_tx, poll_rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel();
        let (start_tx, start_rx) = mpsc::channel();
        let (setup_tx, setup_rx) = mpsc::channel();
        let permission_consumer =
            octarium_domain::session::permission::PermissionConsumer::default();
        let mut runtime = runtime;
        runtime.set_permission_consumer(permission_consumer.clone());
        Self {
            service,
            permission_consumer,
            prompt_delivery_paused: false,
            sessions: HashMap::new(),
            queue_physical: Vec::new(),
            queue_owners: Vec::new(),
            queue_custody_releases: Vec::new(),
            queue_pinned_owners: Vec::new(),
            queue_dispatch_holds: Vec::new(),
            logger: None,
            last_diagnostic_generation: 0,
            runtime: Arc::new(Mutex::new(runtime)),
            session_root,
            events: VecDeque::new(),
            poll_batch: VecDeque::new(),
            poll_tx,
            poll_rx,
            poll_in_flight: false,
            poll_maintenance: None,
            #[cfg_attr(not(test), allow(dead_code))]
            #[cfg(any(test, feature = "test-support"))]
            poll_after_submit: None,
            event_wake_epoch: Arc::new(AtomicU64::new(0)),
            drained_event_epoch: 0,
            event_wake_exhausted: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            stop_tx,
            stop_rx,
            deferred_stops: VecDeque::new(),
            unsubmitted_stops: VecDeque::new(),
            stops: HashMap::new(),
            stop_order: VecDeque::new(),
            #[cfg_attr(not(test), allow(dead_code))]
            #[cfg(any(test, feature = "test-support"))]
            test_stop_dispatch: None,
            start_tx,
            start_rx,
            deferred_starts: VecDeque::new(),
            next_start_token: 0,
            next_start_attempt: 0,
            retiring_starts: HashMap::new(),
            opening_executor: workers.clone(),
            history_preview_policy: HistoryPreviewPolicy::default(),
            agent_catalog: catalog,
            agent_profile: None,
            agents: None,
            discovery_executor: None,
            workers,
            worker_wake: None,
            event_ready_wake: Arc::new(Mutex::new(None)),
            producers: Arc::new(Mutex::new(ProducerState::default())),
            retiring: false,
            setup_tx,
            setup_rx,
        }
    }

    pub fn permission_consumer(&self) -> octarium_domain::session::permission::PermissionConsumer {
        self.permission_consumer.clone()
    }
    pub fn with_agent_profile(
        mut self,
        profile: Option<Arc<dyn octarium_agent_protocol::AgentProfile>>,
    ) -> Self {
        self.agent_profile = profile;
        self
    }
    pub fn agent_profile(&self) -> Option<Arc<dyn octarium_agent_protocol::AgentProfile>> {
        self.agent_profile.clone()
    }
    pub fn with_agent_directory(mut self, agents: Option<Arc<dyn SessionAgentDirectory>>) -> Self {
        self.agents = agents;
        self
    }
    pub fn agent_directory(&self) -> Option<Arc<dyn SessionAgentDirectory>> {
        self.agents.clone()
    }
    pub fn session_profile(
        &self,
        id: &SessionId,
    ) -> Option<Arc<dyn octarium_agent_protocol::AgentProfile>> {
        match &self.agents {
            Some(agents) => agents.profile(id),
            None => self.agent_profile.clone(),
        }
    }
    pub fn session_storage_root(
        &self,
        id: &SessionId,
        workspace: &Path,
    ) -> Result<PathBuf, octarium_agent_protocol::AgentCatalogError> {
        match &self.agents {
            Some(agents) => agents.session_root(id, workspace),
            None => Ok(self.session_root.clone()),
        }
    }
    pub fn session_catalog(
        &self,
        id: &SessionId,
    ) -> Result<
        Arc<dyn octarium_agent_protocol::AgentCatalog>,
        octarium_agent_protocol::AgentCatalogError,
    > {
        match &self.agents {
            Some(agents) => agents.bound_catalog(id),
            None => Ok(self.agent_catalog.clone()),
        }
    }
    pub fn opening_catalog(
        &self,
        id: &SessionId,
        agent: Option<&str>,
    ) -> Result<
        (
            Option<String>,
            Arc<dyn octarium_agent_protocol::AgentCatalog>,
        ),
        BackendError,
    > {
        if let Some(agents) = &self.agents {
            let key = agents.candidate_key(id, agent)?;
            Ok((
                Some(key.as_str().to_owned()),
                agents.candidate_catalog(id, Some(key.as_str()))?,
            ))
        } else {
            if let Some(agent) = agent
                && self
                    .agent_profile
                    .as_ref()
                    .is_none_or(|profile| profile.identity().key.as_str() != agent)
            {
                return Err(BackendError::new(
                    ErrorCode::Unsupported,
                    "Agent is not registered",
                ));
            }
            Ok((agent.map(str::to_owned), self.agent_catalog.clone()))
        }
    }
    pub fn bind_selected_agent(
        &self,
        id: &SessionId,
        agent: Option<&str>,
    ) -> Result<(), BackendError> {
        if let Some(agents) = &self.agents {
            agents.bind_selected(id, agent)?;
        } else if let Some(agent) = agent
            && self
                .agent_profile
                .as_ref()
                .is_none_or(|profile| profile.identity().key.as_str() != agent)
        {
            return Err(BackendError::new(
                ErrorCode::Unsupported,
                "Agent is not registered",
            ));
        }
        Ok(())
    }

    /// Commits a fresh session owner and its project preference together.
    pub fn bind_new_with_project_agent(
        &self,
        id: &SessionId,
        agent: &str,
    ) -> Result<(), BackendError> {
        let agents = self.agents.as_ref().ok_or_else(|| {
            BackendError::new(
                ErrorCode::Unsupported,
                "atomic project agent creation unavailable",
            )
        })?;
        agents.bind_new_with_project_agent(id, agent)?;
        Ok(())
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
        let weak_exhausted = Arc::downgrade(&self.event_wake_exhausted);
        let event_wake: EventReadyWake = Arc::new(move || {
            let (Some(slot), Some(epoch), Some(exhausted)) = (
                weak_wake.upgrade(),
                weak_epoch.upgrade(),
                weak_exhausted.upgrade(),
            ) else {
                return;
            };
            // Record an enqueue even if its capacity-one frame token is already
            // pending, so a later empty poll can schedule a replacement.
            let mut current = epoch.load(Ordering::SeqCst);
            loop {
                let Some(next) = current.checked_add(1) else {
                    exhausted.store(true, Ordering::SeqCst);
                    break;
                };
                match epoch.compare_exchange(current, next, Ordering::SeqCst, Ordering::SeqCst) {
                    Ok(_) => break,
                    Err(actual) => current = actual,
                }
            }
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
        let Ok(mut producer) = self.producer() else {
            return;
        };
        let setup_tx = self.setup_tx.clone();
        self.workers.spawn(Box::new(move || {
            if let Ok(mut runtime) = runtime.lock() {
                if weak_wake.upgrade().is_none() {
                    runtime.set_event_ready_wake(None);
                } else {
                    runtime.set_event_ready_wake(Some(event_wake));
                }
            }
            producer.submitted = setup_tx
                .send(ProducerResult {
                    id: producer.id,
                    value: (),
                })
                .is_ok();
            drop(runtime);
            drop(producer);
        }));
    }

    /// Retains a session identity for execution without starting an agent. Reopening
    /// an identity keeps its prior execution state.
    pub fn open(
        &mut self,
        workspace: WorkspaceKey,
        summary: SessionSummary,
    ) -> Result<(), BackendError> {
        let native = if let Some(native) = self.agent_catalog.confirmed_identity(&summary.id) {
            Some(native.locator)
        } else {
            match summary.session_file.as_ref() {
                Some(path) => Some(
                    self.session_catalog(&summary.id)
                        .map_err(|error| {
                            BackendError::new(ErrorCode::Unsupported, error.to_string())
                        })?
                        .native_ref(&summary.workspace_root, path)
                        .ok_or_else(|| {
                            BackendError::new(
                                ErrorCode::Unsupported,
                                "saved file locator is unsupported by this agent",
                            )
                        })?,
                ),
                None => None,
            }
        };
        self.open_with_native(workspace, summary, native);
        Ok(())
    }

    pub fn open_with_native(
        &mut self,
        workspace: WorkspaceKey,
        summary: SessionSummary,
        native: Option<octarium_agent_protocol::NativeSessionRef>,
    ) {
        let id = summary.id.clone();
        if self
            .sessions
            .get(&id)
            .is_some_and(|owned| !owned.close_open)
        {
            self.detach_owned_queue(&id, None);
            self.sessions.remove(&id);
        }
        let native_identity = self.agent_catalog.confirmed_identity(&id);
        let native = native_identity
            .as_ref()
            .map(|identity| identity.locator.clone())
            .or(native);
        self.sessions.entry(id).or_insert_with(|| OwnedSession {
            host: SessionRuntimeHost::default(),
            prompt_ready: None,
            prompt_input: None,
            prompt_settings_ready: None,
            queue_dispatch_gate: None,
            startup_selection: None,
            delivered_prompt_lease: None,
            prompt_failure: None,
            start_attempt: None,
            workspace,
            generation: None,
            workspace_root: summary.workspace_root.clone(),
            native,
            native_identity,
            has_active_work: false,
            close_open: true,
        });
    }

    /// Adopt an adapter-confirmed locator only for the current live owner.
    /// A later settings read cannot silently replace an existing native source.
    pub fn refresh_native_identity(&mut self, id: &SessionId) -> Option<SessionId> {
        let identity = self.agent_catalog.confirmed_identity(id)?;
        let owned = self.sessions.get_mut(id)?;
        owned.native = Some(identity.locator.clone());
        owned.native_identity = Some(identity.clone());
        Some(identity.session_id)
    }

    pub fn native_session_id(&self, id: &SessionId) -> Option<&SessionId> {
        self.sessions
            .get(id)?
            .native_identity
            .as_ref()
            .map(|native| &native.session_id)
    }

    pub fn confirm_native_source(
        &mut self,
        id: &SessionId,
        generation: u64,
        path: &Path,
    ) -> Result<(), String> {
        let catalog = self
            .session_catalog(id)
            .map_err(|error| error.to_string())?;
        let owned = self.sessions.get_mut(id).ok_or("session is not retained")?;
        if !owned.close_open
            || owned.generation != Some(generation)
            || owned.host.quarantined == Some(generation)
        {
            return Err("native source confirmation is stale".into());
        }
        let native = catalog
            .native_ref(&owned.workspace_root, path)
            .ok_or("adapter cannot interpret the confirmed native locator")?;
        if let Some(current) = &owned.native {
            if current == &native {
                return Ok(());
            }
            if let (Some(current), Some(reported)) = (current.as_file(), native.as_file())
                && let (Ok(current), Ok(reported)) =
                    (current.canonicalize(), reported.canonicalize())
                && current == reported
            {
                return Ok(());
            }
            return Err("adapter changed the retained native session source".into());
        }
        owned.native = Some(native);
        Ok(())
    }

    /// Service identity this runtime is scoped to.
    pub fn service_id(&self) -> &ServiceId {
        &self.service
    }

    pub fn with_agent_catalog(
        mut self,
        catalog: Arc<dyn octarium_agent_protocol::AgentCatalog>,
    ) -> Self {
        self.agent_catalog = catalog;
        self
    }
    pub fn agent_catalog(&self) -> Arc<dyn octarium_agent_protocol::AgentCatalog> {
        self.agent_catalog.clone()
    }

    pub fn session_root(&self) -> &Path {
        &self.session_root
    }

    /// Selects filesystem/catalog job execution before handing this service to
    /// LocalBackend. Runtime start, poll and stop retain their original executor.
    pub fn with_opening_executor(mut self, workers: WorkerSpawner) -> Self {
        self.opening_executor = workers;
        self
    }

    pub fn opening_workers(&self) -> WorkerSpawner {
        self.opening_executor.clone()
    }

    pub fn with_history_preview_policy(mut self, policy: HistoryPreviewPolicy) -> Self {
        self.history_preview_policy = policy;
        self
    }

    pub fn history_preview_policy(&self) -> HistoryPreviewPolicy {
        self.history_preview_policy.clone()
    }

    /// Overrides discovery execution; by default discovery uses the opening executor.
    pub fn with_discovery_executor(mut self, workers: WorkerSpawner) -> Self {
        self.discovery_executor = Some(workers);
        self
    }

    pub fn discovery_workers(&self) -> WorkerSpawner {
        self.discovery_executor
            .clone()
            .unwrap_or_else(|| self.opening_workers())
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
    pub fn validate_lease(&self, lease: &RuntimeLease) -> Result<(), octarium_api::BackendError> {
        let current = self.lease(&lease.session.session).ok_or_else(|| {
            octarium_api::BackendError::new(
                octarium_api::ErrorCode::NotRunning,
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

    pub fn release_capture(&self, id: &SessionId) -> Result<ReleaseCapture, BackendError> {
        self.try_release_capture(id).map_err(|error| match error {
            CaptureAttemptError::MutexWouldBlock => {
                BackendError::new(ErrorCode::Busy, "runtime ownership is contended")
            }
            CaptureAttemptError::Refused(error) => error,
        })
    }

    pub fn release_ownership(&self, id: &SessionId) -> Result<ReleaseOwnership, BackendError> {
        let owned = self.sessions.get(id).ok_or_else(|| {
            BackendError::new(ErrorCode::NotOpen, "runtime authority is not retained")
        })?;
        Ok(ReleaseOwnership {
            open: owned.close_open,
            generation: owned.generation,
            start: owned.host.start_token,
            retiring: self.retiring_starts.get(id).copied(),
        })
    }

    pub fn try_release_capture(
        &self,
        id: &SessionId,
    ) -> Result<ReleaseCapture, CaptureAttemptError> {
        let owned = self.sessions.get(id).ok_or_else(|| {
            BackendError::new(ErrorCode::NotOpen, "runtime authority is not retained")
        })?;
        let status = match self.runtime.try_lock() {
            Ok(runtime) => runtime.status(id),
            Err(TryLockError::WouldBlock) => {
                return Err(CaptureAttemptError::MutexWouldBlock);
            }
            Err(TryLockError::Poisoned(_)) => {
                return Err(BackendError::new(
                    ErrorCode::WorkerFailed,
                    "runtime supervisor lock is poisoned",
                )
                .into());
            }
        };
        match (owned.generation, status) {
            (
                Some(expected),
                RuntimeStatus::Running { generation } | RuntimeStatus::Stopping { generation },
            ) if expected == generation => {}
            (Some(_), _) => {
                return Err(BackendError::new(
                    ErrorCode::StaleGeneration,
                    "retained generation no longer matches actual runtime ownership",
                )
                .into());
            }
            (None, RuntimeStatus::NotRunning) => {}
            (None, _) => {
                return Err(BackendError::new(
                    ErrorCode::Starting,
                    "unattached startup runtime still owns this identity",
                )
                .into());
            }
        }
        Ok(ReleaseCapture {
            open: owned.close_open,
            generation: owned.generation,
            start: owned.host.start_token,
            retiring: self.retiring_starts.get(id).copied(),
            status,
        })
    }

    /// Completes a successful preflight after preparation retires unsent work.
    /// Actual runtime status stays the observed preflight status; commitment
    /// revalidates it. Do not reacquire the runtime mutex after effects begin.
    pub fn refresh_prepared_release_capture(
        &self,
        id: &SessionId,
        capture: &mut ReleaseCapture,
    ) -> Result<(), BackendError> {
        let owned = self.sessions.get(id).ok_or_else(|| {
            BackendError::new(ErrorCode::NotOpen, "runtime authority is not retained")
        })?;
        if owned.close_open != capture.open || owned.generation != capture.generation {
            return Err(BackendError::new(
                ErrorCode::StaleGeneration,
                "runtime authority changed during preparation",
            ));
        }
        capture.start = owned.host.start_token;
        capture.retiring = self.retiring_starts.get(id).copied();
        Ok(())
    }

    pub fn release_result(
        &self,
        id: &SessionId,
        generation: u64,
    ) -> Option<Result<(), BackendError>> {
        self.stops.get(&(id.clone(), generation))?.result.clone()
    }

    /// An unsent prompt may wait for this exact automatic stop. This recognizes
    /// retained retirement ownership, not physical worker occupancy or success.
    pub fn pending_automatic_retirement(&self, id: &SessionId) -> Option<u64> {
        if self.retirement_started() {
            return None;
        }
        let owned = self.sessions.get(id)?;
        if !owned.close_open || owned.host.quarantined.is_some() {
            return None;
        }
        let generation = owned.host.idle_release_generation?;
        self.stops
            .get(&(id.clone(), generation))
            .filter(|operation| operation.result.is_none())
            .map(|_| generation)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_idle_stop_pending(&self, id: &SessionId, generation: u64) -> bool {
        self.sessions
            .get(id)
            .is_some_and(|owned| owned.host.idle_release_generation == Some(generation))
            && self
                .stops
                .get(&(id.clone(), generation))
                .is_some_and(|operation| !operation.unsubmitted && operation.result.is_none())
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_observe_stop(&self, lease: &RuntimeLease) -> Option<TestStopObservation> {
        if lease.service != self.service {
            return None;
        }
        let operation = self
            .stops
            .get(&(lease.session.session.clone(), lease.generation))?;
        if self.sessions.get(&lease.session.session)?.workspace != lease.session.workspace {
            return None;
        }
        Some(TestStopObservation {
            lease: lease.clone(),
            deadline: operation.deadline,
            submitted: !operation.unsubmitted,
            execution_stage: operation.execution.load(Ordering::SeqCst),
            result: operation.result.clone(),
            owns_generation: self.generation(&lease.session.session) == Some(lease.generation),
        })
    }

    /// Capture one original job by exact owner; ordinary polls never use this seam.
    #[cfg_attr(not(test), allow(dead_code))]
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_capture_next_stop(
        &mut self,
        lease: RuntimeLease,
        sender: std::sync::mpsc::SyncSender<WorkerJob>,
    ) {
        assert_eq!(self.lease(&lease.session.session).as_ref(), Some(&lease));
        assert!(
            !self
                .stops
                .contains_key(&(lease.session.session.clone(), lease.generation))
        );
        assert!(self.test_stop_dispatch.is_none());
        self.test_stop_dispatch = Some((lease, sender));
    }

    fn release_in_flight(&self, id: &SessionId) -> bool {
        self.generation(id)
            .is_some_and(|generation| self.stops.contains_key(&(id.clone(), generation)))
    }

    pub fn tick_releases(&mut self, now: Instant) {
        for ((id, _), operation) in &mut self.stops {
            if operation.result.is_none()
                && let Some(error) = operation.absent.take()
            {
                operation.result = Some(Err(error));
            } else if operation.result.is_none() && now >= operation.deadline {
                operation.result = Some(Err(BackendError::new(
                    ErrorCode::DeadlineExceeded,
                    format!("exact stop deadline exceeded for {}", id.0),
                )));
            }
        }
    }

    pub fn release_capacity(&self, additional: usize) -> Result<(), BackendError> {
        if self
            .stops
            .iter()
            .filter(|((id, generation), operation)| {
                operation.result.is_none() || self.generation(id) == Some(*generation)
            })
            .count()
            + additional
            > 1024
        {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "exact stop ownership capacity reached",
            ));
        }
        Ok(())
    }

    /// Accepted-command receipt for a correlated request id, if still pending.
    pub fn queue_response_matches(
        &self,
        id: &SessionId,
        request: &str,
        command: Option<&str>,
    ) -> bool {
        self.sessions
            .get(id)
            .and_then(|owned| owned.host.pending.get(request))
            .is_none_or(|receipt| {
                !matches!(
                    receipt.kind.as_str(),
                    "clear_queue" | "abort" | "resume_queue" | "prompt"
                ) || command.is_none_or(|command| command == receipt.kind)
            })
    }

    pub fn queue_payload_matches(
        &self,
        id: &SessionId,
        request: &str,
        response: &octarium_agent_protocol::AgentResponse,
    ) -> bool {
        self.sessions
            .get(id)
            .and_then(|owned| owned.host.pending.get(request))
            .is_none_or(|receipt| {
                receipt.kind != "resume_queue" || Self::resume_response_is_conclusive(response)
            })
    }

    fn resume_response_is_conclusive(response: &octarium_agent_protocol::AgentResponse) -> bool {
        !matches!(
            response.payload,
            octarium_agent_protocol::ResponsePayload::UnknownOutcome
        ) && (!response.success
            || matches!(
                response.payload,
                octarium_agent_protocol::ResponsePayload::Ack
            ))
    }

    pub fn correlate(&mut self, id: &SessionId, request_id: &str) -> Option<PendingCommand> {
        self.sessions
            .get_mut(id)
            .and_then(|owned| owned.host.correlate(request_id))
    }

    pub fn set_settings_context(&mut self, id: &SessionId, context: u64) {
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.host.settings_context = context;
        }
    }

    pub fn history_pending(&self, id: &SessionId) -> bool {
        self.sessions.get(id).is_some_and(|owned| {
            owned
                .host
                .pending
                .values()
                .any(|receipt| receipt.kind == "get_entries")
        })
    }

    pub fn pending_settings_read(&self, id: &SessionId, context: u64) -> Option<String> {
        self.sessions
            .get(id)?
            .host
            .pending
            .iter()
            .find(|(_, receipt)| receipt.kind == "get_state" && receipt.context == context)
            .map(|(request, _)| request.clone())
    }

    pub fn has_settings_read(&self, id: &SessionId, request: &str, context: u64) -> bool {
        self.sessions
            .get(id)
            .and_then(|owned| owned.host.pending.get(request))
            .is_some_and(|receipt| receipt.kind == "get_state" && receipt.context == context)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_pending_command(&self, id: &SessionId, request: &str) -> Option<&PendingCommand> {
        self.sessions
            .get(id)
            .and_then(|owned| owned.host.pending.get(request))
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

    /// Check static implementation support before startup, custody changes or
    /// transport. Direct hosts without a profile retain adapter-owned refusal;
    /// absence is not advertised as support to clients.
    pub fn validate_intent(
        &self,
        id: &SessionId,
        intent: &SessionIntent,
    ) -> Result<(), RuntimeCommandError> {
        intent.validate_command_target(self.session_profile(id).map_or_else(
            octarium_agent_protocol::AgentCapabilities::none,
            |profile| profile.capabilities(),
        ))?;
        match intent.required_capability() {
            Some(capability) => self.validate_capability(id, capability),
            None => Ok(()),
        }
    }

    fn validate_capability(
        &self,
        id: &SessionId,
        capability: octarium_agent_protocol::Capability,
    ) -> Result<(), RuntimeCommandError> {
        if let Some(profile) = self.session_profile(id)
            && !profile.capabilities().supports(capability)
        {
            return Err(RuntimeCommandError::Unsupported { capability });
        }
        Ok(())
    }

    /// Delivers one command through the bounded runtime seam and registers its
    /// receipt only after the runtime accepted it.
    ///
    /// A full or disconnected command queue is a typed refusal with no pending
    /// entry and no effect on any draft; the caller may defer and retry. This is
    /// the local queue-admission/uncertain-outcome seam: acceptance means the
    /// command reached the agent, not that the agent settled.
    pub fn send_command(
        &mut self,
        id: &SessionId,
        command: SessionIntent,
    ) -> Result<String, ExecutionFeedback> {
        self.try_send_command(id, command)
            .map_err(|error| match error {
                CommandAttemptError::MutexWouldBlock => ExecutionFeedback::Busy,
                CommandAttemptError::Refused(error) => error,
            })
    }

    /// Admits one fenced settings setter across a short runtime-lock turn.
    ///
    /// The retry is strictly before runtime effect: [`Self::try_send_command`]
    /// either registers the original receipt or reports that the internal lock
    /// was busy. Agent refusals are never replayed. A longer availability
    /// failure still returns the typed busy refusal.
    pub fn send_settings_setter(
        &mut self,
        id: &SessionId,
        command: SessionIntent,
    ) -> Result<String, ExecutionFeedback> {
        let until = Instant::now() + Duration::from_millis(250);
        loop {
            match self.try_send_command(id, command.clone()) {
                Ok(receipt) => return Ok(receipt),
                Err(CommandAttemptError::MutexWouldBlock) if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(CommandAttemptError::MutexWouldBlock) => return Err(ExecutionFeedback::Busy),
                Err(CommandAttemptError::Refused(error)) => return Err(error),
            }
        }
    }

    /// Distinguish internal lock contention before any command effect from an
    /// agent refusal. Only the former authorizes a retained unsent read retry.
    pub fn try_send_command(
        &mut self,
        id: &SessionId,
        command: SessionIntent,
    ) -> Result<String, CommandAttemptError> {
        if self.release_in_flight(id) {
            return Err(ExecutionFeedback::Stopping.into());
        }
        let kind = command.name().to_owned();
        if self.queue_control_pending(id)
            && !matches!(
                kind.as_str(),
                "get_state"
                    | "get_entries"
                    | "get_available_models"
                    | "get_available_thinking_levels"
            )
        {
            return Err(ExecutionFeedback::Busy.into());
        }
        let cursor = matches!(
            &command,
            SessionIntent::ReadHistory {
                anchor: HistoryAnchor::After(_)
            }
        );
        if !self.sessions.contains_key(id) {
            return Err(ExecutionFeedback::NotOpen.into());
        }
        self.validate_intent(id, &command)
            .map_err(ExecutionFeedback::from)?;
        let mut command = command;
        if let SessionIntent::Prompt { text, .. } = &mut command {
            *text = text.trim().to_owned();
        }
        let result = match self.runtime.try_lock() {
            Ok(mut runtime) => runtime
                .send(id, command)
                .map(|receipt| receipt.0)
                .map_err(Into::into),
            Err(TryLockError::WouldBlock) => return Err(CommandAttemptError::MutexWouldBlock),
            Err(TryLockError::Poisoned(_)) => Err(ExecutionFeedback::Disconnected),
        };
        let Some(owned) = self.sessions.get_mut(id) else {
            return Err(ExecutionFeedback::NotOpen.into());
        };
        match result {
            Ok(request_id) => {
                if kind == "abort"
                    && let Some(logger) = &self.logger
                {
                    logger.emit(
                        &crate::instrumentation::CANCEL_REQUESTED,
                        &crate::instrumentation::service_context(
                            logger,
                            &self.service,
                            Some(&owned.workspace),
                            Some(&id.0),
                        ),
                        |f| {
                            f.label("origin", "explicit");
                        },
                    );
                }
                owned.host.accepted(request_id.clone(), kind, cursor);
                Ok(request_id)
            }
            Err(error) => {
                owned.host.last_feedback = Some(error.clone());
                Err(error.into())
            }
        }
    }

    pub fn queue_control_pending(&self, id: &SessionId) -> bool {
        self.queue_physical
            .iter()
            .any(|p| &p.lease.session.session == id && !p.pending.is_empty())
            || self
                .sessions
                .get(id)
                .is_some_and(|owned| owned.host.queue_control_deadline.is_some())
    }

    /// Eligibility uses service-owned close, release and idle-release intent.
    pub fn extension_lifecycle_open(&self, id: &SessionId) -> bool {
        self.sessions.get(id).is_some_and(|owned| {
            owned.close_open
                && owned.host.quarantined.is_none()
                && owned.host.idle_release_generation.is_none()
                && !self.release_in_flight(id)
        })
    }

    /// Validate without dispatching. Only mutex contention is retryable; adapter
    /// refusals, including Busy, remain definite operation outcomes.
    pub fn try_validate_subagent_action(
        &self,
        id: &SessionId,
        action: &octarium_agent_protocol::SubagentAction,
    ) -> Result<(), InspectionAttemptError> {
        let mut runtime = self.runtime.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => InspectionAttemptError::MutexWouldBlock,
            TryLockError::Poisoned(_) => InspectionAttemptError::Refused(BackendError::new(
                ErrorCode::WorkerFailed,
                "inspection runtime lock poisoned",
            )),
        })?;
        runtime
            .subagents()
            .ok_or_else(|| {
                BackendError::new(
                    ErrorCode::Unsupported,
                    "active subagent transport unavailable",
                )
            })?
            .validate(id, action)
            .map_err(|error| {
                BackendError::new(
                    if matches!(error, RuntimeCommandError::Unsupported { .. }) {
                        ErrorCode::Unsupported
                    } else {
                        ErrorCode::InvalidInput
                    },
                    error.to_string(),
                )
                .into()
            })
    }

    /// Status and the original absolute deadline are checked at transport admission.
    pub fn send_inspection_command(
        &mut self,
        lease: &RuntimeLease,
        command: impl Into<InspectionTransport>,
        deadline: Instant,
    ) -> Result<String, BackendError> {
        self.try_send_inspection_command(lease, command, deadline)
            .map_err(|error| match error {
                InspectionAttemptError::MutexWouldBlock => {
                    BackendError::new(ErrorCode::Busy, "inspection runtime lock unavailable")
                }
                InspectionAttemptError::Refused(error) => error,
            })
    }

    pub fn native_compact_idle(&self, id: &SessionId) -> bool {
        self.sessions.get(id).is_some_and(|owned| {
            owned.host.start_token.is_none()
                && owned.host.pending_prompt.is_none()
                && !owned.host.accepted_prompts.iter().any(|p| p.queued)
                && !self.queue_control_pending(id)
                && !owned.host.pending.values().any(|p| {
                    matches!(
                        p.kind.as_str(),
                        "prompt"
                            | "compact"
                            | "set_model"
                            | "set_thinking_level"
                            | "reload"
                            | "new_session"
                            | "switch_session"
                    )
                })
        })
    }

    pub fn try_send_inspection_command(
        &mut self,
        lease: &RuntimeLease,
        command: impl Into<InspectionTransport>,
        deadline: Instant,
    ) -> Result<String, InspectionAttemptError> {
        self.validate_lease(lease)?;
        let id = &lease.session.session;
        if !self.extension_lifecycle_open(id) {
            return Err(
                BackendError::new(ErrorCode::Stopping, "inspection lifecycle changed").into(),
            );
        }
        let owned = &self.sessions[id];
        if owned.host.start_token.is_some() {
            return Err(
                BackendError::new(ErrorCode::Starting, "runtime startup is pending").into(),
            );
        }
        let command = command.into();
        // The active prompt may be waiting for this very answer. Only permission
        // replies bypass the ordinary inspection mutation barrier.
        let permission = matches!(
            &command,
            InspectionTransport::Session(SessionIntent::DecidePermission { .. })
        );
        if self.queue_control_pending(id)
            || (!permission && owned.host.pending_prompt.is_some())
            || owned.host.pending.values().any(|p| {
                matches!(p.kind.as_str(), "reload" | "new_session" | "switch_session")
                    || (!permission && p.kind == "prompt")
            })
        {
            return Err(BackendError::new(ErrorCode::Busy, "mutation owns the session").into());
        }
        if let InspectionTransport::Session(intent) = &command {
            self.validate_intent(id, intent)
                .map_err(|error| BackendError::new(ErrorCode::Unsupported, error.to_string()))?;
        }
        let kind = match &command {
            InspectionTransport::Session(intent) => intent.name(),
            InspectionTransport::DiscoverSubagents => "get_commands",
            InspectionTransport::Subagent(_) => "subagent-command",
        }
        .to_owned();
        let request = {
            let mut runtime = self.runtime.try_lock().map_err(|error| match error {
                TryLockError::WouldBlock => InspectionAttemptError::MutexWouldBlock,
                TryLockError::Poisoned(_) => InspectionAttemptError::Refused(BackendError::new(
                    ErrorCode::WorkerFailed,
                    "inspection runtime lock unavailable",
                )),
            })?;
            match runtime.status(id) {
                RuntimeStatus::Running { generation } if generation == lease.generation => {}
                RuntimeStatus::NotRunning => {
                    return Err(BackendError::new(
                        ErrorCode::NotRunning,
                        "inspection runtime disappeared",
                    )
                    .into());
                }
                RuntimeStatus::Stopping { generation } if generation == lease.generation => {
                    return Err(BackendError::new(
                        ErrorCode::Stopping,
                        "inspection runtime stopping",
                    )
                    .into());
                }
                _ => {
                    return Err(BackendError::new(
                        ErrorCode::StaleGeneration,
                        "inspection runtime replaced",
                    )
                    .into());
                }
            }
            if Instant::now() >= deadline {
                return Err(BackendError::new(
                    ErrorCode::DeadlineExceeded,
                    "inspection discovery expired",
                )
                .into());
            }
            let sent = match command {
                InspectionTransport::Session(intent) => runtime.send(id, intent),
                command => {
                    let port = runtime.subagents().ok_or_else(|| {
                        InspectionAttemptError::Refused(BackendError::new(
                            ErrorCode::Unsupported,
                            "active subagent transport unavailable",
                        ))
                    })?;
                    match command {
                        InspectionTransport::DiscoverSubagents => port.discover(id),
                        InspectionTransport::Subagent(action) => {
                            port.validate(id, &action).map_err(|error| {
                                InspectionAttemptError::Refused(BackendError::new(
                                    if matches!(error, RuntimeCommandError::Unsupported { .. }) {
                                        ErrorCode::Unsupported
                                    } else {
                                        ErrorCode::InvalidInput
                                    },
                                    error.to_string(),
                                ))
                            })?;
                            match action {
                                octarium_agent_protocol::SubagentAction::Refresh => {
                                    port.refresh(id)
                                }
                                octarium_agent_protocol::SubagentAction::Inspect(request) => {
                                    port.inspect(id, request)
                                }
                                octarium_agent_protocol::SubagentAction::Steer(request) => {
                                    port.steer(id, request)
                                }
                            }
                        }
                        InspectionTransport::Session(_) => unreachable!(),
                    }
                }
            };
            sent.map(|receipt| receipt.0).map_err(|error| {
                let code = match error {
                    RuntimeCommandError::NotRunning { .. }
                    | RuntimeCommandError::Disconnected { .. } => ErrorCode::NotRunning,
                    RuntimeCommandError::Stopping { .. } => ErrorCode::Stopping,
                    RuntimeCommandError::Backpressure { .. } => ErrorCode::Backpressure,
                    RuntimeCommandError::Unsupported { .. } => ErrorCode::Unsupported,
                    RuntimeCommandError::InvalidCommand | RuntimeCommandError::Rejected { .. } => {
                        ErrorCode::InvalidInput
                    }
                };
                BackendError::new(code, format!("{error:?}"))
            })?
        };
        let host = &mut self.sessions.get_mut(id).expect("validated session").host;
        // The RPC envelope is prompt-shaped, but its receipt must never enter
        // parent prompt mutation, image restoration or queue admission paths.
        host.accepted(
            request.clone(),
            if kind == "prompt" {
                "subagent-command".into()
            } else {
                kind
            },
            false,
        );
        host.pending
            .get_mut(&request)
            .expect("accepted receipt")
            .deadline = deadline;
        Ok(request)
    }

    pub fn forget_inspection_discovery(&mut self, id: &SessionId, receipt: &str) {
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.host.pending.remove(receipt);
        }
    }

    /// Extension replies never enter the ordinary host pending map.
    pub fn deliver_extension_response(
        &mut self,
        lease: &RuntimeLease,
        response: octarium_agent_protocol::ExtensionReply,
        deadline: Option<Instant>,
    ) -> Result<(), BackendError> {
        self.validate_lease(lease)?;
        let id = &lease.session.session;
        if !self.extension_lifecycle_open(id) {
            return Err(BackendError::new(
                ErrorCode::Stopping,
                "runtime lifecycle changed",
            ));
        }
        let owned = &self.sessions[id];
        if owned.host.start_token.is_some() {
            return Err(BackendError::new(
                ErrorCode::Starting,
                "runtime startup is pending",
            ));
        }
        if self.queue_control_pending(id) || owned.host.pending_prompt.is_some() {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "queue or prompt owns the session",
            ));
        }
        let mut runtime = match self.runtime.try_lock() {
            Ok(runtime) => runtime,
            Err(TryLockError::WouldBlock) => {
                return Err(BackendError::new(
                    ErrorCode::Busy,
                    "runtime supervisor is contended",
                ));
            }
            Err(TryLockError::Poisoned(_)) => {
                return Err(BackendError::new(
                    ErrorCode::WorkerFailed,
                    "runtime supervisor lock is poisoned",
                ));
            }
        };
        match runtime.status(id) {
            RuntimeStatus::Running { generation } if generation == lease.generation => {}
            RuntimeStatus::Running { .. } => {
                return Err(BackendError::new(
                    ErrorCode::StaleGeneration,
                    "actual runtime generation changed",
                ));
            }
            RuntimeStatus::Stopping { generation } if generation == lease.generation => {
                return Err(BackendError::new(
                    ErrorCode::Stopping,
                    "actual runtime is stopping",
                ));
            }
            RuntimeStatus::Stopping { .. } => {
                return Err(BackendError::new(
                    ErrorCode::StaleGeneration,
                    "actual stopping generation changed",
                ));
            }
            RuntimeStatus::NotRunning => {
                return Err(BackendError::new(
                    ErrorCode::NotRunning,
                    "actual runtime disappeared",
                ));
            }
        }
        self.validate_capability(id, octarium_agent_protocol::Capability::ExtensionUi)
            .map_err(|error| BackendError::new(ErrorCode::Unsupported, error.to_string()))?;
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err(BackendError::new(
                ErrorCode::DeadlineExceeded,
                "extension request expired",
            ));
        }
        runtime
            .extension_response_typed(id, response)
            .map_err(|error| {
                let code = match error {
                    RuntimeCommandError::NotRunning { .. }
                    | RuntimeCommandError::Disconnected { .. } => ErrorCode::NotRunning,
                    RuntimeCommandError::Stopping { .. } => ErrorCode::Stopping,
                    RuntimeCommandError::Backpressure { .. } => ErrorCode::Backpressure,
                    RuntimeCommandError::Unsupported { .. } => ErrorCode::Unsupported,
                    RuntimeCommandError::InvalidCommand | RuntimeCommandError::Rejected { .. } => {
                        ErrorCode::InvalidInput
                    }
                };
                BackendError::new(code, format!("{error:?}"))
            })
    }

    pub(crate) fn validate_queue_lifecycle(
        &self,
        lease: &RuntimeLease,
    ) -> Result<(), BackendError> {
        self.try_validate_queue_lifecycle(lease)
            .map_err(|error| match error {
                CaptureAttemptError::MutexWouldBlock => {
                    BackendError::new(ErrorCode::Busy, "runtime ownership is contended")
                }
                CaptureAttemptError::Refused(error) => error,
            })
    }

    pub fn try_validate_queue_lifecycle(
        &self,
        lease: &RuntimeLease,
    ) -> Result<(), CaptureAttemptError> {
        self.validate_lease(lease)?;
        let id = &lease.session.session;
        let owned = &self.sessions[id];
        if !owned.close_open || owned.host.quarantined.is_some() || self.release_in_flight(id) {
            return Err(BackendError::new(ErrorCode::Stopping, "runtime lifecycle changed").into());
        }
        self.try_release_capture(id)?;
        Ok(())
    }

    /// Only an explicitly non-queuing agent may skip clear and queue custody.
    /// An absent profile keeps the legacy adapter-owned admission policy.
    pub fn stop_requires_queue_clear(&self, id: &SessionId) -> bool {
        use octarium_agent_protocol::Capability;
        self.session_profile(id).is_none_or(|profile| {
            [
                Capability::QueueControl,
                Capability::QueueSteering,
                Capability::QueueFollowUp,
            ]
            .into_iter()
            .any(|capability| profile.capabilities().supports(capability))
        })
    }

    /// Actual transport admission and generation check share the supervisor lock.
    /// The host owns all issued IDs; Backend receives no transport receipt.
    pub fn send_queue_phase(
        &mut self,
        lease: &RuntimeLease,
        abort: bool,
        deadline: Instant,
    ) -> Result<(), BackendError> {
        self.send_queue_effect(lease, abort, false, deadline)
    }

    pub fn resume_queue(
        &mut self,
        lease: &RuntimeLease,
        deadline: Instant,
    ) -> Result<(), BackendError> {
        self.send_queue_effect(lease, false, true, deadline)
    }

    fn send_queue_effect(
        &mut self,
        lease: &RuntimeLease,
        abort: bool,
        resume: bool,
        deadline: Instant,
    ) -> Result<(), BackendError> {
        self.validate_lease(lease)?;
        let id = &lease.session.session;
        if Instant::now() >= deadline {
            return Err(BackendError::new(
                ErrorCode::DeadlineExceeded,
                "queue operation deadline exceeded",
            ));
        }
        let owned = self.sessions.get(id).expect("validated lease");
        if !owned.close_open || owned.host.quarantined.is_some() || self.release_in_flight(id) {
            return Err(BackendError::new(
                ErrorCode::Stopping,
                "runtime lifecycle changed",
            ));
        }
        if owned.host.start_token.is_some() || owned.host.pending_prompt.is_some() {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "prompt or startup owns the session",
            ));
        }
        if abort || resume {
            if owned.host.queue_control_deadline != Some(deadline)
                || owned.host.pending.values().any(|p| {
                    matches!(p.kind.as_str(), "clear_queue" | "abort" | "resume_queue")
                            // Only this operation's replay acknowledgement is
                            // a phase barrier. An active ordinary prompt must
                            // not prevent Stop from sending its abort.
                            || (p.kind == "prompt" && p.deadline == deadline)
                })
            {
                return Err(BackendError::new(
                    ErrorCode::Rejected,
                    "queue acknowledgement does not authorize the next phase",
                ));
            }
        } else if owned.host.queue_control_deadline.is_some()
            || owned.host.pending.values().any(|p| {
                matches!(
                    p.kind.as_str(),
                    "clear_queue"
                        | "abort"
                        | "resume_queue"
                        | "set_model"
                        | "set_thinking_level"
                        | "set_option"
                )
            })
        {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "queue or settings operation is pending",
            ));
        }
        let command = if abort {
            SessionIntent::Abort
        } else if resume {
            SessionIntent::ResumeQueue
        } else {
            SessionIntent::ClearQueue
        };
        self.validate_intent(id, &command)
            .map_err(|error| BackendError::new(ErrorCode::Unsupported, error.to_string()))?;
        let kind = command.name();
        let needs_custody = !abort || self.stop_requires_queue_clear(id);
        let request = {
            let mut runtime = match self.runtime.try_lock() {
                Ok(runtime) => runtime,
                Err(TryLockError::WouldBlock) => {
                    return Err(BackendError::new(
                        ErrorCode::Busy,
                        "runtime supervisor is contended",
                    ));
                }
                Err(TryLockError::Poisoned(_)) => {
                    return Err(BackendError::new(
                        ErrorCode::WorkerFailed,
                        "runtime supervisor lock is poisoned",
                    ));
                }
            };
            match runtime.status(id) {
                RuntimeStatus::Running { generation } if generation == lease.generation => {}
                RuntimeStatus::Running { .. } | RuntimeStatus::Stopping { .. } => {
                    return Err(BackendError::new(
                        ErrorCode::StaleGeneration,
                        "actual runtime generation changed or is stopping",
                    ));
                }
                RuntimeStatus::NotRunning => {
                    return Err(BackendError::new(
                        ErrorCode::NotRunning,
                        "runtime disappeared",
                    ));
                }
            }
            let owner = self
                .queue_owners
                .iter()
                .find(|(_, candidate, until)| candidate == lease && *until == deadline)
                .map(|(operation, _, _)| operation.clone())
                .ok_or_else(|| {
                    BackendError::new(
                        ErrorCode::InvalidInput,
                        "queue effect has no reserved original owner",
                    )
                })?;
            // Acquire before reserve/send: send may itself poll a completed turn
            // and automatically dequeue. Custody alone does not inhibit that.
            let dispatch_hold = if needs_custody
                && !self
                    .queue_dispatch_holds
                    .iter()
                    .any(|(operation, candidate, _)| operation == &owner && candidate == lease)
            {
                let custody = runtime.queue_custody().ok_or_else(|| {
                    BackendError::new(
                        ErrorCode::Backpressure,
                        "exact response custody is unavailable",
                    )
                })?;
                if custody.dispatch_policy(id, lease.generation)
                    == octarium_agent_protocol::QueueDispatchPolicy::HostManaged
                {
                    Some(custody.hold_dispatch(id, lease.generation).ok_or_else(|| {
                        BackendError::new(
                            ErrorCode::Backpressure,
                            "queue dispatch hold is unavailable",
                        )
                    })?)
                } else {
                    None
                }
            } else {
                None
            };
            if needs_custody
                && !self
                    .queue_pinned_owners
                    .iter()
                    .any(|(operation, candidate)| operation == &owner && candidate == lease)
            {
                let custody = runtime.queue_custody().ok_or_else(|| {
                    BackendError::new(
                        ErrorCode::Backpressure,
                        "exact response custody is unavailable",
                    )
                })?;
                if !custody.reserve(id, lease.generation) {
                    return Err(BackendError::new(
                        ErrorCode::Backpressure,
                        "exact response custody capacity reached",
                    ));
                }
                self.queue_pinned_owners
                    .push((owner.clone(), lease.clone()));
            }
            if let Some(hold) = dispatch_hold {
                self.queue_dispatch_holds.push((owner, lease.clone(), hold));
            }
            runtime
                .send(id, command)
                .map(|receipt| receipt.0)
                .map_err(|error| {
                    let code = match error {
                        RuntimeCommandError::NotRunning { .. }
                        | RuntimeCommandError::Disconnected { .. } => ErrorCode::NotRunning,
                        RuntimeCommandError::Stopping { .. } => ErrorCode::Stopping,
                        RuntimeCommandError::Backpressure { .. } => ErrorCode::Backpressure,
                        RuntimeCommandError::Unsupported { .. } => ErrorCode::Unsupported,
                        RuntimeCommandError::InvalidCommand
                        | RuntimeCommandError::Rejected { .. } => ErrorCode::InvalidInput,
                    };
                    BackendError::new(code, format!("{error:?}"))
                })?
        };
        if abort && let Some(logger) = &self.logger {
            let operation = self
                .queue_owners
                .iter()
                .find(|(_, candidate, until)| candidate == lease && *until == deadline)
                .map(|(request, _, _)| request);
            let context = operation
                .map(|operation| crate::instrumentation::request_context(logger, operation))
                .unwrap_or_else(|| {
                    crate::instrumentation::service_context(
                        logger,
                        &self.service,
                        Some(&lease.session.workspace),
                        Some(&id.0),
                    )
                })
                .with_generation(lease.generation);
            logger.emit(&crate::instrumentation::CANCEL_REQUESTED, &context, |f| {
                f.label(
                    "origin",
                    if needs_custody {
                        "queue_after_clear"
                    } else {
                        "explicit"
                    },
                );
            });
        }
        let host = &mut self.sessions.get_mut(id).expect("admitted session").host;
        host.accepted(request.clone(), kind.into(), false);
        host.pending
            .get_mut(&request)
            .expect("actual transport receipt")
            .deadline = deadline;
        host.queue_control_deadline = Some(deadline);
        Ok(())
    }

    pub fn finish_queue_control(&mut self, lease: &RuntimeLease, deadline: Instant) {
        if self
            .queue_physical
            .iter()
            .any(|p| &p.lease == lease && p.pending.values().any(|r| r.deadline == deadline))
        {
            return;
        }
        if self.lease(&lease.session.session).as_ref() != Some(lease) {
            return;
        }
        if let Some(owned) = self.sessions.get_mut(&lease.session.session)
            && owned.host.queue_control_deadline == Some(deadline)
        {
            owned.host.pending.retain(|_, p| {
                p.deadline != deadline
                    || !matches!(
                        p.kind.as_str(),
                        "clear_queue" | "abort" | "resume_queue" | "prompt"
                    )
            });
            owned.host.queue_control_deadline = None;
        }
    }

    /// Initial abort authority for a non-queuing Stop, or new user authority after
    /// reconciliation. Never substitute this deadline into an old receipt.
    pub fn send_initial_abort(
        &mut self,
        lease: &RuntimeLease,
        deadline: Instant,
    ) -> Result<(), BackendError> {
        self.validate_lease(lease)?;
        if self.queue_control_pending(&lease.session.session) {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "old physical phase still owns the host",
            ));
        }
        self.sessions
            .get_mut(&lease.session.session)
            .expect("validated lease")
            .host
            .queue_control_deadline = Some(deadline);
        let result = self.send_queue_phase(lease, true, deadline);
        if result.is_err() {
            self.finish_queue_control(lease, deadline);
        }
        result
    }

    /// Transfer correlation before semantic cleanup. No timeout or logical
    /// opening transition can conclude these accepted physical effects.
    pub fn detach_queue_receipts(
        &mut self,
        lease: &RuntimeLease,
        operation: octarium_api::RequestId,
        deadline: Instant,
    ) -> bool {
        if self
            .queue_physical
            .iter()
            .any(|p| p.operation == operation && &p.lease == lease)
        {
            return true;
        }
        if self.lease(&lease.session.session).as_ref() != Some(lease) {
            return false;
        }
        let host = &mut self
            .sessions
            .get_mut(&lease.session.session)
            .expect("exact host")
            .host;
        let ids: Vec<_> = host
            .pending
            .iter()
            .filter(|(_, p)| {
                p.deadline == deadline
                    && matches!(
                        p.kind.as_str(),
                        "clear_queue" | "prompt" | "abort" | "resume_queue"
                    )
            })
            .map(|(id, _)| id.clone())
            .collect();
        if ids.is_empty() {
            return false;
        }
        let pending = ids
            .into_iter()
            .map(|id| {
                let p = host.pending.remove(&id).expect("owned receipt");
                (id, p)
            })
            .collect();
        self.queue_physical.push(DetachedQueueReceipts {
            operation,
            lease: lease.clone(),
            pending,
            captured: HashMap::new(),
        });
        true
    }

    pub fn own_queue_control(
        &mut self,
        operation: octarium_api::RequestId,
        lease: RuntimeLease,
        deadline: Instant,
    ) {
        self.queue_owners.push((operation, lease, deadline));
    }

    /// A fresh Stop waiting for an older detached response must already inhibit
    /// automatic dispatch when that older owner's last response releases its hold.
    /// The successor has its own original deadline, but no send authority yet.
    pub fn protect_queue_successor(
        &mut self,
        operation: octarium_api::RequestId,
        lease: &RuntimeLease,
        deadline: Instant,
    ) -> Result<(), BackendError> {
        self.validate_queue_lifecycle(lease)?;
        if Instant::now() >= deadline {
            return Err(BackendError::new(
                ErrorCode::DeadlineExceeded,
                "queue successor expired",
            ));
        }
        let id = &lease.session.session;
        let hold = {
            let mut runtime = self.runtime.try_lock().map_err(|_| {
                BackendError::new(ErrorCode::Busy, "runtime supervisor unavailable")
            })?;
            if !matches!(runtime.status(id), RuntimeStatus::Running { generation } if generation == lease.generation)
            {
                return Err(BackendError::new(
                    ErrorCode::StaleGeneration,
                    "runtime changed",
                ));
            }
            let custody = runtime.queue_custody().ok_or_else(|| {
                BackendError::new(
                    ErrorCode::Backpressure,
                    "exact response custody is unavailable",
                )
            })?;
            if custody.dispatch_policy(id, lease.generation)
                == octarium_agent_protocol::QueueDispatchPolicy::HostManaged
            {
                Some(custody.hold_dispatch(id, lease.generation).ok_or_else(|| {
                    BackendError::new(
                        ErrorCode::Backpressure,
                        "queue successor dispatch hold is unavailable",
                    )
                })?)
            } else {
                None
            }
        };
        self.own_queue_control(operation.clone(), lease.clone(), deadline);
        if let Some(hold) = hold {
            self.queue_dispatch_holds
                .push((operation, lease.clone(), hold));
        }
        Ok(())
    }

    fn detach_owned_queue(&mut self, id: &SessionId, generation: Option<u64>) {
        if let Some((operation, lease, deadline)) = self
            .queue_owners
            .iter()
            .find(|(_, lease, _)| {
                &lease.session.session == id && generation.is_none_or(|g| g == lease.generation)
            })
            .cloned()
        {
            self.detach_queue_receipts(&lease, operation, deadline);
        }
    }

    pub fn release_queue_owner(&mut self, lease: &RuntimeLease, deadline: Instant) {
        let operation = self
            .queue_owners
            .iter()
            .find(|(_, candidate, until)| candidate == lease && *until == deadline)
            .map(|(operation, _, _)| operation.clone());
        self.queue_owners
            .retain(|(_, candidate, until)| candidate != lease || *until != deadline);
        if let Some(operation) = &operation {
            self.queue_dispatch_holds
                .retain(|(owner, candidate, _)| owner != operation || candidate != lease);
        }
        // A contended release keeps custody rather than discarding evidence.
        // Retry is harmless; a bounded retired pin may otherwise outlive its
        // semantic owner, so it is also swept by completed_queue_drains.
        if let Some(operation) = operation
            && let Some(index) = self
                .queue_pinned_owners
                .iter()
                .position(|(owner, candidate)| owner == &operation && candidate == lease)
        {
            self.queue_pinned_owners.remove(index);
            if let Ok(mut runtime) = self.runtime.try_lock()
                && let Some(custody) = runtime.queue_custody()
            {
                custody.release(&lease.session.session, lease.generation);
            } else {
                self.queue_custody_releases.push(lease.clone());
            }
        }
    }

    pub fn retry_queue_custody_releases(&mut self) {
        let Ok(mut runtime) = self.runtime.try_lock() else {
            return;
        };
        let Some(custody) = runtime.queue_custody() else {
            return;
        };
        for lease in self.queue_custody_releases.drain(..) {
            // A later command may have reserved the same still-live process.
            custody.release(&lease.session.session, lease.generation);
        }
    }

    /// Called only after Backend has consumed the entire extracted event batch.
    /// Reader join in the supervisor alone is insufficient: every registered
    /// producer and all captured/deferred poll batches must have been claimed.
    fn queue_drain_accounting_guard(&self) -> Option<std::sync::MutexGuard<'_, ProducerState>> {
        if !self.deferred_starts.is_empty()
            || !self.deferred_stops.is_empty()
            || !self.unsubmitted_stops.is_empty()
        {
            return None;
        }
        if self.poll_in_flight || !self.poll_batch.is_empty() || !self.events.is_empty() {
            return None;
        }
        let producers = self.producers.try_lock().ok()?;
        if producers.broken || !producers.running.is_empty() || !producers.unclaimed.is_empty() {
            return None;
        }
        Some(producers)
    }

    pub fn completed_queue_drains(&self) -> Vec<(octarium_api::RequestId, RuntimeLease)> {
        let Some(_producers) = self.queue_drain_accounting_guard() else {
            return Vec::new();
        };
        let Ok(mut runtime) = self.runtime.try_lock() else {
            return Vec::new();
        };
        let Some(custody) = runtime.queue_custody() else {
            return Vec::new();
        };
        self.queue_physical
            .iter()
            .filter(|p| {
                p.captured.is_empty()
                    && custody.drained(&p.lease.session.session, p.lease.generation)
            })
            .map(|p| (p.operation.clone(), p.lease.clone()))
            .collect()
    }

    pub fn finish_queue_drain(
        &mut self,
        operation: &octarium_api::RequestId,
        lease: &RuntimeLease,
    ) {
        let Some(index) = self
            .queue_physical
            .iter()
            .position(|p| &p.operation == operation && &p.lease == lease && p.captured.is_empty())
        else {
            return;
        };
        let slot = self.queue_physical.remove(index);
        if let Some(deadline) = slot.pending.values().next().map(|p| p.deadline) {
            self.finish_queue_control(lease, deadline);
            self.release_queue_owner(lease, deadline);
        }
    }

    pub fn take_detached_queue_response(
        &mut self,
        id: &SessionId,
        generation: u64,
        response: &octarium_agent_protocol::AgentResponse,
    ) -> Option<(octarium_api::RequestId, RuntimeLease, PendingCommand)> {
        let request = response.id.as_deref()?;
        let index = self.queue_physical.iter().position(|p| {
            &p.lease.session.session == id
                && p.lease.generation == generation
                && p.pending.get(request).is_some_and(|receipt| {
                    (receipt.kind != "resume_queue"
                        || Self::resume_response_is_conclusive(response))
                        && response
                            .command
                            .as_deref()
                            .is_none_or(|kind| kind == receipt.kind)
                })
        })?;
        let slot = &mut self.queue_physical[index];
        if slot.captured.contains_key(request) {
            return None;
        }
        let receipt = slot
            .pending
            .get(request)
            .expect("matched exact receipt")
            .clone();
        slot.captured
            .entry(request.to_owned())
            .or_insert_with(|| Self::captured_queue_proof(&receipt.kind, response));
        let result = (slot.operation.clone(), slot.lease.clone(), receipt);
        Some(result)
    }

    /// A correlated response can arrive in the same turn that observes expiry.
    /// Transfer that already-consumed receipt and proof before terminal cleanup.
    pub fn retain_correlated_queue_response(
        &mut self,
        operation: octarium_api::RequestId,
        lease: RuntimeLease,
        receipt: PendingCommand,
        response: &octarium_agent_protocol::AgentResponse,
    ) {
        let request = response.id.clone().expect("actually correlated response");
        self.queue_physical.push(DetachedQueueReceipts {
            operation,
            lease,
            pending: HashMap::from([(request.clone(), receipt)]),
            captured: HashMap::new(),
        });
    }

    fn captured_queue_proof(
        kind: &str,
        response: &octarium_agent_protocol::AgentResponse,
    ) -> Box<[u8]> {
        let clear = if kind == "clear_queue" && response.success {
            let decoded = response.cleared();
            Some(serde_json::json!({"steering":decoded.steering,"followUp":decoded.follow_up}))
        } else {
            None
        };
        // Serialization into bytes removes arbitrary Value tree/map capacity
        // overhead. The pre-effect frame-rooted reservation covers this retained
        // typed proof; irrelevant raw fields grant no reconciliation authority.
        serde_json::to_vec(&serde_json::json!({"success":response.success,"queued":response.queued(),"clear":clear})).expect("JSON typed proof serialization").into_boxed_slice()
    }

    pub fn finish_detached_queue_response(
        &mut self,
        operation: &octarium_api::RequestId,
        lease: &RuntimeLease,
        response: &octarium_agent_protocol::AgentResponse,
    ) {
        let Some(request) = response.id.as_deref() else {
            return;
        };
        let Some(index) = self
            .queue_physical
            .iter()
            .position(|p| &p.operation == operation && &p.lease == lease)
        else {
            return;
        };
        let slot = &mut self.queue_physical[index];
        let Some(receipt) = slot.pending.remove(request) else {
            return;
        };
        slot.captured.remove(request);
        let complete = slot.pending.is_empty();
        if complete {
            self.queue_physical.remove(index);
        }
        if self.lease(&lease.session.session).as_ref() == Some(lease) {
            match receipt.kind.as_str() {
                "clear_queue" if response.success => {
                    let decoded = response.cleared();
                    self.cleared_prompt_payload(
                        &lease.session.session,
                        decoded.steering,
                        decoded.follow_up,
                    );
                }
                "prompt" => {
                    self.prompt_image_response(&lease.session.session, response);
                }
                _ => {}
            }
        }
        if complete {
            self.finish_queue_control(lease, receipt.deadline);
            self.release_queue_owner(lease, receipt.deadline);
        }
    }

    pub fn queue_projection(
        &self,
        key: &octarium_api::identity::SessionKey,
        busy: bool,
    ) -> Vec<octarium_api::snapshots::QueueItemSnapshot> {
        let Some(lease) = self.lease(&key.session) else {
            return Vec::new();
        };
        let Some(owned) = self.sessions.get(&key.session) else {
            return Vec::new();
        };
        owned
            .host
            .accepted_prompts
            .iter()
            .filter(|p| p.queued)
            .filter_map(|p| {
                Some(octarium_api::snapshots::QueueItemSnapshot {
                    item: octarium_api::identity::QueueItemId::new(
                        lease.clone(),
                        *owned.host.queue_ids.get(&p.request_id)?,
                    ),
                    mode: match p.slot {
                        octarium_domain::session::DraftMode::Steer => {
                            octarium_api::commands::PromptMode::Steer
                        }
                        _ => octarium_api::commands::PromptMode::FollowUp,
                    },
                    text: p.text.clone(),
                    image_count: p.images.len(),
                    mutable: !busy,
                })
            })
            .collect()
    }

    pub fn queue_item_ready(&self, id: &SessionId) -> bool {
        self.sessions
            .get(id)
            .is_some_and(|o| !o.host.pending.values().any(|p| p.kind == "prompt"))
    }

    pub fn queue_inventory(
        &self,
        lease: &RuntimeLease,
    ) -> Vec<(
        octarium_api::identity::QueueItemId,
        super::runtime::host::AcceptedPrompt,
    )> {
        let Some(owned) = self.sessions.get(&lease.session.session) else {
            return Vec::new();
        };
        owned
            .host
            .accepted_prompts
            .iter()
            .filter(|p| p.queued)
            .filter_map(|p| {
                Some((
                    octarium_api::identity::QueueItemId::new(
                        lease.clone(),
                        *owned.host.queue_ids.get(&p.request_id)?,
                    ),
                    p.clone(),
                ))
            })
            .collect()
    }

    /// The queue owner bypasses only its own exclusion marker, never lifecycle
    /// validation. Each replay still has one host-owned transport receipt.
    pub fn replay_queue_payload(
        &mut self,
        lease: &RuntimeLease,
        payload: &super::runtime::host::AcceptedPrompt,
        item_id: &octarium_api::identity::QueueItemId,
        deadline: Instant,
    ) -> Result<(), BackendError> {
        self.validate_queue_lifecycle(lease)?;
        if item_id.lease() != lease {
            return Err(BackendError::new(
                ErrorCode::StaleGeneration,
                "queue replay item belongs to a different lease",
            ));
        }
        if Instant::now() >= deadline {
            return Err(BackendError::new(
                ErrorCode::DeadlineExceeded,
                "queue replay deadline exceeded",
            ));
        }
        let id = &lease.session.session;
        let command = SessionIntent::Prompt {
            text: payload.text.trim().to_owned(),
            images: payload.images.clone(),
            delivery: if payload.slot == octarium_domain::session::DraftMode::Steer {
                PromptDelivery::Steer
            } else {
                PromptDelivery::FollowUp
            },
        };
        self.validate_intent(id, &command)
            .map_err(|error| BackendError::new(ErrorCode::Unsupported, error.to_string()))?;
        let owner = self
            .queue_owners
            .iter()
            .find(|(_, candidate, until)| candidate == lease && *until == deadline)
            .map(|(operation, _, _)| operation)
            .ok_or_else(|| {
                BackendError::new(
                    ErrorCode::InvalidInput,
                    "queue replay has no reserved original owner",
                )
            })?;
        if !self
            .queue_pinned_owners
            .iter()
            .any(|(operation, candidate)| operation == owner && candidate == lease)
        {
            return Err(BackendError::new(
                ErrorCode::Rejected,
                "queue replay has no original response custody",
            ));
        }
        let request = {
            let mut runtime = self.runtime.try_lock().map_err(|_| {
                BackendError::new(ErrorCode::Busy, "runtime supervisor unavailable")
            })?;
            if !matches!(runtime.status(id), RuntimeStatus::Running { generation } if generation == lease.generation)
            {
                return Err(BackendError::new(
                    ErrorCode::StaleGeneration,
                    "runtime changed",
                ));
            }
            let custody = runtime.queue_custody().ok_or_else(|| {
                BackendError::new(
                    ErrorCode::Backpressure,
                    "queue replay response custody is unavailable",
                )
            })?;
            let host_managed = custody.dispatch_policy(id, lease.generation)
                == octarium_agent_protocol::QueueDispatchPolicy::HostManaged;
            if host_managed
                && !self
                    .queue_dispatch_holds
                    .iter()
                    .any(|(operation, candidate, _)| operation == owner && candidate == lease)
            {
                return Err(BackendError::new(
                    ErrorCode::Rejected,
                    "queue replay has no original dispatch hold",
                ));
            }
            let sent = if host_managed {
                custody.replay(
                    id,
                    lease.generation,
                    &octarium_agent_protocol::Receipt::new(&payload.request_id),
                    command,
                )
            } else {
                runtime.send(id, command)
            };
            sent.map(|receipt| receipt.0).map_err(|error| {
                BackendError::new(
                    if matches!(error, RuntimeCommandError::Unsupported { .. }) {
                        ErrorCode::Unsupported
                    } else {
                        ErrorCode::Rejected
                    },
                    format!("{error:?}"),
                )
            })?
        };
        let host = &mut self.sessions.get_mut(id).expect("validated session").host;
        host.accepted(request.clone(), "prompt".into(), false);
        host.pending
            .get_mut(&request)
            .expect("accepted receipt")
            .deadline = deadline;
        host.retain_prompt(
            request.clone(),
            payload.text.clone(),
            payload.images.clone(),
            true,
            if payload.slot == octarium_domain::session::DraftMode::Steer {
                ComposerMode::Steer
            } else {
                ComposerMode::FollowUp
            },
        );
        // Transport receipts change on rebuild; the canonical occurrence does not.
        host.rebind_queue_id(&request, item_id.sequence());
        Ok(())
    }

    /// Deferred prompt intent, if the session holds one.
    pub fn deferred_prompt(&self, id: &SessionId) -> Option<PromptReceipt> {
        let pending = self.sessions.get(id)?.host.pending_prompt.as_ref()?;
        let DeferredIntent::Prompt {
            text,
            images,
            queue,
            mode,
        } = &pending.intent;
        Some(PromptReceipt {
            version: pending.version,
            text: text.clone(),
            images: images.clone(),
            queue: *queue,
            mode: *mode,
            request_id: None,
        })
    }

    /// Defers an unsent prompt until a generation attaches. Identical resubmits
    /// reuse the pending version; a changed submission bumps it.
    pub fn defer_prompt(&mut self, id: &SessionId, text: String, queue: bool, mode: ComposerMode) {
        self.defer_prompt_with_images(id, text, Vec::new(), queue, mode);
    }

    pub fn defer_prompt_with_images(
        &mut self,
        id: &SessionId,
        text: String,
        images: Vec<octarium_domain::session::PromptImage>,
        queue: bool,
        mode: ComposerMode,
    ) {
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.host.defer(DeferredIntent::Prompt {
                text,
                images,
                queue,
                mode,
            });
            owned.prompt_ready = owned.host.pending_prompt.as_ref().map(|p| p.version);
        }
    }

    /// Retain the intent behind Backend's opening/source validation.
    #[cfg_attr(not(test), allow(dead_code))]
    #[cfg(any(test, feature = "test-support"))]
    pub fn hold_prompt(&mut self, id: &SessionId, text: String, queue: bool, mode: ComposerMode) {
        self.hold_prompt_with_images(id, text, Vec::new(), queue, mode);
    }

    pub fn hold_prompt_with_images(
        &mut self,
        id: &SessionId,
        text: String,
        images: Vec<octarium_domain::session::PromptImage>,
        queue: bool,
        mode: ComposerMode,
    ) {
        let was_pending = self.deferred_prompt(id).is_some();
        self.defer_prompt_with_images(id, text, images, queue, mode);
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.prompt_ready = None;
            if !was_pending && owned.host.start_token.is_none() && owned.generation.is_none() {
                // A different command's contended attempt owns no worker yet.
                // Discard its pre-read selection before first-prompt eligibility.
                owned.startup_selection = None;
                owned.host.start_retry = None;
            }
        }
    }

    /// Authorize only the currently retained version after matching reads settle.
    pub fn authorize_prompt(&mut self, id: &SessionId, version: u64) {
        if let Some(owned) = self.sessions.get_mut(id)
            && owned
                .host
                .pending_prompt
                .as_ref()
                .is_some_and(|p| p.version == version)
        {
            owned.prompt_ready = Some(version);
        }
    }

    pub fn set_prompt_input_policy(
        &mut self,
        id: &SessionId,
        generation: Option<u64>,
        input: Option<octarium_domain::session::prompt::PromptInputPolicy>,
        settings_ready: bool,
    ) {
        if let Some(owned) = self.sessions.get_mut(id) {
            let generation = generation.filter(|generation| Some(*generation) == owned.generation);
            owned.prompt_settings_ready = generation.filter(|_| settings_ready);
            owned.prompt_input = generation.zip(input);
        }
    }

    /// Mirror synchronized authority without needing the runtime lock to revoke
    /// it. Obtaining a missing generation-local handle may be retried; until
    /// then the producer's default-denied gate cannot dispatch.
    pub fn set_queue_dispatch_authority(
        &mut self,
        id: &SessionId,
        generation: Option<u64>,
        revision: Option<u64>,
        ready: bool,
    ) {
        let eligible = !self.release_in_flight(id) && !self.retiring_starts.contains_key(id);
        let Some(owned) = self.sessions.get_mut(id) else {
            return;
        };
        let current = generation.filter(|value| Some(*value) == owned.generation);
        if owned
            .queue_dispatch_gate
            .as_ref()
            .is_some_and(|(value, _)| Some(*value) != current)
            && let Some((_, gate)) = owned.queue_dispatch_gate.take()
        {
            gate.set_authority(None, false);
        }
        if owned.queue_dispatch_gate.is_none()
            && let Some(generation) = current
            && let Ok(mut runtime) = self.runtime.try_lock()
            && runtime.status(id).generation() == Some(generation)
            && let Some(port) = runtime.queue_custody()
            && port.dispatch_policy(id, generation)
                == octarium_agent_protocol::QueueDispatchPolicy::HostManaged
            && let Some(gate) = port.dispatch_gate(id, generation)
        {
            owned.queue_dispatch_gate = Some((generation, gate));
        }
        if let Some((_, gate)) = &owned.queue_dispatch_gate {
            gate.set_authority(
                revision,
                ready
                    && eligible
                    && current.is_some()
                    && owned.close_open
                    && owned.host.quarantined.is_none()
                    && !self.retiring,
            );
        }
    }

    pub fn revoke_queue_dispatch(&mut self, id: &SessionId) {
        if let Some((_, gate)) = self
            .sessions
            .get(id)
            .and_then(|owned| owned.queue_dispatch_gate.as_ref())
        {
            gate.set_authority(None, false);
        }
    }

    /// Runtime attachment may progress while Backend projects its ready inputs.
    pub fn pause_prompt_delivery(&mut self, paused: bool) {
        self.prompt_delivery_paused = paused;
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
        if self.generation(id) == Some(generation) {
            self.revoke_queue_dispatch(id);
        }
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
        let result = self.ensure_runtime_inner(id, selection);
        self.log_lifecycle();
        result
    }
    fn ensure_runtime_inner(
        &mut self,
        id: &SessionId,
        selection: RecordedSelection,
    ) -> Result<ExecutionReady, ExecutionFeedback> {
        if self.release_in_flight(id) {
            return Err(ExecutionFeedback::Stopping);
        }
        if self.queue_control_pending(id) {
            return Err(ExecutionFeedback::Busy);
        }
        let Some(owned) = self.sessions.get(id) else {
            return Err(ExecutionFeedback::NotOpen);
        };
        if owned.host.quarantined.is_some() || self.retiring_starts.contains_key(id) {
            return Err(ExecutionFeedback::Stopping);
        }
        if !owned.close_open {
            return Err(ExecutionFeedback::Stopping);
        }
        if owned
            .host
            .pending_prompt
            .as_ref()
            .is_some_and(|p| owned.prompt_ready != Some(p.version))
        {
            // Other commands cannot capture pre-read selection or authorize this slot.
            return Err(ExecutionFeedback::Starting);
        }
        if owned.generation.is_some() {
            return Ok(ExecutionReady::Attached);
        }
        if owned.host.start_token.is_some() {
            // A duplicate request during startup must not spawn a second process.
            return Ok(ExecutionReady::Starting);
        }
        // Exhaustion cannot reuse an earlier worker's token or touch an unsent
        // selection/runtime while deciding whether another start can be owned.
        let token = self.next_start_token.checked_add(1).ok_or_else(|| {
            ExecutionFeedback::StartFailed("runtime startup identity exhausted".into())
        })?;
        let needs_attempt = self.sessions[id]
            .start_attempt
            .as_ref()
            .is_none_or(|attempt| attempt.terminal.is_some());
        if needs_attempt {
            let identity = self.next_start_attempt.checked_add(1).ok_or_else(|| {
                ExecutionFeedback::StartFailed("runtime startup attempt identity exhausted".into())
            })?;
            self.next_start_attempt = identity;
            if let Some(logger) = &self.logger {
                logger.emit(
                    &crate::instrumentation::START_REQUESTED,
                    &crate::instrumentation::start_context(
                        logger,
                        &self.service,
                        &owned.workspace,
                        &id.0,
                        identity,
                    ),
                    |f| {
                        f.unsigned("attempt", identity);
                        f.boolean("model_selection_present", selection.model.is_some());
                        f.boolean("thinking_selection_present", selection.thinking.is_some());
                        f.boolean("saved_session_present", owned.native.is_some());
                    },
                );
            }
            let owned = self.sessions.get_mut(id).expect("open session");
            owned.start_attempt = Some(StartAttemptObservation {
                started: Instant::now(),
                logged: false,
                phase: "unknown",
                reason: "unknown",
                identity,
                worker_token: None,
                terminal: None,
            });
        }
        let selection = self
            .sessions
            .get_mut(id)
            .expect("open session")
            .startup_selection
            .get_or_insert(selection)
            .clone();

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
            Err(error) => {
                if let Some(attempt) = self
                    .sessions
                    .get_mut(id)
                    .and_then(|owned| owned.start_attempt.as_mut())
                {
                    attempt.terminal = Some(Err(StartAttemptFailure::Refused(error.clone())));
                }
                return Err(error);
            }
        };
        let generation = match generation {
            RuntimeStatus::Running { generation } => Some(generation),
            RuntimeStatus::Stopping { .. } => {
                if let Some(attempt) = self
                    .sessions
                    .get_mut(id)
                    .and_then(|owned| owned.start_attempt.as_mut())
                {
                    attempt.terminal = Some(Err(StartAttemptFailure::Refused(
                        ExecutionFeedback::Stopping,
                    )));
                }
                return Err(ExecutionFeedback::Stopping);
            }
            RuntimeStatus::NotRunning => None,
        };
        if let Some(generation) = generation
            && self.stops.contains_key(&(id.clone(), generation))
        {
            // A lagging status is not authority to revive an exact retired generation.
            return self
                .attach_started_runtime(id, generation)
                .map(|()| ExecutionReady::Attached);
        }
        if let Some(generation) = generation.filter(|generation| {
            self.sessions[id].generation == Some(*generation)
                && self.sessions[id].native_identity.is_some()
        }) {
            self.attach_started_runtime(id, generation)?;
            return Ok(ExecutionReady::Attached);
        }

        self.next_start_token = token;
        let workspace_root = PathBuf::from(&self.sessions[id].workspace_root);
        let native = self.sessions[id].native.clone();
        let session_root = self
            .session_storage_root(id, &workspace_root)
            .map_err(|error| ExecutionFeedback::StartFailed(error.to_string()))?;
        let runtime = Arc::clone(&self.runtime);
        let tx = self.start_tx.clone();
        let wake = self.worker_wake.clone();
        let start_session_id = id.clone();
        let log_identity = self.logger.as_ref().map(|logger| {
            crate::instrumentation::service_context(
                logger,
                &self.service,
                Some(&self.sessions[id].workspace),
                Some(&id.0),
            )
        });
        let Some(owned) = self.sessions.get_mut(id) else {
            return Err(ExecutionFeedback::NotOpen);
        };
        if !owned
            .host
            .reserve_start(token, Instant::now() + START_TIMEOUT)
        {
            if let Some(attempt) = &mut owned.start_attempt {
                attempt.terminal = Some(Err(StartAttemptFailure::Refused(
                    ExecutionFeedback::Stopping,
                )));
            }
            return Err(ExecutionFeedback::Stopping);
        }
        if let Some(attempt) = &mut owned.start_attempt {
            attempt.worker_token = Some(token);
        }
        // A fresh start clears the previous retry count; only a contended
        // supervisor re-arms it.
        owned.host.start_retry = None;
        let mut producer = match self.producer() {
            Ok(producer) => producer,
            Err(error) => {
                // No job was issued. Undo only this unscheduled reservation;
                // producer failure and all real obligations remain retained.
                if let Some(owned) = self.sessions.get_mut(id) {
                    owned.host.finish_start(token);
                    if let Some(attempt) = &mut owned.start_attempt {
                        attempt.terminal =
                            Some(Err(StartAttemptFailure::Failed(error.to_string())));
                    }
                }
                return Err(ExecutionFeedback::StartFailed(error.to_string()));
            }
        };
        self.workers.spawn(Box::new(move || {
            let mut phase = "resolve";
            let mut reason = "io";
            let result = std::fs::create_dir_all(&session_root)
                .map_err(|error| error.to_string())
                .and_then(|()| {
                    phase = "adoption";
                    reason = "worker_failed";
                    let mut runtime = runtime
                        .lock()
                        .map_err(|_| "runtime supervisor lock is poisoned".to_owned())?;
                    match runtime.status(&start_session_id) {
                        RuntimeStatus::Stopping { .. } => Err("runtime is stopping".to_owned()),
                        RuntimeStatus::Running { .. } | RuntimeStatus::NotRunning => {
                            if let Some(context) = log_identity {
                                runtime.bind_session_identity(&start_session_id, context);
                            }
                            runtime.start(octarium_agent_protocol::AgentLaunchRequest {
                                session: start_session_id.clone(),
                                workspace: workspace_root.clone(),
                                storage_root: Some(session_root.clone()),
                                resume: native.clone(),
                                selection: selection.clone(),
                            })
                        }
                        .map_err(|error| {
                            match &error {
                                octarium_agent_protocol::AgentStartError::Transport {
                                    phase: actual_phase,
                                    reason: actual_reason,
                                    ..
                                } => {
                                    phase = actual_phase;
                                    reason = actual_reason;
                                }
                                octarium_agent_protocol::AgentStartError::Stopping { .. } => {
                                    phase = "adoption";
                                    reason = "stopping";
                                }
                                octarium_agent_protocol::AgentStartError::Capacity { .. } => {
                                    phase = "adoption";
                                    reason = "capacity";
                                }
                                _ => {
                                    phase = "unknown";
                                    reason = "unknown";
                                }
                            }
                            error.to_string()
                        }),
                    }
                });
            producer.submitted = tx
                .send(ProducerResult {
                    id: producer.id,
                    value: StartDelivery {
                        phase,
                        reason,
                        outcome: StartOutcome {
                            session_id: start_session_id,
                            token,
                            result,
                        },
                    },
                })
                .is_ok();
            if producer.submitted
                && let Some(wake) = wake
            {
                // Even an empty completion needs one wake: its token may have
                // been consumed before the result arrived.
                wake();
            }
            drop(runtime);
            drop(producer);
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
        // A lagging adapter status or a late start result cannot reattach a
        // generation whose exact retirement already has a retained record.
        if self.stops.contains_key(&(id.clone(), generation)) {
            if let Some(attempt) = &mut owned.start_attempt
                && attempt.terminal.is_none()
            {
                attempt.terminal = Some(Err(StartAttemptFailure::Refused(
                    ExecutionFeedback::Stopping,
                )));
            }
            return Err(ExecutionFeedback::Stopping);
        }
        if let Some(token) = owned.host.start_token {
            owned.host.finish_start(token);
        }
        owned.host.start_retry = None;
        owned.startup_selection = None;
        owned.host.idle_since = None;
        owned.host.idle_release_generation = None;
        if owned.generation != Some(generation) {
            owned.prompt_input = None;
            owned.prompt_settings_ready = None;
            if let Some((_, gate)) = owned.queue_dispatch_gate.take() {
                gate.set_authority(None, false);
            }
        }
        owned.generation = Some(generation);
        if let Some(attempt) = &mut owned.start_attempt
            && attempt.terminal.is_none()
        {
            attempt.terminal = Some(Ok(generation));
        }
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
        if self.release_in_flight(id) {
            return;
        }
        let Some(owned) = self.sessions.get(id) else {
            return;
        };
        if !owned.close_open
            || self.prompt_delivery_paused
            || owned.host.queue_control_deadline.is_some()
            || owned
                .host
                .pending_prompt
                .as_ref()
                .is_some_and(|p| owned.prompt_ready != Some(p.version))
            || self.history_pending(id)
            || owned.host.start_token.is_some()
            || owned.host.quarantined.is_some()
            || self.retiring_starts.contains_key(id)
            || owned.generation.is_none()
            || owned.native_identity.is_none()
        {
            return;
        }
        let Some((text, images, queue, mode)) = self.deferred_prompt_intent(id) else {
            return;
        };
        let input = owned
            .prompt_input
            .filter(|(generation, _)| Some(*generation) == owned.generation)
            .map(|(_, input)| input);
        let session_discovery = self.session_profile(id).is_some_and(|profile| {
            profile.settings_discovery() == octarium_agent_protocol::SettingsDiscovery::Session
        });
        if session_discovery && (input.is_none() || owned.prompt_settings_ready != owned.generation)
        {
            // Startup authorization is not input-discovery authorization. Wait
            // without spending transport retries or touching the original slot.
            return;
        }
        if let Some(input) = input
            && let Err(error) = input.validate(&text, &images)
        {
            let owned = self.sessions.get_mut(id).expect("retained prompt");
            let pending = owned.host.pending_prompt.take().expect("retained prompt");
            owned.prompt_ready = None;
            owned.prompt_failure = Some((pending.version, PromptFailure::Input(error)));
            return;
        }
        let command = SessionIntent::Prompt {
            // Canonical delivery is product policy; adapters need not repeat
            // Pi's trimming to produce a matching normalized user message.
            text: text.trim().to_owned(),
            images: images.clone(),
            delivery: if !queue {
                PromptDelivery::Now
            } else {
                match mode {
                    ComposerMode::Steer => PromptDelivery::Steer,
                    ComposerMode::FollowUp => PromptDelivery::FollowUp,
                }
            },
        };
        let version = self
            .deferred_prompt(id)
            .expect("matching unsent prompt")
            .version;
        let generation = self.sessions[id].generation.expect("attached prompt");
        let result = self
            .validate_intent(id, &command)
            .map_err(|error| PromptFailure::Feedback(error.into()))
            .and_then(|()| match self.runtime.try_lock() {
                Ok(mut runtime) => match runtime.status(id) {
                    RuntimeStatus::Running {
                        generation: current,
                    } if current == generation => runtime
                        .send(id, command)
                        .map(|receipt| receipt.0)
                        .map_err(|error| PromptFailure::Feedback(error.into())),
                    RuntimeStatus::Running { .. } => Err(PromptFailure::StaleGeneration),
                    RuntimeStatus::Stopping { .. } => {
                        Err(PromptFailure::Feedback(ExecutionFeedback::Stopping))
                    }
                    RuntimeStatus::NotRunning => {
                        Err(PromptFailure::Feedback(ExecutionFeedback::Disconnected))
                    }
                },
                Err(TryLockError::WouldBlock) => {
                    Err(PromptFailure::Feedback(ExecutionFeedback::Busy))
                }
                Err(TryLockError::Poisoned(_)) => {
                    Err(PromptFailure::Feedback(ExecutionFeedback::Disconnected))
                }
            });
        match result {
            Ok(request_id) => {
                let lease = self.lease(id).expect("accepted attached prompt");
                if let Some(owned) = self.sessions.get_mut(id) {
                    debug_assert!(
                        owned
                            .host
                            .pending_prompt
                            .as_ref()
                            .is_some_and(|pending| pending.version == version)
                    );
                    owned.delivered_prompt_lease = Some(lease);
                    owned
                        .host
                        .accepted(request_id.clone(), "prompt".into(), false);
                    owned.host.retain_prompt(
                        request_id.clone(),
                        text.clone(),
                        images.clone(),
                        queue,
                        mode,
                    );
                    owned.host.pending_prompt = None;
                    owned.prompt_ready = None;
                    owned.host.last_prompt_delivery = Some(PromptReceipt {
                        version,
                        text,
                        images,
                        queue,
                        mode,
                        request_id: Some(request_id),
                    });
                }
            }
            Err(PromptFailure::Feedback(feedback))
                if matches!(
                    feedback,
                    ExecutionFeedback::Busy | ExecutionFeedback::Starting
                ) || (feedback == ExecutionFeedback::Backpressure && !images.is_empty()) =>
            {
                let owned = self.sessions.get_mut(id).expect("open prompt");
                let pending = owned.host.pending_prompt.as_mut().expect("unsent prompt");
                if pending.attempts >= MAX_START_RETRIES {
                    owned.host.pending_prompt = None;
                    owned.host.last_feedback = Some(ExecutionFeedback::StartFailed(
                        "Agent prompt delivery remained busy".into(),
                    ));
                    owned.prompt_failure = Some((
                        version,
                        PromptFailure::Feedback(ExecutionFeedback::StartFailed(
                            "Agent prompt delivery remained busy".into(),
                        )),
                    ));
                } else {
                    pending.attempts += 1;
                }
            }
            Err(error) => {
                if let Some(owned) = self.sessions.get_mut(id) {
                    owned.host.pending_prompt = None;
                    if let PromptFailure::Feedback(feedback) = &error {
                        owned.host.last_feedback = Some(feedback.clone());
                    }
                    owned.prompt_failure = Some((version, error));
                }
            }
        }
    }

    /// The pending deferred prompt's text, queue flag and composer mode.
    fn deferred_prompt_intent(
        &self,
        id: &SessionId,
    ) -> Option<(
        String,
        Vec<octarium_domain::session::PromptImage>,
        bool,
        ComposerMode,
    )> {
        let pending = self.sessions.get(id)?.host.pending_prompt.as_ref()?;
        let DeferredIntent::Prompt {
            text,
            images,
            queue,
            mode,
        } = &pending.intent;
        Some((text.clone(), images.clone(), *queue, *mode))
    }

    pub fn matching_prompt_images(
        &self,
        id: &SessionId,
        message: &octarium_domain::session::message::NormalizedMessage,
    ) -> Option<String> {
        self.sessions.get(id)?.host.matching_prompt_request(message)
    }

    pub fn consume_prompt_images(&mut self, id: &SessionId, request: &str) {
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.host.consume_prompt_request(request);
        }
    }

    pub fn consume_dispatched_prompt(
        &mut self,
        id: &SessionId,
        generation: u64,
        receipt: &octarium_agent_protocol::Receipt,
    ) -> bool {
        // Settlement of an already committed dispatch is not fresh admission.
        // Closing/quarantine may follow commitment, and the queue acknowledgement
        // may still be in flight. The retained queue slot and exact receipt are
        // sufficient; a caption, current status or different occurrence is not.
        let Some(owned) = self
            .sessions
            .get_mut(id)
            .filter(|owned| owned.generation == Some(generation))
        else {
            return false;
        };
        let queued = owned.host.accepted_prompts.iter().any(|prompt| {
            prompt.request_id == receipt.0
                && prompt.slot != octarium_domain::session::DraftMode::Prompt
        });
        if queued {
            owned.host.consume_prompt_request(&receipt.0);
        }
        queued
    }

    pub fn prompt_image_response(
        &mut self,
        id: &SessionId,
        response: &octarium_agent_protocol::AgentResponse,
    ) -> Option<super::runtime::host::AcceptedPrompt> {
        if let Some(owned) = self.sessions.get_mut(id) {
            let queued = response.queued();
            if let Some(request) = response.id.as_deref() {
                return owned
                    .host
                    .prompt_response(request, response.success, queued);
            }
        }
        None
    }

    pub fn cleared_prompt_payload(
        &mut self,
        id: &SessionId,
        steering: Vec<String>,
        follow_up: Vec<String>,
    ) -> octarium_api::QueuedText {
        self.sessions
            .get_mut(id)
            .map(|o| o.host.cleared_payload(steering, follow_up))
            .unwrap_or_default()
    }

    pub fn take_retained_prompt_images(
        &mut self,
        id: &SessionId,
    ) -> Vec<super::runtime::host::AcceptedPrompt> {
        self.sessions
            .get_mut(id)
            .map(|o| std::mem::take(&mut o.host.accepted_prompts))
            .unwrap_or_default()
    }

    /// Releases ownership for exactly one generation; returns true when that
    /// generation was the attached one.
    pub fn note_exited(&mut self, id: &SessionId, generation: u64) -> bool {
        if let Some((operation, lease, deadline)) = self
            .queue_owners
            .iter()
            .find(|(_, lease, _)| &lease.session.session == id && lease.generation == generation)
            .cloned()
        {
            self.detach_queue_receipts(&lease, operation, deadline);
        }
        let Some(owned) = self.sessions.get_mut(id) else {
            return false;
        };
        if owned.generation != Some(generation) {
            return false;
        }
        // A routed exact exit is terminal evidence. Disappearance from status
        // alone cannot settle a committed stop.
        if let Some(operation) = self.stops.get_mut(&(id.clone(), generation))
            && operation.result.is_none()
        {
            operation.result = Some(if Instant::now() < operation.deadline {
                Ok(())
            } else {
                Err(BackendError::new(
                    ErrorCode::DeadlineExceeded,
                    "exit observed after release deadline",
                ))
            });
        }
        if let Some((_, gate)) = owned.queue_dispatch_gate.take() {
            gate.set_authority(None, false);
        }
        owned.generation = None;
        owned.has_active_work = false;
        owned.host.idle_since = None;
        owned.host.pending.clear();
        owned.host.idle_release_generation = None;
        owned.host.abort_after_clear = None;
        owned.host.recovering_history = false;
        true
    }

    /// Schedules one runtime poll on a worker.
    ///
    /// `AgentRuntimeHost::poll` can drain an arbitrarily long producer queue,
    /// so it never runs on a UI frame. Returns true when a job was scheduled,
    /// false while a poll is in flight or an event batch is still retained.
    pub fn request_poll(&mut self) -> bool {
        if self.poll_maintenance.is_some_and(|id| {
            self.producers
                .try_lock()
                .map_or(true, |state| state.running.contains(&id))
        }) {
            return false;
        }
        let cleanup = !self.queue_physical.is_empty()
            || self.event_wake_epoch.load(Ordering::SeqCst) != self.drained_event_epoch
            || self
                .sessions
                .values()
                .any(|session| !session.host.pending.is_empty());
        if (self.retiring && !cleanup)
            || self.poll_in_flight
            || !self.poll_batch.is_empty()
            || !self.events.is_empty()
        {
            return false;
        }
        let Ok(mut producer) = self.producer() else {
            return false;
        };
        self.poll_in_flight = true;
        let runtime = Arc::clone(&self.runtime);
        let tx = self.poll_tx.clone();
        let wake = self.worker_wake.clone();
        let polled_epoch = self.event_wake_epoch.load(Ordering::SeqCst);
        #[cfg_attr(not(test), allow(dead_code))]
        #[cfg(any(test, feature = "test-support"))]
        let after_submit = self.poll_after_submit.take();
        self.workers.spawn(Box::new(move || {
            let events = match runtime.lock() {
                Ok(mut runtime) => runtime.poll(),
                Err(_) => Vec::new(),
            };
            producer.submitted = tx
                .send(ProducerResult {
                    id: producer.id,
                    value: (polled_epoch, events),
                })
                .is_ok();
            #[cfg_attr(not(test), allow(dead_code))]
            #[cfg(any(test, feature = "test-support"))]
            if let Some(after_submit) = after_submit {
                after_submit();
            }
            let submitted = producer.submitted;
            let accounting = Arc::clone(&producer.state);
            drop(runtime);
            drop(producer);
            if submitted && let Some(wake) = wake {
                // Even an empty completion needs one frame: its producer token
                // may have been consumed before the result arrived.
                if let Err(panic) =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| wake()))
                {
                    if let Ok(mut state) = accounting.lock() {
                        state.broken = true;
                    }
                    std::panic::resume_unwind(panic);
                }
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
        let Ok(result) = self.poll_rx.try_recv() else {
            return None;
        };
        if !self.claim_producer(result.id) {
            return None;
        }
        let (polled_epoch, batch) = result.value;
        self.poll_maintenance = Some(result.id);
        self.drained_event_epoch = polled_epoch;
        self.poll_in_flight = false;
        let enqueue_since_poll = self.event_wake_epoch.load(Ordering::SeqCst) != polled_epoch;
        self.poll_batch = batch.into();
        Some(enqueue_since_poll)
    }

    /// Lifecycle completions get their own quota before event intake so a long
    /// poll batch cannot delay a matching stop/start acknowledgement.
    pub fn receive_lifecycle(&mut self, budget: Duration) -> bool {
        let started = Instant::now();
        let mut ready = self.advance_unsubmitted_stops(started, budget);
        while let Ok(result) = self.setup_rx.try_recv() {
            self.claim_producer(result.id);
        }
        while self.deferred_stops.len() <= LIFECYCLE_QUOTA {
            let Ok(outcome) = self.stop_rx.try_recv() else {
                break;
            };
            if self.claim_producer(outcome.id) {
                self.deferred_stops.push_back(outcome.value);
            }
        }
        while self.deferred_starts.len() <= LIFECYCLE_QUOTA {
            let Ok(outcome) = self.start_rx.try_recv() else {
                break;
            };
            if self.claim_producer(outcome.id) {
                self.deferred_starts.push_back(outcome.value);
            }
        }
        for count in 0..LIFECYCLE_QUOTA {
            if count > 0 && started.elapsed() >= budget {
                break;
            }
            let Some(outcome) = self.deferred_stops.pop_front() else {
                break;
            };
            ready = true;
            self.receive_stop_delivery(outcome);
        }
        for count in 0..LIFECYCLE_QUOTA {
            if count > 0 && started.elapsed() >= budget {
                break;
            }
            let Some(outcome) = self.deferred_starts.pop_front() else {
                break;
            };
            ready = true;
            if let Some(attempt) = self
                .sessions
                .get_mut(&outcome.outcome.session_id)
                .and_then(|owned| owned.start_attempt.as_mut())
                && attempt.worker_token == Some(outcome.outcome.token)
                && attempt.terminal.is_none()
            {
                attempt.phase = outcome.phase;
                attempt.reason = outcome.reason;
            }
            self.apply_start_outcome(outcome.outcome);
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
        self.log_diagnostic_snapshot();
        let result = self.drain_with_clock(budget, Instant::now);
        self.log_lifecycle();
        result
    }

    // Keep the budget at the intake owner; callers cannot control its clock.
    fn drain_with_clock(
        &mut self,
        budget: Duration,
        mut now: impl FnMut() -> Instant,
    ) -> DrainResult {
        let started = now();
        let lifecycle_ready = self.receive_lifecycle(budget);
        let received_poll = self.receive_poll_batch();
        let mut moved = 0;
        while moved < EVENT_QUOTA && !self.poll_batch.is_empty() {
            if moved > 0 && now().duration_since(started) >= budget {
                break;
            }
            self.events
                .push_back(self.poll_batch.pop_front().expect("non-empty above"));
            moved += 1;
        }
        let maintenance = self.queued_events() == 0
            && self.poll_maintenance.is_some()
            && self.event_wake_epoch.load(Ordering::SeqCst) == self.drained_event_epoch;
        if maintenance {
            if self.poll_maintenance.is_some_and(|id| {
                self.producers
                    .try_lock()
                    .is_ok_and(|state| !state.running.contains(&id))
            }) {
                self.poll_maintenance = None;
            }
        } else if self.queued_events() == 0 && (received_poll != Some(false) || moved > 0) {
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
                || self.poll_maintenance.is_some()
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
        let logger = self.logger.clone();
        let rejected = || {
            event.observation.trace(
                logger.as_ref(),
                &event.session_id.0,
                event.generation,
                "service",
                "rejected",
                ("unknown", "unknown"),
            )
        };
        if let RuntimeEventKind::Exited { code } = event.kind {
            if self.note_exited(&event.session_id, event.generation) {
                return RoutedExecutionEvent::Released {
                    observation: event.observation,
                    code,
                    session_id: event.session_id,
                    generation: event.generation,
                };
            }
            rejected();
            return RoutedExecutionEvent::Rejected;
        }
        let Some(owned) = self.sessions.get(&event.session_id) else {
            rejected();
            return RoutedExecutionEvent::Rejected;
        };
        if owned.generation != Some(event.generation)
            || owned.host.quarantined == Some(event.generation)
        {
            rejected();
            return RoutedExecutionEvent::Rejected;
        }
        RoutedExecutionEvent::Delivered(Box::new(event))
    }

    /// Schedules a bounded, off-thread stop of exactly one generation.
    ///
    /// Retains one operation and deadline per exact generation. Duplicate
    /// observers share that operation, including its terminal failure.
    pub fn stop_generation(&mut self, id: SessionId, generation: u64) {
        self.stop_generation_until(id, generation, Instant::now() + STOP_TIMEOUT);
    }

    pub fn stop_generation_until(&mut self, id: SessionId, generation: u64, deadline: Instant) {
        if self.generation(&id) == Some(generation) {
            self.revoke_queue_dispatch(&id);
        }
        let key = (id.clone(), generation);
        if self.stops.contains_key(&key) {
            return;
        }
        // Evict only terminal records. Pending operations keep their ownership.
        while self.stops.len() >= 1024 {
            let Some(index) = self.stop_order.iter().position(|key| {
                self.stops
                    .get(key)
                    .is_some_and(|operation| operation.result.is_some())
                    && self.generation(&key.0) != Some(key.1)
            }) else {
                return;
            };
            let retired = self.stop_order.remove(index).expect("terminal stop key");
            self.stops.remove(&retired);
        }
        self.stops.insert(
            key.clone(),
            StopOperation {
                outcome: "unknown",
                started: Instant::now(),
                logged: false,
                deadline,
                result: None,
                absent: None,
                unsubmitted: true,
                #[cfg_attr(not(test), allow(dead_code))]
                #[cfg(any(test, feature = "test-support"))]
                execution: Arc::new(AtomicU64::new(0)),
            },
        );
        self.stop_order.push_back(key);
        if !self.submit_exact_stop(id.clone(), generation) {
            self.unsubmitted_stops.push_back((id, generation));
        }
    }

    /// Retry only producer registration for an operation with no dispatched job.
    /// This queue never contains a new command or renews the captured deadline.
    fn advance_unsubmitted_stops(&mut self, started: Instant, budget: Duration) -> bool {
        let mut changed = false;
        for count in 0..LIFECYCLE_QUOTA {
            if count > 0 && started.elapsed() >= budget {
                break;
            }
            let Some((id, generation)) = self.unsubmitted_stops.pop_front() else {
                break;
            };
            if self.submit_exact_stop(id.clone(), generation) {
                changed = true;
            } else {
                self.unsubmitted_stops.push_back((id, generation));
            }
        }
        changed
    }

    /// True means submitted or terminal; false is this ledger's WouldBlock only.
    fn submit_exact_stop(&mut self, id: SessionId, generation: u64) -> bool {
        let Some(operation) = self.stops.get_mut(&(id.clone(), generation)) else {
            return true;
        };
        if operation.result.is_some() || !operation.unsubmitted {
            operation.unsubmitted = false;
            return true;
        }
        let deadline = operation.deadline;
        if Instant::now() >= deadline {
            operation.result = Some(Err(BackendError::new(
                ErrorCode::DeadlineExceeded,
                "exact stop expired before producer registration",
            )));
            operation.unsubmitted = false;
            return true;
        }
        let runtime = Arc::clone(&self.runtime);
        let tx = self.stop_tx.clone();
        let wake = self.worker_wake.clone();
        let mut producer = match self.producer() {
            Ok(producer) => producer,
            // producer() maps only this accounting mutex's WouldBlock to Busy.
            // No physical job has been registered or dispatched yet.
            Err(error) if error.code == ErrorCode::Busy => return false,
            Err(error) => {
                let operation = self.stops.get_mut(&(id, generation)).expect("owned stop");
                operation.result = Some(Err(error));
                operation.unsubmitted = false;
                return true;
            }
        };
        self.stops
            .get_mut(&(id.clone(), generation))
            .expect("owned stop")
            .unsubmitted = false;
        #[cfg_attr(not(test), allow(dead_code))]
        #[cfg(any(test, feature = "test-support"))]
        let execution = Arc::clone(&self.stops[&(id.clone(), generation)].execution);
        #[cfg_attr(not(test), allow(dead_code))]
        #[cfg(any(test, feature = "test-support"))]
        let capture = if self.test_stop_dispatch.as_ref().is_some_and(|(lease, _)| {
            lease.service == self.service
                && lease.session.session == id
                && lease.generation == generation
                && self
                    .sessions
                    .get(&id)
                    .is_some_and(|owned| owned.workspace == lease.session.workspace)
        }) {
            self.test_stop_dispatch.take().map(|(_, sender)| sender)
        } else {
            None
        };
        let job: WorkerJob = Box::new(move || {
            #[cfg_attr(not(test), allow(dead_code))]
            #[cfg(any(test, feature = "test-support"))]
            execution.store(1, Ordering::SeqCst);
            let result = match runtime.lock() {
                Ok(_) if Instant::now() >= deadline => Err(BackendError::new(
                    ErrorCode::DeadlineExceeded,
                    "stop worker missed absolute deadline",
                )),
                Ok(mut runtime) => match runtime.status(&id) {
                    RuntimeStatus::Running { generation: live }
                    | RuntimeStatus::Stopping { generation: live }
                        if live != generation =>
                    {
                        Err(BackendError::new(
                            ErrorCode::StaleGeneration,
                            "stop worker found a replacement generation",
                        ))
                    }
                    RuntimeStatus::NotRunning => Err(BackendError::new(
                        ErrorCode::NotRunning,
                        "runtime disappeared without exact terminal evidence",
                    )),
                    RuntimeStatus::Running { .. } | RuntimeStatus::Stopping { .. }
                        if Instant::now() >= deadline =>
                    {
                        Err(BackendError::new(
                            ErrorCode::DeadlineExceeded,
                            "stop worker exceeded absolute deadline before dispatch",
                        ))
                    }
                    RuntimeStatus::Running { .. } | RuntimeStatus::Stopping { .. } => {
                        let outcome =
                            runtime.stop(&id, deadline.saturating_duration_since(Instant::now()));
                        let exact = match &outcome {
                            RuntimeStopOutcome::Stopped {
                                session_id,
                                generation: actual,
                                ..
                            }
                            | RuntimeStopOutcome::Forced {
                                session_id,
                                generation: actual,
                                ..
                            }
                            | RuntimeStopOutcome::TimedOut {
                                session_id,
                                generation: actual,
                            } => session_id == &id && *actual == generation,
                            RuntimeStopOutcome::NotRunning { .. } => false,
                        };
                        let terminal = match &outcome {
                            RuntimeStopOutcome::Stopped { .. }
                            | RuntimeStopOutcome::Forced { .. } => {
                                runtime.status(&id) == RuntimeStatus::NotRunning
                            }
                            RuntimeStopOutcome::TimedOut { .. } => true,
                            RuntimeStopOutcome::NotRunning { .. } => false,
                        };
                        if exact && terminal {
                            Ok(outcome)
                        } else {
                            Err(BackendError::new(
                                ErrorCode::UnknownOutcome,
                                "stop outcome is foreign, absent or lacks terminal I/O drain evidence",
                            ))
                        }
                    }
                },
                Err(_) => Err(BackendError::new(
                    ErrorCode::WorkerFailed,
                    "runtime supervisor lock is poisoned",
                )),
            };
            producer.submitted = tx
                .send(ProducerResult {
                    id: producer.id,
                    value: StopDelivery {
                        id,
                        generation,
                        result,
                    },
                })
                .is_ok();
            if producer.submitted
                && let Some(wake) = &wake
            {
                wake();
            }
            drop(runtime);
            drop(producer);
            #[cfg_attr(not(test), allow(dead_code))]
            #[cfg(any(test, feature = "test-support"))]
            execution.store(2, Ordering::SeqCst);
        });
        #[cfg_attr(not(test), allow(dead_code))]
        #[cfg(any(test, feature = "test-support"))]
        if let Some(sender) = capture {
            sender
                .send(job)
                .expect("original stop receiver remains owned");
            return true;
        }
        self.workers.spawn(job);
        true
    }

    fn receive_stop_delivery(&mut self, delivery: StopDelivery) {
        let key = (delivery.id.clone(), delivery.generation);
        let Some(operation) = self.stops.get_mut(&key) else {
            return;
        };
        if operation.result.is_some() {
            return;
        }
        if Instant::now() >= operation.deadline {
            operation.result = Some(Err(BackendError::new(
                ErrorCode::DeadlineExceeded,
                "stop acknowledgement arrived after absolute deadline",
            )));
            return;
        }
        match delivery.result {
            Ok(outcome) => {
                self.apply_stop_outcome(outcome);
            }
            Err(error) if error.code == ErrorCode::NotRunning => {
                operation.outcome = "not_running";
                operation.absent = Some(error);
            }
            Err(error) => {
                operation.result = Some(Err(error));
            }
        }
    }

    /// Applies a stop acknowledgement only to the matching owned generation.
    /// Returns true when the acknowledgement matched and released ownership.
    pub fn apply_stop_outcome(&mut self, outcome: RuntimeStopOutcome) -> bool {
        let result = self.apply_stop_outcome_inner(outcome);
        self.log_lifecycle();
        result
    }
    fn apply_stop_outcome_inner(&mut self, outcome: RuntimeStopOutcome) -> bool {
        let id = outcome.session_id().clone();
        let stop_label = match &outcome {
            RuntimeStopOutcome::Stopped { .. } => "stopped",
            RuntimeStopOutcome::Forced { .. } => "forced",
            RuntimeStopOutcome::NotRunning { .. } => "not_running",
            RuntimeStopOutcome::TimedOut { .. } => "unknown",
        };
        match outcome {
            RuntimeStopOutcome::Stopped { generation, .. }
            | RuntimeStopOutcome::Forced { generation, .. } => {
                self.detach_owned_queue(&id, Some(generation));
                let current = self.generation(&id);
                let retiring =
                    self.retiring_starts.get(&id) == Some(&RetiringStart::Stopping(generation));
                if let Some(operation) = self.stops.get_mut(&(id.clone(), generation)) {
                    if operation.result.is_some() {
                        return false;
                    }
                    if current != Some(generation) && !retiring {
                        operation.result = Some(Err(BackendError::new(
                            ErrorCode::StaleGeneration,
                            "stop acknowledgement no longer owns the captured generation",
                        )));
                        return false;
                    }
                    operation.outcome = stop_label;
                    operation.result = Some(Ok(()));
                }
                if self.retiring_starts.get(&id) == Some(&RetiringStart::Stopping(generation)) {
                    // The exact closed generation is reaped: drop the tombstone.
                    self.retiring_starts.remove(&id);
                    if self
                        .sessions
                        .get(&id)
                        .is_some_and(|owned| !owned.close_open)
                        && !self.queue_control_pending(&id)
                    {
                        self.sessions.remove(&id);
                    }
                    return true;
                }
                let Some(owned) = self.sessions.get_mut(&id) else {
                    return false;
                };
                if owned.generation != Some(generation) {
                    return false;
                }
                if let Some((_, gate)) = owned.queue_dispatch_gate.take() {
                    gate.set_authority(None, false);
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
                if let Some(operation) = self.stops.get_mut(&(id, generation))
                    && operation.result.is_none()
                {
                    operation.result = Some(Err(BackendError::new(
                        ErrorCode::DeadlineExceeded,
                        "runtime stop timed out",
                    )));
                }
                false
            }
            RuntimeStopOutcome::NotRunning { .. } => false,
        }
    }

    /// Resolves one asynchronous start result. Stale successful starts are
    /// stopped on a worker, never attached or left running without an owner.
    pub fn apply_start_outcome(&mut self, outcome: StartOutcome) {
        self.apply_start_outcome_inner(outcome);
        self.log_lifecycle();
    }
    fn apply_start_outcome_inner(&mut self, outcome: StartOutcome) {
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
            if !eligible
                && let Some(attempt) = &mut owned.start_attempt
                && attempt.worker_token == Some(outcome.token)
                && attempt.terminal.is_none()
            {
                attempt.terminal = Some(Err(StartAttemptFailure::Retired));
            }
            owned.host.finish_start(outcome.token);
        }
        match outcome.result {
            Ok(started) if eligible => {
                let generation = started.generation;
                // Do not replace recovery identity when the generation cannot attach.
                if !self.stops.contains_key(&(id.clone(), generation))
                    && let Some(owned) = self.sessions.get_mut(&id)
                {
                    owned.native = Some(started.native.locator.clone());
                    owned.native_identity = Some(started.native);
                }
                if self.attach_started_runtime(&id, generation).is_err()
                    && self
                        .stops
                        .get(&(id.clone(), generation))
                        .is_none_or(|operation| operation.result.is_none())
                {
                    // Share an outstanding exact stop. A retained terminal
                    // record cannot provide another acknowledgement to reap a
                    // newly created retirement tombstone.
                    self.retiring_starts
                        .insert(id.clone(), RetiringStart::Stopping(generation));
                    self.stop_generation(id, generation);
                }
            }
            Ok(ref started)
                if !retiring
                    && self
                        .sessions
                        .get(&id)
                        .is_some_and(|owned| owned.generation == Some(started.generation)) => {}
            Ok(started) => {
                let generation = started.generation;
                // A superseded or post-close start created a process nobody
                // owns. Stop exactly that generation.
                let replacement_attached = self
                    .sessions
                    .get(&id)
                    .is_some_and(|owned| owned.generation.is_some());
                let already_reaped = self
                    .stops
                    .get(&(id.clone(), generation))
                    .is_some_and(|operation| matches!(operation.result, Some(Ok(()))));
                if !replacement_attached && (retiring || matches_request) {
                    if already_reaped {
                        if retiring {
                            self.retiring_starts.remove(&id);
                        }
                    } else {
                        self.retiring_starts
                            .insert(id.clone(), RetiringStart::Stopping(generation));
                    }
                } else if replacement_attached && retiring {
                    self.retiring_starts.remove(&id);
                }
                // Preserve an expired attempt's original failure. Only a
                // successful exact stop proves this old generation reaped;
                // pending or uncertain retirement keeps its custody.
                if !already_reaped {
                    self.stop_generation(id, generation);
                }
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
            if let Some(attempt) = &mut owned.start_attempt
                && attempt.terminal.is_none()
            {
                attempt.terminal = Some(Err(StartAttemptFailure::Failed(message.clone())));
            }
            if let Some(pending) = &owned.host.pending_prompt {
                owned.prompt_failure = Some((
                    pending.version,
                    PromptFailure::Feedback(ExecutionFeedback::StartFailed(message.clone())),
                ));
            }
            owned.host.last_feedback = Some(ExecutionFeedback::StartFailed(message));
            owned.host.pending_prompt = None;
            owned.host.pending_settings = None;
            owned.host.pending_settings_deadline = None;
            owned.host.start_retry = None;
            owned.startup_selection = None;
            if let Some((_, gate)) = owned.queue_dispatch_gate.take() {
                gate.set_authority(None, false);
            }
            owned.generation = None;
        }
    }

    /// Last refusal recorded for this session, cleared by a successful send.
    pub fn last_feedback(&self, id: &SessionId) -> Option<&ExecutionFeedback> {
        self.sessions.get(id)?.host.last_feedback.as_ref()
    }

    /// Actual outstanding reservation; a retry without a worker is not a token.
    pub fn start_reservation(&self, id: &SessionId) -> Option<u64> {
        self.sessions.get(id)?.host.start_token
    }

    pub fn start_attempt(&self, id: &SessionId) -> Option<&StartAttemptObservation> {
        self.sessions.get(id)?.start_attempt.as_ref()
    }

    /// Read-only admission revalidation for an observer of startup ownership.
    /// Does not capture selection, retry, flush a prompt, or access the driver.
    pub fn runtime_intent_guard(&self, id: &SessionId) -> Result<(), ExecutionFeedback> {
        if self.retiring {
            return Err(ExecutionFeedback::Stopping);
        }
        if self.release_in_flight(id) {
            return Err(ExecutionFeedback::Stopping);
        }
        if self.queue_control_pending(id) {
            return Err(ExecutionFeedback::Busy);
        }
        let owned = self.sessions.get(id).ok_or(ExecutionFeedback::NotOpen)?;
        let matching_terminal_failure = owned.start_attempt.as_ref().is_some_and(|attempt| {
            matches!(attempt.terminal, Some(Err(StartAttemptFailure::Failed(_))))
                && attempt.worker_token.is_some_and(|token| {
                    self.retiring_starts.get(id) == Some(&RetiringStart::Pending(token))
                })
        });
        if !owned.close_open
            || owned.host.quarantined.is_some()
            || (self.retiring_starts.contains_key(id) && !matching_terminal_failure)
        {
            return Err(ExecutionFeedback::Stopping);
        }
        if owned
            .host
            .pending_prompt
            .as_ref()
            .is_some_and(|p| owned.prompt_ready != Some(p.version))
        {
            return Err(ExecutionFeedback::Starting);
        }
        Ok(())
    }

    /// Expires stalled starts, then retries unsent user intents that were not
    /// accepted. Bounded by [`MAX_START_RETRIES`]; opening reads defer retries.
    pub fn tick_startups(&mut self, now: Instant) {
        self.tick_startups_inner(now);
        self.log_lifecycle();
    }
    fn tick_startups_inner(&mut self, now: Instant) {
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
            if let Some(pending) = &owned.host.pending_prompt {
                owned.prompt_failure = Some((pending.version, PromptFailure::DeadlineExceeded));
            }
            owned.host.pending_prompt = None;
            owned.host.pending_settings = None;
            owned.host.pending_settings_deadline = None;
            self.retiring_starts
                .insert(id.clone(), RetiringStart::Pending(token));
            if let Some(attempt) = self
                .sessions
                .get_mut(&id)
                .and_then(|owned| owned.start_attempt.as_mut())
            {
                attempt.reason = "deadline_exceeded";
            }
            self.fail_start(&id, "Agent session startup timed out".to_owned());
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
                    self.fail_start(&id, "Agent session startup remained busy".into());
                } else {
                    let selection = self.sessions[&id]
                        .startup_selection
                        .clone()
                        .expect("retry retains selected startup");
                    match self.ensure_runtime(&id, selection) {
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
                        Err(error) => {
                            self.fail_start(&id, format!("{error:?}"));
                        }
                    }
                }
            }
            self.flush_deferred_prompt(&id);
        }
    }

    pub fn delivered_prompt(&self, id: &SessionId) -> Option<(u64, RuntimeLease)> {
        let receipt = self.sessions.get(id)?.host.last_prompt_delivery.as_ref()?;
        Some((
            receipt.version,
            self.sessions.get(id)?.delivered_prompt_lease.clone()?,
        ))
    }

    pub fn prompt_failure(&self, id: &SessionId) -> Option<(u64, PromptFailure)> {
        self.sessions.get(id)?.prompt_failure.clone()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[cfg(any(test, feature = "runtime-test-support"))]
    pub fn test_runtime(&self) -> Arc<Mutex<A>> {
        Arc::clone(&self.runtime)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_start_retry(&self, id: &SessionId) -> Option<u8> {
        self.sessions.get(id)?.host.start_retry
    }

    /// Retire unsent work synchronously; cancellation cannot re-arm its worker.
    pub fn retire_prompt(&mut self, id: &SessionId) {
        if let Some(owned) = self.sessions.get_mut(id) {
            if let Some(attempt) = &mut owned.start_attempt
                && attempt.terminal.is_none()
            {
                attempt.terminal = Some(Err(StartAttemptFailure::Retired));
            }
            owned.host.pending_prompt = None;
            owned.prompt_ready = None;
            owned.host.start_retry = None;
            owned.startup_selection = None;
            if let Some(token) = owned.host.start_token.take() {
                owned.host.start_deadline = None;
                self.retiring_starts
                    .insert(id.clone(), RetiringStart::Pending(token));
            }
        }
    }

    fn settled_work_pending(&self, id: &SessionId) -> bool {
        self.sessions.get(id).is_none_or(|owned| {
            owned.has_active_work
                || owned.host.pending_prompt.is_some()
                || owned.host.pending_settings.is_some()
                || owned.host.pending_settings_deadline.is_some()
                || owned.host.start_token.is_some()
                || owned.host.start_retry.is_some()
                || owned.host.queue_control_deadline.is_some()
                || owned.host.history_refresh
                || owned.host.recovering_history
                || owned.host.abort_after_clear.is_some()
                || owned.host.pending.values().any(|receipt| {
                    matches!(
                        receipt.kind.as_str(),
                        "prompt"
                            | "bash"
                            | "clear_queue"
                            | "resume_queue"
                            | "abort"
                            | "set_model"
                            | "set_thinking_level"
                            | "get_state"
                            | "get_available_models"
                            | "get_available_thinking_levels"
                            | "get_entries"
                    )
                })
        }) || self.retiring_starts.contains_key(id)
    }

    pub fn settled_idle_candidate(
        &mut self,
        id: &SessionId,
        now: Instant,
        grace: Duration,
    ) -> bool {
        if self.settled_work_pending(id) {
            if let Some(owned) = self.sessions.get_mut(id) {
                owned.host.idle_since = None;
            }
            return false;
        }
        !self.retiring
            && self.extension_lifecycle_open(id)
            && self.sessions.get(id).is_some_and(|owned| {
                owned
                    .host
                    .idle_since
                    .is_some_and(|since| now.saturating_duration_since(since) >= grace)
            })
    }

    pub fn note_settled(&mut self, lease: &RuntimeLease, now: Instant) -> Result<(), BackendError> {
        self.validate_lease(lease)?;
        let id = &lease.session.session;
        if self.retiring || !self.extension_lifecycle_open(id) {
            return Err(BackendError::new(
                ErrorCode::Stopping,
                "settled lifecycle is closed",
            ));
        }
        if self.settled_work_pending(id) {
            self.sessions
                .get_mut(id)
                .expect("retained lease")
                .host
                .idle_since = None;
            return Err(BackendError::new(
                ErrorCode::Busy,
                "semantic work blocks settlement",
            ));
        }
        self.sessions
            .get_mut(id)
            .expect("retained lease")
            .host
            .idle_since = Some(now);
        Ok(())
    }

    pub fn try_release_settled(
        &mut self,
        lease: &RuntimeLease,
        now: Instant,
        grace: Duration,
    ) -> Result<Option<IdleRelease>, BackendError> {
        self.validate_lease(lease)?;
        let id = &lease.session.session;
        if self.retiring || !self.extension_lifecycle_open(id) {
            return Err(BackendError::new(
                ErrorCode::Stopping,
                "settled lifecycle is closed",
            ));
        }
        if self.settled_work_pending(id) {
            self.sessions
                .get_mut(id)
                .expect("retained lease")
                .host
                .idle_since = None;
            return Ok(None);
        }
        let Some(since) = self.sessions[id].host.idle_since else {
            return Ok(None);
        };
        if now.saturating_duration_since(since) < grace {
            return Ok(None);
        }
        // Current batch tails and outstanding poll ownership defer admission.
        // An empty claimed batch leaves no poll in flight for this maintenance
        // turn; future periodic polls cannot permanently starve settlement.
        if self.poll_in_flight
            || !self.poll_batch.is_empty()
            || !self.events.is_empty()
            || self.event_wake_epoch.load(Ordering::SeqCst) != self.drained_event_epoch
        {
            return Ok(None);
        }
        self.release_capacity(1)?;
        let runtime = self.runtime.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => {
                BackendError::new(ErrorCode::Busy, "settled runtime is contended")
            }
            TryLockError::Poisoned(_) => {
                BackendError::new(ErrorCode::WorkerFailed, "settled runtime is poisoned")
            }
        })?;
        match runtime.status(id) {
            RuntimeStatus::Running { generation } if generation == lease.generation => {}
            RuntimeStatus::Running { .. } => {
                return Err(BackendError::new(
                    ErrorCode::StaleGeneration,
                    "settled generation was replaced",
                ));
            }
            RuntimeStatus::Stopping { .. } => {
                return Err(BackendError::new(
                    ErrorCode::Stopping,
                    "settled runtime is stopping",
                ));
            }
            RuntimeStatus::NotRunning => {
                return Err(BackendError::new(
                    ErrorCode::NotRunning,
                    "settled runtime disappeared",
                ));
            }
        }
        self.sessions
            .get_mut(id)
            .expect("retained lease")
            .host
            .idle_release_generation = Some(lease.generation);
        drop(runtime);
        self.stop_generation(id.clone(), lease.generation);
        Ok(Some(IdleRelease {
            session_id: id.clone(),
            generation: lease.generation,
        }))
    }

    /// Releases attached runtimes that have remained settled and idle for at
    /// least `grace`. Resources remain open; only their process attachment is
    /// detached. A contended shared runtime mutex defers work to a later tick
    /// without losing the original idle timestamp.
    pub fn tick_idle(&mut self, now: Instant, grace: Duration) -> Vec<IdleRelease> {
        if self.retiring {
            return Vec::new();
        }
        let mut candidates = Vec::new();
        for (id, owned) in &mut self.sessions {
            let idle = !owned.has_active_work
                && owned.close_open
                && owned.host.queue_control_deadline.is_none()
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
        self.revoke_queue_dispatch(id);
        self.detach_owned_queue(id, generation);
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
                if !self.retiring_starts.contains_key(id) && !self.queue_control_pending(id) {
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
