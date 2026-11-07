//! Concrete desktop terminal adapter: headless PTY ownership and the
//! factory the view opens. A workspace view may disappear without stopping
//! its shell.
#[cfg(feature = "legacy-test-support")]
use std::io::{Read, Write};
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use alacritty_terminal::{
    Term,
    event::{Event, EventListener, WindowSize},
    term::Config,
    vte::ansi::{Processor, Rgb},
};
use octarium_ui_terminal::runtime::{TerminalFactory, TerminalSize};
#[cfg(feature = "legacy-test-support")]
use portable_pty::{CommandBuilder, PtySize};

#[cfg(feature = "legacy-test-support")]
mod environment;
pub mod instrumentation;
#[cfg(feature = "legacy-test-support")]
mod managed;
#[cfg(feature = "legacy-test-support")]
mod process_fixture;
#[cfg(all(test, feature = "legacy-test-support"))]
use process_fixture::WorkerIoFaults;
#[cfg(feature = "legacy-test-support")]
use process_fixture::{PreparedAgent, start_failure_reason};
mod remote;
mod wait;
#[cfg(feature = "legacy-test-support")]
pub use environment::LoginEnvironment;
#[cfg(feature = "legacy-test-support")]
pub use managed::{ManagedTerminalAgent, PreparedTerminalAgent};
#[cfg(all(test, feature = "legacy-test-support"))]
mod test_support;
#[cfg(all(test, feature = "legacy-test-support"))]
mod tests;

#[cfg(feature = "legacy-test-support")]
fn pty_size(size: TerminalSize) -> PtySize {
    PtySize {
        rows: size.rows,
        cols: size.columns,
        pixel_width: size.columns.saturating_mul(size.cell_width),
        pixel_height: size.rows.saturating_mul(size.cell_height),
    }
}

enum Input {
    Write(Vec<u8>),
    Resize(TerminalSize),
}

#[derive(Clone)]
struct InputSender {
    queue: SyncSender<Input>,
    wake: wait::Wake,
}
impl InputSender {
    fn try_send(&self, input: Input) -> Result<(), String> {
        self.queue.try_send(input).map_err(|error| match error {
            mpsc::TrySendError::Full(_) => "Terminal input queue is full".to_owned(),
            mpsc::TrySendError::Disconnected(_) => "Terminal input queue is closed".to_owned(),
        })?;
        // Publication precedes wake.
        self.wake.notify().map_err(|error| error.to_string())
    }
}

struct State {
    logger: Option<octarium_logging::Logger>,
    log_context: octarium_logging::LogContext,
    #[cfg(feature = "legacy-test-support")]
    io_failure_logged: AtomicBool,
    cleanup_logged: AtomicBool,
    dirty: AtomicBool,
    closing: AtomicBool,
    title: Mutex<String>,
    error: Mutex<Option<String>>,
    exited: AtomicBool,
    exit_code: Mutex<Option<u32>>,
    size: Mutex<TerminalSize>,
    colors: Mutex<[Rgb; 2]>,
}

impl State {
    #[cfg(feature = "legacy-test-support")]
    fn log_io_failure(&self, stage: &'static str, error: &std::io::Error) {
        if !self.io_failure_logged.swap(true, Ordering::AcqRel)
            && let Some(logger) = &self.logger
        {
            logger.emit(&instrumentation::IO_FAILED, &self.log_context, |f| {
                f.label("stage", stage);
                f.label(
                    "reason",
                    match error.kind() {
                        std::io::ErrorKind::PermissionDenied => "denied",
                        std::io::ErrorKind::NotFound => "missing",
                        _ => "io",
                    },
                );
            });
        }
    }
    fn log_cleanup(&self, result: &Result<(), String>, started: Instant, stage: &'static str) {
        if !self.cleanup_logged.swap(true, Ordering::AcqRel)
            && let Some(logger) = &self.logger
        {
            logger.emit(
                if result.is_ok() {
                    &instrumentation::CLEANUP_COMPLETED
                } else {
                    &instrumentation::CLEANUP_FAILED
                },
                &self.log_context,
                |f| {
                    f.label("stage", stage);
                    if result.is_err() {
                        f.label(
                            "reason",
                            if stage == "deadline" {
                                "deadline_exceeded"
                            } else {
                                "worker_failed"
                            },
                        );
                    }
                    f.unsigned(
                        "duration_ms",
                        started.elapsed().as_millis().min(u64::MAX as u128) as u64,
                    );
                },
            );
        }
    }
}
/// Parser replies must not use a channel consumed by the parsing thread.
#[derive(Clone)]
enum ReplySink {
    Buffered(Arc<Mutex<Vec<u8>>>),
    #[cfg(feature = "legacy-test-support")]
    Queued(InputSender),
}
impl ReplySink {
    fn send(&self, reply: String) -> Result<(), String> {
        match self {
            Self::Buffered(buffer) => {
                let mut buffer = buffer.lock().unwrap();
                // The observer drains this between bounded parser turns.
                if buffer.len().saturating_add(reply.len()) > 64 * 1024 {
                    return Err("Terminal reply buffer is full".into());
                }
                buffer.extend_from_slice(reply.as_bytes());
                Ok(())
            }
            #[cfg(feature = "legacy-test-support")]
            Self::Queued(input) => input.try_send(Input::Write(reply.into_bytes())),
        }
    }
}

/// Alacritty's event boundary has no GPUI dependency.
pub struct TerminalEvents {
    state: Arc<State>,
    replies: ReplySink,
}

impl EventListener for TerminalEvents {
    fn send_event(&self, event: Event) {
        let reply = match event {
            Event::PtyWrite(text) => Some(text),
            Event::Title(title) => {
                *self.state.title.lock().unwrap() = title;
                None
            }
            Event::ResetTitle => {
                self.state.title.lock().unwrap().clear();
                None
            }
            Event::ColorRequest(index, format) => Some(format(default_color(
                index,
                *self.state.colors.lock().unwrap(),
            ))),
            Event::ClipboardLoad(_, format) => Some(format("")),
            Event::TextAreaSizeRequest(format) => {
                let size = *self.state.size.lock().unwrap();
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
            *self.state.error.lock().unwrap() = Some(error);
        }
        self.state.dirty.store(true, Ordering::Release);
    }
}

/// The application registry owns this handle; a panel holds another Arc to it.
/// One worker owns the PTY, shell, parser and bounded nonblocking I/O.
pub struct TerminalRuntime {
    term: Arc<Mutex<Term<TerminalEvents>>>,
    state: Arc<State>,
    input: InputSender,
    worker: Mutex<Option<JoinHandle<()>>>,
    remote_observer: Option<remote::Observer>,
    /// Only the PTY lifecycle tests observe the child identity.
    #[cfg(feature = "legacy-test-support")]
    process_id: u32,
}

/// Safe failure metadata alongside the original error, before UI String conversion.
#[derive(Debug)]
pub struct TerminalStartFailure {
    pub stage: &'static str,
    pub reason: &'static str,
    error: anyhow::Error,
}
impl std::fmt::Display for TerminalStartFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.error, f)
    }
}
impl std::error::Error for TerminalStartFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.error.as_ref())
    }
}
impl TerminalRuntime {
    pub fn with_term<R>(&self, read: impl FnOnce(&mut Term<TerminalEvents>) -> R) -> R {
        read(&mut self.term.lock().unwrap())
    }

    pub fn take_changed(&self) -> bool {
        self.state.dirty.swap(false, Ordering::AcqRel)
    }

    pub fn title(&self) -> String {
        self.state.title.lock().unwrap().clone()
    }

    pub fn set_default_colors(&self, foreground: Rgb, background: Rgb) {
        *self.state.colors.lock().unwrap() = [foreground, background];
    }

    pub fn error(&self) -> Option<String> {
        self.state.error.lock().unwrap().clone()
    }

    pub fn exited(&self) -> bool {
        self.state.exited.load(Ordering::Acquire)
    }

    #[cfg(feature = "legacy-test-support")]
    pub fn exit_code(&self) -> Option<u32> {
        *self.state.exit_code.lock().unwrap()
    }

    pub fn cleanup_finished(&self) -> bool {
        self.worker
            .try_lock()
            .is_ok_and(|worker| worker.as_ref().is_none_or(JoinHandle::is_finished))
    }

    pub fn write(&self, bytes: Vec<u8>) -> Result<(), String> {
        if self.exited() || self.state.closing.load(Ordering::Acquire) {
            return Err("Terminal is closed".into());
        }
        let limit = if self.remote_observer.is_some() {
            16 * 1024
        } else {
            1024 * 1024
        };
        if bytes.len() > limit {
            return Err(format!("Terminal input exceeds {limit} bytes"));
        }
        self.input.try_send(Input::Write(bytes))
    }

    pub fn resize(&self, size: TerminalSize) -> Result<(), String> {
        if size.rows < 2 || size.columns < 2 || self.exited() {
            return Ok(());
        }
        self.input.try_send(Input::Resize(size))
    }

    pub fn request_shutdown(&self) {
        self.state.closing.store(true, Ordering::Release);
        let _ = self.input.wake.notify();
    }

    /// Call on a background thread. Keep the original handle on deadline failure.
    pub fn shutdown_until(&self, deadline: Instant) -> Result<(), String> {
        let started = Instant::now();
        self.request_shutdown();
        let mut worker = loop {
            match self.worker.try_lock() {
                Ok(worker) => break worker,
                Err(std::sync::TryLockError::Poisoned(error)) => break error.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => {
                    if Instant::now() >= deadline {
                        let result = Err("Terminal did not stop before the close deadline".into());
                        self.state.log_cleanup(&result, started, "deadline");
                        return result;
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
                let result = Err("Terminal did not stop before the close deadline".into());
                self.state.log_cleanup(&result, started, "deadline");
                return result;
            }
            thread::sleep(
                deadline
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(5)),
            );
        }
        if let Some(worker) = worker.take() {
            let result = worker
                .join()
                .map_err(|_| "Terminal worker panicked".to_owned());
            self.state.log_cleanup(&result, started, "join");
            result?;
        }
        Ok(())
    }
}

impl Drop for TerminalRuntime {
    fn drop(&mut self) {
        if let Some(observer) = &self.remote_observer {
            observer.detach();
        } else {
            self.request_shutdown();
        }
    }
}

pub fn default_color(index: usize, defaults: [Rgb; 2]) -> Rgb {
    const ANSI: [u32; 16] = [
        0x1b1d23, 0xcc4444, 0x58a65c, 0xbf941b, 0x477dcc, 0x9a59b5, 0x299a9d, 0xc8c8c8, 0x70757d,
        0xee6666, 0x7dca7d, 0xe5c15c, 0x78a3ef, 0xc78cdd, 0x61c4c4, 0xf5f5f5,
    ];
    if index < 16 {
        let color = ANSI[index];
        return Rgb {
            r: (color >> 16) as u8,
            g: (color >> 8) as u8,
            b: color as u8,
        };
    }
    if index < 232 {
        let index = index - 16;
        let level = |component: usize| {
            if component == 0 {
                0
            } else {
                (55 + component * 40) as u8
            }
        };
        return Rgb {
            r: level(index / 36),
            g: level(index / 6 % 6),
            b: level(index % 6),
        };
    }
    if index < 256 {
        let value = (8 + (index - 232) * 10) as u8;
        return Rgb {
            r: value,
            g: value,
            b: value,
        };
    }
    match index {
        257 => defaults[1],
        _ => defaults[0],
    }
}

/// Stateless factory the view opens; ownership lands in [`LocalTerminalRuntime`].
#[cfg(feature = "legacy-test-support")]
pub struct LocalTerminalFactory;
pub struct LocalTerminalRuntime(
    Arc<TerminalRuntime>,
    #[cfg(feature = "legacy-test-support")] Option<ManagedTerminalAgent>,
);
impl LocalTerminalRuntime {
    fn observation(runtime: Arc<TerminalRuntime>) -> Self {
        #[cfg(feature = "legacy-test-support")]
        {
            Self(runtime, None)
        }
        #[cfg(not(feature = "legacy-test-support"))]
        {
            Self(runtime)
        }
    }
}

/// An admitted start, not a completed spawn or a revocable backend lease.
pub struct ScopedTerminalFactory {
    logger: Option<octarium_logging::Logger>,
    root: std::path::PathBuf,
    workspace: octarium_api::WorkspaceKey,
    terminal: octarium_domain::workspace::WorkspaceTerminalId,
    #[cfg(feature = "legacy-test-support")]
    agent_admission: Option<octarium_service::TerminalAgentAdmission>,
    remote: Option<crate::PtyOpener>,
    remote_kind: Option<octarium_api::terminal_agents::TerminalAgentKind>,
    restore: Option<octarium_api::terminal_agents::TerminalAgentRestore>,
    #[cfg(feature = "legacy-test-support")]
    agent: Option<(
        octarium_api::terminal_agents::TerminalAgentKind,
        octarium_service::TerminalAgentReporter,
    )>,
}
impl ScopedTerminalFactory {
    pub fn workspace(&self) -> &octarium_api::WorkspaceKey {
        &self.workspace
    }
    pub fn terminal(&self) -> &octarium_domain::workspace::WorkspaceTerminalId {
        &self.terminal
    }
}
impl crate::app::startup::NativeStartupResources {
    /// The caller retains this admitted start until completion, including when
    /// its workspace begins retiring before the background spawn completes.
    pub fn terminal_factory(
        &self,
        workspace: &octarium_api::WorkspaceKey,
        terminal: octarium_domain::workspace::WorkspaceTerminalId,
    ) -> Result<ScopedTerminalFactory, String> {
        let scope = self
            .0
            .selected
            .as_ref()
            .ok_or("No selected workspace acquisition")?;
        let owner = self
            .0
            .owner
            .as_ref()
            .ok_or("Backend owner is unavailable")?;
        if &scope.workspace != workspace || !owner.0.workspace_tokens().contains(&scope.token) {
            return Err("workspace acquisition is no longer current".into());
        }
        owner
            .0
            .workspace_handle(workspace)
            .map_err(|error| error.to_string())?;
        let remote = owner
            .0
            .remote_client()
            .map(|client| client.workspace_pty_opener(workspace))
            .transpose()
            .map_err(|error| error.to_string())?;
        #[cfg(feature = "legacy-test-support")]
        let agent_admission = if remote.is_none() {
            Some(
                owner
                    .0
                    .terminal_agent_admission(&scope.token)
                    .map_err(|error| error.to_string())?,
            )
        } else {
            None
        };
        Ok(ScopedTerminalFactory {
            #[cfg(feature = "legacy-test-support")]
            agent_admission,
            remote,
            remote_kind: None,
            #[cfg(feature = "legacy-test-support")]
            agent: None,
            restore: None,
            logger: self.0.metadata.logger.clone(),
            root: scope.workspace_root.clone(),
            workspace: scope.workspace.clone(),
            terminal,
        })
    }
}
impl TerminalFactory for ScopedTerminalFactory {
    type Runtime = LocalTerminalRuntime;
    fn with_agent(
        mut self,
        kind: octarium_api::terminal_agents::TerminalAgentKind,
    ) -> Result<Self, String> {
        if self.remote.is_some() {
            self.remote_kind = Some(kind);
        } else {
            #[cfg(not(feature = "legacy-test-support"))]
            return Err("daemon terminal capability is unavailable".into());
            #[cfg(feature = "legacy-test-support")]
            {
                let reporter = self
                    .agent_admission
                    .as_ref()
                    .ok_or("terminal agent admission is unavailable")?
                    .admit(self.terminal.clone(), kind)
                    .map_err(|e| e.to_string())?;
                self.agent = Some((kind, reporter));
            }
        }
        Ok(self)
    }
    fn with_restore(
        self,
        restore: octarium_api::terminal_agents::TerminalAgentRestore,
    ) -> Result<Self, String> {
        let kind = restore
            .kind()
            .ok_or("unsupported terminal agent restore kind or version")?;
        let mut factory = self.with_agent(kind)?;
        factory.restore = Some(restore);
        Ok(factory)
    }
    fn logging_context(&self) -> Option<(octarium_logging::Logger, octarium_logging::LogContext)> {
        let logger = self.logger.clone()?;
        let parent = logger.reference(
            octarium_logging::IdentityKind::Workspace,
            None,
            &format!(
                "{}:{}",
                self.workspace().backend.as_str(),
                self.workspace().workspace
            ),
        );
        let terminal = logger.reference(
            octarium_logging::IdentityKind::Operation,
            parent.as_ref(),
            self.terminal.as_str(),
        );
        let mut context = octarium_logging::LogContext::new();
        if let Some(parent) = parent {
            context = context.with_reference(octarium_logging::IdentityKind::Workspace, parent);
        }
        if let Some(terminal) = terminal {
            context = context.with_reference(octarium_logging::IdentityKind::Operation, terminal);
        }
        Some((logger, context))
    }
    fn spawn_classified(
        self,
        root: &Path,
    ) -> Result<Arc<Self::Runtime>, octarium_ui_terminal::runtime::TerminalStartError> {
        if root != self.root {
            return Err(octarium_ui_terminal::runtime::TerminalStartError::new(
                "admission",
                "rejected",
                "terminal root disagrees with admitted workspace".into(),
            ));
        }
        let context = self
            .logging_context()
            .map(|(_, context)| context)
            .unwrap_or_default();
        self.spawn_runtime(context).map_err(|error| {
            let (stage, reason) = error
                .downcast_ref::<TerminalStartFailure>()
                .map(|failure| (failure.stage, failure.reason))
                .unwrap_or(("unknown", "unknown"));
            octarium_ui_terminal::runtime::TerminalStartError::new(stage, reason, error.to_string())
        })
    }
    fn spawn(self, root: &Path) -> Result<Arc<Self::Runtime>, String> {
        if root != self.root {
            return Err("terminal root disagrees with admitted workspace".into());
        }
        let context = self
            .logging_context()
            .map(|(_, context)| context)
            .unwrap_or_default();
        self.spawn_runtime(context)
            .map_err(|error| error.to_string())
    }
}

impl ScopedTerminalFactory {
    fn spawn_runtime(
        self,
        context: octarium_logging::LogContext,
    ) -> anyhow::Result<Arc<LocalTerminalRuntime>> {
        if let Some(opener) = self.remote {
            let size = remote::size_on_wire(TerminalSize::default());
            let pty = match self.remote_kind {
                Some(kind) => opener.open_agent(size, &self.terminal, kind, self.restore.as_ref()),
                None => opener.open_terminal(size, &self.terminal),
            }
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;
            return TerminalRuntime::observe_remote(pty, self.logger, context)
                .map(|runtime| Arc::new(LocalTerminalRuntime::observation(runtime)));
        }
        #[cfg(not(feature = "legacy-test-support"))]
        return Err(anyhow::anyhow!("daemon terminal capability is unavailable"));
        #[cfg(feature = "legacy-test-support")]
        {
            let Some((kind, reporter)) = self.agent else {
                return TerminalRuntime::spawn_logged(&self.root, self.logger, context)
                    .map(|runtime| Arc::new(LocalTerminalRuntime(runtime, None)));
            };
            let agent = ManagedTerminalAgent::spawn(
                &self.root,
                reporter,
                || {
                    let helper = std::env::current_exe().map_err(|e| e.to_string())?;
                    let prepared = match &self.restore {
                        Some(saved) => octarium_terminal_agents::PreparedAgent::restore(
                            saved, &helper, &self.root,
                        ),
                        None => octarium_terminal_agents::PreparedAgent::prepare_in(
                            kind, &helper, &self.root,
                        ),
                    }?;
                    Ok(Box::new(PreparedAgent(prepared)))
                },
                self.logger,
                context,
            )?;
            Ok(Arc::new(LocalTerminalRuntime(agent.runtime(), Some(agent))))
        }
    }
}

#[cfg(feature = "legacy-test-support")]
impl TerminalFactory for LocalTerminalFactory {
    type Runtime = LocalTerminalRuntime;
    fn spawn(self, root: &Path) -> Result<Arc<Self::Runtime>, String> {
        TerminalRuntime::spawn(root)
            .map(|runtime| Arc::new(LocalTerminalRuntime(runtime, None)))
            .map_err(|error| error.to_string())
    }
}

impl octarium_ui_terminal::runtime::TerminalRuntime for LocalTerminalRuntime {
    type Events = TerminalEvents;
    fn agent_snapshot(&self) -> Option<Arc<octarium_api::terminal_agents::TerminalAgentSnapshot>> {
        let snapshot = self
            .0
            .remote_observer
            .as_ref()
            .and_then(remote::Observer::agent_snapshot);
        #[cfg(feature = "legacy-test-support")]
        let snapshot = snapshot.or_else(|| self.1.as_ref().map(|agent| agent.snapshot()));
        snapshot
    }
    fn with_term<T>(&self, read: impl FnOnce(&mut Term<Self::Events>) -> T) -> T {
        self.0.with_term(read)
    }
    fn take_changed(&self) -> bool {
        #[cfg(feature = "legacy-test-support")]
        let agent_changed = self.1.as_ref().is_some_and(|agent| agent.take_changed());
        #[cfg(not(feature = "legacy-test-support"))]
        let agent_changed = false;
        self.0.take_changed() || agent_changed
    }
    fn title(&self) -> String {
        self.0.title()
    }
    fn set_default_colors(&self, foreground: Rgb, background: Rgb) {
        self.0.set_default_colors(foreground, background);
    }
    fn default_color(index: usize, defaults: [Rgb; 2]) -> Rgb {
        default_color(index, defaults)
    }
    fn error(&self) -> Option<String> {
        self.0.error()
    }
    fn exited(&self) -> bool {
        self.0.exited()
    }
    fn cleanup_finished(&self) -> bool {
        #[cfg(feature = "legacy-test-support")]
        if let Some(agent) = &self.1 {
            return agent.cleanup_finished();
        }
        self.0.cleanup_finished()
    }
    fn write(&self, bytes: Vec<u8>) -> Result<(), String> {
        self.0.write(bytes)
    }
    fn resize(&self, size: TerminalSize) -> Result<(), String> {
        self.0.resize(size)
    }
    fn request_shutdown(&self) {
        #[cfg(feature = "legacy-test-support")]
        if let Some(agent) = &self.1 {
            agent.request_shutdown();
            return;
        }
        self.0.request_shutdown();
    }
    fn shutdown_until(&self, deadline: Instant) -> Result<(), String> {
        #[cfg(feature = "legacy-test-support")]
        if let Some(agent) = &self.1 {
            return agent.shutdown_until(deadline);
        }
        self.0.shutdown_until(deadline)
    }
}
