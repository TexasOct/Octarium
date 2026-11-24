//! Physical terminal processes belong to the daemon, not an observing window.
//! Each terminal is owned by one readiness-driven task (or one thread when no
//! runtime is current) that owns its child, PTY and bounded I/O queues, so open
//! terminals add no OS thread. Disconnect does not close it; explicit close,
//! workspace retirement and daemon drain do.
use std::{
    collections::{HashMap, VecDeque},
    io::{Read, Write},
    os::fd::FromRawFd,
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use octarium_api::{ServiceId, WorkspaceKey};
use octarium_wire::{
    WIRE_SCHEMA_VERSION,
    error::{WireBackendError, WireErrorCode},
    ids::{WireTerminalAgentSnapshot, WireWorkspaceKey},
    pty::{
        OPERATION_PTY_CLOSE, OPERATION_PTY_LOOKUP, OPERATION_PTY_MAPPING, OPERATION_PTY_OPEN,
        OPERATION_PTY_READ, OPERATION_PTY_RESIZE, OPERATION_PTY_WRITE, WirePtyAgent,
        WirePtyAgentKind, WirePtyLookup, WirePtyMapping, WirePtyOpen, WirePtyOutput, WirePtyRead,
        WirePtyResize, WirePtySize, WirePtyStatus, WirePtyTarget, WirePtyWrite,
    },
};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use tokio::sync::Notify;
#[cfg(test)]
mod fixture;
mod foreground;
mod input;
pub(crate) use input::WriteCompletion;
mod replay;
#[cfg(test)]
mod tracking;
mod wait;
use octarium_api::terminal_agents::TerminalAgentObservation as Observation;
use octarium_sync::PoisonExt;

pub(crate) struct AgentLaunch {
    pub request: Option<WirePtyAgent>,
    pub admission: octarium_service::TerminalAgentAdmission,
}
const OUTPUT_BYTES: usize = 1 << 20;
const READ_BYTES: usize = 64 << 10;
const WRITE_BYTES: usize = 16 << 10;
const INPUT_BYTES: usize = 1 << 20;
const EXIT_RETENTION: Duration = Duration::from_secs(60);

enum Input {
    Write(input::Write),
    Resize(WirePtySize),
}
struct Output {
    first: u64,
    bytes: VecDeque<u8>,
    replay: replay::Replay,
    status: WirePtyStatus,
    finished: Option<Instant>,
}
struct Terminal {
    workspace: WorkspaceKey,
    service: ServiceId,
    identity: Option<String>,
    launch: Option<WirePtyAgent>,
    input: mpsc::SyncSender<Input>,
    wake: wait::Wake,
    closing: AtomicBool,
    output: Mutex<Output>,
    observers: Mutex<Vec<Weak<Notify>>>,
    worker: Mutex<Option<Worker>>,
    agent: Mutex<Option<octarium_service::TerminalAgentReporter>>,
}
#[derive(Default)]
struct State {
    stopping: bool,
    next: u64,
    terminals: HashMap<u64, Arc<Terminal>>,
}
#[derive(Default)]
pub struct PtyService {
    state: Mutex<State>,
}
impl PtyService {
    pub fn open(
        &self,
        workspace: WorkspaceKey,
        service: ServiceId,
        root: PathBuf,
        size: WirePtySize,
        identity: Option<String>,
        agent: AgentLaunch,
    ) -> Result<u64, WireBackendError> {
        validate_size(size)?;
        if let Some(identity) = &identity {
            octarium_domain::workspace::WorkspaceTerminalId::parse(identity)
                .map_err(|error| WireBackendError::invalid(error.to_string()))?;
        }
        let launch = agent.request.clone();
        if launch.as_ref().is_some_and(|agent| {
            identity
                .as_ref()
                .is_some_and(|identity| identity != &agent.terminal)
        }) {
            return Err(WireBackendError::invalid(
                "terminal identity disagrees with agent admission",
            ));
        }
        let mut state = self.state.lock_or_recover();
        state.terminals.retain(|_, terminal| {
            let finished = terminal.output.lock_or_recover().finished;
            !finished.is_some_and(|at| at.elapsed() >= EXIT_RETENTION)
        });
        if state.stopping {
            return Err(failure(
                WireErrorCode::Stopping,
                "daemon PTY service is stopping",
            ));
        }
        if let Some(identity) = &identity
            && let Some((id, terminal)) = state.terminals.iter().find(|(_, terminal)| {
                terminal.workspace == workspace
                    && terminal.identity.as_ref() == Some(identity)
                    && terminal.output.lock_or_recover().finished.is_none()
            })
        {
            if terminal.service != service {
                return Err(failure(
                    WireErrorCode::StaleService,
                    "terminal identity belongs to another service",
                ));
            }
            if terminal.closing.load(Ordering::Acquire) {
                return Err(failure(
                    WireErrorCode::Stopping,
                    "terminal identity is still being closed",
                ));
            }
            if !terminal.matches_launch(launch.as_ref()) {
                return Err(failure(
                    WireErrorCode::Rejected,
                    "terminal identity belongs to another launch intent",
                ));
            }
            return Ok(*id);
        }
        let id = state
            .next
            .checked_add(1)
            .ok_or_else(|| failure(WireErrorCode::Busy, "PTY identity exhausted"))?;
        state.next = id;
        let (input, receive) = mpsc::sync_channel(64);
        let (wake, readiness) = wait::channel().map_err(io_failure)?;
        let terminal = Arc::new(Terminal {
            workspace,
            service,
            identity,
            launch,
            input,
            wake,
            observers: Mutex::new(Vec::new()),
            closing: AtomicBool::new(false),
            output: Mutex::new(Output {
                first: 0,
                bytes: VecDeque::new(),
                replay: replay::Replay::default(),
                status: WirePtyStatus::Starting,
                finished: None,
            }),
            worker: Mutex::new(None),
            agent: Mutex::new(None),
        });
        let owned = terminal.clone();
        let worker = spawn_terminal_worker(owned, root, size, receive, readiness, agent)
            .map_err(io_failure)?;
        *terminal.worker.lock_or_recover() = Some(worker);
        state.terminals.insert(id, terminal);
        Ok(id)
    }
    fn get(
        &self,
        workspace: &WorkspaceKey,
        service: &ServiceId,
        id: u64,
    ) -> Result<Arc<Terminal>, WireBackendError> {
        let state = self.state.lock_or_recover();
        let terminal = state
            .terminals
            .get(&id)
            .ok_or_else(|| failure(WireErrorCode::NotFound, "PTY is no longer retained"))?;
        if &terminal.workspace != workspace || &terminal.service != service {
            return Err(failure(
                WireErrorCode::Denied,
                "PTY belongs to another workspace incarnation",
            ));
        }
        Ok(terminal.clone())
    }
    /// Resolve a live logical identity without invoking adapter preparation or
    /// allocating a process. Missing native metadata must never imply Fresh.
    pub fn lookup(
        &self,
        workspace: &WorkspaceKey,
        service: &ServiceId,
        identity: &str,
        agent: Option<WirePtyAgentKind>,
    ) -> Result<WirePtyMapping, WireBackendError> {
        octarium_domain::workspace::WorkspaceTerminalId::parse(identity)
            .map_err(|error| WireBackendError::invalid(error.to_string()))?;
        let state = self.state.lock_or_recover();
        if state.stopping {
            return Err(failure(
                WireErrorCode::Stopping,
                "daemon PTY service is stopping",
            ));
        }
        let (id, terminal) = state
            .terminals
            .iter()
            .find(|(_, terminal)| {
                terminal.workspace == *workspace
                    && terminal.identity.as_deref() == Some(identity)
                    && terminal.output.lock_or_recover().finished.is_none()
            })
            .ok_or_else(|| {
                failure(
                    WireErrorCode::NotFound,
                    "saved terminal process is no longer running",
                )
            })?;
        if terminal.service != *service {
            return Err(failure(
                WireErrorCode::StaleService,
                "terminal identity belongs to another service",
            ));
        }
        if terminal.closing.load(Ordering::Acquire) {
            return Err(failure(
                WireErrorCode::Stopping,
                "terminal identity is still being closed",
            ));
        }
        if terminal.launch.as_ref().map(|launch| launch.kind) != agent {
            return Err(failure(
                WireErrorCode::Rejected,
                "terminal identity belongs to another launch intent",
            ));
        }
        let output = terminal.output.lock_or_recover();
        Ok(WirePtyMapping {
            schema: WIRE_SCHEMA_VERSION,
            workspace: WireWorkspaceKey::from(workspace),
            terminal: *id,
            first: output.first,
            next: output.first + output.bytes.len() as u64,
        })
    }
    pub fn mapping(
        &self,
        workspace: &WorkspaceKey,
        service: &ServiceId,
        id: u64,
    ) -> Result<WirePtyMapping, WireBackendError> {
        let terminal = self.get(workspace, service, id)?;
        let output = terminal.output.lock_or_recover();
        Ok(WirePtyMapping {
            schema: WIRE_SCHEMA_VERSION,
            workspace: WireWorkspaceKey::from(workspace),
            terminal: id,
            first: output.first,
            next: output.first + output.bytes.len() as u64,
        })
    }
    pub fn read(
        &self,
        workspace: &WorkspaceKey,
        service: &ServiceId,
        id: u64,
        cursor: u64,
    ) -> Result<WirePtyOutput, WireBackendError> {
        self.read_limit(workspace, service, id, cursor, READ_BYTES)
    }
    pub(crate) fn watch(
        &self,
        workspace: &WorkspaceKey,
        service: &ServiceId,
        id: u64,
        signal: &Arc<Notify>,
    ) -> Result<(), WireBackendError> {
        let terminal = self.get(workspace, service, id)?;
        let mut observers = terminal.observers.lock_or_recover();
        observers.retain(|s| s.strong_count() > 0);
        observers.push(Arc::downgrade(signal));
        Ok(())
    }
    pub(crate) fn read_limit(
        &self,
        workspace: &WorkspaceKey,
        service: &ServiceId,
        id: u64,
        cursor: u64,
        limit: usize,
    ) -> Result<WirePtyOutput, WireBackendError> {
        let terminal = self.get(workspace, service, id)?;
        let output = terminal.output.lock_or_recover();
        let end = output.first + output.bytes.len() as u64;
        if cursor > end {
            return Err(WireBackendError::invalid(
                "PTY cursor is ahead of the producer",
            ));
        }
        let gap = cursor < output.first;
        let start = cursor.max(output.first);
        let bytes: Vec<_> = output
            .bytes
            .iter()
            .skip((start - output.first) as usize)
            .take(limit.min(READ_BYTES))
            .copied()
            .collect();
        Ok(WirePtyOutput {
            schema: WIRE_SCHEMA_VERSION,
            first: output.first,
            next: start + bytes.len() as u64,
            gap,
            replay_prelude: if start == output.first {
                output.replay.prelude()
            } else {
                Vec::new()
            },
            bytes,
            status: output.status.clone(),
            agent: terminal
                .agent
                .lock_or_recover()
                .as_ref()
                .map(|r| WireTerminalAgentSnapshot::from_api(&r.snapshot()))
                .transpose()?,
        })
    }
    pub fn write(
        &self,
        workspace: &WorkspaceKey,
        service: &ServiceId,
        id: u64,
        bytes: Vec<u8>,
    ) -> Result<(), WireBackendError> {
        if bytes.is_empty() || bytes.len() > WRITE_BYTES {
            return Err(WireBackendError::invalid(
                "PTY writes require 1..=16384 bytes",
            ));
        }
        self.enqueue(
            workspace,
            service,
            id,
            Input::Write(input::Write::new(bytes, None)),
        )
    }
    /// Nonblocking admission; completion follows the original OS writes, outside
    /// authority locks. Dropping admitted work completes Failed, never replays it.
    pub(crate) fn write_observed(
        &self,
        workspace: &WorkspaceKey,
        service: &ServiceId,
        id: u64,
        bytes: Vec<u8>,
        completion: WriteCompletion,
    ) {
        let invalid = bytes.is_empty() || bytes.len() > WRITE_BYTES;
        let write = input::Write::new(bytes, Some(completion));
        if invalid {
            write.reject();
            return;
        }
        let terminal = match self.get(workspace, service, id) {
            Ok(terminal) => terminal,
            Err(_) => {
                write.reject();
                return;
            }
        };
        if terminal.closing.load(Ordering::Acquire)
            || terminal.output.lock_or_recover().finished.is_some()
        {
            write.reject();
            return;
        }
        match terminal.input.try_send(Input::Write(write)) {
            Ok(()) => {
                let _ = terminal.wake.notify();
            }
            Err(
                mpsc::TrySendError::Full(Input::Write(write))
                | mpsc::TrySendError::Disconnected(Input::Write(write)),
            ) => write.reject(),
            Err(_) => unreachable!("write admission returns the original write"),
        }
    }
    pub fn resize(
        &self,
        workspace: &WorkspaceKey,
        service: &ServiceId,
        id: u64,
        size: WirePtySize,
    ) -> Result<(), WireBackendError> {
        validate_size(size)?;
        self.enqueue(workspace, service, id, Input::Resize(size))
    }
    fn enqueue(
        &self,
        workspace: &WorkspaceKey,
        service: &ServiceId,
        id: u64,
        input: Input,
    ) -> Result<(), WireBackendError> {
        let terminal = self.get(workspace, service, id)?;
        if terminal.closing.load(Ordering::Acquire)
            || terminal.output.lock_or_recover().finished.is_some()
        {
            return Err(failure(WireErrorCode::Stopping, "PTY is closed"));
        }
        terminal
            .input
            .try_send(input)
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => {
                    failure(WireErrorCode::Busy, "PTY input queue is full")
                }
                mpsc::TrySendError::Disconnected(_) => {
                    failure(WireErrorCode::Stopping, "PTY worker is closed")
                }
            })?;
        let _ = terminal.wake.notify();
        Ok(())
    }
    pub fn close(
        &self,
        workspace: &WorkspaceKey,
        service: &ServiceId,
        id: u64,
    ) -> Result<(), WireBackendError> {
        let terminal = self.get(workspace, service, id)?;
        terminal.close();
        // The client may retire the tab only after the child and adapter
        // configuration have been cleaned up, not merely signalled.
        terminal.join_until(Instant::now() + Duration::from_secs(4))
    }
    pub(crate) fn has_workspace_terminals(&self, workspace: &WorkspaceKey) -> bool {
        self.state
            .lock_or_recover()
            .terminals
            .values()
            .any(|terminal| {
                &terminal.workspace == workspace
                    && (!matches!(
                        terminal.output.lock_or_recover().status,
                        WirePtyStatus::Exited { .. } | WirePtyStatus::Failed { .. }
                    ) || terminal
                        .worker
                        .lock_or_recover()
                        .as_ref()
                        .is_some_and(|worker| !worker.is_finished()))
            })
    }

    pub fn retire(&self, workspace: &WorkspaceKey) {
        let state = self.state.lock_or_recover();
        for terminal in state
            .terminals
            .values()
            .filter(|t| &t.workspace == workspace)
        {
            terminal.close();
        }
    }
    /// Close and join only the captured workspace's processes. Observing
    /// `closing` alone is not evidence that children or hook custody ended.
    pub fn drain_workspace(
        &self,
        workspace: &WorkspaceKey,
        deadline: Instant,
    ) -> Result<(), WireBackendError> {
        self.retire(workspace);
        let terminals: Vec<_> = self
            .state
            .lock_or_recover()
            .terminals
            .values()
            .filter(|terminal| &terminal.workspace == workspace)
            .cloned()
            .collect();
        for terminal in terminals {
            terminal.join_until(deadline)?;
        }
        self.state
            .lock_or_recover()
            .terminals
            .retain(|_, terminal| &terminal.workspace != workspace);
        Ok(())
    }
    pub fn begin_shutdown(&self) {
        let mut state = self.state.lock_or_recover();
        state.stopping = true;
        for terminal in state.terminals.values() {
            terminal.close();
        }
    }
    pub fn drain(&self, deadline: Instant) -> Result<(), WireBackendError> {
        self.begin_shutdown();
        let terminals: Vec<_> = self
            .state
            .lock_or_recover()
            .terminals
            .values()
            .cloned()
            .collect();
        for terminal in terminals {
            terminal.join_until(deadline)?;
        }
        Ok(())
    }
}
impl Drop for PtyService {
    fn drop(&mut self) {
        self.begin_shutdown();
    }
}
impl Terminal {
    /// Test hook: the owner is a runtime task rather than a dedicated thread.
    #[cfg(test)]
    fn runs_as_runtime_task(&self) -> bool {
        self.worker
            .lock_or_recover()
            .as_ref()
            .is_some_and(|worker| matches!(worker, Worker::Task { .. }))
    }

    fn join_until(&self, deadline: Instant) -> Result<(), WireBackendError> {
        loop {
            let worker = match self.worker.try_lock() {
                Ok(worker) => Some(worker),
                Err(std::sync::TryLockError::Poisoned(error)) => Some(error.into_inner()),
                Err(std::sync::TryLockError::WouldBlock) => None,
            };
            if let Some(mut worker) = worker
                && worker.as_ref().is_none_or(Worker::is_finished)
            {
                return worker.take().map_or(Ok(()), |worker| {
                    worker
                        .join()
                        .map_err(|_| failure(WireErrorCode::WorkerFailed, "PTY join failed"))
                });
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(failure(
                    WireErrorCode::DeadlineExceeded,
                    "PTY cleanup deadline exceeded",
                ));
            }
            thread::sleep(remaining.min(Duration::from_millis(2)));
        }
    }

    fn output_changed(&self) {
        self.observers.lock_or_recover().retain(|observer| {
            if let Some(signal) = observer.upgrade() {
                signal.notify_one();
                true
            } else {
                false
            }
        });
    }
    fn matches_launch(&self, requested: Option<&WirePtyAgent>) -> bool {
        match (self.launch.as_ref(), requested) {
            (None, None) => true,
            (Some(initial), Some(requested))
                if initial.terminal == requested.terminal && initial.kind == requested.kind =>
            {
                // A saved Dock leaf carries the currently observed native target,
                // not necessarily the fresh/resume intent used to start this PTY.
                // Once selection is observed, even an exact original intent must
                // not reattach to a different (or explicitly cleared) session.
                if let Some(locator) = &requested.restore {
                    return self
                        .agent
                        .lock_or_recover()
                        .as_ref()
                        .is_some_and(|reporter| {
                            let snapshot = reporter.snapshot();
                            snapshot.resume_observed
                                && snapshot.kind == requested.kind.into()
                                && snapshot.resume_locator.as_ref() == Some(locator)
                        });
                }
                initial == requested
            }
            _ => false,
        }
    }
    fn close(&self) {
        if !self.closing.swap(true, Ordering::AcqRel)
            && let Some(reporter) = self.agent.lock_or_recover().as_ref()
        {
            reporter.observe(Observation::Stopping);
        }
        let _ = self.wake.notify();
    }
    fn append(&self, bytes: &[u8]) {
        let mut output = self.output.lock_or_recover();
        output.bytes.extend(bytes);
        if output.bytes.len() > OUTPUT_BYTES {
            let remove = output.bytes.len() - OUTPUT_BYTES;
            let Output { bytes, replay, .. } = &mut *output;
            let (front, back) = bytes.as_slices();
            replay.evict(&front[..remove.min(front.len())]);
            replay.evict(&back[..remove.saturating_sub(front.len())]);
            bytes.drain(..remove);
            output.first += remove as u64;
        }
        drop(output);
        self.output_changed();
    }
}
fn validate_size(size: WirePtySize) -> Result<(), WireBackendError> {
    if size.rows == 0 || size.columns == 0 || size.rows > 1000 || size.columns > 1000 {
        Err(WireBackendError::invalid(
            "PTY dimensions require 1..=1000 rows and columns",
        ))
    } else {
        Ok(())
    }
}
fn pty_size(size: WirePtySize) -> PtySize {
    PtySize {
        rows: size.rows,
        cols: size.columns,
        pixel_width: size.pixel_width,
        pixel_height: size.pixel_height,
    }
}
fn failure(code: WireErrorCode, detail: impl Into<String>) -> WireBackendError {
    WireBackendError::new(code, detail)
}
fn io_failure(error: impl std::fmt::Display) -> WireBackendError {
    failure(WireErrorCode::WorkerFailed, error.to_string())
}

struct Child {
    child: Box<dyn portable_pty::Child + Send + Sync>,
    process: Option<u32>,
    foreground: Option<libc::pid_t>,
}
impl Drop for Child {
    fn drop(&mut self) {
        // Unwind and I/O-error paths retain the same process-group custody as
        // normal close. Never abandon a foreground child when the shell dies.
        if let Some(process) = self.process {
            signal_groups(process, self.foreground, libc::SIGKILL);
        }
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
fn signal_groups(shell: u32, foreground: Option<libc::pid_t>, signal: libc::c_int) {
    if let Some(group) = foreground.filter(|group| {
        *group > 0
            && unsafe { libc::getsid(*group) } == shell as i32
            && *group != unsafe { libc::getpgrp() }
    }) {
        unsafe {
            libc::kill(-group, signal);
        }
    }
    if shell > 0
        && shell <= i32::MAX as u32
        && unsafe { libc::getsid(shell as i32) } == shell as i32
        && shell as i32 != unsafe { libc::getpgrp() }
    {
        unsafe {
            libc::kill(-(shell as i32), signal);
        }
    }
}
/// One terminal's owner. It is a task when a runtime is current and a thread
/// otherwise, so every call site keeps the same finish/join contract.
enum Worker {
    Thread(JoinHandle<()>),
    Task {
        handle: tokio::task::JoinHandle<()>,
        done: Arc<(Mutex<bool>, Condvar)>,
    },
}

impl Worker {
    fn is_finished(&self) -> bool {
        match self {
            Self::Thread(handle) => handle.is_finished(),
            Self::Task { handle, done } => *done.0.lock_or_recover() || handle.is_finished(),
        }
    }

    fn join(self) -> thread::Result<()> {
        match self {
            Self::Thread(handle) => handle.join(),
            Self::Task { handle, done } => {
                let guard = done.0.lock_or_recover();
                let guard = done
                    .1
                    .wait_while(guard, |finished| !*finished && !handle.is_finished())
                    .unwrap_or_else(|poison| poison.into_inner());
                if *guard {
                    Ok(())
                } else {
                    Err(Box::new("PTY task ended abnormally"))
                }
            }
        }
    }
}

enum Outcome {
    Result(anyhow::Result<u32>),
    Panicked,
}

/// Publish one terminal's terminal state exactly once, including on unwind.
fn finish(owned: &Terminal, outcome: Outcome) {
    if let Some(reporter) = owned.agent.lock_or_recover().as_ref() {
        match &outcome {
            Outcome::Result(Ok(code)) => reporter.observe(Observation::Exited {
                code: owned.launch.as_ref().map(|_| *code),
            }),
            Outcome::Result(_) if owned.launch.is_none() => {
                // A discovered foreground process was already alive; worker
                // failure is not evidence that it failed to start.
                reporter.observe(Observation::Exited { code: None });
            }
            _ => reporter.observe(Observation::StartFailed),
        }
    }
    let mut output = owned.output.lock_or_recover();
    match outcome {
        Outcome::Result(Ok(code)) => output.status = WirePtyStatus::Exited { code },
        Outcome::Result(Err(error)) => {
            output.status = WirePtyStatus::Failed {
                detail: error.to_string(),
            }
        }
        Outcome::Panicked => {
            output.status = WirePtyStatus::Failed {
                detail: "PTY worker panicked".into(),
            }
        }
    }
    output.finished = Some(Instant::now());
    drop(output);
    owned.output_changed();
}

fn spawn_terminal_worker(
    owned: Arc<Terminal>,
    root: PathBuf,
    size: WirePtySize,
    receive: mpsc::Receiver<Input>,
    readiness: wait::Wait,
    agent: AgentLaunch,
) -> std::io::Result<Worker> {
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        let done = Arc::new((Mutex::new(false), Condvar::new()));
        let task_done = Arc::clone(&done);
        let task_owned = Arc::clone(&owned);
        let task = handle.spawn(async move {
            struct Publish {
                owned: Arc<Terminal>,
                outcome: Option<Outcome>,
                done: Arc<(Mutex<bool>, Condvar)>,
            }
            impl Drop for Publish {
                fn drop(&mut self) {
                    finish(
                        &self.owned,
                        self.outcome.take().unwrap_or(Outcome::Panicked),
                    );
                    *self.done.0.lock_or_recover() = true;
                    self.done.1.notify_all();
                }
            }
            let mut publish = Publish {
                owned: Arc::clone(&task_owned),
                outcome: None,
                done: task_done,
            };
            let outcome = run(task_owned, root, size, receive, readiness, agent).await;
            publish.outcome = Some(Outcome::Result(outcome));
        });
        return Ok(Worker::Task { handle: task, done });
    }
    // Standalone callers and tests have no ambient runtime.
    let handle = thread::Builder::new()
        .name("daemon-pty".into())
        .spawn(move || {
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                fallback_runtime().block_on(run(
                    Arc::clone(&owned),
                    root,
                    size,
                    receive,
                    readiness,
                    agent,
                ))
            }));
            finish(
                &owned,
                match outcome {
                    Ok(result) => Outcome::Result(result),
                    Err(_) => Outcome::Panicked,
                },
            );
        })?;
    Ok(Worker::Thread(handle))
}

fn fallback_runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("PTY fallback runtime starts")
    })
}

/// Setup on the blocking pool, then the readiness loop on the shared runtime.
async fn run(
    terminal: Arc<Terminal>,
    root: PathBuf,
    size: WirePtySize,
    receive: mpsc::Receiver<Input>,
    readiness: wait::Wait,
    agent: AgentLaunch,
) -> anyhow::Result<u32> {
    let setup_terminal = Arc::clone(&terminal);
    let prepared = tokio::task::spawn_blocking(move || setup(&setup_terminal, root, size, agent))
        .await
        .map_err(|error| anyhow::anyhow!("PTY setup did not complete: {error}"))??;
    match prepared {
        Some(prepared) => drive(&terminal, prepared, receive, readiness).await,
        None => Ok(0),
    }
}

/// Blocking part of one terminal: native configuration, PTY allocation, child
/// spawn and the `Running` publication. It runs on a blocking task because the
/// adapter helpers may execute a helper process before any I/O starts.
fn setup(
    terminal: &Terminal,
    root: PathBuf,
    size: WirePtySize,
    agent: AgentLaunch,
) -> anyhow::Result<Option<Prepared>> {
    if terminal.closing.load(Ordering::Acquire) {
        return Ok(None);
    }
    // Keep native configuration alive until AFTER Child's kill/wait guard has
    // finished, on normal exit, I/O failure and unwinding alike.
    let prepared = if let Some(request) = agent.request {
        let id = octarium_domain::workspace::WorkspaceTerminalId::parse(&request.terminal)
            .map_err(anyhow::Error::msg)?;
        let kind = request.kind.into();
        let reporter = agent.admission.admit(id, kind)?;
        *terminal.agent.lock_or_recover() = Some(reporter);
        let helper = std::env::current_exe()?;
        let prepared = match request.restore {
            Some(locator) => octarium_terminal_agents::PreparedAgent::restore_cancellable(
                &octarium_api::terminal_agents::TerminalAgentRestore::new(kind)
                    .with_locator(Some(locator)),
                &helper,
                &root,
                &|| terminal.closing.load(Ordering::Acquire),
            ),
            None => octarium_terminal_agents::PreparedAgent::prepare_in_cancellable(
                kind,
                &helper,
                &root,
                &|| terminal.closing.load(Ordering::Acquire),
            ),
        }
        .map_err(anyhow::Error::msg)?;
        Some(prepared)
    } else {
        None
    };
    let integration = if prepared.is_none() {
        std::env::current_exe()
            .ok()
            .and_then(|helper| octarium_terminal_agents::ShellIntegration::prepare(&helper).ok())
    } else {
        None
    };
    let foreground_observer = if prepared.is_none() {
        let id = terminal
            .identity
            .as_deref()
            .map(octarium_domain::workspace::WorkspaceTerminalId::parse)
            .transpose()
            .map_err(anyhow::Error::msg)?
            .unwrap_or_default();
        Some(foreground::Observer::new(agent.admission, id))
    } else {
        None
    };
    if terminal.closing.load(Ordering::Acquire) {
        return Ok(None);
    }
    let pair = native_pty_system().openpty(pty_size(size))?;
    let portable_pty::PtyPair { master, slave } = pair;
    let reader = master.try_clone_reader()?;
    let writer = master.take_writer()?;
    let fd = master
        .as_raw_fd()
        .ok_or_else(|| anyhow::anyhow!("PTY has no Unix descriptor"))?;
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags == -1 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } == -1 {
        return Err(std::io::Error::last_os_error().into());
    }
    let shell = std::env::var_os("SHELL")
        .filter(|s| std::path::Path::new(s).is_absolute())
        .unwrap_or_else(|| "/bin/sh".into());
    let mut command = if let Some(prepared) = &prepared {
        let mut command = CommandBuilder::new(prepared.executable());
        command.args(prepared.arguments());
        for (name, value) in prepared.environment() {
            command.env(name, value);
        }
        command
    } else {
        let mut command = CommandBuilder::new(&shell);
        match integration
            .as_ref()
            .and_then(|i| i.configure(std::path::Path::new(&shell)).ok())
        {
            Some((arguments, environment)) => {
                command.args(arguments);
                for (name, value) in environment {
                    command.env(name, value);
                }
            }
            None => {
                command.arg("-l");
            }
        }
        command
    };
    command.cwd(root);
    command.env("TERM", "xterm-256color");
    let mut child = Child {
        child: slave.spawn_command(command)?,
        process: None,
        foreground: None,
    };
    let process = child
        .child
        .process_id()
        .ok_or_else(|| anyhow::anyhow!("PTY child has no process identity"))?;
    child.process = Some(process);
    drop(slave);
    terminal.output.lock_or_recover().status = WirePtyStatus::Running;
    terminal.output_changed();
    if let Some(reporter) = terminal.agent.lock_or_recover().as_ref() {
        reporter.observe(Observation::Started);
        if prepared.as_ref().is_some_and(|p| !p.supported()) {
            reporter.observe(Observation::Unsupported);
        }
    }
    Ok(Some(Prepared {
        master,
        reader,
        writer,
        fd,
        child,
        process,
        prepared,
        integration,
        observer: foreground_observer,
    }))
}

/// One live terminal process. The master keeps the descriptor; `reader` and
/// `writer` are duplicates that share its nonblocking file description.
struct Prepared {
    master: Box<dyn portable_pty::MasterPty + Send>,
    reader: Box<dyn Read + Send>,
    writer: Box<dyn Write + Send>,
    fd: std::os::fd::RawFd,
    child: Child,
    process: u32,
    prepared: Option<octarium_terminal_agents::PreparedAgent>,
    integration: Option<octarium_terminal_agents::ShellIntegration>,
    observer: Option<foreground::Observer>,
}

/// One readiness-driven turn per wakeup. Reads and writes happen inside
/// `try_io`, so a `WouldBlock` clears the cached edge instead of spinning or
/// losing a wakeup; every other step is the original bounded loop body.
async fn drive(
    terminal: &Terminal,
    prepared: Prepared,
    receive: mpsc::Receiver<Input>,
    readiness: wait::Wait,
) -> anyhow::Result<u32> {
    let Prepared {
        master,
        reader,
        writer,
        fd,
        mut child,
        process,
        mut prepared,
        integration,
        observer: mut foreground_observer,
    } = prepared;
    let mut reader = reader;
    let mut writer = writer;
    let pty = pty_async_fd(fd)?;
    let wake = readiness.into_async()?;
    let mut sigchld = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::child()).ok();
    let mut observer_failed = false;
    let mut pending = input::Pending::default();
    let mut stopping = None;
    let mut escalated = false;
    let mut foreground = None;
    let mut exited = None;
    let mut eof = false;
    // Set when the last read attempt observed `WouldBlock`, which is what the
    // exit grace period keys on.
    let mut drained = false;
    loop {
        if !observer_failed && let Some(prepared) = &mut prepared {
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| prepared.drain())) {
                Ok(events) => {
                    let reporter = terminal.agent.lock_or_recover().clone();
                    if let Some(reporter) = reporter {
                        for event in events {
                            if matches!(event, Observation::StartFailed) {
                                terminal.close();
                            }
                            reporter.observe(event);
                        }
                    }
                }
                Err(_) => {
                    observer_failed = true;
                    terminal.close();
                    if let Some(reporter) = terminal.agent.lock_or_recover().as_ref() {
                        reporter.observe(Observation::StartFailed);
                    }
                }
            }
        }
        child.foreground = master.process_group_leader();
        if !terminal.closing.load(Ordering::Acquire)
            && let Some(observer) = &mut foreground_observer
        {
            observer.poll(terminal, process, child.foreground, integration.as_ref());
        }
        if terminal.closing.load(Ordering::Acquire) && stopping.is_none() {
            stopping = Some(Instant::now());
            pending.clear();
            foreground = master.process_group_leader();
            signal_groups(process, foreground, libc::SIGHUP);
        }
        if !escalated && stopping.is_some_and(|at| at.elapsed() >= Duration::from_millis(500)) {
            signal_groups(process, foreground, libc::SIGKILL);
            let _ = child.child.kill();
            escalated = true;
        }
        for _ in 0..64 {
            // Keep the channel backpressured instead of consuming input that
            // cannot fit in the worker's independent 1 MiB pending byte budget.
            if pending.len() > INPUT_BYTES - WRITE_BYTES {
                break;
            }
            match receive.try_recv() {
                Ok(Input::Write(write)) if stopping.is_none() => pending.push(write),
                Ok(Input::Resize(size)) if stopping.is_none() => master.resize(pty_size(size))?,
                Ok(_) => {}
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    terminal.close();
                    break;
                }
            }
        }
        if !pending.is_empty() && stopping.is_none() {
            // A pty master does not reliably signal writability through kqueue,
            // so each turn attempts one bounded write instead of waiting for it.
            match write_pending(&mut writer, &mut pending) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(error.into()),
            }
        }
        if exited.is_none()
            && let Some(status) = child.child.try_wait()?
        {
            exited = Some((status.exit_code(), Instant::now()));
        }
        if let Some((code, at)) = exited
            && (eof || (drained && at.elapsed() >= Duration::from_millis(100)))
        {
            return Ok(code);
        }
        let deadline = tokio::time::Instant::now() + Duration::from_millis(100);
        tokio::select! {
            ready = pty.readable(), if !eof => {
                if let Ok(mut guard) = ready {
                    match guard.try_io(|_| read_available(&mut reader, terminal, &mut eof)) {
                        Ok(Ok(())) => drained = false,
                        Ok(Err(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            drained = true;
                        }
                        Ok(Err(error)) => return Err(error.into()),
                        Err(_) => {}
                    }
                }
            }
            ready = wake.readable() => {
                if let Ok(mut guard) = ready {
                    let _ = guard.try_io(|inner| drain_wake(&inner.get_ref().0));
                }
            }
            () = wait_child_signal(sigchld.as_mut()) => {}
            () = tokio::time::sleep_until(deadline) => {}
        }
    }
}

/// Read one bounded burst. `WouldBlock` is returned so the readiness guard can
/// clear its cached edge; EOF and `EIO` both end the readable side.
fn read_available(
    reader: &mut (impl Read + ?Sized),
    terminal: &Terminal,
    eof: &mut bool,
) -> std::io::Result<()> {
    let mut bytes = [0; 16 << 10];
    for _ in 0..16 {
        match reader.read(&mut bytes) {
            Ok(0) => {
                *eof = true;
                return Ok(());
            }
            Ok(n) => terminal.append(&bytes[..n]),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                return Err(error);
            }
            Err(error) if error.raw_os_error() == Some(libc::EIO) => {
                *eof = true;
                return Ok(());
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Write the front of the bounded FIFO once, preserving original boundaries.
fn write_pending(
    writer: &mut (impl Write + ?Sized),
    pending: &mut input::Pending,
) -> std::io::Result<()> {
    match writer.write(pending.front()) {
        Ok(0) => Err(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            "PTY write closed",
        )),
        Ok(n) => {
            pending.advance(n);
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => Ok(()),
        Err(error) => Err(error),
    }
}

fn drain_wake(wake: &std::fs::File) -> std::io::Result<()> {
    let mut bytes = [0; 64];
    loop {
        match (&mut &*wake).read(&mut bytes) {
            Ok(0) => return Ok(()),
            Ok(_) => {}
            // Returned so the readiness guard clears the cached edge; otherwise
            // the wake branch stays "ready" and the loop spins on it.
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return Err(error),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}

async fn wait_child_signal(sigchld: Option<&mut tokio::signal::unix::Signal>) {
    match sigchld {
        Some(signal) => {
            let _ = signal.recv().await;
        }
        None => tokio::time::sleep(Duration::from_millis(20)).await,
    }
}

/// The PTY master, duplicated so readiness registration owns its own handle.
struct PipeFd(std::fs::File);
impl std::os::fd::AsRawFd for PipeFd {
    fn as_raw_fd(&self) -> std::os::fd::RawFd {
        std::os::fd::AsRawFd::as_raw_fd(&self.0)
    }
}

fn pty_async_fd(fd: std::os::fd::RawFd) -> std::io::Result<tokio::io::unix::AsyncFd<PipeFd>> {
    // SAFETY: `dup` returns a new owned descriptor or -1.
    let duplicated = unsafe { libc::dup(fd) };
    if duplicated < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the descriptor is freshly owned and not used elsewhere.
    let owned = unsafe { std::os::fd::OwnedFd::from_raw_fd(duplicated) };
    tokio::io::unix::AsyncFd::with_interest(
        PipeFd(std::fs::File::from(owned)),
        tokio::io::Interest::READABLE | tokio::io::Interest::WRITABLE,
    )
}

pub fn answer(
    state: &super::state::DaemonState,
    origin: u64,
    request: &octarium_protocol::OperationRequest,
) -> octarium_protocol::Outcome {
    let result = (|| -> Result<serde_json::Value, WireBackendError> {
        if request.name.as_str() == OPERATION_PTY_LOOKUP {
            let body: WirePtyLookup =
                serde_json::from_value(request.arguments.clone()).map_err(io_failure)?;
            schema(body.schema)?;
            let workspace = body.workspace.to_api()?;
            let service = state.handle(origin, &workspace)?.identity();
            return serde_json::to_value(state.pty.lookup(
                &workspace,
                &service,
                &body.terminal,
                body.agent,
            )?)
            .map_err(io_failure);
        }
        if request.name.as_str() == OPERATION_PTY_OPEN {
            let body: WirePtyOpen =
                serde_json::from_value(request.arguments.clone()).map_err(io_failure)?;
            schema(body.schema)?;
            let workspace = body.workspace.to_api()?;
            state.handle(origin, &workspace)?;
            // Resolve only the pre-effect registry read under bounded Busy
            // observation. Never retry an admitted PTY open/spawn.
            let root = state.file_workspace_root(&workspace)?;
            let mapping = state.open_pty(
                origin,
                workspace.clone(),
                root,
                body.size,
                body.terminal,
                body.agent,
            )?;
            return serde_json::to_value(mapping).map_err(io_failure);
        }
        let target: WirePtyTarget = if request.name.as_str() == OPERATION_PTY_READ
            || request.name.as_str() == OPERATION_PTY_WRITE
            || request.name.as_str() == OPERATION_PTY_RESIZE
        {
            serde_json::from_value(
                request
                    .arguments
                    .get("target")
                    .cloned()
                    .ok_or_else(|| WireBackendError::invalid("PTY target missing"))?,
            )
            .map_err(io_failure)?
        } else {
            serde_json::from_value(request.arguments.clone()).map_err(io_failure)?
        };
        schema(target.schema)?;
        let workspace = target.workspace.to_api()?;
        let service = state.handle(origin, &workspace)?.identity();
        match request.name.as_str() {
            OPERATION_PTY_MAPPING => {
                serde_json::to_value(state.pty.mapping(&workspace, &service, target.terminal)?)
                    .map_err(io_failure)
            }
            OPERATION_PTY_READ => {
                let body: WirePtyRead =
                    serde_json::from_value(request.arguments.clone()).map_err(io_failure)?;
                serde_json::to_value(state.pty.read(
                    &workspace,
                    &service,
                    target.terminal,
                    body.cursor,
                )?)
                .map_err(io_failure)
            }
            OPERATION_PTY_WRITE => {
                let body: WirePtyWrite =
                    serde_json::from_value(request.arguments.clone()).map_err(io_failure)?;
                state
                    .pty
                    .write(&workspace, &service, target.terminal, body.bytes)?;
                Ok(serde_json::Value::Null)
            }
            OPERATION_PTY_RESIZE => {
                let body: WirePtyResize =
                    serde_json::from_value(request.arguments.clone()).map_err(io_failure)?;
                state
                    .pty
                    .resize(&workspace, &service, target.terminal, body.size)?;
                Ok(serde_json::Value::Null)
            }
            OPERATION_PTY_CLOSE => {
                state.pty.close(&workspace, &service, target.terminal)?;
                Ok(serde_json::Value::Null)
            }
            _ => Err(failure(WireErrorCode::Unsupported, "unknown PTY operation")),
        }
    })();
    match result {
        Ok(value) => crate::ipc::outcome::completed(&value),
        Err(error) => crate::ipc::outcome::failed(error),
    }
}
fn schema(value: u32) -> Result<(), WireBackendError> {
    if octarium_wire::schema_is_supported(value) {
        Ok(())
    } else {
        Err(WireBackendError::invalid("PTY schema mismatch"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terminal(workspace: WorkspaceKey, service: ServiceId) -> Terminal {
        let (input, _receive) = mpsc::sync_channel(1);
        let (wake, _readiness) = wait::channel().expect("wake channel");
        Terminal {
            workspace,
            service,
            identity: None,
            launch: None,
            input,
            wake,
            observers: Mutex::new(Vec::new()),
            closing: AtomicBool::new(false),
            output: Mutex::new(Output {
                first: 0,
                bytes: VecDeque::new(),
                replay: replay::Replay::default(),
                status: WirePtyStatus::Running,
                finished: None,
            }),
            worker: Mutex::new(None),
            agent: Mutex::new(None),
        }
    }

    #[test]
    fn saved_identity_lookup_never_spawns_and_fences_product_service_and_exit() {
        let backend = octarium_api::BackendId::parse("lookup").unwrap();
        let service = octarium_api::identity::allocate_service_id_or_panic(backend.clone());
        let workspace = WorkspaceKey {
            backend: backend.clone(),
            workspace: octarium_domain::workspace::WorkspaceId::new(),
        };
        let identity = octarium_domain::workspace::WorkspaceTerminalId::new();
        let pty = PtyService::default();
        for _ in 0..3 {
            assert_eq!(
                pty.lookup(
                    &workspace,
                    &service,
                    identity.as_str(),
                    Some(WirePtyAgentKind::Pi)
                )
                .unwrap_err()
                .code,
                WireErrorCode::NotFound
            );
        }
        assert_eq!(pty.state.lock().unwrap().next, 0);
        assert!(pty.state.lock().unwrap().terminals.is_empty());
        let mut live = terminal(workspace.clone(), service.clone());
        live.identity = Some(identity.as_str().into());
        live.launch = Some(WirePtyAgent {
            terminal: identity.as_str().into(),
            kind: WirePtyAgentKind::Pi,
            restore: Some("original-exact-session".into()),
        });
        let live = Arc::new(live);
        pty.state.lock().unwrap().terminals.insert(7, live.clone());
        assert_eq!(
            pty.lookup(
                &workspace,
                &service,
                identity.as_str(),
                Some(WirePtyAgentKind::Pi)
            )
            .unwrap()
            .terminal,
            7
        );
        assert_eq!(
            pty.lookup(
                &workspace,
                &service,
                identity.as_str(),
                Some(WirePtyAgentKind::Codex)
            )
            .unwrap_err()
            .code,
            WireErrorCode::Rejected
        );
        assert_eq!(
            pty.lookup(&workspace, &service, identity.as_str(), None)
                .unwrap_err()
                .code,
            WireErrorCode::Rejected
        );
        let other = octarium_api::identity::allocate_service_id_or_panic(backend);
        assert_eq!(
            pty.lookup(
                &workspace,
                &other,
                identity.as_str(),
                Some(WirePtyAgentKind::Pi)
            )
            .unwrap_err()
            .code,
            WireErrorCode::StaleService
        );
        live.closing.store(true, Ordering::Release);
        assert_eq!(
            pty.lookup(
                &workspace,
                &service,
                identity.as_str(),
                Some(WirePtyAgentKind::Pi)
            )
            .unwrap_err()
            .code,
            WireErrorCode::Stopping
        );
        live.output.lock().unwrap().finished = Some(Instant::now());
        assert_eq!(
            pty.lookup(
                &workspace,
                &service,
                identity.as_str(),
                Some(WirePtyAgentKind::Pi)
            )
            .unwrap_err()
            .code,
            WireErrorCode::NotFound
        );
        assert_eq!(pty.state.lock().unwrap().next, 0, "lookup never allocates");
    }

    #[test]
    fn mapping_starts_new_observers_inside_the_retained_window() {
        let backend = octarium_api::BackendId::parse("pty-mapping").unwrap();
        let service = octarium_api::identity::allocate_service_id_or_panic(backend.clone());
        let workspace = WorkspaceKey {
            backend,
            workspace: octarium_domain::workspace::WorkspaceId::parse("workspace").unwrap(),
        };
        let pty = PtyService::default();
        let terminal = Arc::new(terminal(workspace.clone(), service.clone()));
        terminal.append(&vec![b'x'; OUTPUT_BYTES + 32]);
        pty.state.lock().unwrap().terminals.insert(7, terminal);

        let mapping = pty.mapping(&workspace, &service, 7).unwrap();
        assert_eq!(mapping.first, 32);
        assert_eq!(mapping.next, (OUTPUT_BYTES + 32) as u64);
        let output = pty
            .read(&workspace, &service, 7, mapping.first)
            .expect("mapped output");
        assert!(!output.gap);
        assert_eq!(output.first, mapping.first);
        assert_eq!(output.next, mapping.first + READ_BYTES as u64);
    }
}
