use std::{
    collections::HashMap,
    fmt,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result};
use serde_json::Value;

use super::{
    event_queue::{EventQueue, EventReceiver},
    lifecycle::{RuntimeStartError, RuntimeStatus, RuntimeStopOutcome},
    liveness_bridge::LivenessBridge,
    transport::{
        count_decoder_tail, count_stderr_records, send_until_reaped, set_nonblocking, write_command,
    },
};
use crate::{
    domain::SessionId,
    pi::protocol::{DecodedRecord, FrameResult, JsonlDecoder},
};

/// Bounded capacity of one runtime's UI-to-process command queue.
const CHANNEL_CAPACITY: usize = 256;
const MAX_RUNTIME_SLOTS: usize = 256;

fn command_has_images(command: &Value) -> bool {
    matches!(
        command.get("type").and_then(Value::as_str),
        Some("prompt" | "steer" | "follow_up")
    ) && command
        .get("images")
        .and_then(Value::as_array)
        .is_some_and(|images| !images.is_empty())
}

/// Grace period between closing Pi's command input and forcing a kill.
pub const GRACEFUL_STOP_TIMEOUT: Duration = Duration::from_millis(750);

/// Extra grace period after a forced kill before a blocking stop gives up.
pub const FORCED_STOP_TIMEOUT: Duration = Duration::from_millis(500);

/// How often the process worker re-checks exit, a stop request, or a lapsed deadline.
pub(super) const WORKER_POLL_INTERVAL: Duration = Duration::from_millis(20);

/// Upper bound for a caller-supplied kill deadline, so `Instant` math cannot overflow.
const MAX_KILL_AFTER: Duration = Duration::from_secs(600);

#[derive(Clone, Debug, PartialEq)]
pub enum RuntimeEventKind {
    Record(DecodedRecord),
    MalformedRecord { line: String, error: String },
    Stderr(String),
    Exited { code: Option<i32> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct RuntimeEvent {
    pub observation: octarium_agent_protocol::AgentObservation,
    pub session_id: SessionId,
    pub generation: u64,
    pub kind: RuntimeEventKind,
}

/// Wake a consumer after an event enters the bounded queue. Implementations
/// must return promptly (for example, try_send into a capacity-one wake queue)
/// and must not capture a strong UI entity or call GPUI from a producer thread.
pub type EventReadyWake = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub(super) struct EventSender {
    queue: Arc<EventQueue<RuntimeEvent>>,
    wake: Arc<Mutex<Option<EventReadyWake>>>,
    queue_response_pins: Arc<Mutex<HashMap<(SessionId, u64), usize>>>,
    producer_owner_alive: Arc<AtomicBool>,
    producer: octarium_agent_protocol::observation::ObservationProducer,
    logger: Option<octarium_logging::Logger>,
    #[cfg(test)]
    emission_receipts: Option<Arc<EmissionReceipts>>,
}

#[cfg(test)]
#[derive(Debug)]
struct EmissionReceipts {
    send: SyncSender<(
        &'static str,
        octarium_logging::LogContext,
        octarium_logging::EmitOutcome,
    )>,
    overflow: AtomicBool,
}
#[cfg(test)]
impl EventSender {
    fn observe_emission(
        &self,
        event: &'static str,
        context: octarium_logging::LogContext,
        outcome: octarium_logging::EmitOutcome,
    ) {
        if let Some(receipts) = &self.emission_receipts
            && receipts.send.try_send((event, context, outcome)).is_err()
        {
            receipts.overflow.store(true, Ordering::Release);
        }
    }
}
impl fmt::Debug for EventSender {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventSender").finish_non_exhaustive()
    }
}

impl EventSender {
    pub(super) fn logger(&self) -> Option<&octarium_logging::Logger> {
        self.logger.as_ref()
    }
    fn protects_generation(&self, id: &SessionId, generation: u64) -> bool {
        self.producer_owner_alive.load(Ordering::Acquire)
            && self
                .queue_response_pins
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .contains_key(&(id.clone(), generation))
    }
    pub(super) fn protects_response(&self, event: &RuntimeEvent) -> bool {
        matches!(
            &event.kind,
            RuntimeEventKind::Record(DecodedRecord::Response(_))
        ) && self.protects_generation(&event.session_id, event.generation)
    }
    fn notify(&self) {
        // Never invoke client code under the callback lock. Replacing or
        // removing a callback is safe even while a producer is notifying.
        let wake = self
            .wake
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        if let Some(wake) = wake {
            wake();
        }
    }

    #[cfg(test)]
    fn send(
        &self,
        event: RuntimeEvent,
    ) -> std::result::Result<(), Box<mpsc::SendError<RuntimeEvent>>> {
        self.queue
            .send_blocking(event, |_| false)
            .map_err(Box::new)?;
        self.notify();
        Ok(())
    }

    pub(super) fn try_send(
        &self,
        event: RuntimeEvent,
    ) -> std::result::Result<(), Box<TrySendError<RuntimeEvent>>> {
        self.queue.try_send(event).map_err(Box::new)?;
        self.notify();
        Ok(())
    }

    /// Enqueue once the consumer makes space, waiting on the queue instead of a
    /// timer. `abort` is re-evaluated whenever a slot frees or the process is
    /// reaped; unlike [`Self::try_send`] this path may block, so it is only used
    /// by producers (pipe readers) and never by a caller on a UI thread.
    pub(super) fn send_blocking(
        &self,
        event: RuntimeEvent,
        abort: impl FnMut(&RuntimeEvent) -> bool,
    ) -> bool {
        if self.queue.send_blocking(event, abort).is_err() {
            return false;
        }
        self.notify();
        true
    }

    /// Release producers waiting on a full queue so they can re-evaluate their
    /// abort predicate. Called when this generation's process is reaped.
    pub(super) fn wake_producers(&self) {
        self.queue.wake_producers();
    }
}

/// A command could not be handed to a Pi runtime.
///
/// Delivery is bounded and non-blocking, so the UI thread never stalls on a
/// saturated or dead Pi process. A failed delivery never registers a pending
/// request and never reaches the process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuntimeCommandError {
    /// No live runtime is registered for the session.
    NotRunning { session_id: SessionId },
    /// The session's command queue is full; the command was dropped.
    Backpressure {
        session_id: SessionId,
        capacity: usize,
    },
    /// The runtime's process worker is gone; the runtime must be restarted.
    Disconnected { session_id: SessionId },
    /// Shutdown is in progress; commands must not be sent to the old process.
    Stopping { session_id: SessionId },
    /// The command was not a JSON object.
    InvalidCommand,
}

impl RuntimeCommandError {
    /// Session whose runtime rejected the command, when one is known.
    pub fn session_id(&self) -> Option<&SessionId> {
        match self {
            Self::NotRunning { session_id }
            | Self::Backpressure { session_id, .. }
            | Self::Disconnected { session_id }
            | Self::Stopping { session_id } => Some(session_id),
            Self::InvalidCommand => None,
        }
    }

    /// True when the command was dropped because the queue was full.
    pub fn is_backpressure(&self) -> bool {
        matches!(self, Self::Backpressure { .. })
    }

    /// True when the runtime can no longer accept commands and must be restarted.
    pub fn is_disconnected(&self) -> bool {
        matches!(self, Self::Disconnected { .. })
    }

    /// True when no runtime was registered for the session.
    pub fn is_not_running(&self) -> bool {
        matches!(self, Self::NotRunning { .. })
    }
}

impl fmt::Display for RuntimeCommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotRunning { session_id } => {
                write!(f, "session {session_id} has no running Pi process")
            }
            Self::Backpressure {
                session_id,
                capacity,
            } => write!(
                f,
                "Pi RPC command queue for session {session_id} is full ({capacity} pending commands); the command was not delivered"
            ),
            Self::Disconnected { session_id } => write!(
                f,
                "Pi RPC process for session {session_id} is not accepting commands"
            ),
            Self::Stopping { session_id } => write!(f, "session {session_id} is stopping"),
            Self::InvalidCommand => f.write_str("Pi RPC command must be a JSON object"),
        }
    }
}

impl std::error::Error for RuntimeCommandError {}

/// Control messages from the supervisor to one runtime's process worker.
#[derive(Debug)]
enum ProcessControl {
    /// Command input is closing; kill the child if it outlives this grace period.
    Stop { kill_after: Duration },
    /// Kill the child immediately.
    Kill,
}

/// How the worker observed a confirmed, reaped process exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExitReport {
    Exited { code: Option<i32> },
    Killed { code: Option<i32> },
}

impl ExitReport {
    fn code(self) -> Option<i32> {
        match self {
            Self::Exited { code } | Self::Killed { code } => code,
        }
    }
}

/// Background process owner for one Pi runtime.
///
/// The worker owns the child process, so shutdown never depends on a dropped
/// handle: it observes exit, honors a graceful deadline, and kills a process
/// that ignores closed input.
struct RuntimeWorker {
    done_rx: Receiver<ExitReport>,
    report: Option<ExitReport>,
    reaped: Arc<AtomicBool>,
    dropped_output: Arc<AtomicUsize>,
    handle: Option<JoinHandle<()>>,
    readers: Vec<JoinHandle<()>>,
    writer: Option<JoinHandle<()>>,
}

impl fmt::Debug for RuntimeWorker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RuntimeWorker")
            .field("attached", &self.handle.is_some())
            .finish_non_exhaustive()
    }
}

impl RuntimeWorker {
    /// Wait up to `timeout` for confirmed OS exit and reap.
    fn wait(&mut self, timeout: Duration) -> Option<ExitReport> {
        if self.report.is_none() {
            self.report = self.done_rx.recv_timeout(timeout).ok();
        }
        self.report
    }

    fn finished_without_consuming(&self) -> bool {
        self.reaped.load(Ordering::Acquire)
    }

    fn take_report(&mut self) -> Option<ExitReport> {
        self.report.take().or_else(|| self.done_rx.try_recv().ok())
    }

    fn io_finished(&self) -> bool {
        self.readers.iter().all(JoinHandle::is_finished)
            && self.writer.as_ref().is_none_or(JoinHandle::is_finished)
    }

    fn join(&mut self) {
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        for reader in self.readers.drain(..) {
            let _ = reader.join();
        }
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

#[derive(Debug)]
struct RuntimeHandle {
    generation: u64,
    events: EventSender,
    command_tx: SyncSender<Value>,
    command_capacity: usize,
    control_tx: Sender<ProcessControl>,
    worker: RuntimeWorker,
}

#[derive(Debug)]
struct StoppingRuntime {
    generation: u64,
    events: EventSender,
    /// True only when a naturally exited generation still owes Exited delivery.
    deliver_exit: bool,
    control_tx: Sender<ProcessControl>,
    worker: RuntimeWorker,
}

impl From<RuntimeHandle> for StoppingRuntime {
    fn from(handle: RuntimeHandle) -> Self {
        let RuntimeHandle {
            generation,
            events,
            command_tx,
            control_tx,
            worker,
            ..
        } = handle;
        // Closing the queue is asynchronous: buffered writes may still keep
        // stdin open or block the writer until the child exits.
        drop(command_tx);
        Self {
            generation,
            events,
            deliver_exit: false,
            control_tx,
            worker,
        }
    }
}

#[derive(Debug)]
pub struct RuntimeSupervisor {
    pi_path: PathBuf,
    shared_runtime: bool,
    #[cfg(test)]
    resolved_runtime: Option<crate::runtime::ResolvedRuntime>,
    liveness_bridge: Option<Arc<LivenessBridge>>,
    runtimes: HashMap<SessionId, RuntimeHandle>,
    /// Reservations for processes not yet reaped OR whose readers have not
    /// finished delivering records. No-poll callers receive Stopping on restart
    /// rather than accumulating I/O threads or losing already-read records.
    /// MAX_RUNTIME_SLOTS bounds outstanding reservations across sessions.
    stopping: HashMap<SessionId, StoppingRuntime>,
    generations: HashMap<SessionId, u64>,
    pending: HashMap<(SessionId, String), String>,
    pub(crate) agent_pending: HashMap<(SessionId, u64, String), String>,
    pub(crate) native_sessions:
        HashMap<(SessionId, u64), octarium_agent_protocol::NativeSessionIdentity>,
    deferred_events: std::collections::VecDeque<RuntimeEvent>,
    next_request_id: u64,
    event_tx: EventSender,
    event_rx: EventReceiver<RuntimeEvent>,
    /// At most two undelivered events per session: an optional truncation
    /// diagnostic followed by Exited. A replacement supersedes its old events;
    /// other sessions retain theirs until poll/release. MAX_RUNTIME_SLOTS caps
    /// the number of sessions and outstanding I/O threads.
    completions: HashMap<SessionId, Vec<RuntimeEvent>>,
    /// Reserved before destructive effects. A true barrier is written only by
    /// poll after actual reader/writer join and draining their shared receiver.
    queue_response_custody: HashMap<(SessionId, u64), bool>,
    /// One-shot binding consumed by the next start, including failure paths.
    next_session_identity: Option<(SessionId, octarium_logging::LogContext)>,
}

impl RuntimeSupervisor {
    pub fn new(pi_path: impl Into<PathBuf>) -> Self {
        let queue = Arc::new(EventQueue::new(CHANNEL_CAPACITY));
        Self {
            pi_path: pi_path.into(),
            shared_runtime: false,
            #[cfg(test)]
            resolved_runtime: None,
            liveness_bridge: None,
            runtimes: HashMap::new(),
            stopping: HashMap::new(),
            generations: HashMap::new(),
            pending: HashMap::new(),
            agent_pending: HashMap::new(),
            native_sessions: HashMap::new(),
            deferred_events: Default::default(),
            next_request_id: 1,
            event_tx: EventSender {
                producer_owner_alive: Arc::new(AtomicBool::new(true)),
                producer: Default::default(),
                logger: None,
                #[cfg(test)]
                emission_receipts: None,
                queue_response_pins: Default::default(),
                queue: Arc::clone(&queue),
                wake: Arc::new(Mutex::new(None)),
            },
            event_rx: EventReceiver::new(queue),
            completions: HashMap::new(),
            queue_response_custody: HashMap::new(),
            next_session_identity: None,
        }
    }

    /// Production construction remains lazy until actual prompt startup.
    pub fn with_shared_runtime() -> Self {
        let mut supervisor = Self::new("pi");
        supervisor.shared_runtime = true;
        supervisor
    }

    pub fn set_logger(&mut self, logger: Option<octarium_logging::Logger>) {
        self.event_tx.logger = logger;
    }

    /// Logging-only canonical identity for the next matching start; no authority.
    pub fn bind_session_identity(
        &mut self,
        session: &SessionId,
        context: octarium_logging::LogContext,
    ) {
        self.next_session_identity = Some((session.clone(), context.session_identity()));
    }

    /// A rejected neutral launch never reaches start_selected's one-shot take.
    pub(crate) fn abandon_start_identity(&mut self) {
        self.next_session_identity.take();
    }

    fn session_events(&self, id: &SessionId) -> &EventSender {
        self.runtimes
            .get(id)
            .map(|h| &h.events)
            .or_else(|| self.stopping.get(id).map(|h| &h.events))
            .unwrap_or(&self.event_tx)
    }

    pub fn default_pi_path() -> PathBuf {
        std::env::var_os("OCTARIUM_PI_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("pi"))
    }

    /// Replace or remove the event-ready wake shared by existing and future
    /// producer clones. A wake means an enqueue succeeded, not that poll will
    /// return a live-generation event; the consumer must still call poll.
    /// A callback already cloned by a concurrent producer may run once after
    /// replacement. Keep callbacks nonblocking; use a coalescing wake channel.
    pub fn set_event_ready_wake(&mut self, wake: Option<EventReadyWake>) {
        *self
            .event_tx
            .wake
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = wake;
    }

    pub fn status(&self, session_id: &SessionId) -> RuntimeStatus {
        if let Some(handle) = self.stopping.get(session_id) {
            RuntimeStatus::Stopping {
                generation: handle.generation,
            }
        } else if let Some(handle) = self.runtimes.get(session_id) {
            if handle.worker.reaped.load(Ordering::Acquire) {
                RuntimeStatus::Stopping {
                    generation: handle.generation,
                }
            } else {
                RuntimeStatus::Running {
                    generation: handle.generation,
                }
            }
        } else {
            RuntimeStatus::NotRunning
        }
    }

    pub fn is_running(&self, session_id: &SessionId) -> bool {
        matches!(self.status(session_id), RuntimeStatus::Running { .. })
    }

    pub fn start(
        &mut self,
        session_id: SessionId,
        workspace: &Path,
        session_root: &Path,
        session_file: Option<&Path>,
    ) -> Result<u64> {
        self.start_selected(
            session_id,
            workspace,
            session_root,
            session_file,
            &Default::default(),
        )
    }

    pub(crate) fn confirm_native_start(
        &mut self,
        id: &SessionId,
        generation: u64,
        resume: Option<&Path>,
    ) -> Result<octarium_agent_protocol::NativeSessionIdentity> {
        if let Some(native) = self.native_sessions.get(&(id.clone(), generation)) {
            return Ok(native.clone());
        }
        let request = self.send_command(id, serde_json::json!({"type":"get_state"}))?;
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                anyhow::bail!("Pi native identity handshake timed out");
            }
            let event = self
                .event_rx
                .recv_timeout(remaining)
                .map_err(|error| anyhow::anyhow!("Pi identity handshake: {error}"))?;
            if event.session_id == *id
                && event.generation == generation
                && let RuntimeEventKind::Record(DecodedRecord::Response(response)) = &event.kind
                && response.id.as_deref() == Some(request.as_str())
                && response
                    .command
                    .as_deref()
                    .is_none_or(|command| command == "get_state")
            {
                self.pending.remove(&(id.clone(), request));
                if !response.success {
                    anyhow::bail!("Pi rejected native identity handshake");
                }
                let data = response
                    .data
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("Pi get_state omitted identity"))?;
                let native_id = data["sessionId"]
                    .as_str()
                    .filter(|value| {
                        !value.is_empty()
                            && value.len() <= 512
                            && !value.chars().any(char::is_control)
                    })
                    .ok_or_else(|| anyhow::anyhow!("Pi get_state returned invalid sessionId"))?;
                let path = data["sessionFile"]
                    .as_str()
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute())
                    .ok_or_else(|| anyhow::anyhow!("Pi get_state returned invalid sessionFile"))?;
                if let Some(resume) = resume {
                    let expected = crate::pi::history::index::session_file_identity(resume)?;
                    if expected.as_ref().map(|id| id.0.as_str()) != Some(native_id)
                        || std::fs::canonicalize(resume)? != std::fs::canonicalize(&path)?
                    {
                        anyhow::bail!("Pi resumed a different native session");
                    }
                }
                let native = octarium_agent_protocol::NativeSessionIdentity::new(
                    SessionId(native_id.into()),
                    octarium_agent_protocol::NativeSessionRef::file(path),
                );
                self.native_sessions.retain(|(session, _), _| session != id);
                self.native_sessions
                    .insert((id.clone(), generation), native.clone());
                return Ok(native);
            }
            let exited = event.session_id == *id
                && event.generation == generation
                && matches!(event.kind, RuntimeEventKind::Exited { .. });
            self.deferred_events.push_back(event);
            if exited {
                anyhow::bail!("Pi exited before native identity confirmation");
            }
            if self.deferred_events.len() >= CHANNEL_CAPACITY {
                anyhow::bail!("Pi native identity handshake event capacity exceeded");
            }
        }
    }

    pub fn start_selected(
        &mut self,
        session_id: SessionId,
        workspace: &Path,
        session_root: &Path,
        session_file: Option<&Path>,
        selection: &crate::pi::history::saved::RecordedSelection,
    ) -> Result<u64> {
        let identity = self
            .next_session_identity
            .take()
            .filter(|(id, _)| id == &session_id)
            .map(|(_, context)| context);
        self.retire_exited(&session_id);
        self.reap_stopping();
        if let Some(handle) = self.stopping.get(&session_id) {
            return Err(RuntimeStartError::Stopping {
                session_id,
                generation: handle.generation,
            }
            .into());
        }
        if let Some(handle) = self.runtimes.get(&session_id) {
            if handle.worker.finished_without_consuming() {
                return Err(RuntimeStartError::Stopping {
                    session_id,
                    generation: handle.generation,
                }
                .into());
            }
            return Ok(handle.generation);
        }

        // Capacity failure must not erase a completion still owed to an
        // existing session. Only a successful replacement supersedes it.
        let occupied = self.runtimes.len() + self.stopping.len() + self.completions.len()
            - usize::from(self.completions.contains_key(&session_id));
        if occupied >= MAX_RUNTIME_SLOTS {
            return Err(RuntimeStartError::Capacity {
                capacity: MAX_RUNTIME_SLOTS,
            }
            .into());
        }
        if let Some(session_file) = session_file {
            let actual = crate::pi::history::index::session_file_identity(session_file)?;
            let Some(actual) = actual else {
                anyhow::bail!(
                    "Pi session file has no valid session identity: {}",
                    session_file.display()
                );
            };
            let _ = actual; // Native identity is confirmed by get_state, never by the local key.
        }

        let generation = self.generations.get(&session_id).copied().unwrap_or(0) + 1;
        self.generations.insert(session_id.clone(), generation);
        let mut events = self.event_tx.clone();
        if let Some(identity) = identity {
            events.producer = events.producer.with_session_identity(&identity);
        }

        if self.liveness_bridge.is_none() {
            self.liveness_bridge = Some(Arc::new(
                LivenessBridge::create()
                    .context("failed to prepare Pi session liveness")
                    .map_err(|error| {
                        super::lifecycle::RuntimeStartPhaseError::wrap(error, "bridge", "io")
                    })?,
            ));
        }
        let liveness_bridge = Arc::clone(self.liveness_bridge.as_ref().expect("prepared bridge"));
        let mut cached_versions = None;
        let mut command = if self.shared_runtime {
            #[cfg(test)]
            let resolved = if let Some(resolved) = &self.resolved_runtime {
                Ok(resolved)
            } else {
                crate::runtime::shared()
            };
            #[cfg(not(test))]
            let resolved = crate::runtime::shared();
            let resolved = resolved.map_err(anyhow::Error::msg).map_err(|error| {
                super::lifecycle::RuntimeStartPhaseError::wrap(error, "resolve", "unknown")
            })?;
            cached_versions = Some((
                octarium_logging::is_valid_version(&resolved.node_version)
                    .then_some(resolved.node_version.clone()),
                octarium_logging::is_valid_version(&resolved.pi_version)
                    .then_some(resolved.pi_version.clone()),
            ));
            // Pi loads Octarium through its public extension entrypoint. No
            // module-loader hooks or producer source transformation is installed.
            let mut command = Command::new(&resolved.node);
            command.arg(&resolved.entrypoint);
            command
        } else {
            Command::new(&self.pi_path)
        };
        command
            .arg("--mode")
            .arg("rpc")
            .arg("--session-dir")
            .arg(session_root)
            .current_dir(workspace)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command.arg("--extension").arg(liveness_bridge.path());
        if let Some(session_file) = session_file {
            command.arg("--session").arg(session_file);
        }
        if let Some(model) = &selection.model {
            command
                .arg("--provider")
                .arg(&model.provider)
                .arg("--model")
                .arg(&model.id);
        }
        if let Some(thinking) = &selection.thinking {
            command.arg("--thinking").arg(thinking.as_str());
        }

        let mut child = command
            .spawn()
            .with_context(|| {
                format!(
                    "failed to start Pi RPC from {}",
                    self.pi_path.to_string_lossy()
                )
            })
            .map_err(|error| {
                super::lifecycle::RuntimeStartPhaseError::wrap(error, "spawn", "io")
            })?;
        if let Some(logger) = &events.logger {
            let context = events.producer.context(logger, &session_id.0, generation);
            let outcome = logger.emit(&crate::instrumentation::PROCESS_SPAWNED, &context, |f| {
                f.unsigned("child_pid", child.id() as u64);
                f.label(
                    "launch_source",
                    if self.shared_runtime {
                        "shared_runtime"
                    } else {
                        "explicit_executable"
                    },
                );
                if let Some((node, pi)) = &cached_versions {
                    if let Some(node) = node {
                        f.version("node_version", node);
                    }
                    if let Some(pi) = pi {
                        f.version("pi_version", pi);
                    }
                }
            });
            #[cfg(test)]
            events.observe_emission("runtime.process.spawned", context, outcome);
            #[cfg(not(test))]
            let _ = outcome;
        }
        let stdin = child
            .stdin
            .take()
            .context("Pi RPC stdin was not available")
            .map_err(|error| {
                super::lifecycle::RuntimeStartPhaseError::wrap(error, "pipe_setup", "io")
            })?;
        let stdout = child
            .stdout
            .take()
            .context("Pi RPC stdout was not available")
            .map_err(|error| {
                super::lifecycle::RuntimeStartPhaseError::wrap(error, "pipe_setup", "io")
            })?;
        let stderr = child
            .stderr
            .take()
            .context("Pi RPC stderr was not available")
            .map_err(|error| {
                super::lifecycle::RuntimeStartPhaseError::wrap(error, "pipe_setup", "io")
            })?;
        // Nonblocking Unix pipes let readers finish after reap even if an
        // unrelated descendant inherited their write ends. Never close an
        // fd from another thread to try to interrupt a blocked read.
        #[cfg(unix)]
        if let Err(error) = set_nonblocking(&stdin)
            .and_then(|()| set_nonblocking(&stdout))
            .and_then(|()| set_nonblocking(&stderr))
        {
            // A failed pipe setup still owns a spawned process. Reserve this
            // session until its kill/reap worker confirms exit. Otherwise
            // repeated failed starts could create unbounded detached workers.
            let (control_tx, control_rx) = mpsc::channel();
            let (done_tx, done_rx) = mpsc::channel();
            let reaped = Arc::new(AtomicBool::new(false));
            let worker_reaped = Arc::clone(&reaped);
            let process_logger = events.logger.clone();
            let worker_events = events.clone();
            let process_context = process_logger
                .as_ref()
                .map(|logger| events.producer.context(logger, &session_id.0, generation));
            let worker = thread::spawn(move || {
                let _liveness_bridge = liveness_bridge;
                let report = run_process_worker(&mut child, &control_rx);
                if let (Some(logger), Some(context)) = (&process_logger, &process_context) {
                    logger.emit(&crate::instrumentation::PROCESS_EXITED, context, |f| {
                        f.boolean("forced", matches!(report, ExitReport::Killed { .. }));
                        f.boolean("has_exit_code", report.code().is_some());
                        if let Some(code) = report.code() {
                            f.unsigned("exit_code_magnitude", code.unsigned_abs() as u64);
                            f.boolean("exit_code_negative", code < 0);
                        }
                    });
                }
                let _ = done_tx.send(report);
                worker_reaped.store(true, Ordering::Release);
                // A reader may be parked on a full queue. Reaping is the event
                // that lets it abandon its undeliverable tail.
                worker_events.wake_producers();
            });
            let _ = control_tx.send(ProcessControl::Kill);
            self.stopping.insert(
                session_id,
                StoppingRuntime {
                    generation,
                    events: events.clone(),
                    deliver_exit: false,
                    control_tx,
                    worker: RuntimeWorker {
                        done_rx,
                        report: None,
                        reaped,
                        dropped_output: Arc::new(AtomicUsize::new(0)),
                        handle: Some(worker),
                        readers: Vec::new(),
                        writer: None,
                    },
                },
            );
            return Err(error)
                .context("failed to configure Pi RPC pipes")
                .map_err(|error| {
                    super::lifecycle::RuntimeStartPhaseError::wrap(error, "pipe_setup", "io")
                });
        }
        let (command_tx, command_rx) = mpsc::sync_channel::<Value>(CHANNEL_CAPACITY);

        // The writer owns stdin, so dropping the last command sender closes Pi's
        // input, which is Pi's documented request to dispose its runtime and exit.
        let reader_reaped = Arc::new(AtomicBool::new(false));
        // Resumed history may return image records before any new prompt is written.
        let image_records = Arc::new(AtomicBool::new(session_file.is_some()));
        let writer_image_records = Arc::clone(&image_records);
        let dropped_output = Arc::new(AtomicUsize::new(0));
        let writer_reaped = Arc::clone(&reader_reaped);
        let writer_session = session_id.clone();
        let writer_events = events.clone();
        let writer = thread::spawn(move || {
            let mut stdin = stdin;
            loop {
                let command = match command_rx.recv_timeout(WORKER_POLL_INTERVAL) {
                    Ok(command) => command,
                    Err(RecvTimeoutError::Timeout) if !writer_reaped.load(Ordering::Acquire) => {
                        continue;
                    }
                    Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
                };
                if writer_reaped.load(Ordering::Acquire) {
                    break;
                }
                if command_has_images(&command) {
                    writer_image_records.store(true, Ordering::Release);
                }
                let write_started = Instant::now();
                let safe_kind = crate::instrumentation::command_kind(
                    command
                        .get("type")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown"),
                );
                let write_context = writer_events.logger.as_ref().map(|logger| {
                    let mut context =
                        writer_events
                            .producer
                            .context(logger, &writer_session.0, generation);
                    let parent = logger
                        .reference(
                            octarium_logging::IdentityKind::RuntimeOwner,
                            None,
                            &writer_events.producer.owner_key(),
                        )
                        .expect("bounded owner");
                    if let Some(id) = command.get("id").and_then(Value::as_str).and_then(|id| {
                        logger.reference(
                            octarium_logging::IdentityKind::RpcRequest,
                            Some(&parent),
                            id,
                        )
                    }) {
                        context =
                            context.with_reference(octarium_logging::IdentityKind::RpcRequest, id);
                    }
                    context
                });
                let result = serde_json::to_vec(&command).and_then(|mut bytes| {
                    bytes.push(b'\n');
                    write_command(&mut stdin, &bytes, &writer_reaped).map_err(serde_json::Error::io)
                });
                if let (Some(logger), Some(context)) = (&writer_events.logger, &write_context) {
                    logger.emit(
                        if result.is_ok() {
                            &crate::instrumentation::COMMAND_WRITTEN
                        } else {
                            &crate::instrumentation::COMMAND_WRITE_FAILED
                        },
                        context,
                        |f| {
                            f.label("kind", safe_kind);
                            f.label("reason", if result.is_ok() { "none" } else { "io" });
                            f.unsigned(
                                "duration_ms",
                                write_started.elapsed().as_millis().min(u64::MAX as u128) as u64,
                            );
                        },
                    );
                }
                if let Err(error) = result {
                    let observation = writer_events
                        .producer
                        .observe(octarium_agent_protocol::ObservationOrigin::Synthetic);
                    observation.trace(
                        writer_events.logger.as_ref(),
                        &writer_session.0,
                        generation,
                        "created",
                        "received",
                        ("unknown", "unknown"),
                    );
                    let _ = writer_events.try_send(RuntimeEvent {
                        observation,
                        session_id: writer_session.clone(),
                        generation,
                        kind: RuntimeEventKind::Stderr(format!(
                            "failed to write Pi RPC command: {error}"
                        )),
                    });
                    break;
                }
            }
        });

        let stdout_reaped = Arc::clone(&reader_reaped);
        let stdout_session = session_id.clone();
        let stdout_events = events.clone();
        let stdout_dropped = Arc::clone(&dropped_output);
        let stdout_reader = thread::spawn(move || {
            let mut stdout = stdout;
            let mut buffer = [0_u8; 8192];
            let mut decoder = JsonlDecoder::default();
            loop {
                match stdout.read(&mut buffer) {
                    Ok(0) => break,
                    #[cfg(unix)]
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        if stdout_reaped.load(Ordering::Acquire)
                            && !stdout_events.protects_generation(&stdout_session, generation)
                        {
                            break;
                        }
                        thread::sleep(WORKER_POLL_INTERVAL);
                    }
                    Ok(read) => {
                        if image_records.load(Ordering::Acquire) {
                            decoder.permit_image_records();
                        }
                        let frames = decoder.push(&buffer[..read]);
                        let frame_count = frames.len();
                        for (index, frame) in frames.into_iter().enumerate() {
                            if let Some(logger) = &stdout_events.logger {
                                let invalid = match &frame {
                                    FrameResult::Malformed { .. } => Some("malformed"),
                                    FrameResult::Oversized => Some("oversized"),
                                    _ => None,
                                };
                                if let Some(kind) = invalid {
                                    let context = stdout_events.producer.context(
                                        logger,
                                        &stdout_session.0,
                                        generation,
                                    );
                                    let outcome = logger.emit(
                                        &crate::instrumentation::PROTOCOL_INVALID,
                                        &context,
                                        |f| {
                                            f.label("kind", kind);
                                            f.unsigned("count", 1);
                                            match &frame {
                                                FrameResult::Malformed { raw_bytes, .. } => {
                                                    f.unsigned("size_bytes", *raw_bytes as u64);
                                                }
                                                FrameResult::Oversized => {
                                                    f.unsigned(
                                                        "size_lower_bound_bytes",
                                                        decoder.max_record_bytes().saturating_add(1)
                                                            as u64,
                                                    );
                                                }
                                                _ => {}
                                            }
                                        },
                                    );
                                    #[cfg(test)]
                                    stdout_events.observe_emission(
                                        "runtime.protocol.invalid",
                                        context,
                                        outcome,
                                    );
                                    #[cfg(not(test))]
                                    let _ = outcome;
                                }
                            }
                            let kind = match frame {
                                FrameResult::Record(record) => RuntimeEventKind::Record(record),
                                FrameResult::Malformed { line, error, .. } => {
                                    RuntimeEventKind::MalformedRecord { line, error }
                                }
                                FrameResult::Oversized => RuntimeEventKind::Stderr(format!(
                                    "Pi RPC record exceeded the {} MiB limit",
                                    decoder.max_record_bytes() / (1024 * 1024)
                                )),
                            };
                            if !send_until_reaped(
                                &stdout_events,
                                &stdout_reaped,
                                RuntimeEvent {
                                    observation: stdout_events
                                        .producer
                                        .observe(octarium_agent_protocol::ObservationOrigin::Stdout),
                                    session_id: stdout_session.clone(),
                                    generation,
                                    kind,
                                },
                            ) {
                                if stdout_events.protects_generation(&stdout_session, generation) {
                                    // A dropped non-response must not discard a
                                    // following response in this decoded chunk.
                                    // Protected responses themselves backpressure.
                                    stdout_dropped.fetch_add(1, Ordering::Relaxed);
                                    continue;
                                }
                                stdout_dropped.fetch_add(
                                    frame_count - index + count_decoder_tail(&mut decoder),
                                    Ordering::Relaxed,
                                );
                                return;
                            }
                        }
                    }
                    Err(error) => {
                        if !send_until_reaped(
                            &stdout_events,
                            &stdout_reaped,
                            RuntimeEvent {
                                observation: stdout_events
                                    .producer
                                    .observe(octarium_agent_protocol::ObservationOrigin::Stdout),
                                session_id: stdout_session.clone(),
                                generation,
                                kind: RuntimeEventKind::Stderr(format!(
                                    "failed to read Pi RPC stdout: {error}"
                                )),
                            },
                        ) {
                            stdout_dropped.fetch_add(1, Ordering::Relaxed);
                        }
                        break;
                    }
                }
            }
            // Only a valid JSON value may become an event without its final
            // LF. Invalid/partial input is accounted for, never synthesized
            // into a malformed protocol frame.
            let tail_size = decoder.buffered_bytes();
            if let Some(frame) = decoder.push(b"\n").pop() {
                let delivered = match frame {
                    FrameResult::Record(record) => send_until_reaped(
                        &stdout_events,
                        &stdout_reaped,
                        RuntimeEvent {
                            observation: stdout_events
                                .producer
                                .observe(octarium_agent_protocol::ObservationOrigin::Stdout),
                            session_id: stdout_session,
                            generation,
                            kind: RuntimeEventKind::Record(record),
                        },
                    ),
                    FrameResult::Malformed { .. } | FrameResult::Oversized => {
                        if let Some(logger) = &stdout_events.logger {
                            let context = stdout_events.producer.context(
                                logger,
                                &stdout_session.0,
                                generation,
                            );
                            let outcome = logger.emit(
                                &crate::instrumentation::PROTOCOL_INVALID,
                                &context,
                                |f| {
                                    f.label("kind", "unterminated");
                                    f.unsigned("count", 1);
                                    f.unsigned("size_bytes", tail_size as u64);
                                },
                            );
                            #[cfg(test)]
                            stdout_events.observe_emission(
                                "runtime.protocol.invalid",
                                context,
                                outcome,
                            );
                            #[cfg(not(test))]
                            let _ = outcome;
                        }
                        false
                    }
                };
                if !delivered {
                    stdout_dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
        });

        let stderr_reaped = Arc::clone(&reader_reaped);
        let stderr_session = session_id.clone();
        let stderr_events = events.clone();
        let stderr_dropped = Arc::clone(&dropped_output);
        let stderr_reader = thread::spawn(move || {
            let mut stderr = stderr;
            let mut buffer = [0_u8; 8192];
            let mut partial = Vec::new();
            loop {
                match stderr.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(n) => {
                        for (index, &byte) in buffer[..n].iter().enumerate() {
                            if byte == b'\n' {
                                let line = String::from_utf8_lossy(&partial)
                                    .trim_end_matches('\r')
                                    .to_owned();
                                partial.clear();
                                if !send_until_reaped(
                                    &stderr_events,
                                    &stderr_reaped,
                                    RuntimeEvent {
                                        observation: stderr_events.producer.observe(
                                            octarium_agent_protocol::ObservationOrigin::Synthetic,
                                        ),
                                        session_id: stderr_session.clone(),
                                        generation,
                                        kind: RuntimeEventKind::Stderr(line),
                                    },
                                ) {
                                    let remaining = count_stderr_records(&buffer[index + 1..n]);
                                    stderr_dropped.fetch_add(1 + remaining, Ordering::Relaxed);
                                    return;
                                }
                            } else {
                                partial.push(byte);
                            }
                        }
                    }
                    #[cfg(unix)]
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        if stderr_reaped.load(Ordering::Acquire) {
                            if !partial.is_empty() {
                                let line = String::from_utf8_lossy(&partial).to_string();
                                if !send_until_reaped(
                                    &stderr_events,
                                    &stderr_reaped,
                                    RuntimeEvent {
                                        observation: stderr_events.producer.observe(
                                            octarium_agent_protocol::ObservationOrigin::Synthetic,
                                        ),
                                        session_id: stderr_session.clone(),
                                        generation,
                                        kind: RuntimeEventKind::Stderr(line),
                                    },
                                ) {
                                    stderr_dropped.fetch_add(1, Ordering::Relaxed);
                                }
                                partial.clear();
                            }
                            break;
                        }
                        thread::sleep(WORKER_POLL_INTERVAL);
                    }
                    Err(error) => {
                        partial.extend_from_slice(
                            format!("failed to read Pi RPC stderr: {error}").as_bytes(),
                        );
                        break;
                    }
                }
            }
            if !partial.is_empty()
                && !send_until_reaped(
                    &stderr_events,
                    &stderr_reaped,
                    RuntimeEvent {
                        observation: stderr_events
                            .producer
                            .observe(octarium_agent_protocol::ObservationOrigin::Synthetic),
                        session_id: stderr_session,
                        generation,
                        kind: RuntimeEventKind::Stderr(
                            String::from_utf8_lossy(&partial).to_string(),
                        ),
                    },
                )
            {
                stderr_dropped.fetch_add(1, Ordering::Relaxed);
            }
        });

        let (control_tx, control_rx) = mpsc::channel::<ProcessControl>();
        let (done_tx, done_rx) = mpsc::channel::<ExitReport>();
        let reaped = Arc::new(AtomicBool::new(false));
        let worker_reaped = Arc::clone(&reaped);
        let worker_reader_reaped = Arc::clone(&reader_reaped);
        let process_logger = events.logger.clone();
        let worker_events = events.clone();
        let process_context = process_logger
            .as_ref()
            .map(|logger| events.producer.context(logger, &session_id.0, generation));
        let worker = thread::spawn(move || {
            let _liveness_bridge = liveness_bridge;
            let report = run_process_worker(&mut child, &control_rx);
            if let (Some(logger), Some(context)) = (&process_logger, &process_context) {
                logger.emit(&crate::instrumentation::PROCESS_EXITED, context, |f| {
                    f.boolean("forced", matches!(report, ExitReport::Killed { .. }));
                    f.boolean("has_exit_code", report.code().is_some());
                    if let Some(code) = report.code() {
                        f.unsigned("exit_code_magnitude", code.unsigned_abs() as u64);
                        f.boolean("exit_code_negative", code < 0);
                    }
                });
            }
            // The process owner and stop result cannot wait for the UI queue.
            let _ = done_tx.send(report);
            worker_reaped.store(true, Ordering::Release);
            worker_reader_reaped.store(true, Ordering::Release);
            // A reader may be parked on a full queue; reaping releases it so the
            // abort predicate can abandon undeliverable output.
            worker_events.wake_producers();
        });

        self.completions.remove(&session_id);
        self.runtimes.insert(
            session_id,
            RuntimeHandle {
                generation,
                events,
                command_tx,
                command_capacity: CHANNEL_CAPACITY,
                control_tx,
                worker: RuntimeWorker {
                    done_rx,
                    report: None,
                    reaped,
                    dropped_output,
                    handle: Some(worker),
                    readers: vec![stdout_reader, stderr_reader],
                    writer: Some(writer),
                },
            },
        );
        Ok(generation)
    }

    /// Send one command through the session's bounded queue without blocking.
    ///
    /// The pending request is registered only after the command reaches the
    /// process worker, so a full or disconnected queue cannot leave a phantom
    /// request behind.
    pub fn send_command(
        &mut self,
        session_id: &SessionId,
        mut command: Value,
    ) -> std::result::Result<String, RuntimeCommandError> {
        let kind = command
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_owned();
        let id = format!("gui-{}", self.next_request_id);
        self.next_request_id += 1;
        let Some(object) = command.as_object_mut() else {
            let events = self.session_events(session_id);
            if let Some(logger) = &events.logger {
                logger.emit(
                    &crate::instrumentation::COMMAND_REJECTED,
                    &events.producer.context(
                        logger,
                        &session_id.0,
                        match self.status(session_id) {
                            RuntimeStatus::Running { generation }
                            | RuntimeStatus::Stopping { generation } => generation,
                            RuntimeStatus::NotRunning => 0,
                        },
                    ),
                    |f| {
                        f.label("kind", "unknown");
                        f.label("reason", "invalid");
                    },
                );
            }
            return Err(RuntimeCommandError::InvalidCommand);
        };
        object
            .entry("id")
            .or_insert_with(|| Value::String(id.clone()));
        let actual_id = object
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or(&id)
            .to_owned();

        let admission = self.deliver(session_id, command);
        let events = self.session_events(session_id);
        if let Some(logger) = &events.logger {
            let generation = match self.status(session_id) {
                RuntimeStatus::Running { generation } | RuntimeStatus::Stopping { generation } => {
                    generation
                }
                RuntimeStatus::NotRunning => 0,
            };
            let mut context = events.producer.context(logger, &session_id.0, generation);
            let parent = logger
                .reference(
                    octarium_logging::IdentityKind::RuntimeOwner,
                    None,
                    &events.producer.owner_key(),
                )
                .expect("bounded owner");
            if let Some(id) = logger.reference(
                octarium_logging::IdentityKind::RpcRequest,
                Some(&parent),
                &actual_id,
            ) {
                context = context.with_reference(octarium_logging::IdentityKind::RpcRequest, id);
            }
            logger.emit(
                if admission.is_ok() {
                    &crate::instrumentation::COMMAND_ADMITTED
                } else {
                    &crate::instrumentation::COMMAND_REJECTED
                },
                &context,
                |f| {
                    f.label("kind", crate::instrumentation::command_kind(&kind));
                    f.label(
                        "reason",
                        match &admission {
                            Ok(()) => "none",
                            Err(RuntimeCommandError::NotRunning { .. }) => "not_running",
                            Err(RuntimeCommandError::Backpressure { .. }) => "backpressure",
                            Err(RuntimeCommandError::Disconnected { .. }) => "disconnected",
                            Err(RuntimeCommandError::Stopping { .. }) => "stopping",
                            Err(RuntimeCommandError::InvalidCommand) => "invalid",
                        },
                    );
                },
            );
        }
        admission?;
        self.pending
            .insert((session_id.clone(), actual_id.clone()), kind);
        Ok(actual_id)
    }

    /// Hand one already-built command to the process worker without registering
    /// a pending request. Used by fire-and-forget responses.
    fn deliver(
        &self,
        session_id: &SessionId,
        command: Value,
    ) -> std::result::Result<(), RuntimeCommandError> {
        let runtime = self.runtimes.get(session_id).ok_or_else(|| {
            if self.stopping.contains_key(session_id) {
                RuntimeCommandError::Stopping {
                    session_id: session_id.clone(),
                }
            } else {
                RuntimeCommandError::NotRunning {
                    session_id: session_id.clone(),
                }
            }
        })?;
        if runtime.worker.reaped.load(Ordering::Acquire) {
            return Err(RuntimeCommandError::Stopping {
                session_id: session_id.clone(),
            });
        }
        match runtime.command_tx.try_send(command) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err(RuntimeCommandError::Backpressure {
                session_id: session_id.clone(),
                capacity: runtime.command_capacity,
            }),
            Err(TrySendError::Disconnected(_)) => Err(RuntimeCommandError::Disconnected {
                session_id: session_id.clone(),
            }),
        }
    }

    /// Deliver an extension reply without registering an ordinary pending request.
    pub fn extension_response_typed(
        &mut self,
        session_id: &SessionId,
        response: crate::protocol::ExtensionUiResponse,
    ) -> Result<()> {
        self.deliver(session_id, serde_json::to_value(response)?)
            .map_err(anyhow::Error::from)
    }

    /// Release a session runtime without blocking the caller.
    ///
    /// The command sender closes, but queued writes may delay stdin EOF. The
    /// worker enforces a graceful deadline and retains process ownership until
    /// confirmed exit; start rejects this session while it remains reserved.
    /// Events from the released generation are dropped by [`Self::poll`].
    pub fn release(&mut self, session_id: &SessionId) {
        self.retire_exited(session_id);
        if let Some(handle) = self.stopping.get_mut(session_id) {
            handle.deliver_exit = false;
        }
        if let Some(handle) = self.runtimes.remove(session_id) {
            if let Some(logger) = &handle.events.logger {
                logger.emit(
                    &crate::instrumentation::STOP_REQUESTED,
                    &handle
                        .events
                        .producer
                        .context(logger, &session_id.0, handle.generation),
                    |f| {
                        f.label("origin", "release");
                        f.unsigned("grace_ms", GRACEFUL_STOP_TIMEOUT.as_millis() as u64);
                    },
                );
            }
            let _ = handle.control_tx.send(ProcessControl::Stop {
                kill_after: GRACEFUL_STOP_TIMEOUT,
            });
            // The reservation outlives the sender. Buffered commands may still
            // be draining, so dropping it does not synchronously close stdin.
            self.stopping.insert(session_id.clone(), handle.into());
        }
        self.pending.retain(|(id, _), _| id != session_id);
        self.completions.remove(session_id);
        self.reap_stopping();
    }

    fn reap_stopping(&mut self) {
        let mut completed = Vec::new();
        self.stopping.retain(|session_id, handle| {
            // is_finished is a nonblocking check. A reader held by the full
            // event queue keeps this slot reserved until poll frees capacity.
            // Joining that reader here without this check could hang forever.
            if handle.worker.finished_without_consuming() && handle.worker.io_finished() {
                let report = handle.worker.take_report();
                handle.worker.join();
                let dropped = handle.worker.dropped_output.load(Ordering::Acquire);
                if dropped > 0
                    && let Some(logger) = &handle.events.logger { logger.emit(&crate::instrumentation::OUTPUT_TRUNCATED, &handle.events.producer.context(logger, &session_id.0, handle.generation), |f| { f.unsigned("dropped_count", dropped as u64); f.label("phase", "reap"); }); }
                if dropped > 0 && handle.deliver_exit {
                    completed.push(RuntimeEvent {
                        observation: handle.events.producer.observe(octarium_agent_protocol::ObservationOrigin::Supervisor),
session_id: session_id.clone(),
                        generation: handle.generation,
                        kind: RuntimeEventKind::Stderr(format!(
                            "Pi RPC output truncated after process exit: at least {dropped} already-read records or diagnostics could not be delivered (event queue full or unterminated stdout; includes buffered stdout tails)"
                        )),
                    });
                }
                if handle.deliver_exit
                    && let Some(report) = report
                {
                    completed.push(RuntimeEvent {
                        observation: handle.events.producer.observe(octarium_agent_protocol::ObservationOrigin::Supervisor),
session_id: session_id.clone(),
                        generation: handle.generation,
                        kind: RuntimeEventKind::Exited {
                            code: report.code(),
                        },
                    });
                }
                return false;
            }
            true
        });
        for event in completed {
            event.observation.trace(
                self.event_tx.logger.as_ref(),
                &event.session_id.0,
                event.generation,
                "created",
                "received",
                ("unknown", "unknown"),
            );
            self.completions
                .entry(event.session_id.clone())
                .or_default()
                .push(event);
        }
    }

    fn retire_exited(&mut self, session_id: &SessionId) {
        if self.runtimes.get(session_id).is_some_and(|handle| {
            handle.worker.reaped.load(Ordering::Acquire) && handle.worker.io_finished()
        }) {
            let handle = self.runtimes.remove(session_id).expect("checked above");
            let mut stopping: StoppingRuntime = handle.into();
            stopping.deliver_exit = true;
            self.stopping.insert(session_id.clone(), stopping);
            self.pending.retain(|(id, _), _| id != session_id);
        }
    }

    /// Stop one session runtime deterministically within a bounded window.
    ///
    /// Closes the command queue, waits for confirmed exit, and forces a kill
    /// when the graceful window lapses. Buffered writes can delay stdin EOF.
    /// Blocking: call it from a teardown worker or the close coordinator, never
    /// from a rendered frame. A runtime already [`Self::release`]d remains reserved;
    /// stop can wait for and escalate its shutdown.
    pub fn stop(&mut self, session_id: &SessionId, timeout: Duration) -> RuntimeStopOutcome {
        let timeout = timeout.min(MAX_KILL_AFTER);
        if let Some(handle) = self.stopping.get_mut(session_id) {
            handle.deliver_exit = false;
        }
        if let Some(handle) = self.runtimes.remove(session_id) {
            if let Some(logger) = &handle.events.logger {
                logger.emit(
                    &crate::instrumentation::STOP_REQUESTED,
                    &handle
                        .events
                        .producer
                        .context(logger, &session_id.0, handle.generation),
                    |f| {
                        f.label("origin", "explicit_stop");
                        f.unsigned("grace_ms", timeout.as_millis() as u64);
                    },
                );
            }
            // Dropping the sender does not synchronously close stdin: buffered
            // commands can keep the writer (and stdin) alive or block in write.
            let _ = handle.control_tx.send(ProcessControl::Stop {
                kill_after: timeout,
            });
            self.stopping.insert(session_id.clone(), handle.into());
        } else if !self.stopping.contains_key(session_id) {
            return RuntimeStopOutcome::NotRunning {
                session_id: session_id.clone(),
            };
        }
        self.pending.retain(|(id, _), _| id != session_id);

        let handle = self.stopping.get_mut(session_id).expect("reserved above");
        let generation = handle.generation;
        let mut report = handle
            .worker
            .wait(timeout.saturating_add(FORCED_STOP_TIMEOUT));
        if report.is_none() {
            let _ = handle.control_tx.send(ProcessControl::Kill);
            report = handle.worker.wait(FORCED_STOP_TIMEOUT);
        }
        if let Some(report) = report {
            // The child is reaped; I/O may still be delivering to a full queue.
            let drain_deadline = Instant::now() + FORCED_STOP_TIMEOUT;
            while !self.stopping[session_id].worker.io_finished() && Instant::now() < drain_deadline
            {
                thread::sleep(WORKER_POLL_INTERVAL);
            }
            if self.stopping[session_id].worker.io_finished() {
                let mut handle = self.stopping.remove(session_id).expect("reserved above");
                handle.worker.join();
            }
            match report {
                ExitReport::Exited { code } => RuntimeStopOutcome::Stopped {
                    session_id: session_id.clone(),
                    generation,
                    code,
                },
                ExitReport::Killed { code } => RuntimeStopOutcome::Forced {
                    session_id: session_id.clone(),
                    generation,
                    code,
                },
            }
        } else {
            // The background owner continues kill/reap attempts; start is
            // rejected until it confirms exit.
            RuntimeStopOutcome::TimedOut {
                session_id: session_id.clone(),
                generation,
            }
        }
    }

    /// Drain queued runtime events, keeping live events and eligible natural exits.
    /// A full queue may keep a reaped generation reserved until its reader
    /// delivers already-read records. Polling makes space; records are not
    /// discarded just to allow a restart. With no poll, start returns Stopping
    /// without blocking or spawning another generation. The supervisor's
    /// MAX_RUNTIME_SLOTS limit caps such reservations across sessions.
    pub fn poll(&mut self) -> Vec<RuntimeEvent> {
        self.reap_stopping();
        let joined_before_drain: Vec<_> = self
            .queue_response_custody
            .keys()
            .filter(|(id, generation)| {
                self.runtimes
                    .get(id)
                    .is_none_or(|h| h.generation != *generation)
                    && self
                        .stopping
                        .get(id)
                        .is_none_or(|h| h.generation != *generation)
            })
            .cloned()
            .collect();
        let mut events = Vec::new();
        while let Some(event) = self
            .deferred_events
            .pop_front()
            .or_else(|| self.event_rx.try_recv().ok())
        {
            let current_generation = self
                .runtimes
                .get(&event.session_id)
                .map(|runtime| runtime.generation);
            let is_exit = matches!(event.kind, RuntimeEventKind::Exited { .. });
            let protected_response = self
                .queue_response_custody
                .contains_key(&(event.session_id.clone(), event.generation))
                && matches!(
                    &event.kind,
                    RuntimeEventKind::Record(DecodedRecord::Response(_))
                );
            if current_generation != Some(event.generation) && !protected_response {
                event.observation.trace(
                    self.event_tx.logger.as_ref(),
                    &event.session_id.0,
                    event.generation,
                    "supervisor",
                    "rejected",
                    ("unknown", "unknown"),
                );
                continue;
            }

            if let RuntimeEventKind::Record(DecodedRecord::Response(response)) = &event.kind
                && let Some(id) = &response.id
            {
                self.pending.remove(&(event.session_id.clone(), id.clone()));
            }
            if is_exit {
                self.pending.retain(|(id, _), _| id != &event.session_id);
            }
            events.push(event);
        }
        let exited: Vec<_> = self
            .runtimes
            .iter()
            .filter(|(_, handle)| {
                handle.worker.finished_without_consuming() && handle.worker.io_finished()
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in exited {
            self.retire_exited(&id);
        }
        events.extend(self.completions.drain().flat_map(|(_, events)| events));
        // The receive loop above is the barrier. Generations joined by the
        // following reap must wait for a later poll; their last buffered record
        // may have been enqueued after the receive loop ended.
        for key in joined_before_drain {
            if let Some(drained) = self.queue_response_custody.get_mut(&key) {
                *drained = true;
            }
        }
        self.reap_stopping();
        events.extend(self.completions.drain().flat_map(|(_, events)| events));
        events
    }

    pub fn pending_command(&self, session_id: &SessionId, id: &str) -> Option<&str> {
        self.pending
            .get(&(session_id.clone(), id.to_owned()))
            .map(String::as_str)
    }
}

impl octarium_agent_protocol::QueueCustody for RuntimeSupervisor {
    fn reserve(&mut self, id: &SessionId, generation: u64) -> bool {
        let key = (id.clone(), generation);
        if self.queue_response_custody.contains_key(&key) {
            let mut pins = self
                .event_tx
                .queue_response_pins
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let count = pins.entry(key).or_default();
            let Some(next) = count.checked_add(1) else {
                return false;
            };
            *count = next;
            return true;
        }
        if self.queue_response_custody.len() >= MAX_RUNTIME_SLOTS
            || self
                .runtimes
                .get(id)
                .is_none_or(|h| h.generation != generation)
        {
            return false;
        }
        self.event_tx
            .queue_response_pins
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(key.clone(), 1);
        self.queue_response_custody.insert(key, false);
        true
    }

    fn drained(&mut self, id: &SessionId, generation: u64) -> bool {
        self.queue_response_custody.get(&(id.clone(), generation)) == Some(&true)
    }

    fn release(&mut self, id: &SessionId, generation: u64) {
        let key = (id.clone(), generation);
        let mut pins = self
            .event_tx
            .queue_response_pins
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(count) = pins.get_mut(&key) {
            *count -= 1;
            if *count == 0 {
                pins.remove(&key);
                self.queue_response_custody.remove(&key);
            }
        }
    }
}

impl Drop for RuntimeSupervisor {
    fn drop(&mut self) {
        // Whole service lifetime end only. This atomic never settles a queue
        // operation and is unrelated to dropping an observer or tab. It lets
        // inherited idle pipes leave without a blocking destructor/join.
        self.event_tx
            .producer_owner_alive
            .store(false, Ordering::Release);
        // Release any producer parked on a full queue so its reader thread can
        // finish instead of waiting for a consumer that no longer exists.
        self.event_rx.close();
    }
}

trait ProcessObservation {
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>>;
    fn kill(&mut self) -> io::Result<()>;
}

impl ProcessObservation for Child {
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        Child::try_wait(self)
    }

    fn kill(&mut self) -> io::Result<()> {
        Child::kill(self)
    }
}

/// Own the child process: detect exit, honor a graceful stop, and force a kill
/// once the graceful window lapses.
fn run_process_worker(
    child: &mut impl ProcessObservation,
    control_rx: &Receiver<ProcessControl>,
) -> ExitReport {
    let mut graceful_deadline: Option<Instant> = None;
    let mut control_disconnected = false;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return ExitReport::Exited {
                    code: status.code(),
                };
            }
            Ok(None) => {}
            Err(_) => {
                // Observation failed, not exit. Keep the child owned and retry
                // termination; never report an unconfirmed successful exit.
                return kill_now(child);
            }
        }

        if graceful_deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return kill_now(child);
        }

        let wait = if control_disconnected {
            WORKER_POLL_INTERVAL
        } else {
            graceful_deadline
                .map(|deadline| {
                    deadline
                        .saturating_duration_since(Instant::now())
                        .min(WORKER_POLL_INTERVAL)
                })
                .unwrap_or(WORKER_POLL_INTERVAL)
        };

        match control_rx.recv_timeout(wait) {
            Ok(ProcessControl::Stop { kill_after }) => {
                graceful_deadline = Some(Instant::now() + kill_after.min(MAX_KILL_AFTER));
            }
            Ok(ProcessControl::Kill) => return kill_now(child),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                // The supervisor is gone and never asked for a stop, but a
                // dropped runtime still must not leak a child process.
                control_disconnected = true;
                graceful_deadline.get_or_insert_with(|| Instant::now() + GRACEFUL_STOP_TIMEOUT);
            }
        }
    }
}

fn kill_now(child: &mut impl ProcessObservation) -> ExitReport {
    loop {
        // A failed kill can mean the child just exited, or an OS error. Only
        // try_wait confirms exit; do not block indefinitely in child.wait().
        let _ = child.kill();
        match child.try_wait() {
            Ok(Some(status)) => {
                return ExitReport::Killed {
                    code: status.code(),
                };
            }
            Ok(None) | Err(_) => thread::sleep(WORKER_POLL_INTERVAL),
        }
    }
}

#[cfg(test)]
mod tests;
