use super::lifecycle::{RuntimeStartError, RuntimeStatus, RuntimeStopOutcome};
use super::liveness_bridge::LivenessBridge;
use super::transport::{
    count_decoder_tail, count_stderr_records, send_until_reaped, set_nonblocking, write_command,
};
use std::collections::HashMap;
use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use serde_json::{Value, json};

use crate::domain::SessionId;
use crate::pi::protocol::{DecodedRecord, FrameResult, JsonlDecoder};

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
    sender: SyncSender<RuntimeEvent>,
    wake: Arc<Mutex<Option<EventReadyWake>>>,
    queue_response_pins: Arc<Mutex<HashMap<(SessionId, u64), usize>>>,
    producer_owner_alive: Arc<AtomicBool>,
}

impl fmt::Debug for EventSender {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventSender").finish_non_exhaustive()
    }
}

impl EventSender {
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
        self.sender.send(event).map_err(Box::new)?;
        self.notify();
        Ok(())
    }

    pub(super) fn try_send(
        &self,
        event: RuntimeEvent,
    ) -> std::result::Result<(), Box<TrySendError<RuntimeEvent>>> {
        self.sender.try_send(event).map_err(Box::new)?;
        self.notify();
        Ok(())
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
    command_tx: SyncSender<Value>,
    command_capacity: usize,
    control_tx: Sender<ProcessControl>,
    worker: RuntimeWorker,
}

#[derive(Debug)]
struct StoppingRuntime {
    generation: u64,
    /// True only when a naturally exited generation still owes Exited delivery.
    deliver_exit: bool,
    control_tx: Sender<ProcessControl>,
    worker: RuntimeWorker,
}

impl From<RuntimeHandle> for StoppingRuntime {
    fn from(handle: RuntimeHandle) -> Self {
        let RuntimeHandle {
            generation,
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
    liveness_bridge: Option<Arc<LivenessBridge>>,
    runtimes: HashMap<SessionId, RuntimeHandle>,
    /// Reservations for processes not yet reaped OR whose readers have not
    /// finished delivering records. No-poll callers receive Stopping on restart
    /// rather than accumulating I/O threads or losing already-read records.
    /// MAX_RUNTIME_SLOTS bounds outstanding reservations across sessions.
    stopping: HashMap<SessionId, StoppingRuntime>,
    generations: HashMap<SessionId, u64>,
    pending: HashMap<(SessionId, String), String>,
    next_request_id: u64,
    event_tx: EventSender,
    event_rx: Receiver<RuntimeEvent>,
    /// At most two undelivered events per session: an optional truncation
    /// diagnostic followed by Exited. A replacement supersedes its old events;
    /// other sessions retain theirs until poll/release. MAX_RUNTIME_SLOTS caps
    /// the number of sessions and outstanding I/O threads.
    completions: HashMap<SessionId, Vec<RuntimeEvent>>,
    /// Reserved before destructive effects. A true barrier is written only by
    /// poll after actual reader/writer join and draining their shared receiver.
    queue_response_custody: HashMap<(SessionId, u64), bool>,
}

impl RuntimeSupervisor {
    pub fn new(pi_path: impl Into<PathBuf>) -> Self {
        let (event_tx, event_rx) = mpsc::sync_channel(CHANNEL_CAPACITY);
        Self {
            pi_path: pi_path.into(),
            shared_runtime: false,
            liveness_bridge: None,
            runtimes: HashMap::new(),
            stopping: HashMap::new(),
            generations: HashMap::new(),
            pending: HashMap::new(),
            next_request_id: 1,
            event_tx: EventSender {
                producer_owner_alive: Arc::new(AtomicBool::new(true)),
                queue_response_pins: Default::default(),
                sender: event_tx,
                wake: Arc::new(Mutex::new(None)),
            },
            event_rx,
            completions: HashMap::new(),
            queue_response_custody: HashMap::new(),
        }
    }

    /// Production construction remains lazy until actual prompt startup.
    pub fn with_shared_runtime() -> Self {
        let mut supervisor = Self::new("pi");
        supervisor.shared_runtime = true;
        supervisor
    }

    pub fn default_pi_path() -> PathBuf {
        std::env::var_os("MINIPI_PI_PATH")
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

    pub fn start_selected(
        &mut self,
        session_id: SessionId,
        workspace: &Path,
        session_root: &Path,
        session_file: Option<&Path>,
        selection: &crate::pi::history::saved::RecordedSelection,
    ) -> Result<u64> {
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
            if actual != session_id {
                anyhow::bail!(
                    "Pi session file identity {actual} does not match requested session {session_id}"
                );
            }
        }

        let generation = self.generations.get(&session_id).copied().unwrap_or(0) + 1;
        self.generations.insert(session_id.clone(), generation);

        if self.liveness_bridge.is_none() {
            self.liveness_bridge = Some(Arc::new(
                LivenessBridge::create().context("failed to prepare Pi session liveness")?,
            ));
        }
        let liveness_bridge = Arc::clone(self.liveness_bridge.as_ref().expect("prepared bridge"));
        let mut command = if self.shared_runtime {
            crate::runtime_resolution::shared()
                .map_err(anyhow::Error::msg)?
                .launch()
                .command()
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
        } else {
            command.arg("--session-id").arg(&session_id.0);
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

        let mut child = command.spawn().with_context(|| {
            format!(
                "failed to start Pi RPC from {}",
                self.pi_path.to_string_lossy()
            )
        })?;
        let stdin = child
            .stdin
            .take()
            .context("Pi RPC stdin was not available")?;
        let stdout = child
            .stdout
            .take()
            .context("Pi RPC stdout was not available")?;
        let stderr = child
            .stderr
            .take()
            .context("Pi RPC stderr was not available")?;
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
            let worker = thread::spawn(move || {
                let _liveness_bridge = liveness_bridge;
                let report = run_process_worker(&mut child, &control_rx);
                let _ = done_tx.send(report);
                worker_reaped.store(true, Ordering::Release);
            });
            let _ = control_tx.send(ProcessControl::Kill);
            self.stopping.insert(
                session_id,
                StoppingRuntime {
                    generation,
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
            return Err(error).context("failed to configure Pi RPC pipes");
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
        let writer_events = self.event_tx.clone();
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
                let result = serde_json::to_vec(&command).and_then(|mut bytes| {
                    bytes.push(b'\n');
                    write_command(&mut stdin, &bytes, &writer_reaped).map_err(serde_json::Error::io)
                });
                if let Err(error) = result {
                    let _ = writer_events.try_send(RuntimeEvent {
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
        let stdout_events = self.event_tx.clone();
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
                            let kind = match frame {
                                FrameResult::Record(record) => RuntimeEventKind::Record(record),
                                FrameResult::Malformed { line, error } => {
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
            if let Some(frame) = decoder.push(b"\n").pop() {
                let delivered = match frame {
                    FrameResult::Record(record) => send_until_reaped(
                        &stdout_events,
                        &stdout_reaped,
                        RuntimeEvent {
                            session_id: stdout_session,
                            generation,
                            kind: RuntimeEventKind::Record(record),
                        },
                    ),
                    FrameResult::Malformed { .. } | FrameResult::Oversized => false,
                };
                if !delivered {
                    stdout_dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
        });

        let stderr_reaped = Arc::clone(&reader_reaped);
        let stderr_session = session_id.clone();
        let stderr_events = self.event_tx.clone();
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
        let worker = thread::spawn(move || {
            let _liveness_bridge = liveness_bridge;
            let report = run_process_worker(&mut child, &control_rx);
            // The process owner and stop result cannot wait for the UI queue.
            let _ = done_tx.send(report);
            worker_reaped.store(true, Ordering::Release);
            worker_reader_reaped.store(true, Ordering::Release);
        });

        self.completions.remove(&session_id);
        self.runtimes.insert(
            session_id,
            RuntimeHandle {
                generation,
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

    /// Send one command with the standard anyhow error surface.
    ///
    /// The typed cause stays inspectable with `downcast_ref::<RuntimeCommandError>()`.
    pub fn send(&mut self, session_id: &SessionId, command: Value) -> Result<String> {
        self.send_command(session_id, command)
            .map_err(anyhow::Error::from)
    }

    /// Serialize a typed request before using the standard delivery and pending path.
    pub fn send_typed(
        &mut self,
        session_id: &SessionId,
        request: impl Into<crate::protocol::PiRequest>,
    ) -> Result<String> {
        let command = serde_json::to_value(request.into())?;
        self.send(session_id, command)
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
        let object = command
            .as_object_mut()
            .ok_or(RuntimeCommandError::InvalidCommand)?;
        object
            .entry("id")
            .or_insert_with(|| Value::String(id.clone()));
        let actual_id = object
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or(&id)
            .to_owned();

        self.deliver(session_id, command)?;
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

    pub fn prompt(
        &mut self,
        session_id: &SessionId,
        message: &str,
        behavior: Option<&str>,
    ) -> Result<String> {
        let mut command = json!({"type":"prompt", "message":message});
        if let Some(behavior) = behavior {
            command["streamingBehavior"] = Value::String(behavior.to_owned());
        }
        self.send(session_id, command)
    }

    pub fn extension_response(
        &mut self,
        session_id: &SessionId,
        request_id: &str,
        value: Value,
    ) -> Result<()> {
        let mut response = json!({"type":"extension_ui_response", "id":request_id});
        if let Some(object) = value.as_object() {
            for (key, value) in object {
                response[key] = value.clone();
            }
        }
        self.deliver(session_id, response)
            .map_err(anyhow::Error::from)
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
                if dropped > 0 && handle.deliver_exit {
                    completed.push(RuntimeEvent {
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
        while let Ok(event) = self.event_rx.try_recv() {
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

    pub fn reserve_queue_response_custody(&mut self, id: &SessionId, generation: u64) -> bool {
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

    pub fn queue_responses_drained(&self, id: &SessionId, generation: u64) -> bool {
        self.queue_response_custody.get(&(id.clone(), generation)) == Some(&true)
    }

    pub fn release_queue_response_custody(&mut self, id: &SessionId, generation: u64) {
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
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::mpsc::{self, Receiver, TryRecvError};
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};

    use super::{
        EventSender, ExitReport, FORCED_STOP_TIMEOUT, ProcessControl, RuntimeCommandError,
        RuntimeEvent, RuntimeEventKind, RuntimeHandle, RuntimeStopOutcome, RuntimeSupervisor,
        RuntimeWorker, count_stderr_records, send_until_reaped,
    };
    use crate::domain::SessionId;
    use crate::pi::process::lifecycle::RuntimeStopResult;
    use crate::pi::protocol::{DecodedRecord, RpcResponse};

    /// A runtime backed by a bounded command channel with no process behind it.
    fn channel_runtime(generation: u64, capacity: usize) -> (RuntimeHandle, Receiver<Value>) {
        let (command_tx, command_rx) = mpsc::sync_channel(capacity);
        let (control_tx, _control_rx) = mpsc::channel::<ProcessControl>();
        let (_done_tx, done_rx) = mpsc::channel::<ExitReport>();
        let handle = RuntimeHandle {
            generation,
            command_capacity: capacity,
            command_tx,
            control_tx,
            worker: RuntimeWorker {
                done_rx,
                report: None,
                reaped: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                dropped_output: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
                handle: None,
                readers: Vec::new(),
                writer: None,
            },
        };
        (handle, command_rx)
    }

    fn supervisor_with_runtime(
        generation: u64,
        capacity: usize,
    ) -> (RuntimeSupervisor, SessionId, Receiver<Value>) {
        let mut supervisor = RuntimeSupervisor::new("pi");
        let session = SessionId::new("a");
        let (handle, command_rx) = channel_runtime(generation, capacity);
        supervisor.runtimes.insert(session.clone(), handle);
        (supervisor, session, command_rx)
    }

    fn response_record(id: &str) -> RuntimeEventKind {
        RuntimeEventKind::Record(DecodedRecord::Response(RpcResponse {
            id: Some(id.to_owned()),
            command: Some("prompt".into()),
            success: true,
            data: None,
            error: None,
            raw: json!({"type":"response"}),
        }))
    }

    #[test]
    fn retained_old_response_crosses_replacement_only_after_actual_reader_delivery_and_join() {
        // Channel-backed producer control, not an OS-process/reap claim. IDs
        // still come from the production supervisor's transport admission.
        let (mut supervisor, session, old_commands) = supervisor_with_runtime(1, 2);
        assert!(supervisor.reserve_queue_response_custody(&session, 1));
        let request = supervisor
            .send_command(&session, json!({"type":"prompt","message":"old"}))
            .unwrap();
        old_commands.recv_timeout(Duration::from_secs(1)).unwrap();
        let old_event = RuntimeEvent {
            session_id: session.clone(),
            generation: 1,
            kind: response_record(&request),
        };
        let expected = old_event.clone();
        let producer = supervisor.event_tx.clone();
        let (release_tx, release_rx) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            release_rx.recv().unwrap();
            producer.try_send(old_event).unwrap();
        });
        let mut old = supervisor.runtimes.remove(&session).unwrap();
        old.worker.reaped.store(true, Ordering::Release);
        old.worker.readers.push(reader);
        old.worker.report = Some(ExitReport::Exited { code: Some(0) });
        supervisor.stopping.insert(session.clone(), old.into());
        let (replacement, replacement_commands) = channel_runtime(2, 2);
        supervisor.runtimes.insert(session.clone(), replacement);
        let replacement_request = supervisor
            .send_command(&session, json!({"type":"prompt","message":"new"}))
            .unwrap();
        replacement_commands
            .recv_timeout(Duration::from_secs(1))
            .unwrap();
        assert!(supervisor.poll().is_empty());
        assert!(!supervisor.queue_responses_drained(&session, 1));
        assert!(!supervisor.queue_responses_drained(&session, 2));
        release_tx.send(()).unwrap();
        let until = Instant::now() + Duration::from_secs(1);
        let mut observed = Vec::new();
        while !supervisor.queue_responses_drained(&session, 1) && Instant::now() < until {
            observed.extend(supervisor.poll());
            std::thread::yield_now();
        }
        assert_eq!(observed, vec![expected]);
        assert!(supervisor.queue_responses_drained(&session, 1));
        assert_eq!(
            supervisor.pending_command(&session, &replacement_request),
            Some("prompt")
        );
        assert!(supervisor.poll().is_empty());
        supervisor.release_queue_response_custody(&session, 1);
        assert!(!supervisor.queue_responses_drained(&session, 1));
    }

    #[test]
    fn protected_response_backpressures_a_full_queue_after_reap_without_a_side_queue() {
        let (mut supervisor, session, commands) = supervisor_with_runtime(1, 1);
        assert!(supervisor.reserve_queue_response_custody(&session, 1));
        assert!(supervisor.reserve_queue_response_custody(&session, 1));
        let request = supervisor
            .send_command(&session, json!({"type":"prompt","message":"owned"}))
            .unwrap();
        commands.recv_timeout(Duration::from_secs(1)).unwrap();
        while supervisor
            .event_tx
            .try_send(stderr_event(&session, 1, "full"))
            .is_ok()
        {}
        let sender = supervisor.event_tx.clone();
        let event = RuntimeEvent {
            session_id: session.clone(),
            generation: 1,
            kind: response_record(&request),
        };
        let expected = event.clone();
        let (started_tx, started_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            started_tx.send(()).unwrap();
            done_tx
                .send(send_until_reaped(&sender, &AtomicBool::new(true), event))
                .unwrap();
        });
        started_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(done_rx.try_recv(), Err(TryRecvError::Empty));
        supervisor.release_queue_response_custody(&session, 1);
        assert!(
            supervisor.event_tx.protects_generation(&session, 1),
            "second owner must retain the reader pin"
        );
        let mut observed = supervisor.poll();
        assert!(done_rx.recv_timeout(Duration::from_secs(1)).unwrap());
        reader.join().unwrap();
        observed.extend(supervisor.poll());
        assert_eq!(
            observed.iter().filter(|event| **event == expected).count(),
            1
        );
        assert!(
            !supervisor.queue_responses_drained(&session, 1),
            "a live runtime is not a join/drain barrier"
        );
        supervisor.release_queue_response_custody(&session, 1);
        assert!(!supervisor.event_tx.protects_generation(&session, 1));
    }

    fn stderr_event(session: &SessionId, generation: u64, line: &str) -> RuntimeEvent {
        RuntimeEvent {
            session_id: session.clone(),
            generation,
            kind: RuntimeEventKind::Stderr(line.to_owned()),
        }
    }

    fn coalescing_wake(supervisor: &mut RuntimeSupervisor) -> Receiver<()> {
        let (wake_tx, wake_rx) = mpsc::sync_channel(1);
        supervisor.set_event_ready_wake(Some(Arc::new(move || {
            let _ = wake_tx.try_send(());
        })));
        wake_rx
    }

    #[test]
    fn a_late_event_wakes_after_a_confirmed_empty_poll_without_a_new_request() {
        let (mut supervisor, session, _commands) = supervisor_with_runtime(1, 1);
        let wake_rx = coalescing_wake(&mut supervisor);
        assert!(supervisor.poll().is_empty());

        let producer = supervisor.event_tx.clone();
        let expected = stderr_event(&session, 1, "late");
        let producer_event = expected.clone();
        std::thread::spawn(move || producer.try_send(producer_event).unwrap())
            .join()
            .unwrap();
        wake_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(supervisor.poll(), vec![expected]);
    }

    #[test]
    fn callback_runs_only_after_the_event_is_receivable() {
        let session = SessionId::new("a");
        let (tx, rx) = mpsc::sync_channel(1);
        let rx = Arc::new(std::sync::Mutex::new(rx));
        let expected = stderr_event(&session, 1, "queued");
        let observed = expected.clone();
        let sender = EventSender {
            producer_owner_alive: Arc::new(AtomicBool::new(true)),
            queue_response_pins: Default::default(),
            sender: tx,
            wake: Arc::new(std::sync::Mutex::new(Some(Arc::new(move || {
                assert_eq!(rx.lock().unwrap().try_recv(), Ok(observed.clone()));
            })))),
        };
        sender.try_send(expected).unwrap();
    }

    #[test]
    fn every_successful_send_invokes_the_wake_but_a_capacity_one_receiver_coalesces() {
        let (mut supervisor, session, _commands) = supervisor_with_runtime(1, 1);
        let callback_count = Arc::new(AtomicUsize::new(0));
        let (wake_tx, wake_rx) = mpsc::sync_channel(1);
        let count = Arc::clone(&callback_count);
        supervisor.set_event_ready_wake(Some(Arc::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
            let _ = wake_tx.try_send(());
        })));
        supervisor
            .event_tx
            .send(stderr_event(&session, 1, "first"))
            .unwrap();
        supervisor
            .event_tx
            .try_send(stderr_event(&session, 1, "second"))
            .unwrap();
        assert_eq!(callback_count.load(Ordering::SeqCst), 2);
        assert_eq!(wake_rx.try_recv(), Ok(()));
        assert_eq!(wake_rx.try_recv(), Err(TryRecvError::Empty));
        assert_eq!(supervisor.poll().len(), 2);
    }

    #[test]
    fn failed_enqueue_does_not_wake_and_retry_wakes_only_after_delivery() {
        let (mut supervisor, session, _commands) = supervisor_with_runtime(1, 1);
        let wake_rx = coalescing_wake(&mut supervisor);
        for index in 0..super::CHANNEL_CAPACITY {
            supervisor
                .event_tx
                .try_send(stderr_event(&session, 1, &index.to_string()))
                .unwrap();
        }
        assert_eq!(wake_rx.try_recv(), Ok(()));
        assert_eq!(wake_rx.try_recv(), Err(TryRecvError::Empty));
        let unsent = match supervisor
            .event_tx
            .try_send(stderr_event(&session, 1, "retry"))
        {
            Err(error) => match *error {
                std::sync::mpsc::TrySendError::Full(event) => event,
                error => panic!("expected full queue, got {error:?}"),
            },
            result => panic!("expected full queue, got {result:?}"),
        };
        assert_eq!(wake_rx.try_recv(), Err(TryRecvError::Empty));
        let reaped = Arc::new(AtomicBool::new(false));
        let sender = supervisor.event_tx.clone();
        let reaped_for_reader = Arc::clone(&reaped);
        let reader =
            std::thread::spawn(move || send_until_reaped(&sender, &reaped_for_reader, unsent));
        assert_eq!(wake_rx.try_recv(), Err(TryRecvError::Empty));
        // A single freed slot permits the reader's retry; no other poll request
        // or maintenance tick is needed to notify this delivery.
        supervisor.event_rx.try_recv().unwrap();
        assert!(reader.join().unwrap());
        assert_eq!(wake_rx.recv_timeout(Duration::from_secs(1)), Ok(()));
        assert_eq!(wake_rx.try_recv(), Err(TryRecvError::Empty));
        reaped.store(true, Ordering::Release);
    }

    #[test]
    fn disconnected_sender_and_removed_or_replaced_wakes_are_safe() {
        let mut supervisor = RuntimeSupervisor::new("pi");
        let session = SessionId::new("a");
        let first = coalescing_wake(&mut supervisor);
        let producer = supervisor.event_tx.clone();
        supervisor.set_event_ready_wake(None);
        producer
            .try_send(stderr_event(&session, 1, "no wake"))
            .unwrap();
        assert_eq!(first.try_recv(), Err(TryRecvError::Disconnected));
        let second = coalescing_wake(&mut supervisor);
        producer
            .try_send(stderr_event(&session, 1, "new wake"))
            .unwrap();
        assert_eq!(second.try_recv(), Ok(()));
        assert_eq!(supervisor.poll().len(), 0); // No live generation.

        let (tx, rx) = mpsc::sync_channel(1);
        drop(rx);
        let disconnected = EventSender {
            producer_owner_alive: Arc::new(AtomicBool::new(true)),
            queue_response_pins: Default::default(),
            sender: tx,
            wake: Arc::clone(&supervisor.event_tx.wake),
        };
        assert!(
            disconnected
                .try_send(stderr_event(&session, 1, "dropped"))
                .is_err()
        );
        assert_eq!(second.try_recv(), Err(TryRecvError::Empty));
    }

    #[test]
    fn full_event_queue_counts_all_buffered_stderr_records_after_reap() {
        let supervisor = RuntimeSupervisor::new("pi");
        let sender = supervisor.event_tx.clone();
        let _receiver = &supervisor.event_rx;
        let session_id = SessionId::new("stderr-count");
        for index in 0..super::CHANNEL_CAPACITY {
            sender
                .try_send(stderr_event(&session_id, 1, &index.to_string()))
                .unwrap();
        }
        let reaped = std::sync::atomic::AtomicBool::new(true);
        let delivered = send_until_reaped(
            &sender,
            &reaped,
            RuntimeEvent {
                session_id,
                generation: 1,
                kind: RuntimeEventKind::Stderr("first".into()),
            },
        );
        assert!(!delivered);
        assert_eq!(1 + count_stderr_records(b"second\nthird\ntrailing"), 4);
        assert_eq!(count_stderr_records(b"second\nthird\n"), 2);
    }

    #[test]
    fn pending_commands_are_scoped_to_the_owning_session() {
        let mut supervisor = RuntimeSupervisor::new("pi");
        let a = SessionId::new("a");
        let b = SessionId::new("b");
        let (a_handle, a_rx) = channel_runtime(1, 2);
        let (b_handle, _b_rx) = channel_runtime(1, 2);
        supervisor.runtimes.insert(a.clone(), a_handle);
        supervisor.runtimes.insert(b.clone(), b_handle);

        let request_id = supervisor.prompt(&a, "hello", None).unwrap();
        assert_eq!(supervisor.pending_command(&a, &request_id), Some("prompt"));
        assert_eq!(supervisor.pending_command(&b, &request_id), None);
        let sent = a_rx.recv().unwrap();
        assert_eq!(sent["message"], "hello");
    }

    #[test]
    fn request_ids_stay_unique_across_sessions() {
        let mut supervisor = RuntimeSupervisor::new("pi");
        let a = SessionId::new("a");
        let b = SessionId::new("b");
        let (a_handle, a_rx) = channel_runtime(1, 2);
        let (b_handle, b_rx) = channel_runtime(1, 2);
        supervisor.runtimes.insert(a.clone(), a_handle);
        supervisor.runtimes.insert(b.clone(), b_handle);

        let a_id = supervisor.prompt(&a, "a", None).unwrap();
        let b_id = supervisor.prompt(&b, "b", None).unwrap();
        assert_ne!(a_id, b_id);
        assert_eq!(supervisor.pending_command(&a, &a_id), Some("prompt"));
        assert_eq!(supervisor.pending_command(&b, &a_id), None);
        assert_eq!(supervisor.pending_command(&b, &b_id), Some("prompt"));
        assert_eq!(a_rx.recv().unwrap()["id"], json!(a_id));
        assert_eq!(b_rx.recv().unwrap()["id"], json!(b_id));
    }

    #[test]
    fn typed_requests_preserve_ids_delivery_and_pending_semantics() {
        use crate::protocol::{PiCommand, PiRequest};
        let (mut supervisor, session, command_rx) = supervisor_with_runtime(1, 1);
        let id = supervisor
            .send_typed(&session, PiCommand::GetState)
            .unwrap();
        assert_eq!(id, "gui-1");
        assert_eq!(
            command_rx.recv().unwrap(),
            json!({"type":"get_state","id":"gui-1"})
        );
        assert_eq!(supervisor.pending_command(&session, &id), Some("get_state"));
        let request = PiRequest {
            id: Some("chosen".into()),
            command: PiCommand::Abort,
        };
        assert_eq!(supervisor.send_typed(&session, request).unwrap(), "chosen");
        let error = supervisor
            .send_typed(&session, PiCommand::ClearQueue)
            .unwrap_err();
        assert!(
            error
                .downcast_ref::<RuntimeCommandError>()
                .unwrap()
                .is_backpressure()
        );
        assert_eq!(supervisor.pending.len(), 2);
        assert_eq!(
            command_rx.recv().unwrap(),
            json!({"type":"abort","id":"chosen"})
        );
        assert_eq!(
            supervisor.pending_command(&session, "chosen"),
            Some("abort")
        );
        assert_eq!(
            supervisor
                .send_typed(&session, PiCommand::ClearQueue)
                .unwrap(),
            "gui-4"
        );
    }

    #[test]
    fn a_full_command_queue_reports_backpressure_without_registering_pending() {
        let (mut supervisor, session, command_rx) = supervisor_with_runtime(1, 1);

        let first = supervisor.prompt(&session, "first", None).unwrap();
        assert_eq!(supervisor.pending_command(&session, &first), Some("prompt"));
        assert_eq!(supervisor.pending.len(), 1);

        let error = supervisor
            .send_command(&session, json!({"type":"prompt","message":"second"}))
            .unwrap_err();
        assert!(error.is_backpressure());
        assert_eq!(
            error,
            RuntimeCommandError::Backpressure {
                session_id: session.clone(),
                capacity: 1,
            }
        );
        // The dropped command must not leave a phantom request behind.
        assert_eq!(supervisor.pending.len(), 1);

        assert_eq!(command_rx.recv().unwrap()["message"], "first");
        assert!(matches!(command_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn a_disconnected_command_queue_reports_disconnected_without_registering_pending() {
        let (mut supervisor, session, command_rx) = supervisor_with_runtime(1, 2);
        drop(command_rx);

        let error = supervisor
            .send_command(&session, json!({"type":"abort"}))
            .unwrap_err();
        assert!(error.is_disconnected());
        assert_eq!(error.session_id(), Some(&session));
        assert!(supervisor.pending.is_empty());

        // The anyhow surface keeps the typed cause inspectable for callers.
        let error = supervisor
            .send(&session, json!({"type":"abort"}))
            .unwrap_err();
        let typed = error.downcast_ref::<RuntimeCommandError>();
        assert!(typed.is_some_and(RuntimeCommandError::is_disconnected));
    }

    #[test]
    fn commands_for_unknown_sessions_report_not_running() {
        let mut supervisor = RuntimeSupervisor::new("pi");
        let session = SessionId::new("missing");

        let error = supervisor
            .send_command(&session, json!({"type":"abort"}))
            .unwrap_err();
        assert!(error.is_not_running());
        assert!(error.session_id().is_some_and(|id| id == &session));
        assert!(supervisor.pending.is_empty());
    }

    #[test]
    fn a_non_object_command_is_rejected_without_touching_the_queue() {
        let (mut supervisor, session, command_rx) = supervisor_with_runtime(1, 2);

        let error = supervisor
            .send_command(&session, json!("not-an-object"))
            .unwrap_err();
        assert_eq!(error, RuntimeCommandError::InvalidCommand);
        assert!(error.session_id().is_none());
        assert!(supervisor.pending.is_empty());
        assert!(matches!(command_rx.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn responses_resolve_pending_requests_for_the_live_generation_only() {
        let (mut supervisor, session, _command_rx) = supervisor_with_runtime(2, 2);
        let request_id = supervisor.prompt(&session, "hello", None).unwrap();

        supervisor
            .event_tx
            .send(RuntimeEvent {
                session_id: session.clone(),
                generation: 1,
                kind: response_record(&request_id),
            })
            .unwrap();
        assert!(supervisor.poll().is_empty());
        assert_eq!(
            supervisor.pending_command(&session, &request_id),
            Some("prompt")
        );

        supervisor
            .event_tx
            .send(RuntimeEvent {
                session_id: session.clone(),
                generation: 2,
                kind: response_record(&request_id),
            })
            .unwrap();
        assert_eq!(supervisor.poll().len(), 1);
        assert!(supervisor.pending.is_empty());
    }

    #[test]
    fn stale_generation_events_are_dropped() {
        let (mut supervisor, session, _command_rx) = supervisor_with_runtime(2, 1);
        let wake_rx = coalescing_wake(&mut supervisor);
        supervisor
            .event_tx
            .send(RuntimeEvent {
                session_id: session,
                generation: 1,
                kind: RuntimeEventKind::Exited { code: Some(1) },
            })
            .unwrap();
        assert_eq!(wake_rx.try_recv(), Ok(()));
        assert!(supervisor.poll().is_empty());
        assert_eq!(supervisor.runtimes.len(), 1);
    }

    #[test]
    fn releasing_a_session_clears_its_pending_requests() {
        let (mut supervisor, session, _command_rx) = supervisor_with_runtime(1, 1);
        supervisor.prompt(&session, "hello", None).unwrap();
        assert_eq!(supervisor.pending.len(), 1);

        supervisor.release(&session);
        assert!(!supervisor.is_running(&session));
        assert!(supervisor.pending.is_empty());
        assert_eq!(
            supervisor.stop(&session, Duration::from_millis(10)),
            RuntimeStopOutcome::TimedOut {
                session_id: session.clone(),
                generation: 1
            }
        );
        assert_eq!(
            supervisor
                .stop(&session, Duration::from_millis(10))
                .result(),
            RuntimeStopResult::TimedOut
        );
    }

    /// Fake Pi processes, so shutdown behavior is exercised against a real child.
    #[cfg(unix)]
    mod fake_process {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;
        use std::path::{Path, PathBuf};
        use std::time::{Duration, Instant};

        use crate::domain::SessionId;
        use crate::pi::process::RuntimeSupervisor;

        /// Script name inside the per-test temporary directory.
        const SCRIPT_NAME: &str = "fake-pi.sh";

        /// Marker the graceful fake leaves behind once it exits on its own.
        const MARKER_NAME: &str = "fake-pi-exited";
        const READY_NAME: &str = "fake-pi-ready";

        /// A fake Pi that drains stdin and reports the orderly shutdown.
        ///
        /// The path and the EOF drain use shell built-ins only, so nothing is
        /// spawned between the closed input and the exit marker. An external
        /// `cat` or `dirname` can be scheduled past the graceful window on a
        /// loaded machine, which forces a kill before the marker is written.
        pub fn graceful_script(directory: &Path) -> PathBuf {
            write_script(
                directory,
                "#!/bin/sh\ndir=${0%/*}\nprintf '%s' \"$$\" > \"$dir/fake-pi-pid\"\nprintf ready > \"$dir/fake-pi-ready\"\nwhile IFS= read -r line; do :; done\nprintf done > \"$dir/fake-pi-exited\"\n",
            )
        }

        /// First Pi exits while a descendant keeps the stream pipes open.
        /// Subsequent starts stay alive until the supervisor stops them.
        pub fn inherited_pipes_script(directory: &Path) -> PathBuf {
            write_script(
                directory,
                "#!/bin/sh\ndir=$(dirname \"$0\")\nif [ ! -f \"$dir/first-started\" ]; then\n  printf '%s' \"$$\" > \"$dir/first-pid\"\n  printf ready > \"$dir/first-started\"\n  sleep 2 &\n  printf '%s' \"$!\" > \"$dir/descendant-pid\"\n  exit 0\nfi\nprintf '%s' \"$$\" > \"$dir/replacement-pid\"\nexec sleep 30\n",
            )
        }

        /// Wait until the test fills the event queue, then produce a record.
        pub fn queued_record_script(directory: &Path) -> PathBuf {
            write_script(
                directory,
                "#!/bin/sh\ndir=$(dirname \"$0\")\nprintf ready > \"$dir/ready\"\nwhile [ ! -f \"$dir/continue\" ]; do sleep 0.01; done\nprintf '%s\\n' '{\"type\":\"response\",\"id\":\"queued-record\",\"command\":\"get_state\",\"success\":true}'\n",
            )
        }

        pub fn queued_stdout_script(
            directory: &Path,
            trailing_newline: bool,
            incomplete_tail: bool,
        ) -> PathBuf {
            let ending = if trailing_newline { "\\n" } else { "" };
            let tail = if incomplete_tail {
                "{\"type\":\"response\",\"id\":"
            } else {
                "{\"type\":\"response\",\"id\":\"last\",\"command\":\"get_state\",\"success\":true}"
            };
            write_script(
                directory,
                &format!(
                    "#!/bin/sh\ndir=${{0%/*}}\nprintf ready > \"$dir/ready\"\nwhile [ ! -f \"$dir/continue\" ]; do sleep 0.01; done\nprintf '%s\\n' '{{\"type\":\"response\",\"id\":\"first\",\"command\":\"get_state\",\"success\":true}}'\nprintf '%s{ending}' '{tail}'\n"
                ),
            )
        }

        /// Keep the streams idle until the test has observed an empty poll.
        pub fn delayed_record_script(directory: &Path) -> PathBuf {
            write_script(
                directory,
                "#!/bin/sh\ndir=${0%/*}\nprintf ready > \"$dir/ready\"\nwhile [ ! -f \"$dir/continue\" ]; do sleep 0.01; done\nprintf '%s\\n' '{\"type\":\"response\",\"id\":\"late-record\",\"command\":\"get_state\",\"success\":true}'\n",
            )
        }

        /// Every generation leaves a pipe holder that the test kills later.
        pub fn repeated_held_pipes_script(directory: &Path) -> PathBuf {
            write_script(
                directory,
                "#!/bin/sh\ndir=$(dirname \"$0\")\nsleep 120 &\nprintf '%s\\n' \"$!\" >> \"$dir/descendant-pids\"\nexit 0\n",
            )
        }

        /// Produce a partial stderr line across an idle nonblocking read.
        pub fn partial_stderr_script(directory: &Path) -> PathBuf {
            write_script(
                directory,
                "#!/bin/sh\ndir=$(dirname \"$0\")\nprintf 'first-' >&2\nwhile [ ! -f \"$dir/continue\" ]; do sleep 0.01; done\nprintf 'second\\nlast-part' >&2\n",
            )
        }

        /// Wait for the test to fill the event queue, then emit stderr records.
        pub fn queued_stderr_script(directory: &Path) -> PathBuf {
            write_script(
                directory,
                "#!/bin/sh\ndir=$(dirname \"$0\")\nprintf ready > \"$dir/fake-pi-ready\"\nwhile [ ! -f \"$dir/continue\" ]; do sleep 0.01; done\nprintf 'first\\nsecond\\nthird\\ntrailing' >&2\n",
            )
        }

        /// Exit immediately without a pipe-inheriting descendant.
        pub fn immediate_script(directory: &Path) -> PathBuf {
            write_script(directory, "#!/bin/sh\nexit 0\n")
        }

        /// Leave a descendant holding both pipes until the test releases it.
        pub fn held_pipes_script(directory: &Path) -> PathBuf {
            write_script(
                directory,
                "#!/bin/sh\ndir=$(dirname \"$0\")\nif [ ! -f \"$dir/first-started\" ]; then\n  sleep 120 &\n  printf '%s' \"$!\" > \"$dir/descendant-pid\"\n  printf ready > \"$dir/first-started\"\n  exit 0\nfi\nexec sleep 120\n",
            )
        }

        /// A fake Pi that never reads stdin and never exits on its own.
        pub fn stubborn_script(directory: &Path) -> PathBuf {
            write_script(
                directory,
                "#!/bin/sh\nprintf '%s' \"$$\" > \"$(dirname \"$0\")/fake-pi-pid\"\nexec sleep 30\n",
            )
        }

        pub fn pid(directory: &Path) -> u32 {
            let path = directory.join("fake-pi-pid");
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                if let Ok(pid) = fs::read_to_string(&path)
                    && let Ok(pid) = pid.parse()
                {
                    return pid;
                }
                assert!(
                    Instant::now() < deadline,
                    "fake process did not write its PID"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        pub fn alive(pid: u32) -> bool {
            // A reaped child no longer has a PID in the kernel table.
            unsafe { libc::kill(pid as i32, 0) == 0 }
        }

        pub fn marker_path(directory: &Path) -> PathBuf {
            directory.join(MARKER_NAME)
        }

        pub fn ready_path(directory: &Path) -> PathBuf {
            directory.join(READY_NAME)
        }

        /// Explain a missing exit marker with test-only supervisor state:
        /// whether the child is still alive, whether it was reaped, and
        /// whether its I/O threads and command writer have finished.
        pub fn marker_diagnostic(
            supervisor: &RuntimeSupervisor,
            session: &SessionId,
            directory: &Path,
        ) -> String {
            let pid = fs::read_to_string(directory.join("fake-pi-pid"))
                .ok()
                .and_then(|raw| raw.trim().parse::<u32>().ok());
            let process = match pid {
                Some(pid) => format!("pid={pid} alive={}", alive(pid)),
                None => "pid=missing".to_owned(),
            };
            let worker = supervisor
                .runtimes
                .get(session)
                .map(|handle| worker_state(&handle.worker))
                .or_else(|| {
                    supervisor
                        .stopping
                        .get(session)
                        .map(|handle| worker_state(&handle.worker))
                })
                .unwrap_or_else(|| "worker=absent".to_owned());
            format!("{process} {worker}")
        }

        fn worker_state(worker: &super::super::RuntimeWorker) -> String {
            let writer_finished = worker
                .writer
                .as_ref()
                .is_none_or(|writer| writer.is_finished());
            format!(
                "reaped={} io_finished={} writer_finished={}",
                worker.reaped.load(std::sync::atomic::Ordering::Acquire),
                worker.io_finished(),
                writer_finished,
            )
        }

        fn write_script(directory: &Path, body: &str) -> PathBuf {
            let path = directory.join(SCRIPT_NAME);
            fs::write(&path, body).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            path
        }

        /// Wait for the fake process to report that it exited on its own.
        pub fn wait_for_marker(directory: &Path, timeout: Duration) -> bool {
            wait_for_marker_path(&marker_path(directory), timeout)
        }

        pub fn wait_for_marker_path(path: &Path, timeout: Duration) -> bool {
            let deadline = Instant::now() + timeout;
            loop {
                if path.exists() {
                    return true;
                }
                if Instant::now() >= deadline {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        /// Start a fake runtime, using the temporary directory as workspace and
        /// session root.
        pub fn start(
            supervisor: &mut RuntimeSupervisor,
            directory: &Path,
            session: &SessionId,
        ) -> u64 {
            supervisor
                .start(session.clone(), directory, directory, None)
                .unwrap()
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_image_prompt_enables_large_records_in_the_real_pipe_reader() {
        use std::os::unix::fs::PermissionsExt as _;
        for resumed in [false, true] {
            let directory = tempfile::tempdir().unwrap();
            let script = directory.path().join("image-pi");
            std::fs::write(&script, "#!/bin/sh\nIFS= read -r command\nprintf '%s' '{\"type\":\"message_start\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"image\",\"mimeType\":\"image/png\",\"data\":\"'\ndd if=/dev/zero bs=1048576 count=17 2>/dev/null | LC_ALL=C tr '\\000' a\nprintf '%s\\n' '\"}]}}'\nwhile IFS= read -r command; do :; done\n").unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            let mut supervisor = RuntimeSupervisor::new(script);
            let session = SessionId::new("large-image-reader");
            let session_file = directory.path().join("restored.jsonl");
            std::fs::write(
                &session_file,
                format!(
                    "{}\n",
                    json!({"type":"session", "version":3,"id":session.0,"cwd":directory.path()})
                ),
            )
            .unwrap();
            let generation = supervisor
                .start(
                    session.clone(),
                    directory.path(),
                    directory.path(),
                    resumed.then_some(session_file.as_path()),
                )
                .unwrap();
            let command = if resumed {
                json!({"type":"get_messages"})
            } else {
                json!({"type":"prompt", "message":"", "images":[{"type":"image", "mimeType":"image/png", "data":"YWJj"}]})
            };
            supervisor.send_command(&session, command).unwrap();
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut received = false;
            while Instant::now() < deadline && !received {
                for event in supervisor.poll() {
                    assert_eq!(event.generation, generation);
                    if let RuntimeEventKind::Record(DecodedRecord::Event(event)) = event.kind
                        && let crate::pi::protocol::PiEvent::MessageStart { message } =
                            event.as_ref()
                    {
                        assert_eq!(
                            message.raw["content"][0]["data"].as_str().unwrap().len(),
                            17 * 1024 * 1024
                        );
                        received = true;
                    }
                }
                if !received {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            let outcome = supervisor.stop(&session, Duration::from_secs(5));
            assert!(received, "large image response was not received");
            assert!(matches!(
                outcome,
                RuntimeStopOutcome::Stopped { code: Some(0), .. }
            ));
        }
        assert!(!super::command_has_images(
            &json!({"type":"prompt", "message":"plain"})
        ));
        assert!(!super::command_has_images(
            &json!({"type":"prompt", "images":[]})
        ));
        assert!(!super::command_has_images(
            &json!({"type":"get_state", "images":[{}]})
        ));
    }

    #[cfg(unix)]
    #[test]
    fn selected_startup_passes_separate_arguments_before_the_first_prompt() {
        use std::os::unix::fs::PermissionsExt as _;
        let directory = tempfile::tempdir().unwrap();
        let script = directory.path().join("selected-pi");
        std::fs::write(&script, "#!/bin/sh\nprintf '%s\\n' \"$@\" > argv\nIFS= read -r first\nprintf '%s\\n' \"$first\" > first-prompt\ncat > /dev/null\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut supervisor = RuntimeSupervisor::new(script);
        let id = SessionId::new("selected");
        let selection = crate::pi::history::saved::RecordedSelection {
            model: Some(crate::pi::protocol::ModelIdentity {
                provider: "fixture provider".into(),
                id: "model with spaces/$literal".into(),
            }),
            thinking: Some(crate::pi::protocol::ThinkingLevel::Max),
            ..Default::default()
        };
        supervisor
            .start_selected(
                id.clone(),
                directory.path(),
                directory.path(),
                None,
                &selection,
            )
            .unwrap();
        supervisor
            .send_command(&id, json!({"type":"prompt","message":"first"}))
            .unwrap();
        let first = directory.path().join("first-prompt");
        assert!(fake_process::wait_for_marker_path(
            &first,
            Duration::from_secs(5)
        ));
        assert!(matches!(
            supervisor.stop(&id, Duration::from_secs(5)),
            RuntimeStopOutcome::Stopped { code: Some(0), .. }
        ));
        let argv = std::fs::read_to_string(directory.path().join("argv")).unwrap();
        let args = argv.lines().collect::<Vec<_>>();
        assert_eq!(
            &args[args.len() - 6..],
            [
                "--provider",
                "fixture provider",
                "--model",
                "model with spaces/$literal",
                "--thinking",
                "max"
            ]
        );
        assert_eq!(
            serde_json::from_str::<Value>(&std::fs::read_to_string(first).unwrap()).unwrap()["message"],
            "first"
        );
    }

    #[cfg(unix)]
    #[test]
    fn session_file_identity_is_checked_before_spawning_pi() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::graceful_script(directory.path());
        let file = directory.path().join("history.jsonl");
        let requested = SessionId::new("requested");
        let mut supervisor = RuntimeSupervisor::new(&script);

        std::fs::write(
            &file,
            format!(
                "{{\"type\":\"session\",\"id\":\"other\",\"cwd\":{}}}\n",
                json!(directory.path().to_str().unwrap())
            ),
        )
        .unwrap();
        let error = supervisor
            .start(
                requested.clone(),
                directory.path(),
                directory.path(),
                Some(&file),
            )
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("other does not match requested session requested")
        );
        assert!(!fake_process::ready_path(directory.path()).exists());
        assert!(supervisor.generations.is_empty());

        std::fs::write(&file, "{\"type\":\"message\"}\n").unwrap();
        let error = supervisor
            .start(
                requested.clone(),
                directory.path(),
                directory.path(),
                Some(&file),
            )
            .unwrap_err();
        assert!(error.to_string().contains("no valid session identity"));
        assert!(!fake_process::ready_path(directory.path()).exists());

        std::fs::remove_file(&file).unwrap();
        let error = supervisor
            .start(
                requested.clone(),
                directory.path(),
                directory.path(),
                Some(&file),
            )
            .unwrap_err();
        assert!(error.to_string().contains("failed to read Pi session"));
        assert!(!fake_process::ready_path(directory.path()).exists());

        std::fs::write(
            &file,
            format!(
                "{{\"type\":\"session\",\"id\":\"requested\",\"cwd\":{}}}\n",
                json!(directory.path().to_str().unwrap())
            ),
        )
        .unwrap();
        assert_eq!(
            supervisor
                .start(
                    requested.clone(),
                    directory.path(),
                    directory.path(),
                    Some(&file)
                )
                .unwrap(),
            1
        );
        assert!(fake_process::wait_for_marker_path(
            &fake_process::ready_path(directory.path()),
            Duration::from_secs(5)
        ));
        let _ = supervisor.stop(&requested, Duration::from_secs(2));
    }

    #[cfg(unix)]
    #[test]
    fn a_pi_reader_wakes_after_empty_poll_when_its_record_arrives_later() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::delayed_record_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script);
        let session = SessionId::new("late-reader");
        let generation = fake_process::start(&mut supervisor, directory.path(), &session);
        assert!(fake_process::wait_for_marker_path(
            &directory.path().join("ready"),
            Duration::from_secs(5)
        ));
        let wake_rx = coalescing_wake(&mut supervisor);
        assert!(supervisor.poll().is_empty());
        std::fs::write(directory.path().join("continue"), "go").unwrap();
        wake_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(supervisor.poll().iter().any(|event| {
            event.session_id == session
                && event.generation == generation
                && matches!(
                    &event.kind,
                    RuntimeEventKind::Record(DecodedRecord::Response(response))
                        if response.id.as_deref() == Some("late-record")
                )
        }));
        let _ = supervisor.stop(&session, Duration::from_secs(2));
    }

    #[cfg(unix)]
    #[test]
    fn release_closes_input_so_the_process_exits_without_blocking() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::graceful_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script.as_path());
        let session = SessionId::new("a");
        fake_process::start(&mut supervisor, directory.path(), &session);
        assert!(fake_process::wait_for_marker_path(
            &fake_process::ready_path(directory.path()),
            Duration::from_secs(5)
        ));
        assert!(supervisor.is_running(&session));

        let started = Instant::now();
        supervisor.release(&session);
        assert!(started.elapsed() < Duration::from_millis(250));
        assert!(!supervisor.is_running(&session));

        assert!(
            fake_process::wait_for_marker(directory.path(), Duration::from_millis(2_000)),
            "a released runtime must exit once its command input closes: {}",
            fake_process::marker_diagnostic(&supervisor, &session, directory.path())
        );
    }

    #[cfg(unix)]
    #[test]
    fn stop_closes_input_and_reports_a_graceful_exit() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::graceful_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script.as_path());
        let session = SessionId::new("a");
        let generation = fake_process::start(&mut supervisor, directory.path(), &session);
        assert!(fake_process::wait_for_marker_path(
            &fake_process::ready_path(directory.path()),
            Duration::from_secs(5)
        ));

        match supervisor.stop(&session, Duration::from_secs(5)) {
            RuntimeStopOutcome::Stopped {
                generation: actual,
                code,
                ..
            } => {
                assert_eq!(actual, generation);
                assert_eq!(code, Some(0));
            }
            other => panic!("expected a graceful stop, got {other:?}"),
        }
        assert!(
            fake_process::marker_path(directory.path()).exists(),
            "closing stdin must let Pi dispose its runtime and exit"
        );
        assert!(!supervisor.is_running(&session));
        assert_eq!(
            supervisor.stop(&session, Duration::from_millis(50)),
            RuntimeStopOutcome::NotRunning {
                session_id: session
            }
        );
    }

    #[cfg(unix)]
    #[test]
    fn stop_forces_a_kill_when_the_process_ignores_closed_input() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::stubborn_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script.as_path());
        let session = SessionId::new("a");
        fake_process::start(&mut supervisor, directory.path(), &session);

        let started = Instant::now();
        match supervisor.stop(&session, Duration::from_millis(150)) {
            RuntimeStopOutcome::Forced { code, .. } => {
                assert!(code.is_none(), "a killed process reports no exit code");
            }
            other => panic!("expected a forced stop, got {other:?}"),
        }
        let elapsed = started.elapsed();
        assert!(
            elapsed >= Duration::from_millis(150),
            "the graceful window must elapse before the kill: {elapsed:?}"
        );
        assert!(
            elapsed < Duration::from_millis(150) + FORCED_STOP_TIMEOUT,
            "the forced stop must stay bounded: {elapsed:?}"
        );
        assert!(!supervisor.is_running(&session));
        assert!(!fake_process::marker_path(directory.path()).exists());
    }

    #[cfg(unix)]
    #[test]
    fn stop_completes_with_an_undrained_full_event_queue() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::graceful_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script.as_path());
        let session = SessionId::new("a");
        fake_process::start(&mut supervisor, directory.path(), &session);
        assert!(fake_process::wait_for_marker_path(
            &fake_process::ready_path(directory.path()),
            Duration::from_secs(5)
        ));
        let pid = fake_process::pid(directory.path());
        assert!(fake_process::alive(pid));
        // Fill command input as well as the UI event stream. The child must
        // consume all accepted input before observing EOF and writing done.
        for index in 0..super::CHANNEL_CAPACITY {
            let _ = supervisor.send_command(
                &session,
                json!({"type":"prompt", "message":format!("load-{index}")}),
            );
        }
        for index in 0..super::CHANNEL_CAPACITY {
            supervisor
                .event_tx
                .try_send(RuntimeEvent {
                    session_id: session.clone(),
                    generation: 1,
                    kind: RuntimeEventKind::Stderr(format!("preexisting-{index}")),
                })
                .unwrap();
        }
        assert!(matches!(
            supervisor.stop(&session, Duration::from_secs(5)),
            RuntimeStopOutcome::Stopped { code: Some(0), .. }
        ));
        assert!(fake_process::marker_path(directory.path()).exists());
        assert!(
            !fake_process::alive(pid),
            "full-load stop must reap the child"
        );
        for index in 0..super::CHANNEL_CAPACITY {
            let event = supervisor.event_rx.try_recv().unwrap();
            assert_eq!(
                event.kind,
                RuntimeEventKind::Stderr(format!("preexisting-{index}"))
            );
        }
        assert!(
            supervisor
                .start(session.clone(), directory.path(), directory.path(), None)
                .is_ok()
        );
        supervisor.release(&session);
    }

    #[cfg(unix)]
    #[test]
    fn restarting_after_release_bumps_the_generation() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::graceful_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script.as_path());
        let session = SessionId::new("a");

        let first = fake_process::start(&mut supervisor, directory.path(), &session);
        assert_eq!(
            fake_process::start(&mut supervisor, directory.path(), &session),
            first,
            "a live runtime must not be replaced"
        );
        assert!(fake_process::wait_for_marker_path(
            &fake_process::ready_path(directory.path()),
            Duration::from_secs(5)
        ));
        let old_pid = fake_process::pid(directory.path());

        supervisor.release(&session);
        assert!(!supervisor.is_running(&session));
        assert_eq!(
            supervisor
                .send_command(&session, json!({"type":"prompt"}))
                .unwrap_err(),
            RuntimeCommandError::Stopping {
                session_id: session.clone()
            }
        );
        let error = supervisor
            .start(session.clone(), directory.path(), directory.path(), None)
            .unwrap_err();
        assert_eq!(
            error.downcast_ref::<super::RuntimeStartError>(),
            Some(&super::RuntimeStartError::Stopping {
                session_id: session.clone(),
                generation: first,
            })
        );
        assert!(fake_process::alive(old_pid));
        assert!(
            fake_process::wait_for_marker(directory.path(), Duration::from_secs(5)),
            "the released runtime must leave its exit marker: {}",
            fake_process::marker_diagnostic(&supervisor, &session, directory.path())
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while !matches!(
            supervisor.status(&session),
            super::RuntimeStatus::NotRunning
        ) {
            supervisor.poll();
            assert!(
                Instant::now() < deadline,
                "old process was not confirmed reaped"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            !fake_process::alive(old_pid),
            "old PID must be gone before restart"
        );
        let second = fake_process::start(&mut supervisor, directory.path(), &session);
        assert_eq!(second, first + 1);
        assert!(supervisor.is_running(&session));
    }

    #[cfg(unix)]
    #[test]
    fn full_queue_counts_buffered_stderr_records_and_orders_exit() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::queued_stderr_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script);
        let session = SessionId::new("queued-stderr");
        let generation = fake_process::start(&mut supervisor, directory.path(), &session);
        assert!(fake_process::wait_for_marker_path(
            &fake_process::ready_path(directory.path()),
            Duration::from_secs(5)
        ));
        for index in 0..super::CHANNEL_CAPACITY {
            supervisor
                .event_tx
                .try_send(RuntimeEvent {
                    session_id: SessionId::new(format!("filler-{index}")),
                    generation: 1,
                    kind: RuntimeEventKind::Stderr("occupied".into()),
                })
                .unwrap();
        }
        std::fs::write(directory.path().join("continue"), "").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !supervisor.runtimes.get(&session).is_some_and(|runtime| {
            runtime.worker.finished_without_consuming() && runtime.worker.io_finished()
        }) {
            assert!(
                Instant::now() < deadline,
                "Pi and its readers were not reaped"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let mut session_events = Vec::new();
        while !session_events
            .iter()
            .any(|event: &RuntimeEvent| matches!(event.kind, RuntimeEventKind::Exited { .. }))
        {
            session_events.extend(
                supervisor
                    .poll()
                    .into_iter()
                    .filter(|event| event.session_id == session && event.generation == generation),
            );
            assert!(Instant::now() < deadline, "exit was not delivered");
            if !session_events
                .iter()
                .any(|event| matches!(event.kind, RuntimeEventKind::Exited { .. }))
            {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let exit_index = session_events
            .iter()
            .position(|event| matches!(event.kind, RuntimeEventKind::Exited { .. }))
            .unwrap();
        let truncation_index = session_events.iter().position(|event| matches!(
            &event.kind,
            RuntimeEventKind::Stderr(message)
                if message.contains("at least ")
                    && message.contains("already-read records or diagnostics could not be delivered")
        ));
        assert!(truncation_index.is_some_and(|index| index < exit_index));
        assert!(matches!(
            &session_events[truncation_index.unwrap()].kind,
            RuntimeEventKind::Stderr(message)
                if message
                    .split("at least ")
                    .nth(1)
                    .and_then(|count| count.split_whitespace().next())
                    .and_then(|count| count.parse::<usize>().ok())
                    .is_some_and(|count| count > 0)
        ));
        assert!(matches!(
            session_events[exit_index].kind,
            RuntimeEventKind::Exited { code: Some(0) }
        ));
    }

    #[cfg(unix)]
    fn stdout_exit_events(
        trailing_newline: bool,
        incomplete_tail: bool,
        fill_queue: bool,
    ) -> Vec<RuntimeEventKind> {
        let directory = tempfile::tempdir().unwrap();
        let script =
            fake_process::queued_stdout_script(directory.path(), trailing_newline, incomplete_tail);
        let mut supervisor = RuntimeSupervisor::new(script);
        let session = SessionId::new("stdout-tail");
        let generation = fake_process::start(&mut supervisor, directory.path(), &session);
        assert!(fake_process::wait_for_marker_path(
            &directory.path().join("ready"),
            Duration::from_secs(5)
        ));
        if fill_queue {
            for index in 0..super::CHANNEL_CAPACITY {
                supervisor
                    .event_tx
                    .try_send(stderr_event(
                        &SessionId::new(format!("filler-{index}")),
                        1,
                        "occupied",
                    ))
                    .unwrap();
            }
        }
        std::fs::write(directory.path().join("continue"), "").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        if fill_queue {
            // Do not make space until the process and its blocked reader have
            // finished; otherwise the test would not exercise the lost tail.
            while !supervisor.runtimes.get(&session).is_some_and(|runtime| {
                runtime.worker.finished_without_consuming() && runtime.worker.io_finished()
            }) {
                assert!(Instant::now() < deadline, "stdout reader did not finish");
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let mut events = Vec::new();
        while !events
            .iter()
            .any(|event: &RuntimeEventKind| matches!(event, RuntimeEventKind::Exited { .. }))
        {
            events.extend(
                supervisor
                    .poll()
                    .into_iter()
                    .filter(|event| event.session_id == session && event.generation == generation)
                    .map(|event| event.kind),
            );
            assert!(Instant::now() < deadline, "stdout exit was not delivered");
            if !events
                .iter()
                .any(|event| matches!(event, RuntimeEventKind::Exited { .. }))
            {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        events
    }

    #[cfg(unix)]
    fn assert_stdout_truncation(events: &[RuntimeEventKind], expected_count: usize) {
        assert_eq!(events.len(), 2, "only truncation and exit are deliverable");
        assert!(matches!(
            &events[0],
            RuntimeEventKind::Stderr(message)
                if message.contains(&format!("at least {expected_count} "))
                    && message.contains("buffered stdout tails")
        ));
        assert!(matches!(
            events[1],
            RuntimeEventKind::Exited { code: Some(0) }
        ));
    }

    #[cfg(unix)]
    #[test]
    fn full_queue_counts_complete_record_and_incomplete_stdout_tail() {
        // The final unterminated JSON object must be counted, not emitted.
        let events = stdout_exit_events(false, true, true);
        assert_stdout_truncation(&events, 2);
    }

    #[cfg(unix)]
    #[test]
    fn full_queue_counts_every_complete_stdout_frame() {
        let events = stdout_exit_events(true, false, true);
        assert_stdout_truncation(&events, 2);
    }

    #[cfg(unix)]
    #[test]
    fn graceful_exit_delivers_each_complete_stdout_frame_once_without_truncation() {
        let events = stdout_exit_events(true, false, false);
        let ids: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                RuntimeEventKind::Record(DecodedRecord::Response(response)) => {
                    response.id.as_deref()
                }
                _ => None,
            })
            .collect();
        assert_eq!(ids, ["first", "last"]);
        assert_eq!(events.len(), 3, "no unexpected diagnostic or duplicate");
        assert!(matches!(
            events[2],
            RuntimeEventKind::Exited { code: Some(0) }
        ));
    }

    #[cfg(unix)]
    #[test]
    fn graceful_exit_without_final_lf_delivers_valid_tail_once() {
        let events = stdout_exit_events(false, false, false);
        let ids: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                RuntimeEventKind::Record(DecodedRecord::Response(response)) => {
                    response.id.as_deref()
                }
                _ => None,
            })
            .collect();
        assert_eq!(ids, ["first", "last"]);
        assert_eq!(events.len(), 3);
        assert!(matches!(
            events[2],
            RuntimeEventKind::Exited { code: Some(0) }
        ));
    }

    #[cfg(unix)]
    #[test]
    fn incomplete_tail_never_becomes_a_malformed_runtime_event() {
        let events = stdout_exit_events(false, true, false);
        assert_eq!(events.len(), 3);
        assert!(matches!(
            &events[0],
            RuntimeEventKind::Record(DecodedRecord::Response(response))
                if response.id.as_deref() == Some("first")
        ));
        assert!(matches!(
            &events[1],
            RuntimeEventKind::Stderr(message) if message.contains("at least 1 ")
        ));
        assert!(matches!(
            events[2],
            RuntimeEventKind::Exited { code: Some(0) }
        ));
    }

    #[cfg(unix)]
    #[test]
    fn inherited_streams_cannot_reserve_a_reaped_session() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::inherited_pipes_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script.as_path());
        let session = SessionId::new("inherited-pipes");
        let first = fake_process::start(&mut supervisor, directory.path(), &session);
        let descendant_path = directory.path().join("descendant-pid");
        assert!(fake_process::wait_for_marker_path(
            &descendant_path,
            Duration::from_secs(5)
        ));
        let old_pid: u32 = std::fs::read_to_string(directory.path().join("first-pid"))
            .unwrap()
            .parse()
            .unwrap();
        let descendant: u32 = std::fs::read_to_string(descendant_path)
            .unwrap()
            .parse()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut delivered = Vec::new();
        while !supervisor
            .runtimes
            .get(&session)
            .is_some_and(|runtime| runtime.worker.finished_without_consuming())
        {
            delivered.extend(supervisor.poll());
            assert!(Instant::now() < deadline, "Pi was not reaped");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!fake_process::alive(old_pid));
        assert!(fake_process::alive(descendant), "pipes must still be open");
        let drain_deadline = Instant::now() + Duration::from_secs(5);
        while !delivered
            .iter()
            .any(|event| matches!(event.kind, RuntimeEventKind::Exited { .. }))
        {
            delivered.extend(supervisor.poll());
            assert!(
                Instant::now() < drain_deadline,
                "exit not delivered after pipe drain"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(delivered.iter().any(|event| {
            event.generation == first
                && matches!(event.kind, RuntimeEventKind::Exited { code: Some(0) })
        }));
        assert_eq!(
            supervisor.status(&session),
            super::RuntimeStatus::NotRunning
        );
        assert!(!supervisor.stopping.contains_key(&session));

        let second = fake_process::start(&mut supervisor, directory.path(), &session);
        assert_eq!(second, first + 1);
        assert!(supervisor.is_running(&session));
        let request_id = supervisor.prompt(&session, "new generation", None).unwrap();
        assert_eq!(
            supervisor.pending_command(&session, &request_id),
            Some("prompt")
        );

        let events = supervisor.poll();
        assert!(events.iter().all(|event| event.generation == second));
        assert!(supervisor.is_running(&session));
        assert_eq!(
            supervisor.pending_command(&session, &request_id),
            Some("prompt")
        );
        // A delayed stream event from the old generation cannot retire the replacement.
        supervisor
            .event_tx
            .try_send(RuntimeEvent {
                session_id: session.clone(),
                generation: first,
                kind: RuntimeEventKind::Stderr("late old output".into()),
            })
            .unwrap();
        assert!(supervisor.poll().is_empty());
        assert!(supervisor.is_running(&session));
        supervisor.release(&session);
    }

    #[cfg(unix)]
    #[test]
    fn inherited_pipes_beyond_the_old_drain_window_do_not_accumulate_threads() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::held_pipes_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script);
        let session = SessionId::new("held-pipes");
        let first = fake_process::start(&mut supervisor, directory.path(), &session);
        let descendant_path = directory.path().join("descendant-pid");
        assert!(fake_process::wait_for_marker_path(
            &descendant_path,
            Duration::from_secs(5)
        ));
        let descendant: i32 = std::fs::read_to_string(descendant_path)
            .unwrap()
            .parse()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut delivered = Vec::new();
        while !delivered
            .iter()
            .any(|event: &RuntimeEvent| matches!(event.kind, RuntimeEventKind::Exited { .. }))
        {
            delivered.extend(supervisor.poll());
            assert!(
                Instant::now() < deadline,
                "inherited pipes prevented cleanup"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(fake_process::alive(descendant as u32));
        assert!(supervisor.stopping.is_empty());
        assert!(supervisor.runtimes.is_empty());
        assert!(supervisor.completions.is_empty());
        let second = fake_process::start(&mut supervisor, directory.path(), &session);
        assert_eq!(second, first + 1);
        let _ = supervisor.stop(&session, Duration::from_millis(30));
        unsafe { libc::kill(descendant, libc::SIGKILL) };
    }

    #[cfg(unix)]
    #[test]
    fn repeated_inherited_pipes_leave_no_cleanup_threads_or_reservations() {
        struct Descendants(std::path::PathBuf);
        impl Drop for Descendants {
            fn drop(&mut self) {
                if let Ok(pids) = std::fs::read_to_string(&self.0) {
                    for pid in pids.lines().filter_map(|line| line.parse::<i32>().ok()) {
                        unsafe { libc::kill(pid, libc::SIGKILL) };
                    }
                }
            }
        }
        let directory = tempfile::tempdir().unwrap();
        let _descendants = Descendants(directory.path().join("descendant-pids"));
        let script = fake_process::repeated_held_pipes_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script);
        let session = SessionId::new("repeated-held-pipes");
        let deadline = Instant::now() + Duration::from_secs(10);
        for expected in 1..=16 {
            let generation = loop {
                match supervisor.start(session.clone(), directory.path(), directory.path(), None) {
                    Ok(generation) => break generation,
                    Err(error)
                        if error.downcast_ref::<super::RuntimeStartError>()
                            == Some(&super::RuntimeStartError::Stopping {
                                session_id: session.clone(),
                                generation: expected - 1,
                            }) =>
                    {
                        std::thread::sleep(Duration::from_millis(2))
                    }
                    Err(error) => panic!("unexpected restart error: {error}"),
                }
                assert!(Instant::now() < deadline);
            };
            assert_eq!(generation, expected);
            while supervisor.completions.get(&session).is_none_or(|events| {
                events
                    .last()
                    .is_none_or(|event| event.generation != generation)
            }) {
                supervisor.retire_exited(&session);
                supervisor.reap_stopping();
                assert!(Instant::now() < deadline, "pipe holder stalled cleanup");
                std::thread::sleep(Duration::from_millis(2));
            }
            assert!(supervisor.runtimes.is_empty());
            assert!(supervisor.stopping.is_empty());
            assert_eq!(supervisor.completions.len(), 1);
        }
        let pids = std::fs::read_to_string(directory.path().join("descendant-pids")).unwrap();
        assert_eq!(pids.lines().count(), 16);
        assert!(
            pids.lines()
                .all(|line| fake_process::alive(line.parse().unwrap()))
        );
        assert_eq!(
            supervisor
                .poll()
                .iter()
                .filter(|event| matches!(event.kind, RuntimeEventKind::Exited { .. }))
                .count(),
            1
        );
    }

    #[cfg(unix)]
    #[test]
    fn stderr_partial_lines_survive_would_block_and_flush_on_reap() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::partial_stderr_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script);
        let session = SessionId::new("partial-stderr");
        let generation = fake_process::start(&mut supervisor, directory.path(), &session);
        std::thread::sleep(Duration::from_millis(80));
        std::fs::write(directory.path().join("continue"), "go").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut events = Vec::new();
        while !events
            .iter()
            .any(|event: &RuntimeEvent| matches!(event.kind, RuntimeEventKind::Exited { .. }))
        {
            events.extend(supervisor.poll());
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        let stderr: Vec<_> = events
            .iter()
            .filter_map(|event| match &event.kind {
                RuntimeEventKind::Stderr(line) => Some((event.generation, line.as_str())),
                _ => None,
            })
            .collect();
        assert_eq!(
            stderr,
            vec![(generation, "first-second"), (generation, "last-part")]
        );
    }

    #[test]
    fn capacity_rejects_new_sessions_without_losing_owed_exits() {
        let mut supervisor = RuntimeSupervisor::new("pi");
        for index in 0..super::MAX_RUNTIME_SLOTS {
            let session = SessionId::new(format!("session-{index}"));
            supervisor.completions.insert(
                session.clone(),
                vec![RuntimeEvent {
                    session_id: session,
                    generation: 1,
                    kind: RuntimeEventKind::Exited { code: Some(0) },
                }],
            );
        }
        let new_session = SessionId::new("unrelated");
        let error = supervisor
            .start(
                new_session,
                std::path::Path::new("."),
                std::path::Path::new("."),
                None,
            )
            .unwrap_err();
        assert_eq!(
            error.downcast_ref::<super::RuntimeStartError>(),
            Some(&super::RuntimeStartError::Capacity {
                capacity: super::MAX_RUNTIME_SLOTS
            })
        );
        assert_eq!(supervisor.completions.len(), super::MAX_RUNTIME_SLOTS);
        assert_eq!(supervisor.poll().len(), super::MAX_RUNTIME_SLOTS);
    }

    #[cfg(unix)]
    #[test]
    fn restart_without_poll_coalesces_only_superseded_exits() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::immediate_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script);
        let session = SessionId::new("restarted");
        let other = SessionId::new("other");
        let other_gen = fake_process::start(&mut supervisor, directory.path(), &other);
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            supervisor.retire_exited(&other);
            supervisor.reap_stopping();
            if supervisor.completions.contains_key(&other) {
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        for expected in 1..=300 {
            let generation = loop {
                match supervisor.start(session.clone(), directory.path(), directory.path(), None) {
                    Ok(generation) => break generation,
                    Err(error)
                        if error.downcast_ref::<super::RuntimeStartError>()
                            == Some(&super::RuntimeStartError::Stopping {
                                session_id: session.clone(),
                                generation: expected - 1,
                            }) =>
                    {
                        std::thread::sleep(Duration::from_millis(2))
                    }
                    Err(error) => panic!("unexpected start failure: {error}"),
                }
                assert!(Instant::now() < deadline, "cleanup did not finish");
            };
            assert_eq!(generation, expected);
            loop {
                supervisor.retire_exited(&session);
                supervisor.reap_stopping();
                if supervisor.completions.contains_key(&session) {
                    break;
                }
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!(supervisor.completions.len(), 2);
            assert_eq!(
                supervisor.completions[&session].last().unwrap().generation,
                expected
            );
        }
        let events = supervisor.poll();
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event.kind, RuntimeEventKind::Exited { .. }))
                .count(),
            2
        );
        assert!(
            events
                .iter()
                .any(|event| event.session_id == session && event.generation == 300)
        );
        assert!(
            events
                .iter()
                .any(|event| event.session_id == other && event.generation == other_gen)
        );
    }

    #[cfg(unix)]
    #[test]
    fn reaped_reader_waiting_on_full_queue_preserves_record_and_exit() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::queued_record_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script);
        let session = SessionId::new("blocked-reader");
        let generation = fake_process::start(&mut supervisor, directory.path(), &session);
        let (reader_release_tx, reader_release_rx) = std::sync::mpsc::channel::<()>();
        let readers = &mut supervisor
            .runtimes
            .get_mut(&session)
            .unwrap()
            .worker
            .readers;
        let reader = readers.remove(0);
        // Hold one completion slot through the restart assertions even if the
        // real reader finishes after reap by reporting a discarded tail.
        readers.insert(
            0,
            std::thread::spawn(move || {
                let outcome = reader.join();
                // Dropping the sender on test panic also releases this wait.
                let _ = reader_release_rx.recv();
                match outcome {
                    Ok(outcome) => outcome,
                    Err(panic) => std::panic::resume_unwind(panic),
                }
            }),
        );
        assert!(fake_process::wait_for_marker_path(
            &directory.path().join("ready"),
            Duration::from_secs(5)
        ));
        for index in 0..super::CHANNEL_CAPACITY {
            supervisor
                .event_tx
                .try_send(RuntimeEvent {
                    session_id: session.clone(),
                    generation,
                    kind: RuntimeEventKind::Stderr(format!("queued-{index}")),
                })
                .unwrap();
        }
        std::fs::write(directory.path().join("continue"), "go").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !supervisor.runtimes[&session]
            .worker
            .finished_without_consuming()
        {
            assert!(Instant::now() < deadline, "child was not reaped");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(matches!(
            supervisor.status(&session),
            super::RuntimeStatus::Stopping { .. }
        ));
        assert!(
            supervisor
                .start(session.clone(), directory.path(), directory.path(), None)
                .is_err()
        );
        for _ in 0..300 {
            let error = supervisor
                .start(session.clone(), directory.path(), directory.path(), None)
                .unwrap_err();
            assert_eq!(
                error.downcast_ref::<super::RuntimeStartError>(),
                Some(&super::RuntimeStartError::Stopping {
                    session_id: session.clone(),
                    generation,
                })
            );
        }
        assert_eq!(supervisor.runtimes.len(), 1);
        assert!(supervisor.stopping.is_empty());
        assert_eq!(supervisor.runtimes[&session].worker.readers.len(), 2);
        reader_release_tx.send(()).unwrap();
        let mut delivered = supervisor.poll();
        while !delivered
            .iter()
            .any(|event| matches!(event.kind, RuntimeEventKind::Exited { .. }))
        {
            delivered.extend(supervisor.poll());
            assert!(Instant::now() < deadline, "reader did not drain after poll");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(delivered.len() > super::CHANNEL_CAPACITY);
        let truncation = delivered.iter().find_map(|event| match &event.kind {
            RuntimeEventKind::Stderr(message)
                if message.contains("truncated after process exit") =>
            {
                message
                    .split_whitespace()
                    .find_map(|word| word.parse::<usize>().ok())
            }
            _ => None,
        });
        // The producer may have completed delivery just before reap, or its
        // record may be in the explicitly reported discarded tail.
        assert!(
            truncation.is_none_or(|count| count > 0),
            "truncation diagnostics must report a positive record count"
        );
        assert!(
            delivered.iter().any(|event| matches!(
                &event.kind,
                RuntimeEventKind::Record(DecodedRecord::Response(response))
                    if response.id.as_deref() == Some("queued-record")
            )) || truncation.is_some()
        );
        assert!(matches!(
            delivered.last().unwrap().kind,
            RuntimeEventKind::Exited { code: Some(0) }
        ));
        assert!(supervisor.stopping.is_empty());
        let replacement = fake_process::start(&mut supervisor, directory.path(), &session);
        assert_eq!(replacement, generation + 1);
        supervisor.release(&session);
    }

    #[cfg(unix)]
    #[test]
    fn full_queue_after_reap_reserves_reader_until_records_are_delivered() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::immediate_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script);
        let session = SessionId::new("full-exit");
        let first = fake_process::start(&mut supervisor, directory.path(), &session);
        for index in 0..super::CHANNEL_CAPACITY {
            supervisor
                .event_tx
                .try_send(RuntimeEvent {
                    session_id: session.clone(),
                    generation: first,
                    kind: RuntimeEventKind::Stderr(format!("queued-{index}")),
                })
                .unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while !supervisor.runtimes[&session]
            .worker
            .finished_without_consuming()
        {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        // The reader may finish between two try_recv calls in the first poll.
        // Wait for the exit, then verify the entire ordered sequence; neither
        // an early 257th item nor a delayed one may be lost.
        let mut events = Vec::new();
        while !events
            .iter()
            .any(|event: &RuntimeEvent| matches!(event.kind, RuntimeEventKind::Exited { .. }))
        {
            events.extend(supervisor.poll());
            assert!(Instant::now() < deadline, "exit not delivered");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(events.len(), super::CHANNEL_CAPACITY + 1);
        for (index, event) in events.iter().take(super::CHANNEL_CAPACITY).enumerate() {
            assert_eq!(
                event.kind,
                RuntimeEventKind::Stderr(format!("queued-{index}"))
            );
        }
        assert_eq!(
            events.last().unwrap().kind,
            RuntimeEventKind::Exited { code: Some(0) }
        );
    }

    #[cfg(unix)]
    #[test]
    fn observation_errors_and_failed_kills_never_report_an_unconfirmed_exit() {
        use std::collections::VecDeque;
        use std::io;
        use std::os::unix::process::ExitStatusExt;
        use std::process::ExitStatus;

        struct FaultyProcess {
            observations: VecDeque<io::Result<Option<ExitStatus>>>,
            kills: usize,
        }
        impl super::ProcessObservation for FaultyProcess {
            fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
                self.observations
                    .pop_front()
                    .expect("unexpected observation")
            }
            fn kill(&mut self) -> io::Result<()> {
                self.kills += 1;
                Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "injected kill failure",
                ))
            }
        }
        let mut child = FaultyProcess {
            observations: VecDeque::from([
                Err(io::Error::other("injected observation failure")),
                Ok(None),
                Ok(Some(ExitStatus::from_raw(0))),
            ]),
            kills: 0,
        };
        let (_tx, rx) = mpsc::channel();
        assert_eq!(
            super::run_process_worker(&mut child, &rx),
            ExitReport::Killed { code: Some(0) }
        );
        assert_eq!(child.kills, 2);
    }

    #[cfg(unix)]
    #[test]
    fn release_reserves_a_real_pid_until_reap() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::stubborn_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script.as_path());
        let session = SessionId::new("reserved-release");
        let first = fake_process::start(&mut supervisor, directory.path(), &session);
        let pid = fake_process::pid(directory.path());
        assert!(fake_process::alive(pid));
        supervisor.release(&session);
        assert_eq!(
            supervisor.status(&session),
            super::RuntimeStatus::Stopping { generation: first }
        );
        let error = supervisor
            .start(session.clone(), directory.path(), directory.path(), None)
            .unwrap_err();
        assert_eq!(
            error.downcast_ref::<super::RuntimeStartError>(),
            Some(&super::RuntimeStartError::Stopping {
                session_id: session.clone(),
                generation: first
            })
        );
        assert!(
            fake_process::alive(pid),
            "a rejected restart must leave the original PID alive"
        );
        assert!(matches!(
            supervisor.stop(&session, Duration::from_millis(100)),
            RuntimeStopOutcome::Forced { .. }
        ));
        assert!(!fake_process::alive(pid), "stop must reap the old child");
        assert_eq!(
            fake_process::start(&mut supervisor, directory.path(), &session),
            first + 1
        );
        supervisor.release(&session);
    }

    #[cfg(unix)]
    #[test]
    fn timed_out_stop_reserves_a_real_pid_until_reap() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::stubborn_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script.as_path());
        let session = SessionId::new("reserved-timeout");
        let first = fake_process::start(&mut supervisor, directory.path(), &session);
        let pid = fake_process::pid(directory.path());
        let worker = &mut supervisor.runtimes.get_mut(&session).unwrap().worker;
        let (done_tx, done_rx) = mpsc::channel();
        let original_done_rx = std::mem::replace(&mut worker.done_rx, done_rx);
        let started = Instant::now();
        assert_eq!(
            supervisor.stop(&session, Duration::ZERO),
            RuntimeStopOutcome::TimedOut {
                session_id: session.clone(),
                generation: first
            }
        );
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(fake_process::alive(pid) || supervisor.stopping.contains_key(&session));
        if fake_process::alive(pid) {
            assert_eq!(
                supervisor.status(&session),
                super::RuntimeStatus::Stopping { generation: first }
            );
            assert!(
                supervisor
                    .start(session.clone(), directory.path(), directory.path(), None)
                    .is_err()
            );
            assert_eq!(
                supervisor
                    .send_command(&session, json!({"type":"prompt"}))
                    .unwrap_err(),
                RuntimeCommandError::Stopping {
                    session_id: session.clone()
                }
            );
        }
        // Restore the worker's real acknowledgement so the owner can be retired.
        if let Some(stopping) = supervisor.stopping.get_mut(&session) {
            stopping.worker.done_rx = original_done_rx;
            drop(done_tx);
            let outcome = supervisor.stop(&session, Duration::from_secs(5));
            assert!(matches!(
                outcome,
                RuntimeStopOutcome::Forced { .. } | RuntimeStopOutcome::Stopped { .. }
            ));
        }
        assert!(!fake_process::alive(pid));
        assert_eq!(
            fake_process::start(&mut supervisor, directory.path(), &session),
            first + 1
        );
        supervisor.release(&session);
    }

    #[test]
    fn timed_out_stop_keeps_the_process_reserved_until_confirmed_exit() {
        let (mut supervisor, session, _command_rx) = supervisor_with_runtime(1, 1);
        let start = Instant::now();
        assert_eq!(
            supervisor.stop(&session, Duration::ZERO),
            RuntimeStopOutcome::TimedOut {
                session_id: session.clone(),
                generation: 1,
            }
        );
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(!supervisor.is_running(&session));
        assert!(
            supervisor
                .start(
                    session.clone(),
                    std::path::Path::new("."),
                    std::path::Path::new("."),
                    None
                )
                .is_err()
        );
        assert_eq!(
            supervisor
                .send_command(&session, json!({"type":"prompt"}))
                .unwrap_err(),
            RuntimeCommandError::Stopping {
                session_id: session
            }
        );
    }

    #[cfg(unix)]
    #[test]
    fn late_exit_events_from_a_released_generation_do_not_touch_the_replacement() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_process::graceful_script(directory.path());
        let mut supervisor = RuntimeSupervisor::new(script.as_path());
        let session = SessionId::new("a");

        let first = fake_process::start(&mut supervisor, directory.path(), &session);
        assert!(fake_process::wait_for_marker_path(
            &fake_process::ready_path(directory.path()),
            Duration::from_secs(5)
        ));
        supervisor.release(&session);
        assert!(matches!(
            supervisor.stop(&session, Duration::from_secs(5)),
            RuntimeStopOutcome::Stopped { .. }
        ));
        let second = fake_process::start(&mut supervisor, directory.path(), &session);
        assert_ne!(first, second);

        supervisor
            .event_tx
            .send(RuntimeEvent {
                session_id: session.clone(),
                generation: first,
                kind: RuntimeEventKind::Exited { code: Some(0) },
            })
            .unwrap();
        assert!(supervisor.poll().is_empty());
        assert!(supervisor.is_running(&session));

        supervisor.release(&session);
    }
}
