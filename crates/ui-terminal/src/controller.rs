//! Explicit launch/attach custody for one NSH terminal observation.
//!
//! The worker owns the parser, the daemon PTY handle and every blocking call. A
//! mounted view owns an observation, never the daemon process: releasing it
//! detaches, while Close is the only operation that asks the daemon to end it.
//! Launch, attach and close publish the original outcome verbatim, and every
//! request is fenced by the generation of the source it was admitted for.
#![allow(
    dead_code,
    reason = "consumed once the App/Connection integration injects the owned controller"
)]
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

use octarium_api::{WorkspaceKey, terminal_agents::TerminalAgentSnapshot};
use octarium_domain::workspace::WorkspaceTerminalId;

use crate::{
    frame::TerminalFrame,
    pty::PtyOpener,
    runtime::{TerminalRuntime, TerminalSize},
    settlement::StartSettlement,
};

mod operation;
mod pointer;
pub use pointer::{PointerClaimError, PointerEffect, PointerLease, RemotePointer};
mod runtime;
#[cfg(test)]
mod tests;
mod wait;

use octarium_sync::PoisonExt;
use operation::Completion;
pub use operation::{AppliedResult, OperationId};
use runtime::{CloseSettlement, Runtime, ScopedFactory};

/// Bounded command queue; a saturated queue rejects instead of blocking the UI.
const COMMAND_QUEUE: usize = 16;
/// One coalescing publication turn.
const TURN: Duration = Duration::from_millis(16);
/// Bounded off-thread close settlement; the original handle survives a timeout.
const CLOSE_GRACE: Duration = Duration::from_secs(5);

/// One terminal's identity inside an acquired workspace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalScope {
    workspace: WorkspaceKey,
    root: PathBuf,
    terminal: WorkspaceTerminalId,
}

impl TerminalScope {
    pub fn new(workspace: WorkspaceKey, root: PathBuf, terminal: WorkspaceTerminalId) -> Self {
        Self {
            workspace,
            root,
            terminal,
        }
    }

    pub fn workspace(&self) -> &WorkspaceKey {
        &self.workspace
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn terminal(&self) -> &WorkspaceTerminalId {
        &self.terminal
    }
}

/// The observation state of one terminal, never the daemon process state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalState {
    /// No launch or attach was requested.
    Idle,
    /// Custody exists and the admitted factory is still running.
    Launching,
    /// The parser observes daemon output.
    Running,
    /// The daemon reported the process exited; the observation is still held.
    Exited,
    /// An explicit close is settling.
    Closing,
    /// The explicit close settled and the daemon process was confirmed closed.
    Closed,
    /// A close was attempted but its real outcome is a failure or unknown; the
    /// daemon process may still run, so this is never reported as `Closed`.
    CloseFailed,
    /// Launch, observation or close failed.
    Failed,
}

/// An admitted launch, attach or close whose receipt is retained verbatim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalReceiptKind {
    Launch,
    Attach,
    Close,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalReceipt {
    pub kind: TerminalReceiptKind,
    pub request: u64,
    pub generation: u64,
    pub result: Result<(), String>,
}

/// The latest immutable observation published to the native view.
#[derive(Clone)]
pub struct TerminalView {
    pub generation: u64,
    /// Advances once per captured frame; the view applies newer frames only.
    pub sequence: u64,
    pub state: TerminalState,
    pub detail: Option<String>,
    pub title: String,
    pub agent: Option<Arc<TerminalAgentSnapshot>>,
    pub size: TerminalSize,
    pub exit: Option<u32>,
    pub frame: Option<Arc<TerminalFrame>>,
    /// Requested `[foreground, background]` the frame palette resolves against.
    pub colors: [[u8; 3]; 2],
    /// Owner value: a new launch/attach observation is admissible right now.
    pub can_start: bool,
}

enum Command {
    Launch {
        request: u64,
        scope: TerminalScope,
        opener: PtyOpener,
    },
    Attach {
        request: u64,
        scope: TerminalScope,
        opener: PtyOpener,
        terminal: u64,
    },
    Write {
        generation: u64,
        bytes: Vec<u8>,
        /// Real apply outcome, reported after the runtime actually accepted it.
        applied: Completion,
    },
    Resize {
        generation: u64,
        size: TerminalSize,
        applied: Completion,
    },
    Select {
        generation: u64,
        start: (i32, u16),
        end: (i32, u16),
        block: bool,
        applied: Completion,
    },
    Scroll {
        generation: u64,
        delta: i32,
        applied: Completion,
    },
    Close {
        request: u64,
        generation: u64,
    },
    Dispose,
}

/// A non-blocking handle. Cloned handles share one worker; dropping all of them
/// detaches without closing the daemon process.
pub struct TerminalController {
    inner: Arc<Inner>,
}

/// Admission metadata shared by the controller and its worker. Locked only for
/// bookkeeping; `try_send` inside the same critical section linearizes admission
/// with dispose without ever blocking on IO or on the queue being full.
#[derive(Debug, Default)]
struct Admission {
    /// No new command is admitted; commands already accepted still run in FIFO.
    stopped: bool,
    /// The single launch/attach entry was consumed; a second one is refused.
    entry_used: bool,
}

struct Inner {
    pointer: Arc<Mutex<pointer::Custody>>,
    commands: SyncSender<Command>,
    view: Arc<Mutex<Option<Arc<TerminalView>>>>,
    receipts: Arc<Mutex<TerminalReceipts>>,
    generation: Arc<AtomicU64>,
    admission: Arc<Mutex<Admission>>,
    /// A completed explicit close is final; a later request cannot overwrite it.
    closed: Arc<AtomicBool>,
    display_active: Arc<AtomicBool>,
    recapture: Arc<AtomicBool>,

    colors: Arc<Mutex<Option<[[u8; 3]; 2]>>>,
}

/// The original launch/attach result and the close result are separate slots, so
/// a close admitted in the same turn can never overwrite an unobserved launch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerminalReceipts {
    pub terminal: Option<TerminalReceipt>,
    pub close: Option<TerminalReceipt>,
}

impl Clone for TerminalController {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        // Owner release stops admission only. The worker keeps any accepted launch
        // or close custody alive until it really settles, then detaches.
        let mut admission = self.admission.lock_or_recover();
        admission.stopped = true;
        // Independent of queue capacity: the worker reads the shared flag each turn.
        let _ = self.commands.try_send(Command::Dispose);
    }
}

impl TerminalController {
    pub fn start() -> std::io::Result<Self> {
        let (commands, queue) = mpsc::sync_channel(COMMAND_QUEUE);
        let view = Arc::new(Mutex::new(None));
        let receipts = Arc::new(Mutex::new(TerminalReceipts::default()));
        let generation = Arc::new(AtomicU64::new(0));
        let admission = Arc::new(Mutex::new(Admission::default()));
        let closed = Arc::new(AtomicBool::new(false));
        let display_active = Arc::new(AtomicBool::new(true));
        let worker_display = display_active.clone();
        let recapture = Arc::new(AtomicBool::new(false));
        let worker_recapture = recapture.clone();
        let colors = Arc::new(Mutex::new(None));
        let worker_colors = colors.clone();
        let pointer = Arc::new(Mutex::new(pointer::Custody::default()));
        let worker_pointer = pointer.clone();
        let memory = crate::memory::register();
        let worker_memory = memory.clone();
        let worker_view = view.clone();
        let worker_receipts = receipts.clone();
        let worker_generation = generation.clone();
        let worker_admission = admission.clone();
        let worker_closed = closed.clone();
        thread::Builder::new()
            .name("octarium-nsh-terminal".into())
            .spawn(move || {
                Worker {
                    pointer: worker_pointer,
                    commands: queue,
                    view: worker_view,
                    receipts: worker_receipts,
                    generation: worker_generation,
                    admission: worker_admission,
                    closed: worker_closed,
                    display_active: worker_display,
                    recapture: worker_recapture,
                    memory: worker_memory,
                    requested_colors: worker_colors,
                    capture_pending: false,
                    state: TerminalState::Idle,
                    detail: None,
                    title: String::new(),
                    agent: None,
                    size: TerminalSize::default(),
                    exit: None,
                    sequence: 0,
                    frame: None,
                    colors: [[0xdc, 0xdc, 0xdc], [0x14, 0x14, 0x14]],
                    settlement: None,
                    runtime: None,
                    generation_value: 0,
                    pending: None,
                    closing: None,
                    released: false,
                    dirty: true,
                }
                .run();
            })?;
        Ok(Self {
            inner: Arc::new(Inner {
                pointer,
                commands,
                view,
                receipts,
                generation,
                admission,
                closed,
                display_active,
                recapture,
                colors,
            }),
        })
    }

    /// Explicit launch: ensure the named terminal exists and observe it. Opening
    /// a panel never launches; only this call does.
    pub fn launch(
        &self,
        request: u64,
        scope: TerminalScope,
        opener: PtyOpener,
    ) -> Result<(), String> {
        self.send(Command::Launch {
            request,
            scope,
            opener,
        })
    }

    /// Admit a logical open/restore once, even before the worker publishes its
    /// first view. An existing entry (including an uncertain receipt) is retained,
    /// never retried or replaced.
    pub fn launch_once(
        &self,
        request: u64,
        scope: TerminalScope,
        opener: PtyOpener,
    ) -> Result<(), String> {
        self.send_entry(
            Command::Launch {
                request,
                scope,
                opener,
            },
            true,
        )
    }

    /// Refresh the observation of an existing daemon terminal without spawning.
    pub fn attach(
        &self,
        request: u64,
        scope: TerminalScope,
        opener: PtyOpener,
        terminal: u64,
    ) -> Result<(), String> {
        self.send(Command::Attach {
            request,
            scope,
            opener,
            terminal,
        })
    }

    /// Gate display capture only. Parsing, metadata and original operation
    /// receipts continue while hidden. The next visible turn captures fresh state.
    pub fn set_display_active(&self, active: bool) {
        if active && !self.inner.display_active.load(Ordering::Acquire) {
            // A hide/show can complete between worker turns. Set the request
            // before revealing demand so a worker cannot capture twice merely
            // because it observed demand before this invalidation.
            self.inner.recapture.store(true, Ordering::Release);
        }
        self.inner.display_active.store(active, Ordering::Release);
    }

    /// Update OSC default-color replies independently of terminal output.
    pub fn set_default_colors(&self, foreground: [u8; 3], background: [u8; 3]) {
        *self.inner.colors.lock_or_recover() = Some([foreground, background]);
    }

    /// Current observation generation; input fenced by another one is refused.
    pub fn generation(&self) -> u64 {
        self.inner.generation.load(Ordering::Acquire)
    }

    pub fn write(&self, id: OperationId, bytes: Vec<u8>) -> Result<AppliedResult, String> {
        let generation = id.generation;
        self.fence(generation)?;
        let (applied, result) = Completion::channel(id);
        self.send(Command::Write {
            generation,
            bytes,
            applied,
        })?;
        Ok(result)
    }

    /// Typed admission result for observation diagnostics; never steals a lease.
    pub fn try_claim_pointer(
        &self,
        generation: u64,
        mount: u64,
    ) -> Result<PointerLease, PointerClaimError> {
        self.fence(generation)
            .map_err(|_| PointerClaimError::GenerationChanged)?;
        self.inner
            .pointer
            .lock_or_recover()
            .claim(generation, mount)?;
        Ok(PointerLease {
            custody: self.inner.pointer.clone(),
            generation,
            mount,
        })
    }

    /// Bind the real Completion to retained generation custody before publication.
    pub fn write_pointer(
        &self,
        id: OperationId,
        effect: PointerEffect,
        bytes: Vec<u8>,
    ) -> Result<AppliedResult, String> {
        self.fence(id.generation)?;
        let admission = self.inner.admission.lock_or_recover();
        if admission.stopped {
            return Err("Terminal observation is closed".into());
        }
        let mut custody = self.inner.pointer.lock_or_recover();
        custody.admit(id, effect)?;
        let (completion, result) = Completion::channel(id);
        let applied = completion.with_pointer(pointer::Settlement {
            custody: self.inner.pointer.clone(),
            id,
        });
        let sent = self.inner.commands.try_send(Command::Write {
            generation: id.generation,
            bytes,
            applied,
        });
        if sent.is_err() {
            custody.rollback(id);
        }
        drop(custody);
        drop(admission);
        // A refused command's Completion drops only after locks are released; its
        // rolled-back identity cannot overwrite retained remote state.
        sent.map_err(|error| match error {
            TrySendError::Full(_) => "Terminal command queue is full".to_owned(),
            TrySendError::Disconnected(_) => "Terminal worker is unavailable".to_owned(),
        })?;
        Ok(result)
    }

    pub fn resize(&self, id: OperationId, size: TerminalSize) -> Result<AppliedResult, String> {
        let generation = id.generation;
        self.fence(generation)?;
        let (applied, result) = Completion::channel(id);
        self.send(Command::Resize {
            generation,
            size,
            applied,
        })?;
        Ok(result)
    }

    pub fn select(
        &self,
        id: OperationId,
        start: (i32, u16),
        end: (i32, u16),
        block: bool,
    ) -> Result<AppliedResult, String> {
        let generation = id.generation;
        self.fence(generation)?;
        let (applied, result) = Completion::channel(id);
        self.send(Command::Select {
            generation,
            start,
            end,
            block,
            applied,
        })?;
        Ok(result)
    }

    pub fn scroll(&self, id: OperationId, delta: i32) -> Result<AppliedResult, String> {
        let generation = id.generation;
        self.fence(generation)?;
        let (applied, result) = Completion::channel(id);
        self.send(Command::Scroll {
            generation,
            delta,
            applied,
        })?;
        Ok(result)
    }

    /// Explicit process close with its real receipt; never issued by unmounting.
    pub fn close(&self, request: u64, generation: u64) -> Result<(), String> {
        if self.inner.closed.load(Ordering::Acquire) {
            return Err("Terminal is already closed".into());
        }
        self.send(Command::Close {
            request,
            generation,
        })
    }

    /// Release the observation only: the daemon process keeps running.
    pub fn dispose(&self) {
        let mut admission = self.inner.admission.lock_or_recover();
        admission.stopped = true;
        // A full queue must not lose the stop: the worker reads the shared flag.
        let _ = self.inner.commands.try_send(Command::Dispose);
    }

    /// Latest observation; never blocks the UI thread.
    pub fn latest(&self) -> Option<Arc<TerminalView>> {
        self.inner.view.try_lock().ok()?.clone()
    }

    /// Latest launch/attach and close receipts; never blocks the UI thread.
    pub fn receipts(&self) -> TerminalReceipts {
        self.inner
            .receipts
            .try_lock()
            .map(|receipts| receipts.clone())
            .unwrap_or_default()
    }

    fn fence(&self, generation: u64) -> Result<(), String> {
        if generation == 0 || generation != self.generation() {
            return Err("Terminal input belongs to another observation".into());
        }
        Ok(())
    }

    fn send(&self, command: Command) -> Result<(), String> {
        self.send_entry(command, false)
    }

    fn send_entry(&self, command: Command, retain_entry: bool) -> Result<(), String> {
        let mut admission = self.inner.admission.lock_or_recover();
        if admission.stopped {
            return Err("Terminal observation is closed".into());
        }
        let entry = matches!(command, Command::Launch { .. } | Command::Attach { .. });
        if entry && admission.entry_used {
            if retain_entry {
                return Ok(());
            }
            // Single-use: the original launch/attach receipt is never overwritten.
            return Err("Terminal controller is single-use; a new controller is required".into());
        }
        // Nonblocking send inside the same critical section: admission and dispose
        // are linearized, and a full queue never leaves a half-admitted entry.
        self.inner
            .commands
            .try_send(command)
            .map_err(|error| match error {
                TrySendError::Full(_) => "Terminal command queue is full".to_owned(),
                TrySendError::Disconnected(_) => "Terminal worker is unavailable".to_owned(),
            })?;
        if entry {
            admission.entry_used = true;
        }
        Ok(())
    }
}

/// An explicit close whose real settlement may outlive the 5 second deadline.
struct ClosePending {
    request: u64,
    deadline: Instant,
    /// A deadline timeout is reported once; custody stays until the real join.
    timeout_published: bool,
}

struct Worker {
    pointer: Arc<Mutex<pointer::Custody>>,
    commands: mpsc::Receiver<Command>,
    view: Arc<Mutex<Option<Arc<TerminalView>>>>,
    receipts: Arc<Mutex<TerminalReceipts>>,
    generation: Arc<AtomicU64>,
    admission: Arc<Mutex<Admission>>,
    closed: Arc<AtomicBool>,
    display_active: Arc<AtomicBool>,
    recapture: Arc<AtomicBool>,
    memory: Option<Arc<Mutex<crate::memory::ControllerMemory>>>,
    capture_pending: bool,
    requested_colors: Arc<Mutex<Option<[[u8; 3]; 2]>>>,
    state: TerminalState,
    detail: Option<String>,
    title: String,
    agent: Option<Arc<TerminalAgentSnapshot>>,
    size: TerminalSize,
    exit: Option<u32>,
    sequence: u64,
    frame: Option<Arc<TerminalFrame>>,
    colors: [[u8; 3]; 2],
    settlement: Option<StartSettlement<Runtime>>,
    runtime: Option<Arc<Runtime>>,
    generation_value: u64,
    /// The launch/attach receipt kind still owed by the current settlement.
    pending: Option<(TerminalReceiptKind, u64)>,
    /// The one admitted close; duplicates never replace its receipt.
    closing: Option<ClosePending>,
    /// The owner released the view: stop admitting, keep accepted custody.
    released: bool,
    dirty: bool,
}

impl Worker {
    fn run(mut self) {
        let (_wake, readiness) = wait::channel();
        loop {
            let stopped = self.admission.lock_or_recover().stopped;
            if stopped {
                // Drain every command admitted before the stop, FIFO, before release:
                // a Close that already returned Ok must still be handled.
                while let Ok(command) = self.commands.try_recv() {
                    if !matches!(command, Command::Dispose) {
                        self.handle(command);
                    }
                }
                if !self.released {
                    self.release();
                }
            } else {
                match self.commands.recv_timeout(TURN) {
                    Ok(Command::Dispose) => self.release(),
                    Ok(command) => self.handle(command),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => self.release(),
                }
            }
            self.adopt();
            self.advance_close();
            self.poll();
            if let Some(memory) = &self.memory {
                let mut stats = memory.lock_or_recover();
                if stats.sampled_at.elapsed() >= Duration::from_secs(5) {
                    stats.sampled_at = Instant::now();
                    stats.display_active = self.display_active.load(Ordering::Acquire);
                    stats.capture_vec_capacity_bytes = self
                        .frame
                        .as_ref()
                        .map_or(0, |frame| frame.capacity_bytes());
                    if let Some(runtime) = &self.runtime {
                        stats.grid = runtime.with_term(|term| crate::memory::GridMemory::of(term));
                        stats.parser_sync_pending_bytes = runtime.sync_pending_bytes();
                        stats.parser_present = runtime.parser_present();
                    } else {
                        stats.grid = crate::memory::GridMemory::default();
                        stats.parser_sync_pending_bytes = 0;
                        stats.parser_present = false;
                    }
                }
            }
            if std::mem::take(&mut self.dirty) {
                self.publish();
            }
            // With no accepted close, a released owner only detaches: the runtime
            // is dropped (observation release) and the daemon process keeps running.
            if self.released && self.closing.is_none() && self.settlement.is_none() {
                break;
            }
            // Released pending custody has no command producer to wait on. Sleep
            // a bounded readiness turn instead of spinning until launch settles.
            if stopped {
                readiness.wait(Instant::now() + TURN);
            }
            // An accepted close keeps its custody until the real settlement.
            if self.released && self.custody_idle() {
                break;
            }
        }
        // Dropping the runtime detaches the parser; it never closes the process.
        self.runtime = None;
        self.settlement = None;
    }

    fn release(&mut self) {
        self.released = true;
    }

    fn custody_idle(&self) -> bool {
        self.settlement.is_none() && self.runtime.is_none() && self.closing.is_none()
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Launch {
                request,
                scope,
                opener,
            } => self.start(TerminalReceiptKind::Launch, request, scope, opener, None),
            Command::Attach {
                request,
                scope,
                opener,
                terminal,
            } => self.start(
                TerminalReceiptKind::Attach,
                request,
                scope,
                opener,
                Some(terminal),
            ),
            Command::Write {
                generation,
                bytes,
                applied,
            } => self.with_runtime(generation, applied, |runtime, applied| {
                runtime.write_applied(bytes, applied)
            }),
            Command::Resize {
                generation,
                size,
                applied,
            } => self.with_runtime(generation, applied, |runtime, applied| {
                runtime.resize_applied(size, applied)
            }),
            Command::Select {
                generation,
                start,
                end,
                block,
                applied,
            } => self.with_runtime(generation, applied, |runtime, applied| {
                runtime.select(start, end, block);
                applied.finish(Ok(()));
            }),
            Command::Scroll {
                generation,
                delta,
                applied,
            } => self.with_runtime(generation, applied, |runtime, applied| {
                runtime.scroll(delta);
                applied.finish(Ok(()));
            }),
            Command::Close {
                request,
                generation,
            } => self.close(request, generation),
            Command::Dispose => {}
        }
    }

    /// Apply one admitted input against the runtime and report the real outcome
    /// back to its owner. A stale source, a missing runtime or a full runtime
    /// input queue is an original-operation failure, never a silent enqueue.
    fn with_runtime(
        &mut self,
        generation: u64,
        applied: Completion,
        apply: impl FnOnce(&Runtime, Completion),
    ) {
        if generation != self.generation_value {
            applied.finish(Err("Terminal input belongs to another observation".into()));
        } else if let Some(runtime) = &self.runtime {
            apply(runtime, applied);
        } else {
            applied.finish(Err("Terminal observation is not running".into()));
        }
    }

    fn start(
        &mut self,
        kind: TerminalReceiptKind,
        request: u64,
        scope: TerminalScope,
        opener: PtyOpener,
        attached: Option<u64>,
    ) {
        if self.settlement.is_some()
            || self.runtime.is_some()
            || self.closing.is_some()
            || self.closed.load(Ordering::Acquire)
            || self.released
        {
            // A refused entry never overwrites the original launch/attach receipt.
            self.detail = Some("A terminal observation is already held".into());
            self.dirty = true;
            return;
        }
        self.generation_value = self.generation_value.wrapping_add(1).max(1);
        self.pointer.lock_or_recover().begin(self.generation_value);
        self.generation
            .store(self.generation_value, Ordering::Release);
        self.state = TerminalState::Launching;
        self.detail = None;
        self.exit = None;
        self.title.clear();
        self.frame = None;
        self.pending = Some((kind, request));
        self.settlement = Some(match attached {
            Some(terminal) => StartSettlement::launch(
                ScopedFactory::attach(opener, scope.clone(), terminal),
                scope.root(),
            ),
            None => {
                StartSettlement::launch(ScopedFactory::launch(opener, scope.clone()), scope.root())
            }
        });
        self.dirty = true;
    }

    fn adopt(&mut self) {
        let Some(settlement) = &self.settlement else {
            return;
        };
        let Some(result) = settlement.settled() else {
            return;
        };
        let Some((kind, request)) = self.pending.take() else {
            return;
        };
        self.settlement = None;
        // The original launch/attach outcome is published in its own slot even when
        // a close was admitted while the launch was still settling.
        match result {
            Ok(runtime) => {
                self.size = runtime.size();
                self.runtime = Some(runtime);
                if self.closing.is_none() {
                    self.state = TerminalState::Running;
                }
                self.publish_terminal_receipt(TerminalReceipt {
                    kind,
                    request,
                    generation: self.generation_value,
                    result: Ok(()),
                });
            }
            Err(detail) => {
                if self.closing.is_none() {
                    self.state = TerminalState::Failed;
                }
                self.detail = Some(detail.clone());
                self.publish_terminal_receipt(TerminalReceipt {
                    kind,
                    request,
                    generation: self.generation_value,
                    result: Err(detail),
                });
                if let Some(closing) = self.closing.take() {
                    // A close of a launch that never ran reports that original
                    // outcome instead of inventing a missing observation.
                    self.finish_close(closing, None);
                }
            }
        }
        self.dirty = true;
    }

    /// The close admitted for this observation settles the real runtime, including
    /// a launch whose settlement outlived the deadline.
    fn advance_close(&mut self) {
        let Some(closing) = self.closing.as_ref() else {
            return;
        };
        let (deadline, timeout_published) = (closing.deadline, closing.timeout_published);
        if self.runtime.is_none() {
            // Still launching: the settle path completes this close. Custody is never
            // dropped by a deadline; only the real settlement decides the outcome.
            if Instant::now() >= deadline && !timeout_published {
                if let Some(closing) = self.closing.as_mut() {
                    closing.timeout_published = true;
                    closing.deadline = Instant::now() + CLOSE_GRACE;
                }
                self.detail =
                    Some("Terminal launch is still settling at the close deadline".into());
                self.dirty = true;
            }
            return;
        }
        let Some(closing) = self.closing.take() else {
            return;
        };
        let result = self
            .runtime
            .as_ref()
            .expect("runtime checked above")
            .close_until(closing.deadline);
        match result {
            CloseSettlement::Settled(result) => self.finish_close(closing, Some(result)),
            CloseSettlement::JoinPending => {
                self.detail = Some("Terminal observer join is still pending".into());
                self.closing = Some(ClosePending {
                    deadline: Instant::now() + CLOSE_GRACE,
                    ..closing
                });
                self.dirty = true;
            }
        }
    }

    /// Retain custody on a deadline miss; only a real join completes the operation.
    fn finish_close(&mut self, closing: ClosePending, result: Option<Result<(), String>>) {
        if let Some(runtime) = &self.runtime {
            // Once the observer is removed its final screen is no longer
            // reconstructible. Keep one owned capture even if close settled
            // while hidden; mailbox/native display copies remain demand-gated.
            self.frame = Some(Arc::new(
                runtime.with_term(|term| TerminalFrame::capture(term)),
            ));
            self.sequence = self.sequence.saturating_add(1);
            self.capture_pending = false;
        }
        // Dropping observation custody also drops its semantic projection.
        self.agent = None;
        match result {
            Some(Ok(())) => {
                self.runtime = None;
                self.pending = None;
                self.state = TerminalState::Closed;
                self.closed.store(true, Ordering::Release);
                self.publish_close_receipt(TerminalReceipt {
                    kind: TerminalReceiptKind::Close,
                    request: closing.request,
                    generation: self.generation_value,
                    result: Ok(()),
                });
            }
            Some(Err(error)) => {
                // A real failure is not proof that the daemon process closed: report
                // CloseFailed and keep the fact that this controller cannot restart.
                self.runtime = None;
                self.pending = None;
                self.state = TerminalState::CloseFailed;
                self.closed.store(true, Ordering::Release);
                self.detail = Some(error.clone());
                self.publish_close_receipt(TerminalReceipt {
                    kind: TerminalReceiptKind::Close,
                    request: closing.request,
                    generation: self.generation_value,
                    result: Err(error),
                });
            }
            None => {
                // The launch itself failed; that original detail is the close result.
                self.runtime = None;
                self.pending = None;
                self.state = TerminalState::Failed;
                self.closed.store(true, Ordering::Release);
                let detail = self
                    .detail
                    .clone()
                    .unwrap_or_else(|| "Terminal launch failed before the close settled".into());
                self.publish_close_receipt(TerminalReceipt {
                    kind: TerminalReceiptKind::Close,
                    request: closing.request,
                    generation: self.generation_value,
                    result: Err(detail),
                });
            }
        }
        self.dirty = true;
    }

    fn poll(&mut self) {
        let recapture = self.recapture.swap(false, Ordering::AcqRel);
        let Some(runtime) = &self.runtime else {
            self.capture_pending |= recapture;
            if self.capture_pending
                && self.display_active.load(Ordering::Acquire)
                && self.frame.is_some()
            {
                // Re-notify the retained final screen through the existing
                // sequence gate. Equal notices are suppressed by NSH; native
                // show can precede the worker's mailbox publication. Keep the
                // request pending if observed before demand becomes active.
                self.sequence = self.sequence.saturating_add(1);
                self.capture_pending = false;
                self.dirty = true;
            }
            return;
        };
        if let Some(colors) = *self.requested_colors.lock_or_recover() {
            let rgb = |[r, g, b]: [u8; 3]| alacritty_terminal::vte::ansi::Rgb { r, g, b };
            if runtime.defaults() != [rgb(colors[0]), rgb(colors[1])] {
                runtime.set_default_colors(rgb(colors[0]), rgb(colors[1]));
                self.colors = colors;
                self.dirty = true;
            }
        }
        if let Some(error) = runtime.error()
            && self.detail.as_deref() != Some(error.as_str())
        {
            self.detail = Some(error);
            if self.state == TerminalState::Running {
                self.state = TerminalState::Failed;
            }
            self.dirty = true;
        }
        if runtime.exited() {
            if self.exit.is_none() {
                self.exit = runtime.exit_code();
                self.dirty = true;
            }
            if self.state == TerminalState::Running {
                self.state = TerminalState::Exited;
                self.dirty = true;
            }
        }
        let agent = runtime.agent_snapshot();
        if self.agent != agent {
            self.agent = agent;
            self.dirty = true;
        }
        let changed = runtime.take_changed();
        self.capture_pending |= changed | recapture;
        if !self.display_active.load(Ordering::Acquire) {
            // Keep the emulator current, but release the controller's display copy.
            if self.frame.take().is_some() {
                self.capture_pending = true;
                self.dirty = true;
            }
        } else if self.capture_pending {
            let captured = runtime.with_term(|term| TerminalFrame::capture(term));
            self.sequence = self.sequence.saturating_add(1);
            self.frame = Some(Arc::new(captured));
            self.capture_pending = false;
            self.dirty = true;
        }
        if changed {
            let defaults = runtime.defaults();
            self.colors = [
                [defaults[0].r, defaults[0].g, defaults[0].b],
                [defaults[1].r, defaults[1].g, defaults[1].b],
            ];
            self.size = runtime.size();
            self.title = runtime.title();
            self.dirty = true;
        }
    }

    fn close(&mut self, request: u64, generation: u64) {
        // One admitted close per observation: a duplicate never replaces its receipt
        // and a completed close is final.
        if self.closing.is_some() || self.closed.load(Ordering::Acquire) {
            return;
        }
        if generation != self.generation_value {
            self.publish_close_receipt(TerminalReceipt {
                kind: TerminalReceiptKind::Close,
                request,
                generation: self.generation_value,
                result: Err("Terminal close belongs to another observation".into()),
            });
            return;
        }
        if self.settlement.is_none() && self.runtime.is_none() {
            self.publish_close_receipt(TerminalReceipt {
                kind: TerminalReceiptKind::Close,
                request,
                generation: self.generation_value,
                result: Err("No terminal observation is held".into()),
            });
            return;
        }
        self.state = TerminalState::Closing;
        self.closing = Some(ClosePending {
            request,
            deadline: Instant::now() + CLOSE_GRACE,
            timeout_published: false,
        });
        self.dirty = true;
        self.publish();
        // A settled runtime closes now; a pending launch completes through adopt().
        self.advance_close();
    }

    fn fail(&mut self, detail: &str) {
        self.detail = Some(detail.to_owned());
        self.dirty = true;
    }

    fn publish_terminal_receipt(&self, receipt: TerminalReceipt) {
        self.receipts.lock_or_recover().terminal = Some(receipt);
    }

    fn publish_close_receipt(&self, receipt: TerminalReceipt) {
        self.receipts.lock_or_recover().close = Some(receipt);
    }

    fn publish(&self) {
        let view = TerminalView {
            generation: self.generation_value,
            sequence: self.sequence,
            state: self.state,
            detail: self.detail.clone(),
            title: self.title.clone(),
            agent: self.agent.clone(),
            size: self.size,
            exit: self.exit,
            frame: self.frame.clone(),
            colors: self.colors,
            can_start: self.settlement.is_none()
                && self.runtime.is_none()
                && self.closing.is_none()
                && !self.closed.load(Ordering::Acquire)
                && !self.released
                && {
                    let admission = self.admission.lock_or_recover();
                    !admission.entry_used && !admission.stopped
                },
        };
        *self.view.lock_or_recover() = Some(Arc::new(view));
    }
}
