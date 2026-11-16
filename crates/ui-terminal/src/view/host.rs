//! One observation worker between the controller and the retained native grid.
//!
//! The engine thread never acquires the emulator, performs PTY IO or serializes a
//! whole frame. Admission is fenced by the exact native mount, a strictly
//! increasing native sequence and the observation generation (a persistent fact,
//! never reset by an empty poll). A failure captures the atomic admission epoch
//! high-water under one small metadata lock, so every command already admitted
//! before it is cancelled; only an explicit Resume opens a new epoch.
use std::{
    cell::Cell,
    rc::Rc,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, SyncSender, TrySendError},
    },
    time::{Duration, Instant},
};

use alacritty_terminal::term::TermMode;
use octarium_api::terminal_agents::TerminalAgentSnapshot;
use octarium_sync::PoisonExt;

use super::{
    mailbox::{Mailbox, Notice},
    protocol::{self, Button, Command, Event, Frame, Geometry, GeometryState, MAX_ERROR},
};
use crate::{
    controller::{
        AppliedResult, OperationId, PointerClaimError, TerminalController, TerminalReceipt,
        TerminalState, TerminalView,
    },
    input_protocol::{
        self, Button as PointerButton, Cell as PointerCell, Key, Modifiers, MouseReport,
    },
    runtime::TerminalSize,
};

/// Bounded command queue; a saturated queue rejects instead of blocking the UI.
/// Ordinary input cannot consume the final slot: the original pointer release
/// must be admitted behind a burst without bypassing ordering or IO receipts.
const COMMAND_QUEUE: usize = 64;
/// Owned variable-length payloads waiting behind the original operation. One
/// maximum paste may wait, not 63 maximum pastes (plus one in flight).
const QUEUED_INPUT_BYTES: usize = 1 << 20;
/// Daemon write limit for one accepted request.
const WRITE_LIMIT: usize = 16 << 10;
const TURN: Duration = Duration::from_millis(16);
/// Ordinary mount handoff should not flash an alarming diagnostic.
const CUSTODY_NOTICE_DELAY: Duration = Duration::from_millis(500);
/// Per-axis bound for one batched wheel turn.
const WHEEL_STEPS: i32 = 20;

static NEXT_MOUNT: AtomicU64 = AtomicU64::new(1);

/// One outstanding failure per mount. Input stays paused until an explicit Resume
/// acknowledges this exact identity; everything admitted before it is cancelled
/// by the epoch watermark, so acknowledging can never replay queued input.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Failure {
    id: u64,
    token: u64,
    message: String,
}

/// The observation facts the leaf renders around the grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Status {
    pub(super) state: TerminalState,
    pub(super) title: String,
    pub(super) agent: Option<Arc<TerminalAgentSnapshot>>,
    pub(super) detail: Option<String>,
    pub(super) input_wait: Option<PointerClaimError>,
    pub(super) exit: Option<u32>,
    pub(super) generation: u64,
    /// Owner value: the controller can accept a new launch/attach observation.
    pub(super) can_start: bool,
}

impl Status {
    fn of(view: &TerminalView) -> Self {
        Self {
            state: view.state,
            title: view.title.clone(),
            agent: view.agent.clone(),
            detail: view.detail.clone(),
            input_wait: None,
            exit: view.exit,
            generation: view.generation,
            can_start: view.can_start,
        }
    }
}

/// Admission metadata. Locked only for bookkeeping, never across IO.
#[derive(Debug, Default)]
struct Meta {
    custody_ready: bool,
    /// Commands waiting for the serial worker (not the operation in flight).
    queued: usize,
    queued_bytes: usize,
    /// Only the still-queued tail may absorb compatible wheel deltas or
    /// identical pointer samples. Withdraw it before executing original IO.
    input_tail: Option<(Weak<Mutex<Event>>, u32)>,
    source: (u64, u64),
    stroke: Option<protocol::StrokeReset>,
    native_stroke_ack: u64,

    /// One native geometry identity, including known rejection versus unknown IO.
    geometry: Option<Geometry>,
    /// Next admission epoch; strictly increasing, never reused.
    next_epoch: u64,
    /// Every admitted epoch at or below this was cancelled by a failure.
    cancel_through: u64,
    /// Set by a failure token, cleared only by an explicit Resume of that token.
    paused: Option<u64>,
}

#[derive(Default)]
struct Output {
    frame: Option<Notice>,
    status: Option<Status>,
    terminal_receipt: Option<TerminalReceipt>,
    close_receipt: Option<TerminalReceipt>,
    failure: Option<Failure>,
    mode: u32,
    generation: u64,
    next_failure: u64,
    observed: u64,
}

fn bounded(mut text: String) -> String {
    if text.len() > MAX_ERROR {
        let mut end = MAX_ERROR;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text
}

pub(super) struct Update {
    pub(super) stroke: Option<protocol::StrokeReset>,
    pub(super) geometry: Option<Geometry>,
    pub(super) frame: Option<Notice>,
    pub(super) status: Option<Status>,
    pub(super) terminal_receipt: Option<TerminalReceipt>,
    pub(super) close_receipt: Option<TerminalReceipt>,
    pub(super) failure: Option<(u64, String)>,
    pub(super) can_resume: bool,
    /// Ordinary admission has recovered; does not acknowledge an IO failure.
    pub(super) admission_ready: bool,
}

struct Admitted {
    epoch: u64,
    event: Arc<Mutex<Event>>,
}

impl Admitted {
    // The sender drops its strong reference before releasing Meta. Wheel merging
    // also holds Meta, so after withdrawing the tail the worker owns the payload.
    fn into_event(self) -> Event {
        Arc::try_unwrap(self.event)
            .expect("dequeued terminal event has one owner")
            .into_inner()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}

/// Retained observation for one native mount. Dropping it releases this view
/// only; the App-owned controller (and the daemon process) keep running.
pub(super) struct Host {
    sender: SyncSender<Admitted>,
    output: Arc<Mutex<Output>>,
    meta: Arc<Mutex<Meta>>,
    stopped: Arc<AtomicBool>,
    mailbox: Arc<Mailbox>,
    controller: TerminalController,
    display_active: Arc<AtomicBool>,
    refresh_display: Arc<AtomicBool>,
    mount: u64,
    generation: Cell<u64>,
    sequence: Cell<u64>,
}

pub(super) struct StopGuard(Arc<AtomicBool>, Arc<Mailbox>, TerminalController);

impl StopGuard {
    pub(super) fn stop(&self) {
        self.0.store(true, Ordering::Release);
        self.1.revoke();
        self.2.set_display_active(false);
    }
}

impl Drop for StopGuard {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Input facts that survive across commands on this view.
struct Admission {
    /// The button whose press this worker reported; its release belongs to it.
    captured: Option<PointerButton>,
    lease: Option<crate::controller::PointerLease>,
    remote: protocol::RemoteStroke,
    remote_operation: Option<OperationId>,

    remainder: [f64; 2],
    last_size: Option<TerminalSize>,
}

impl Default for Admission {
    fn default() -> Self {
        Self {
            captured: None,
            lease: None,
            remote: protocol::RemoteStroke::Unknown,
            remote_operation: None,
            remainder: [0.0; 2],
            last_size: None,
        }
    }
}

impl Admission {
    fn refresh_remote(&mut self) {
        if let Some(lease) = &self.lease {
            let view = lease.view();
            self.remote = match view.remote {
                crate::controller::RemotePointer::Released => protocol::RemoteStroke::Released,
                crate::controller::RemotePointer::Pressed => protocol::RemoteStroke::Pressed,
                crate::controller::RemotePointer::Unknown => protocol::RemoteStroke::Unknown,
            };
            self.remote_operation = view.operation;
        }
    }
}

impl Host {
    pub(super) fn start(controller: TerminalController) -> Result<Rc<Self>, String> {
        let mount = NEXT_MOUNT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
                next.checked_add(1)
            })
            .map_err(|_| "Terminal mount identifiers are exhausted")?;
        let mailbox = Mailbox::new(mount);
        let frames = mailbox.clone();
        let retained_controller = controller.clone();
        let display_active = Arc::new(AtomicBool::new(true));
        let displaying = display_active.clone();
        let refresh_display = Arc::new(AtomicBool::new(false));
        let refreshing = refresh_display.clone();
        let (sender, receiver) = mpsc::sync_channel::<Admitted>(COMMAND_QUEUE);
        let output = Arc::new(Mutex::new(Output::default()));
        let meta = Arc::new(Mutex::new(Meta::default()));
        let stopped = Arc::new(AtomicBool::new(false));
        let published = output.clone();
        let admission_meta = meta.clone();
        let stop = stopped.clone();
        std::thread::Builder::new()
            .name("octarium-nsh-terminal-view".into())
            .spawn(move || {
                let mut sequence = 0;
                let mut status: Option<Status> = None;
                let mut terminal_receipt: Option<TerminalReceipt> = None;
                let mut close_receipt: Option<TerminalReceipt> = None;
                let mut admission = Admission::default();
                let mut custody_wait: Option<(PointerClaimError, Instant)> = None;
                // Pump observations while waiting for IO, not just between commands.
                let mut observe = |custody_wait: Option<(PointerClaimError, Instant)>| {
                    if stop.load(Ordering::Acquire) {
                        return;
                    }
                    if let Some(view) = controller.latest() {
                        let mut next = Status::of(&view);
                        if matches!(view.state, TerminalState::Launching | TerminalState::Running)
                            && view.generation == controller.generation()
                            && let Some((reason, since)) = custody_wait
                            && since.elapsed() >= CUSTODY_NOTICE_DELAY
                        {
                            next.input_wait = Some(reason);
                        }
                        // Capture/validate outside the mailbox lock: input admission
                        // and the UI poll must never wait on frame construction.
                        let active = displaying.load(Ordering::Acquire);
                        let refresh = active && refreshing.swap(false, Ordering::AcqRel);
                        let captured = if active && (view.sequence != sequence || refresh) {
                            view.frame.as_ref().map(|frame| Frame::capture(
                                frame, mount, view.sequence, view.generation,
                            ))
                        } else { None };
                        let mut output = published.lock_or_recover();
                        // The generation is a persistent observation fact: only a
                        // view carrying one may change it, never an empty poll.
                        if next.generation != 0 {
                            output.generation = next.generation;
                            admission_meta.lock_or_recover().source =
                                (mount, next.generation);
                        }
                        if status.as_ref() != Some(&next) {
                            status = Some(next.clone());
                            output.status = Some(next);
                        }
                        if let Some(captured) = captured {
                            sequence = view.sequence;
                            match captured {
                                Ok(frame) => {
                                    output.mode = frame.mode;
                                    drop(output);
                                    let notice = frames.publish(frame);
                                    output = published.lock_or_recover();
                                    output.frame = notice;
                                }
                                Err(error) => output.fail(&admission_meta, error),
                            }
                        }
                        drop(output);
                    }
                    let receipts = controller.receipts();
                    if receipts.terminal != terminal_receipt {
                        terminal_receipt = receipts.terminal.clone();
                        if let Some(receipt) = receipts.terminal {
                            published
                                .lock_or_recover()
                                .terminal_receipt = Some(receipt);
                        }
                    }
                    if receipts.close != close_receipt {
                        close_receipt = receipts.close.clone();
                        if let Some(receipt) = receipts.close {
                            published
                                .lock_or_recover()
                                .close_receipt = Some(receipt);
                        }
                    }
                };
                while !stop.load(Ordering::Acquire) {
                    let generation = controller.generation();
                    if admission.lease.is_none() && generation != 0 {
                        match controller.try_claim_pointer(generation, mount) {
                        Ok(lease) => {
                            custody_wait = None;
                            admission.lease = Some(lease);
                            admission.refresh_remote();
                            let mut output = published.lock_or_recover();
                            let mut meta = admission_meta.lock_or_recover();
                            meta.source = (mount, generation);
                            meta.custody_ready = true;
                            drop(meta);
                            if admission.remote != protocol::RemoteStroke::Released {
                                output.fail(&admission_meta, "Retained remote mouse button is not confirmed released; remount cannot clear it".into());
                            }
                        }
                        Err(PointerClaimError::GenerationChanged) => custody_wait = None,
                        Err(reason) => {
                            if custody_wait.is_none_or(|(previous, _)| previous != reason) {
                                custody_wait = Some((reason, Instant::now()));
                            }
                        }
                        }
                    } else {
                        custody_wait = None;
                    }
                    match receiver.recv_timeout(TURN) {
                        Ok(admitted) => {
                            if stop.load(Ordering::Acquire) {
                                break;
                            }
                            let epoch = admitted.epoch;
                            let (event, cancelled) = {
                                let mut meta = admission_meta.lock_or_recover();
                                meta.queued -= 1;
                                if meta.input_tail.as_ref().is_some_and(|(tail, _)| {
                                    tail.ptr_eq(&Arc::downgrade(&admitted.event))
                                }) {
                                    meta.input_tail = None;
                                }
                                let event = admitted.into_event();
                                meta.queued_bytes -= payload_bytes(&event.command);
                                admission.refresh_remote();
                                meta.settle_stroke(&mut admission);
                                let cancelled = epoch <= meta.cancel_through
                                    || event.stroke_revision != meta.stroke_revision();
                                (event, cancelled)
                            };
                            if matches!(&event.command, Command::Dispose) {
                                // Detach the view only, never the retained PTY.
                                stop.store(true, Ordering::Release);
                                break;
                            }
                            if cancelled {
                                if matches!(event.command, Command::Resize { .. }) {
                                    admission_meta
                                        .lock_or_recover()
                                        .geometry_result(
                                            &event,
                                            GeometryState::NotAdmitted,
                                        );
                                }
                                continue;
                            }
                            let mode = TermMode::from_bits_retain(
                                published.lock_or_recover().mode,
                            );
                            let id = OperationId {
                                mount,
                                generation: event.generation,
                                epoch,
                                sequence: event.sequence,
                            };
                            // Exactly one source operation in flight. No metadata or
                            // output lock is held while waiting on its original IO.
                            // Only fixed-size geometry needs an identity after apply;
                            // never retain another copy of text or paste payloads.
                            let geometry = matches!(event.command, Command::Resize { .. })
                                .then(|| event.clone());
                            let mut observed = Instant::now();
                            let result = apply(
                                &mut Operations {
                                    controller: &controller,
                                    id,
                                    progress: &mut || {
                                        // Fast chunk receipts must not drive frame
                                        // capture faster than the normal display turn.
                                        if observed.elapsed() >= TURN {
                                            observe(custody_wait);
                                            observed = Instant::now();
                                        }
                                    },
                                },
                                &mut admission,
                                event,
                                mode,
                            );
                            if let Some(geometry) = geometry {
                                admission_meta
                                    .lock_or_recover()
                                    .geometry_result(
                                        &geometry,
                                        if result.is_ok() {
                                            GeometryState::Confirmed
                                        } else {
                                            GeometryState::Unknown
                                        },
                                    );
                            }
                            if let Err(error) = result {
                                published
                                    .lock_or_recover()
                                    .fail(&admission_meta, error);
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                    {
                        let mut meta = admission_meta.lock_or_recover();
                        admission.refresh_remote();
                        meta.settle_stroke(&mut admission);
                        let ready = meta.paused.is_none() && meta.custody_ready;
                        meta.geometry_ready(ready);
                    }
                    observe(custody_wait);
                }
            })
            .map_err(|error| error.to_string())?;
        Ok(Rc::new(Self {
            sender,
            output,
            meta,
            stopped,
            mailbox,
            controller: retained_controller,
            display_active,
            refresh_display,
            mount,
            generation: Cell::new(0),
            sequence: Cell::new(0),
        }))
    }

    pub(super) fn stop_guard(&self) -> StopGuard {
        StopGuard(
            self.stopped.clone(),
            self.mailbox.clone(),
            self.controller.clone(),
        )
    }

    /// Admit one native command under the admission epoch, then send. Only the
    /// metadata lock and a bounded channel send happen here; no IO.
    pub(super) fn submit(&self, event: Event) -> Result<(), String> {
        if self.stopped.load(Ordering::Acquire) {
            return Err("Terminal view is closed".into());
        }
        if event.mount != self.mount {
            // A view from another mount can never feed this observation.
            return Err("Terminal event belongs to another mount".into());
        }
        // The generation is the persistent observation fact learned from a real
        // view; a stale source is dropped without pretending it was applied.
        if event.generation != self.generation.get() {
            return Ok(());
        }
        if let Command::StrokeAck { revision } = event.command {
            let mut meta = self.meta.lock_or_recover();
            if meta.source == (event.mount, event.generation)
                && meta
                    .stroke
                    .as_ref()
                    .is_some_and(|reset| reset.revision == revision)
                && event.stroke_revision == revision
            {
                meta.native_stroke_ack = revision;
            }
            return Ok(()); // Metadata path bypasses paused/full business admission.
        }
        let last = self.sequence.get();
        if event.sequence <= last {
            // Duplicate or reordered native command.
            return Ok(());
        }
        if !event.validate() {
            return Err("Malformed terminal command was not sent".into());
        }
        // Keep output -> metadata lock ordering, including failure publication.
        let mode = self.output.lock_or_recover().mode;
        let mut meta = self.meta.lock_or_recover();
        let resize = matches!(event.command, Command::Resize { .. });
        if event.stroke_revision != meta.stroke_revision() {
            if resize {
                meta.geometry_set(&event, GeometryState::NotAdmitted);
            }
            return Err("Terminal event belongs to an old stroke revision".into());
        }
        if !meta.custody_ready {
            if resize {
                // A newly mounted native view proposes geometry before the
                // preceding owner necessarily settles. Publish the retry fact,
                // not a sticky UI failure; never enqueue this stale resize.
                meta.geometry_set(&event, GeometryState::NotAdmitted);
                return Ok(());
            }
            return Err(
                "Terminal pointer custody is not ready; previous mount may still be settling"
                    .into(),
            );
        }
        if let Some(token) = meta.paused {
            if resize {
                meta.geometry_set(&event, GeometryState::NotAdmitted);
            }
            return Err(format!(
                "Terminal input is paused by failure {token}. Resume is required."
            ));
        }
        if let Some((tail, tail_mode)) = &meta.input_tail
            && *tail_mode == mode
            && let Some(tail) = tail.upgrade()
            && merge_tail(&mut tail.lock_or_recover(), &event)
        {
            self.sequence.set(event.sequence);
            return Ok(());
        }
        let Some(next) = meta.next_epoch.checked_add(1) else {
            return Err("Terminal admission epochs are exhausted".into());
        };
        let release = matches!(
            event.command,
            Command::Mouse {
                kind: protocol::MouseKind::Release,
                ..
            }
        );
        if !release && meta.queued >= COMMAND_QUEUE - 1 {
            if resize {
                meta.geometry_set(&event, GeometryState::NotAdmitted);
            }
            return Err("Terminal input queue is full. Input was not sent.".into());
        }
        let bytes = payload_bytes(&event.command);
        if bytes > QUEUED_INPUT_BYTES - meta.queued_bytes {
            return Err("Terminal input byte budget is full. Input was not sent.".into());
        }
        let sequence = event.sequence;
        let geometry = resize.then(|| event.clone());
        let mergeable = matches!(
            event.command,
            Command::Wheel { .. }
                | Command::Select { .. }
                | Command::Mouse {
                    kind: protocol::MouseKind::Motion,
                    ..
                }
        );
        let event = Arc::new(Mutex::new(event));
        match self.sender.try_send(Admitted {
            epoch: next,
            event: event.clone(),
        }) {
            Ok(()) => {
                meta.queued += 1;
                meta.queued_bytes += bytes;
                meta.input_tail = mergeable.then(|| (Arc::downgrade(&event), mode));
                if let Some(geometry) = &geometry {
                    meta.geometry_set(geometry, GeometryState::InFlight);
                }
            }
            Err(error) => {
                if let Some(geometry) = &geometry {
                    meta.geometry_set(geometry, GeometryState::NotAdmitted);
                }
                drop(meta);
                if release {
                    self.output.lock_or_recover().fail(
                        &self.meta,
                        "Pointer release was not admitted; local stroke reset required".into(),
                    );
                }
                return Err(match error {
                    TrySendError::Full(_) => {
                        "Terminal input queue is full. Input was not sent.".into()
                    }
                    TrySendError::Disconnected(_) => {
                        "Terminal view worker is unavailable. Input was not sent.".into()
                    }
                });
            }
        }
        // The consumer may take ownership as soon as Meta is released.
        drop(event);
        meta.next_epoch = next;
        self.sequence.set(sequence);
        Ok(())
    }

    pub(super) fn set_display_active(&self, active: bool) {
        if active {
            self.mailbox.set_display_active(true);
            if !self.display_active.load(Ordering::Acquire) {
                // A final read-only frame may outlive the runtime after close.
                // Re-convert it even without a new controller frame sequence.
                self.refresh_display.store(true, Ordering::Release);
            }
            self.display_active.store(true, Ordering::Release);
        } else {
            self.display_active.store(false, Ordering::Release);
            self.mailbox.set_display_active(false);
            self.output.lock_or_recover().frame = None;
        }
        self.controller.set_display_active(active);
    }

    /// Latest observations; never blocks the UI thread. Generation is never reset.
    pub(super) fn poll(&self) -> Option<Update> {
        let mut output = self.output.try_lock().ok()?;
        if output.generation != 0 {
            self.generation.set(output.generation);
        }
        if let Some(failure) = &output.failure {
            output.observed = failure.id;
        }
        let (stroke, can_resume, admission_ready) =
            self.meta
                .try_lock()
                .ok()
                .map_or((None, false, false), |meta| {
                    let can_resume = output.failure.as_ref().is_some_and(|failure| {
                        output.observed == failure.id
                            && meta.paused == Some(failure.token)
                            && meta.stroke.as_ref().is_some_and(|reset| {
                                reset.worker_ready
                                    && reset.revision == meta.native_stroke_ack
                                    && reset.remote == protocol::RemoteStroke::Released
                            })
                    });
                    (
                        meta.stroke.clone(),
                        can_resume,
                        meta.custody_ready
                            && meta.paused.is_none()
                            && meta.queued < COMMAND_QUEUE - 1
                            && meta.queued_bytes < QUEUED_INPUT_BYTES,
                    )
                });
        let mut failure = output
            .failure
            .as_ref()
            .map(|failure| (failure.id, failure.message.clone()));
        if stroke.as_ref().is_some_and(|reset| {
            reset.worker_ready && reset.remote != protocol::RemoteStroke::Released
        }) && let Some((_, message)) = &mut failure
        {
            message.push_str(". Remote mouse button may remain held; Resume is blocked. Explicitly close this terminal, or reattach only after independently resolving the remote button state. No release bytes were replayed");
        }
        Some(Update {
            stroke,
            geometry: self
                .meta
                .try_lock()
                .ok()
                .and_then(|meta| meta.geometry.clone()),
            frame: output.frame.take(),
            status: output.status.take(),
            terminal_receipt: output.terminal_receipt.take(),
            close_receipt: output.close_receipt.take(),
            failure,
            can_resume,
            admission_ready,
        })
    }

    /// Explicit Resume: the only way to open a new epoch after a failure. The
    /// failed epoch batch is already cancelled; nothing queued before it can run.
    pub(super) fn resume(&self, id: u64) -> bool {
        let Ok(mut output) = self.output.try_lock() else {
            return false;
        };
        let Some(failure) = output.failure.as_ref() else {
            return false;
        };
        if output.observed != id || failure.id != id {
            return false;
        }
        let token = failure.token;
        // Output -> Meta everywhere; contention changes neither half.
        let Ok(mut meta) = self.meta.try_lock() else {
            return false;
        };
        if meta.paused != Some(token)
            || !meta.stroke.as_ref().is_some_and(|reset| {
                reset.worker_ready
                    && reset.revision == meta.native_stroke_ack
                    && reset.remote == protocol::RemoteStroke::Released
            })
        {
            return false;
        }
        meta.cancel_through = meta.next_epoch;
        meta.paused = None;
        if let Some(reset) = &mut meta.stroke {
            reset.input_ready = true;
        }
        output.failure = None;
        meta.geometry_ready(true);
        true
    }
}

impl Meta {
    fn stroke_revision(&self) -> u64 {
        self.stroke.as_ref().map_or(0, |reset| reset.revision)
    }

    fn request_stroke_reset(&mut self) {
        let revision = self
            .stroke_revision()
            .checked_add(1)
            .expect("terminal stroke revision exhausted");
        self.stroke = Some(protocol::StrokeReset {
            mount: self.source.0,
            generation: self.source.1,
            revision,
            worker_ready: false,
            input_ready: false,
            remote: protocol::RemoteStroke::Unknown,
            operation: None,
        });
    }

    // Called only by the serial worker, after consuming any original IO receipt.
    fn settle_stroke(&mut self, admission: &mut Admission) {
        if admission.lease.is_none() {
            return; // No default remote fact may acknowledge a retained-owner reset.
        }
        if let Some(reset) = &mut self.stroke
            && !reset.worker_ready
        {
            admission.captured = None;
            reset.remote = admission.remote;
            reset.operation = admission.remote_operation.map(|id| (id.epoch, id.sequence));
            reset.worker_ready = true;
        }
    }

    fn geometry_set(&mut self, event: &Event, state: GeometryState) {
        let Command::Resize {
            rows,
            columns,
            width,
            height,
        } = event.command
        else {
            return;
        };
        let revision = self
            .geometry
            .as_ref()
            .map_or(1, |old| old.revision.saturating_add(1));
        self.geometry = Some(Geometry {
            mount: event.mount,
            generation: event.generation,
            sequence: event.sequence,
            revision,
            size: (rows, columns, width, height),
            state,
            retry: false,
        });
    }

    fn geometry_result(&mut self, event: &Event, state: GeometryState) {
        if self.geometry.as_ref().is_some_and(|ack| {
            ack.mount == event.mount
                && ack.generation == event.generation
                && ack.sequence == event.sequence
        }) {
            self.geometry_set(event, state);
        }
    }

    fn geometry_ready(&mut self, ready: bool) {
        if let Some(ack) = &mut self.geometry
            && ack.state == GeometryState::NotAdmitted
            && ack.retry != ready
        {
            ack.retry = ready;
            ack.revision = ack.revision.saturating_add(1);
        }
    }
}

impl Output {
    /// Record the first failure and cancel every epoch admitted so far in one
    /// atomic step (under the caller's output lock, with the epoch high-water
    /// captured by the worker). Later admissions stay blocked by `paused`.
    fn fail(&mut self, admission_meta: &Mutex<Meta>, message: String) {
        if self.failure.is_some() {
            return;
        }
        let Some(id) = self.next_failure.checked_add(1) else {
            return;
        };
        let mut meta = admission_meta.lock_or_recover();
        meta.cancel_through = meta.next_epoch;
        meta.paused = Some(id);
        meta.request_stroke_reset();
        self.next_failure = id;
        self.failure = Some(Failure {
            id,
            token: id,
            // The localized paused-input guidance already explains recovery.
            message: bounded(message),
        });
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.mailbox.revoke();
        // Owner cleanup gates display synchronously. A late Rc drop from a
        // retired native callback must not hide a newly mounted observation.
        self.stopped.store(true, Ordering::Release);
    }
}

fn payload_bytes(command: &Command) -> usize {
    match command {
        Command::Text(text) | Command::Paste(text) | Command::Error(text) => text.len(),
        Command::Key { key, character, .. } => {
            key.len() + character.as_ref().map_or(0, String::len)
        }
        _ => 0,
    }
}

fn merge_tail(tail: &mut Event, next: &Event) -> bool {
    if (tail.mount, tail.generation, tail.stroke_revision)
        != (next.mount, next.generation, next.stroke_revision)
    {
        return false;
    }
    // Do not discard paths, button transitions, modifier changes or changed
    // selection endpoints. Only identical still-queued samples are redundant.
    if matches!(
        tail.command,
        Command::Mouse {
            kind: protocol::MouseKind::Motion,
            ..
        } | Command::Select { .. }
    ) && tail.command == next.command
    {
        return true;
    }
    merge_wheel(tail, next)
}

/// Combine only adjacent wheel turns with identical routing facts. Bound the
/// total to one normal wheel turn; reversals and input/mode boundaries stay FIFO.
/// Never touch an operation the worker has already taken (original IO custody).
fn merge_wheel(tail: &mut Event, next: &Event) -> bool {
    if (tail.mount, tail.generation, tail.stroke_revision)
        != (next.mount, next.generation, next.stroke_revision)
    {
        return false;
    }
    match (&mut tail.command, &next.command) {
        (
            Command::Wheel {
                column,
                row,
                dx,
                dy,
                shift,
                alt,
                control,
            },
            Command::Wheel {
                column: nc,
                row: nr,
                dx: nx,
                dy: ny,
                shift: ns,
                alt: na,
                control: nt,
            },
        ) if (*column, *row, *shift, *alt, *control) == (*nc, *nr, *ns, *na, *nt) => {
            let compatible = |a: f64, b: f64| {
                (a == 0.0 || b == 0.0 || a.signum() == b.signum())
                    && a.abs() <= f64::from(WHEEL_STEPS)
                    && b.abs() <= f64::from(WHEEL_STEPS)
                    && (a + b).abs() <= f64::from(WHEEL_STEPS)
            };
            if !compatible(*dx, *nx) || !compatible(*dy, *ny) {
                return false;
            }
            *dx += nx;
            *dy += ny;
            true
        }
        _ => false,
    }
}

/// Apply one admitted native command through the controller. No IO happens here:
/// the controller owns the bounded worker queues.
fn apply(
    operations: &mut Operations<'_>,
    admission: &mut Admission,
    event: Event,
    mode: TermMode,
) -> Result<(), String> {
    let controller = operations.controller;
    let id = operations.id;
    match event.command {
        Command::Dispose | Command::StrokeAck { .. } => Ok(()),
        Command::Text(text) => operations.write(text.into_bytes()),
        Command::Paste(text) => {
            let bytes = input_protocol::encode_paste(mode, &text);
            operations.write(bytes)
        }
        Command::Key {
            key,
            shift,
            alt,
            control,
            platform,
            character,
        } => {
            let key = match key.as_str() {
                "ArrowUp" => Key::Up,
                "ArrowDown" => Key::Down,
                "ArrowLeft" => Key::Left,
                "ArrowRight" => Key::Right,
                "Enter" => Key::Enter,
                "Tab" => Key::Tab,
                "Escape" => Key::Escape,
                "Backspace" => Key::Backspace,
                "Delete" => Key::Delete,
                "Insert" => Key::Insert,
                "Home" => Key::Home,
                "End" => Key::End,
                "PageUp" => Key::PageUp,
                "PageDown" => Key::PageDown,
                name if name
                    .strip_prefix('F')
                    .is_some_and(|number| number.parse::<u8>().is_ok()) =>
                {
                    Key::Function(key[1..].parse().expect("checked function key"))
                }
                _ => Key::Text(&key),
            };
            let modifiers = Modifiers::new(shift, alt, control, platform);
            match input_protocol::encode_key(mode, key, modifiers, character.as_deref()) {
                Some(bytes) => operations.write(bytes),
                // Unmapped keys are not an IO failure and must not cancel input.
                None => Ok(()),
            }
        }
        Command::Mouse {
            column,
            row,
            kind,
            button,
            shift,
            alt,
            control,
        } => pointer(
            operations,
            admission,
            mode,
            PointerInput {
                cell: PointerCell::new(column, row),
                kind,
                button,
                modifiers: Modifiers::new(shift, alt, control, false),
            },
        ),
        Command::Wheel {
            column,
            row,
            dx,
            dy,
            shift,
            alt,
            control,
        } => wheel(
            operations,
            admission,
            mode,
            PointerCell::new(column, row),
            [dx, dy],
            Modifiers::new(shift, alt, control, false),
        ),
        Command::Select { start, end, block } => controller
            .select(id, start, end, block)
            .and_then(|receipt| operations.completed(receipt)),
        Command::Resize {
            rows,
            columns,
            width,
            height,
        } => {
            let size = TerminalSize {
                rows,
                columns,
                cell_width: width,
                cell_height: height,
            };
            if admission.last_size == Some(size) {
                return Ok(());
            }
            let result = controller
                .resize(id, size)
                .and_then(|receipt| operations.completed(receipt));
            if result.is_ok() {
                admission.last_size = Some(size);
            }
            result
        }
        Command::Error(error) => Err(error),
    }
}

/// One native pointer event, already clamped to the grid.
struct PointerInput {
    cell: PointerCell,
    kind: protocol::MouseKind,
    button: Option<Button>,
    modifiers: Modifiers,
}

/// Terminal mouse reporting. A captured stroke is settled before the current
/// Shift/tracking decision, so holding Shift mid-stroke cannot swallow its
/// release; coordinates outside the grid are clamped by the native view.
fn pointer(
    operations: &mut Operations<'_>,
    admission: &mut Admission,
    mode: TermMode,
    input: PointerInput,
) -> Result<(), String> {
    let PointerInput {
        cell,
        kind,
        button,
        modifiers,
    } = input;
    let button = button.map(|button| match button {
        Button::Left => PointerButton::Left,
        Button::Middle => PointerButton::Middle,
        Button::Right => PointerButton::Right,
    });
    let captured = admission.captured;
    let tracking = mode.intersects(TermMode::MOUSE_MODE) && !modifiers.shift();
    if !tracking && captured.is_none() {
        // Without tracking a press starts a local selection, reported as Select.
        return Ok(());
    }
    let report = match kind {
        protocol::MouseKind::Press => match (tracking, captured, button) {
            (true, None, Some(button)) => {
                admission.captured = Some(button);
                MouseReport::Press(button)
            }
            _ => return Ok(()),
        },
        protocol::MouseKind::Release => match (captured, button) {
            (Some(captured), Some(button)) if captured == button => {
                admission.captured = None;
                MouseReport::Release(button)
            }
            _ => return Ok(()),
        },
        protocol::MouseKind::Motion => {
            if !(mode.contains(TermMode::MOUSE_MOTION)
                || (mode.contains(TermMode::MOUSE_DRAG) && captured.is_some()))
            {
                return Ok(());
            }
            MouseReport::Motion(captured)
        }
    };
    match input_protocol::encode_mouse(mode, cell, report, modifiers) {
        Some(bytes) => {
            // Synchronous controller rejection is known not sent. Once admitted,
            // an Err/disconnect is conservatively Unknown, not remotely Released.
            let effect = match report {
                MouseReport::Press(button) => crate::controller::PointerEffect::Press(button),
                MouseReport::Release(button) => crate::controller::PointerEffect::Release(button),
                _ => crate::controller::PointerEffect::Motion,
            };
            let receipt = operations
                .controller
                .write_pointer(operations.id, effect, bytes)?;
            let result = operations.completed(receipt);
            admission.refresh_remote();
            result
        }
        None => Err("Pointer report cannot be encoded for this terminal".into()),
    }
}

/// Wheel routing: Shift always scrolls the local display and never enters the
/// alternate-screen key fallback. Tracking keeps priority otherwise.
fn wheel(
    operations: &mut Operations<'_>,
    admission: &mut Admission,
    mode: TermMode,
    cell: PointerCell,
    delta: [f64; 2],
    modifiers: Modifiers,
) -> Result<(), String> {
    let controller = operations.controller;
    let id = operations.id;
    let mut steps = [0i32; 2];
    for axis in 0..2 {
        let total = admission.remainder[axis] + delta[axis];
        let whole = total.trunc();
        admission.remainder[axis] = total - whole;
        steps[axis] = whole.clamp(-20.0, 20.0) as i32;
    }
    if steps == [0, 0] {
        return Ok(());
    }
    if modifiers.shift() {
        return controller
            .scroll(id, steps[1])
            .and_then(|receipt| operations.completed(receipt));
    }
    if mode.intersects(TermMode::MOUSE_MODE) {
        let bytes = input_protocol::encode_mouse_wheel(mode, cell, steps, modifiers);
        return operations.write(bytes);
    }
    if mode.contains(TermMode::ALT_SCREEN) && mode.contains(TermMode::ALTERNATE_SCROLL) {
        // Alternate scroll reuses the terminal's own key encoding, never a guess.
        let count = steps[1].unsigned_abs().min(WHEEL_STEPS as u32) as usize;
        if count == 0 {
            return Ok(());
        }
        let key = if steps[1] > 0 { Key::Up } else { Key::Down };
        let Some(bytes) = input_protocol::encode_key(mode, key, modifiers, None) else {
            return Err("Alternate scroll cannot be encoded for this terminal".into());
        };
        // One bounded payload and original receipt, not a synchronous transport
        // round-trip for every arrow in a high-resolution wheel turn.
        return operations.write(bytes.repeat(count));
    }
    controller
        .scroll(id, steps[1])
        .and_then(|receipt| operations.completed(receipt))
}

/// Exactly one original operation in flight. Waiting never prevents output
/// observation, but never dequeues, retries or reorders later input either.
struct Operations<'a> {
    controller: &'a TerminalController,
    id: OperationId,
    progress: &'a mut dyn FnMut(),
}

impl Operations<'_> {
    fn write(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        if bytes.is_empty() {
            return Err("Empty terminal input was not sent".into());
        }
        for chunk in bytes.chunks(WRITE_LIMIT) {
            self.completed(self.controller.write(self.id, chunk.to_vec())?)?;
            (self.progress)();
        }
        Ok(())
    }

    fn completed(&mut self, receipt: AppliedResult) -> Result<(), String> {
        let applied = loop {
            match receipt.recv_timeout(TURN) {
                Ok(applied) => break applied,
                Err(mpsc::RecvTimeoutError::Timeout) => (self.progress)(),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("Terminal operation outcome is unknown: receipt disconnected; do not replay".into());
                }
            }
        };
        if applied.id != self.id {
            return Err(
                "Terminal operation receipt belongs to another source; do not replay".into(),
            );
        }
        applied.result
    }
}

#[cfg(test)]
mod tests {
    use octarium_api::{
        BackendId, ServiceId, WorkspaceKey,
        terminal_agents::{TerminalAgentKind, TerminalAgentRunId},
    };
    use octarium_domain::workspace::{WorkspaceId, WorkspaceTerminalId};

    use super::*;

    mod admission;

    #[test]
    fn unsupported_control_key_is_not_a_terminal_failure() {
        let controller = TerminalController::start().unwrap();
        let id = OperationId {
            mount: 1,
            generation: 1,
            epoch: 1,
            sequence: 1,
        };
        let event = Event {
            mount: id.mount,
            generation: id.generation,
            sequence: id.sequence,
            stroke_revision: 0,
            command: Command::Key {
                key: "中".into(),
                shift: false,
                alt: false,
                control: true,
                platform: false,
                character: None,
            },
        };
        assert_eq!(
            apply(
                &mut Operations {
                    controller: &controller,
                    id,
                    progress: &mut || {}
                },
                &mut Admission::default(),
                event,
                TermMode::empty()
            ),
            Ok(())
        );
    }

    #[test]
    fn status_tracks_agent_metadata_without_a_new_frame() {
        let backend = BackendId::parse("local").unwrap();
        let service = ServiceId {
            backend: backend.clone(),
            epoch: 1,
        };
        let terminal = WorkspaceTerminalId::new();
        let mut snapshot = TerminalAgentSnapshot::starting(
            TerminalAgentRunId::new(service.clone(), terminal.clone(), 1),
            WorkspaceKey {
                backend,
                workspace: WorkspaceId::new(),
            },
            TerminalAgentKind::ClaudeCode,
        );
        let mut view = TerminalView {
            generation: 7,
            sequence: 9,
            state: TerminalState::Running,
            detail: None,
            title: "shell".into(),
            agent: Some(Arc::new(snapshot.clone())),
            size: TerminalSize::default(),
            exit: None,
            frame: None,
            colors: [[0; 3]; 2],
            can_start: false,
        };
        let initial = Status::of(&view);
        assert_eq!(initial, Status::of(&view));
        snapshot.session_name = Some("Review changes".into());
        view.agent = Some(Arc::new(snapshot.clone()));
        let renamed = Status::of(&view);
        assert_ne!(initial, renamed);
        assert_eq!(
            renamed.agent.as_ref().unwrap().session_name.as_deref(),
            Some("Review changes")
        );
        view.agent = None;
        let shell = Status::of(&view);
        assert_ne!(renamed, shell);
        assert!(shell.agent.is_none());
        snapshot.run = TerminalAgentRunId::new(service, terminal, 2);
        snapshot.kind = TerminalAgentKind::Codex;
        snapshot.session_name = None;
        view.agent = Some(Arc::new(snapshot));
        let replaced = Status::of(&view);
        assert_ne!(initial, replaced);
        assert_eq!(
            replaced.agent.as_ref().unwrap().kind,
            TerminalAgentKind::Codex
        );
        assert_eq!(view.generation, 7);
        assert_eq!(view.sequence, 9);
        assert!(view.frame.is_none());
    }
}
