//! Worker-owned VT emulator and daemon PTY observation for one terminal.
//!
//! The daemon owns the process. This module owns the client parser only: a view
//! that stops observing detaches, and a close is attempted exactly once with its
//! outcome retained verbatim. No read is retried, no input is replayed, and no
//! parser work runs on the UI thread.
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, SyncSender, TrySendError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use alacritty_terminal::{
    Term,
    event::{Event, EventListener, WindowSize},
    index::{Column, Line, Point, Side},
    selection::{Selection, SelectionType},
    term::Config,
    vte::ansi::{Processor, Rgb},
};
use octarium_api::terminal_agents::TerminalAgentSnapshot;
use octarium_sync::PoisonExt;

use super::{TerminalScope, operation::Completion, wait};
use crate::{
    palette::default_color,
    pty::{Pty, PtyOpener, PtyStatus},
    runtime::{TerminalFactory, TerminalRuntime, TerminalSize, TerminalStartError},
};

/// Bounded input queue. A saturated queue rejects input instead of blocking.
const INPUT_QUEUE: usize = 8;
/// Bounded parser reply buffer; drained between bounded parse turns.
const REPLY_LIMIT: usize = 64 << 10;
/// Daemon write limit for one accepted request.
const WRITE_LIMIT: usize = 16 << 10;
/// Daemon response limit for one read.
const READ_LIMIT: usize = 64 << 10;
/// Bounded readiness turn; every turn rechecks close/detach deadlines.
const TURN: Duration = Duration::from_millis(20);
/// An exited process still accepts an explicit close receipt, so poll slowly.
const EXITED_TURN: Duration = Duration::from_millis(200);

enum Input {
    Write(Vec<u8>, Option<Completion>),
    Resize(TerminalSize, Option<Completion>),
    Replies(Vec<u8>),
    Barrier,
}

fn fail_input(input: Input, message: &str) {
    if let Input::Write(_, Some(completion)) | Input::Resize(_, Some(completion)) = input {
        completion.finish(Err(message.into()));
    }
}

/// Only this worker performs blocking control RPCs. Parser and parsed credit
/// remain live even while a child cannot accept input. Admission order is the
/// one bounded FIFO shared by user input, resize and formatted replies.
fn control_worker(
    remote: Box<dyn Pty>,
    receive: mpsc::Receiver<Input>,
    state: Arc<State>,
    term: Arc<Mutex<Term<TerminalEvents>>>,
    detached: Arc<AtomicBool>,
    wake: wait::Wake,
) {
    loop {
        if detached.load(Ordering::Acquire) {
            break;
        }
        if state.closing.load(Ordering::Acquire) {
            let receipt = remote.close();
            if let Err(error) = &receipt {
                *state.error.lock_or_recover() = Some(error.clone());
            }
            *state.close_receipt.lock_or_recover() = Some(receipt);
            state.dirty.store(true, Ordering::Release);
            let _ = wake.notify();
            break;
        }
        let input = match receive.recv_timeout(TURN) {
            Ok(input) => input,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if let Some(error) = state.control_error.lock_or_recover().clone() {
            fail_input(input, &error);
            continue;
        }
        let result = match input {
            Input::Write(bytes, completion) => {
                let result = remote.write(&bytes);
                if let Some(completion) = completion {
                    completion.finish(result.clone());
                }
                result
            }
            Input::Resize(size, completion) => {
                let result = remote.resize(size);
                if result.is_ok() {
                    *state.size.lock_or_recover() = size;
                    term.lock_or_recover().resize(size);
                    state.dirty.store(true, Ordering::Release);
                }
                if let Some(completion) = completion {
                    completion.finish(result.clone());
                }
                result
            }
            Input::Replies(bytes) => bytes
                .chunks(WRITE_LIMIT)
                .try_for_each(|bytes| remote.write(bytes)),
            Input::Barrier => {
                state.replies_drained.store(true, Ordering::Release);
                Ok(())
            }
        };
        let _ = wake.notify();
        if let Err(error) = result {
            *state.control_error.lock_or_recover() = Some(error);
            let _ = wake.notify();
        }
    }
    while let Ok(input) = receive.try_recv() {
        fail_input(
            input,
            "Terminal control worker stopped; input was not replayed",
        );
    }
}

#[derive(Clone)]
struct InputSender {
    queue: SyncSender<Input>,
    wake: wait::Wake,
}

impl InputSender {
    fn try_send(&self, input: Input) -> Result<(), String> {
        self.queue.try_send(input).map_err(|error| {
            let (input, message) = match error {
                TrySendError::Full(input) => (input, "Terminal input queue is full"),
                TrySendError::Disconnected(input) => (input, "Terminal input queue is closed"),
            };
            fail_input(input, message);
            message.to_owned()
        })?;
        self.wake.notify()
    }
}

struct State {
    dirty: AtomicBool,
    sync_pending: AtomicUsize,
    parser_present: AtomicBool,
    closing: AtomicBool,
    exited: AtomicBool,
    title: Mutex<String>,
    agent: Mutex<Option<Arc<TerminalAgentSnapshot>>>,
    error: Mutex<Option<String>>,
    exit_code: Mutex<Option<u32>>,
    size: Mutex<TerminalSize>,
    colors: Mutex<[Rgb; 2]>,
    close_receipt: Mutex<Option<Result<(), String>>>,
    control_error: Mutex<Option<String>>,
    replies_drained: AtomicBool,
}

impl State {
    fn observe_agent(
        &self,
        agent: Option<TerminalAgentSnapshot>,
        terminal: &octarium_domain::workspace::WorkspaceTerminalId,
    ) -> Result<(), String> {
        if agent
            .as_ref()
            .is_some_and(|agent| &agent.run.terminal != terminal)
        {
            return Err("Terminal agent evidence belongs to another terminal".into());
        }
        *self.agent.lock_or_recover() = agent.map(Arc::new);
        Ok(())
    }
}

/// Parser replies are buffered; the parser never feeds its own input channel.
#[derive(Clone)]
struct ReplySink(Arc<Mutex<Vec<u8>>>);

impl ReplySink {
    fn send(&self, reply: String) -> Result<(), String> {
        let mut buffer = self.0.lock_or_recover();
        if buffer.len().saturating_add(reply.len()) > REPLY_LIMIT {
            return Err("Terminal reply buffer is full".into());
        }
        buffer.extend_from_slice(reply.as_bytes());
        Ok(())
    }
}

/// Alacritty's event boundary has no toolkit dependency.
///
/// Match the GPUI baseline: format color replies immediately from renderer
/// defaults, then queue the formatted bytes with every other parser reply.
/// The handler never locks the emulator or retains a color-query callback.
pub(super) struct TerminalEvents {
    state: Arc<State>,
    replies: ReplySink,
}

impl EventListener for TerminalEvents {
    fn send_event(&self, event: Event) {
        let reply = match event {
            Event::PtyWrite(text) => Some(text),
            Event::Title(title) => {
                *self.state.title.lock_or_recover() = bounded(title);
                None
            }
            Event::ResetTitle => {
                self.state.title.lock_or_recover().clear();
                None
            }
            Event::ColorRequest(index, format) => Some(format(default_color(
                index,
                *self.state.colors.lock_or_recover(),
            ))),
            Event::ClipboardLoad(_, format) => Some(format("")),
            Event::TextAreaSizeRequest(format) => {
                let size = *self.state.size.lock_or_recover();
                Some(format(WindowSize {
                    num_lines: size.rows,
                    num_cols: size.columns,
                    cell_width: size.cell_width,
                    cell_height: size.cell_height,
                }))
            }
            _ => None,
        };
        if let Some(reply) = reply
            && let Err(error) = self.replies.send(reply)
        {
            *self.state.error.lock_or_recover() = Some(error);
        }
        self.state.dirty.store(true, Ordering::Release);
    }
}

/// One observation of a daemon-owned terminal. Dropping this stops reading; only
/// an explicit shutdown closes the process.
pub(super) struct Runtime {
    term: Arc<Mutex<Term<TerminalEvents>>>,
    state: Arc<State>,
    input: InputSender,
    worker: Mutex<Option<JoinHandle<()>>>,
    control: Mutex<Option<JoinHandle<()>>>,
    detached: Arc<AtomicBool>,
}

impl Runtime {
    pub(super) fn parser_present(&self) -> bool {
        self.state.parser_present.load(Ordering::Relaxed)
    }

    pub(super) fn sync_pending_bytes(&self) -> usize {
        self.state.sync_pending.load(Ordering::Relaxed)
    }

    /// Called on the launch executor, never on the UI thread.
    pub(super) fn observe(
        remote: Box<dyn Pty>,
        terminal: octarium_domain::workspace::WorkspaceTerminalId,
    ) -> Result<Arc<Self>, TerminalStartError> {
        let size = TerminalSize::default();
        let (queue, receive) = mpsc::sync_channel(INPUT_QUEUE);
        let (wake, readiness) = wait::channel();
        let output_wake = wake.clone();
        remote.set_wake(Arc::new(move || {
            let _ = output_wake.notify();
        }));
        let input = InputSender { queue, wake };
        let state = Arc::new(State {
            dirty: AtomicBool::new(true),
            sync_pending: AtomicUsize::new(0),
            parser_present: AtomicBool::new(false),
            closing: AtomicBool::new(false),
            exited: AtomicBool::new(false),
            title: Mutex::new(String::new()),
            agent: Mutex::new(None),
            error: Mutex::new(None),
            exit_code: Mutex::new(None),
            size: Mutex::new(size),
            colors: Mutex::new([
                Rgb {
                    r: 220,
                    g: 220,
                    b: 220,
                },
                Rgb {
                    r: 20,
                    g: 20,
                    b: 20,
                },
            ]),
            close_receipt: Mutex::new(None),
            control_error: Mutex::new(None),
            replies_drained: AtomicBool::new(false),
        });
        let replies = Arc::new(Mutex::new(Vec::new()));
        let events = || TerminalEvents {
            state: state.clone(),
            replies: ReplySink(replies.clone()),
        };
        let term = Arc::new(Mutex::new(Term::new(Config::default(), &size, events())));
        let detached = Arc::new(AtomicBool::new(false));
        let worker_state = state.clone();
        let worker_term = term.clone();
        let worker_replies = replies.clone();
        let worker_detached = detached.clone();
        let split = remote.split_control();
        if remote.event_driven() && split.is_none() {
            return Err(TerminalStartError::new(
                "writer",
                "unsupported",
                "event-driven PTY requires an isolated control handle".into(),
            ));
        }
        let mut parser_receive = Some(receive);
        let mut control_worker_handle = None;
        if let Some(control) = split {
            let receive = parser_receive.take().expect("control receiver");
            let state = state.clone();
            let term = term.clone();
            let detached = detached.clone();
            let wake = input.wake.clone();
            control_worker_handle = Some(
                thread::Builder::new()
                    .name(format!("terminal-control-{}", remote.id()))
                    .spawn(move || {
                        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            control_worker(
                                control,
                                receive,
                                state.clone(),
                                term,
                                detached,
                                wake.clone(),
                            );
                        }));
                        if result.is_err() {
                            *state.control_error.lock_or_recover() =
                                Some("Terminal control worker panicked".into());
                            *state.close_receipt.lock_or_recover() = Some(Err(
                                "Terminal control worker panicked; close outcome unknown".into(),
                            ));
                            let _ = wake.notify();
                        }
                    })
                    .map_err(|error| TerminalStartError::new("writer", "io", error.to_string()))?,
            );
        }
        let worker_queue = if parser_receive.is_none() {
            Some(input.queue.clone())
        } else {
            None
        };
        let worker = thread::Builder::new()
            .name(format!("terminal-observer-{}", remote.id()))
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    observe::run(
                        remote.as_ref(),
                        observe::Parts {
                            state: &worker_state,
                            terminal: &terminal,
                            term: &worker_term,
                            replies: &worker_replies,
                            detached: &worker_detached,
                            readiness,
                            receive: parser_receive,
                            writer: worker_queue,
                        },
                    )
                }))
                .unwrap_or_else(|_| Err("Terminal observer panicked".to_owned()));
                if let Err(error) = result {
                    *worker_state.agent.lock_or_recover() = None;
                    *worker_state.error.lock_or_recover() = Some(error);
                    worker_state.dirty.store(true, Ordering::Release);
                }
            })
            .map_err(|error| {
                detached.store(true, Ordering::Release);
                let _ = input.wake.notify();
                TerminalStartError::new("reader", "io", error.to_string())
            })?;
        Ok(Arc::new(Self {
            term,
            state,
            input,
            worker: Mutex::new(Some(worker)),
            control: Mutex::new(control_worker_handle),
            detached,
        }))
    }

    /// Completion travels with the original input to the actual remote call.
    pub(super) fn write_applied(&self, bytes: Vec<u8>, completion: Completion) {
        if self.exited() || self.state.closing.load(Ordering::Acquire) {
            completion.finish(Err("Terminal is closed".into()));
        } else if bytes.is_empty() || bytes.len() > WRITE_LIMIT {
            completion.finish(Err(format!(
                "Terminal input requires 1..={WRITE_LIMIT} bytes"
            )));
        } else {
            let _ = self.input.try_send(Input::Write(bytes, Some(completion)));
        }
    }

    pub(super) fn resize_applied(&self, size: TerminalSize, completion: Completion) {
        if size.rows < 2
            || size.columns < 2
            || self.exited()
            || self.state.closing.load(Ordering::Acquire)
        {
            completion.finish(Err("Terminal resize is unavailable or invalid".into()));
        } else {
            let _ = self.input.try_send(Input::Resize(size, Some(completion)));
        }
    }

    pub(super) fn close_receipt(&self) -> Option<Result<(), String>> {
        self.state.close_receipt.lock_or_recover().clone()
    }

    pub(super) fn exit_code(&self) -> Option<u32> {
        *self.state.exit_code.lock_or_recover()
    }

    pub(super) fn size(&self) -> TerminalSize {
        *self.state.size.lock_or_recover()
    }

    /// Default foreground and background the emulator reports for cells that name
    /// them; frame capture resolves the whole palette against this pair.
    pub(super) fn defaults(&self) -> [Rgb; 2] {
        *self.state.colors.lock_or_recover()
    }

    /// Selection lives in the emulator; the view only reports cell endpoints.
    pub(super) fn select(&self, start: (i32, u16), end: (i32, u16), block: bool) {
        let point =
            |(line, column): (i32, u16)| Point::new(Line(line), Column(usize::from(column)));
        let kind = if block {
            SelectionType::Block
        } else {
            SelectionType::Simple
        };
        let mut selection = Selection::new(kind, point(start), Side::Left);
        selection.update(point(end), Side::Right);
        self.term.lock_or_recover().selection = Some(selection);
        self.state.dirty.store(true, Ordering::Release);
    }

    pub(super) fn scroll(&self, delta: i32) {
        if delta == 0 {
            return;
        }
        self.term
            .lock_or_recover()
            .scroll_display(alacritty_terminal::grid::Scroll::Delta(delta));
        self.state.dirty.store(true, Ordering::Release);
    }
}

impl TerminalRuntime for Runtime {
    type Events = TerminalEvents;

    fn with_term<T>(&self, read: impl FnOnce(&mut Term<Self::Events>) -> T) -> T {
        read(&mut self.term.lock_or_recover())
    }

    fn take_changed(&self) -> bool {
        self.state.dirty.swap(false, Ordering::AcqRel)
    }

    fn title(&self) -> String {
        self.state.title.lock_or_recover().clone()
    }

    fn set_default_colors(&self, foreground: Rgb, background: Rgb) {
        *self.state.colors.lock_or_recover() = [foreground, background];
    }

    fn default_color(index: usize, defaults: [Rgb; 2]) -> Rgb {
        default_color(index, defaults)
    }

    fn agent_snapshot(&self) -> Option<Arc<TerminalAgentSnapshot>> {
        self.state.agent.lock_or_recover().clone()
    }

    fn error(&self) -> Option<String> {
        self.state.error.lock_or_recover().clone()
    }

    fn exited(&self) -> bool {
        self.state.exited.load(Ordering::Acquire)
    }

    fn cleanup_finished(&self) -> bool {
        self.worker
            .try_lock()
            .is_ok_and(|worker| worker.as_ref().is_none_or(JoinHandle::is_finished))
            && self
                .control
                .try_lock()
                .is_ok_and(|worker| worker.as_ref().is_none_or(JoinHandle::is_finished))
    }

    fn write(&self, bytes: Vec<u8>) -> Result<(), String> {
        if self.exited() || self.state.closing.load(Ordering::Acquire) {
            return Err("Terminal is closed".into());
        }
        if bytes.is_empty() || bytes.len() > WRITE_LIMIT {
            return Err(format!("Terminal input requires 1..={WRITE_LIMIT} bytes"));
        }
        self.input.try_send(Input::Write(bytes, None))
    }

    fn resize(&self, size: TerminalSize) -> Result<(), String> {
        if size.rows < 2 || size.columns < 2 || self.exited() {
            return Ok(());
        }
        self.input.try_send(Input::Resize(size, None))
    }

    fn request_shutdown(&self) {
        self.state.closing.store(true, Ordering::Release);
        let _ = self.input.wake.notify();
    }

    fn shutdown_until(&self, deadline: Instant) -> Result<(), String> {
        match self.close_until(deadline) {
            CloseSettlement::JoinPending => {
                Err("Terminal did not stop before the close deadline".into())
            }
            CloseSettlement::Settled(result) => result,
        }
    }
}

/// Only a real join can settle close; remote error text is never control flow.
pub(super) enum CloseSettlement {
    JoinPending,
    Settled(Result<(), String>),
}

impl Runtime {
    pub(super) fn close_until(&self, deadline: Instant) -> CloseSettlement {
        self.request_shutdown();
        let mut worker = loop {
            match self.worker.try_lock() {
                Ok(worker) => break worker,
                Err(std::sync::TryLockError::Poisoned(error)) => break error.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => {
                    if Instant::now() >= deadline {
                        return CloseSettlement::JoinPending;
                    }
                    thread::sleep(
                        deadline
                            .saturating_duration_since(Instant::now())
                            .min(Duration::from_millis(5)),
                    );
                }
            }
        };
        while worker.as_ref().is_some_and(|worker| !worker.is_finished()) {
            if Instant::now() >= deadline {
                return CloseSettlement::JoinPending;
            }
            thread::sleep(
                deadline
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(5)),
            );
        }
        if let Some(worker) = worker.take()
            && worker.join().is_err()
        {
            return CloseSettlement::Settled(Err("Terminal observer join panicked".into()));
        }
        let Ok(mut control) = self.control.try_lock() else {
            return CloseSettlement::JoinPending;
        };
        while control.as_ref().is_some_and(|worker| !worker.is_finished()) {
            if Instant::now() >= deadline {
                return CloseSettlement::JoinPending;
            }
            thread::sleep(
                deadline
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(5)),
            );
        }
        if let Some(control) = control.take() {
            let _ = control.join();
        }
        CloseSettlement::Settled(match self.close_receipt() {
            Some(receipt) => receipt,
            // A process the daemon already reported exited has nothing left to close.
            None if self.exited() => Ok(()),
            None => Err("Terminal observation ended without a close receipt".into()),
        })
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        // Releasing the view is not a process close: detach stops reading only.
        self.detached.store(true, Ordering::Release);
        let _ = self.input.wake.notify();
    }
}

/// One admitted launch or attach, resolved to the daemon PTY on its own thread.
pub(super) struct ScopedFactory {
    opener: PtyOpener,
    scope: TerminalScope,
    attached: Option<u64>,
}

impl ScopedFactory {
    pub(super) fn launch(opener: PtyOpener, scope: TerminalScope) -> Self {
        Self {
            opener,
            scope,
            attached: None,
        }
    }

    pub(super) fn attach(opener: PtyOpener, scope: TerminalScope, terminal: u64) -> Self {
        Self {
            opener,
            scope,
            attached: Some(terminal),
        }
    }
}

impl TerminalFactory for ScopedFactory {
    type Runtime = Runtime;

    fn spawn(self, root: &Path) -> Result<Arc<Self::Runtime>, String> {
        self.spawn_classified(root)
            .map_err(|error| error.into_detail())
    }

    fn spawn_classified(self, root: &Path) -> Result<Arc<Self::Runtime>, TerminalStartError> {
        if root != self.scope.root() {
            return Err(TerminalStartError::new(
                "admission",
                "rejected",
                "terminal root disagrees with the admitted workspace".into(),
            ));
        }
        let size = TerminalSize::default();
        let remote = match self.attached {
            Some(terminal) => self.opener.attach(terminal),
            None => self.opener.open_terminal(size, self.scope.terminal()),
        }
        .map_err(|error| TerminalStartError::new("openpty", "unavailable", error))?;
        Runtime::observe(remote, self.scope.terminal().clone())
    }
}

/// The bounded parser/observation worker: reads daemon output, parses it in
/// bounded chunks, forwards parser replies and attempts one close.
mod observe {
    use super::*;

    pub(super) struct Parts<'a> {
        pub(super) state: &'a Arc<State>,
        pub(super) terminal: &'a octarium_domain::workspace::WorkspaceTerminalId,
        pub(super) term: &'a Arc<Mutex<Term<TerminalEvents>>>,
        pub(super) replies: &'a Arc<Mutex<Vec<u8>>>,
        pub(super) detached: &'a Arc<AtomicBool>,
        pub(super) readiness: wait::Wait,
        pub(super) receive: Option<mpsc::Receiver<Input>>,
        pub(super) writer: Option<SyncSender<Input>>,
    }

    /// Returns `Ok` when the observation ended (detached, exited, or closed).
    pub(super) fn run(remote: &dyn Pty, parts: Parts<'_>) -> Result<(), String> {
        let Parts {
            state,
            terminal,
            term,
            replies,
            detached,
            readiness,
            receive,
            writer,
        } = parts;
        let mut parser: Processor = Processor::new();
        // Only live parser reservations belong in the version-specific estimate.
        struct ParserPresence<'a>(&'a State);
        impl Drop for ParserPresence<'_> {
            fn drop(&mut self) {
                self.0.parser_present.store(false, Ordering::Relaxed);
                self.0.sync_pending.store(0, Ordering::Relaxed);
            }
        }
        state.parser_present.store(true, Ordering::Relaxed);
        let _presence = ParserPresence(state);
        let mut cursor = remote.mapped_cursor();
        let mut fresh_parser = true;
        let mut eof = None;
        let mut barrier_sent = false;
        loop {
            if crate::memory::enabled() {
                state
                    .sync_pending
                    .store(parser.sync_bytes_count(), Ordering::Relaxed);
            }
            if detached.load(Ordering::Acquire) {
                return Ok(());
            }
            if let Some(error) = state.control_error.lock_or_recover().clone() {
                return Err(error);
            }
            if state.closing.load(Ordering::Acquire) {
                if writer.is_some() {
                    if state.close_receipt.lock_or_recover().is_some() {
                        return Ok(());
                    }
                    readiness.wait(Instant::now() + TURN);
                    continue;
                }
                // A failed close has an uncertain outcome; it is attempted once and
                // its receipt is retained verbatim, never replayed.
                let receipt = remote.close();
                if let Err(error) = &receipt {
                    *state.error.lock_or_recover() = Some(error.clone());
                }
                *state.close_receipt.lock_or_recover() = Some(receipt);
                state.dirty.store(true, Ordering::Release);
                return Ok(());
            }
            for _ in 0..INPUT_QUEUE {
                let Some(receive) = &receive else {
                    break;
                };
                match receive.try_recv() {
                    Ok(Input::Write(bytes, completion)) => {
                        let result = remote.write(&bytes);
                        if let Some(completion) = completion {
                            completion.finish(result.clone());
                        }
                        result?;
                    }
                    Ok(Input::Resize(size, completion)) => {
                        let result = remote.resize(size);
                        if result.is_ok() {
                            *state.size.lock_or_recover() = size;
                            term.lock_or_recover().resize(size);
                            state.dirty.store(true, Ordering::Release);
                        }
                        if let Some(completion) = completion {
                            completion.finish(result.clone());
                        }
                        result?;
                    }
                    Ok(Input::Replies(_)) | Ok(Input::Barrier) => unreachable!("legacy input only"),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
                }
            }
            // A full control FIFO must not suppress synchronized-update
            // deadlines or credit for bytes already parsed by the VT machine.
            if sync_expired(&parser, Instant::now()) {
                parser.stop_sync(&mut *term.lock_or_recover());
                check_parser(state)?;
                state.dirty.store(true, Ordering::Release);
                parsed(remote, cursor, &parser)?;
            }
            // Replies must enter the FIFO before its EOF barrier.
            if !drain_replies(remote, writer.as_ref(), replies, state)? {
                readiness.wait_until(sync_deadline(&parser));
                continue;
            }
            if let Some(code) = eof {
                if !barrier_sent {
                    if let Some(writer) = &writer {
                        match writer.try_send(Input::Barrier) {
                            Ok(()) => barrier_sent = true,
                            Err(TrySendError::Full(_)) => {
                                readiness.wait(Instant::now() + TURN);
                                continue;
                            }
                            Err(_) => {
                                return Err("Terminal control writer stopped before EOF".into());
                            }
                        }
                    } else {
                        state.replies_drained.store(true, Ordering::Release);
                        barrier_sent = true;
                    }
                }
                if state.replies_drained.load(Ordering::Acquire) {
                    *state.exit_code.lock_or_recover() = Some(code);
                    state.exited.store(true, Ordering::Release);
                    state.dirty.store(true, Ordering::Release);
                    eof = None;
                } else {
                    readiness.wait(Instant::now() + TURN);
                    continue;
                }
            }
            let Some(mut output) = remote.try_pull(cursor)? else {
                let deadline = if remote.event_driven() {
                    sync_deadline(&parser)
                } else {
                    Some(Instant::now() + TURN)
                };
                readiness.wait_until(deadline);
                continue;
            };
            if state.exited.load(Ordering::Acquire) {
                state.observe_agent(output.agent, terminal)?;
                if !remote.event_driven() {
                    readiness.wait(Instant::now() + EXITED_TURN);
                }
                continue;
            }
            // Semantic metadata changes even with no VT bytes. Keep it out of
            // the emulator's dirty bit so a rename never recaptures the grid.
            state.observe_agent(output.agent.take(), terminal)?;
            if output.gap {
                // Never feed a discontinuous byte stream into the old parser.
                let size = *state.size.lock_or_recover();
                *term.lock_or_recover() = Term::new(
                    Config::default(),
                    &size,
                    TerminalEvents {
                        state: state.clone(),
                        replies: ReplySink(replies.clone()),
                    },
                );
                parser = Processor::new();
                fresh_parser = true;
                state.dirty.store(true, Ordering::Release);
            }
            if fresh_parser {
                parser.advance(&mut *term.lock_or_recover(), &output.replay_prelude);
                // Prelude is mode state, never stream credit.
                parser.stop_sync(&mut *term.lock_or_recover());
                check_parser(state)?;
                fresh_parser = false;
                state.dirty.store(true, Ordering::Release);
            }
            cursor = output
                .next
                .checked_sub(output.bytes.len() as u64)
                .ok_or("Terminal output cursor underflow")?;
            if !output.bytes.is_empty() {
                // Keep bounded parse turns and drain already-formatted replies
                // between escape-delimited segments.
                'parse: for segment in segments(&output.bytes) {
                    for chunk in segment.chunks(4096) {
                        parser.advance(&mut *term.lock_or_recover(), chunk);
                        cursor += chunk.len() as u64;
                        // Strict parsed credit must not stall before ESU arrives.
                        if parser.sync_bytes_count() >= 128 << 10
                            || sync_expired(&parser, Instant::now())
                        {
                            parser.stop_sync(&mut *term.lock_or_recover());
                        }
                        check_parser(state)?;
                        parsed(remote, cursor, &parser)?;
                        while !drain_replies(remote, writer.as_ref(), replies, state)? {
                            if detached.load(Ordering::Acquire) {
                                return Ok(());
                            }
                            if state.closing.load(Ordering::Acquire) {
                                break 'parse;
                            }
                            if let Some(error) = state.control_error.lock_or_recover().clone() {
                                return Err(error);
                            }
                            if sync_expired(&parser, Instant::now()) {
                                parser.stop_sync(&mut *term.lock_or_recover());
                                check_parser(state)?;
                                state.dirty.store(true, Ordering::Release);
                                parsed(remote, cursor, &parser)?;
                            }
                            readiness.wait_until(sync_deadline(&parser));
                        }
                        if detached.load(Ordering::Acquire) || state.closing.load(Ordering::Acquire)
                        {
                            break 'parse;
                        }
                    }
                }
                state.dirty.store(true, Ordering::Release);
            }
            // A synchronized update must end on its own deadline even if the child
            // keeps streaming; buffered output is then parsed in this bounded turn.
            let now = Instant::now();
            if sync_expired(&parser, now) {
                parser.stop_sync(&mut *term.lock_or_recover());
                check_parser(state)?;
                state.dirty.store(true, Ordering::Release);
                drain_replies(remote, writer.as_ref(), replies, state)?;
            }
            match output.status {
                PtyStatus::Exited { code } if output.bytes.is_empty() => {
                    // EOF: no synchronized update may stay buffered, and its replies
                    // are written before completion is published.
                    parser.stop_sync(&mut *term.lock_or_recover());
                    check_parser(state)?;
                    state.dirty.store(true, Ordering::Release);
                    drain_replies(remote, writer.as_ref(), replies, state)?;
                    parsed(remote, cursor, &parser)?;
                    eof = Some(code);
                }
                PtyStatus::Exited { .. } | PtyStatus::Starting | PtyStatus::Running => {}
                PtyStatus::Failed { detail } => return Err(bounded(detail)),
            }
            parsed(remote, cursor, &parser)?;
            if !remote.event_driven() && output.bytes.len() < READ_LIMIT {
                // The next turn is the sooner of the poll interval and the
                // synchronized-update deadline, so continuous output stays fair.
                let deadline =
                    sync_deadline(&parser).map_or(now + TURN, |sync| sync.min(now + TURN));
                readiness.wait(deadline.max(now));
            }
        }
    }

    /// Split output at escape boundaries for bounded reply draining.
    /// Large plain text is still bounded by `READ_LIMIT`.
    fn segments(bytes: &[u8]) -> Vec<&[u8]> {
        let mut segments = Vec::new();
        let mut start = 0;
        for index in 1..bytes.len() {
            if bytes[index] == 0x1B {
                segments.push(&bytes[start..index]);
                start = index;
            }
        }
        if start < bytes.len() {
            segments.push(&bytes[start..]);
        }
        segments
    }

    fn parsed(remote: &dyn Pty, cursor: u64, parser: &Processor) -> Result<(), String> {
        remote.parsed(
            cursor
                .checked_sub(parser.sync_bytes_count() as u64)
                .ok_or("Terminal synchronized cursor underflow")?,
        )
    }

    fn check_parser(state: &State) -> Result<(), String> {
        match state.error.lock_or_recover().clone() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// Overflow fails the observation, never drops replies and continues.
    /// The parser never waits for a blocking control RPC.
    fn drain_replies(
        remote: &dyn Pty,
        writer: Option<&SyncSender<Input>>,
        replies: &Arc<Mutex<Vec<u8>>>,
        state: &Arc<State>,
    ) -> Result<bool, String> {
        let bytes = std::mem::take(&mut *replies.lock_or_recover());
        if bytes.is_empty() {
            return Ok(true);
        }
        if state.closing.load(Ordering::Acquire) {
            return Err("Terminal replies cancelled by close".into());
        }
        if let Some(writer) = writer {
            match writer.try_send(Input::Replies(bytes)) {
                Ok(()) => {}
                Err(TrySendError::Full(Input::Replies(bytes))) => {
                    *replies.lock_or_recover() = bytes;
                    return Ok(false);
                }
                Err(_) => return Err("Terminal reply writer stopped".into()),
            }
        } else {
            for reply in bytes.chunks(WRITE_LIMIT) {
                remote.write(reply)?;
            }
        }
        Ok(true)
    }

    fn sync_deadline(parser: &Processor) -> Option<Instant> {
        parser.sync_timeout().sync_timeout()
    }

    fn sync_expired(parser: &Processor, now: Instant) -> bool {
        sync_deadline(parser).is_some_and(|deadline| deadline <= now)
    }
}

fn bounded(mut text: String) -> String {
    const LIMIT: usize = 4096;
    if text.len() > LIMIT {
        let mut end = LIMIT;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text
}

#[cfg(test)]
mod tests;
