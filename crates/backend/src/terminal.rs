//! Headless PTY ownership. A workspace view may disappear without stopping its shell.
use std::{
    io::{Read, Write},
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
    grid::Dimensions,
    term::Config,
    vte::ansi::{Processor, Rgb},
};
use portable_pty::{CommandBuilder, PtySize};

mod environment;
pub use environment::LoginEnvironment;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerminalSize {
    pub rows: u16,
    pub columns: u16,
    pub cell_width: u16,
    pub cell_height: u16,
}

impl Default for TerminalSize {
    fn default() -> Self {
        Self {
            rows: 24,
            columns: 80,
            cell_width: 8,
            cell_height: 18,
        }
    }
}

impl Dimensions for TerminalSize {
    fn total_lines(&self) -> usize {
        self.rows as usize
    }
    fn screen_lines(&self) -> usize {
        self.rows as usize
    }
    fn columns(&self) -> usize {
        self.columns as usize
    }
}

impl TerminalSize {
    fn pty(self) -> PtySize {
        PtySize {
            rows: self.rows,
            cols: self.columns,
            pixel_width: self.columns.saturating_mul(self.cell_width),
            pixel_height: self.rows.saturating_mul(self.cell_height),
        }
    }
}

enum Input {
    Write(Vec<u8>),
    Resize(TerminalSize),
}

struct State {
    dirty: AtomicBool,
    closing: AtomicBool,
    title: Mutex<String>,
    error: Mutex<Option<String>>,
    exited: AtomicBool,
    size: Mutex<TerminalSize>,
    colors: Mutex<[Rgb; 2]>,
}

/// Alacritty's event boundary has no GPUI dependency.
pub struct TerminalEvents {
    state: Arc<State>,
    input: SyncSender<Input>,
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
            && self
                .input
                .try_send(Input::Write(reply.into_bytes()))
                .is_err()
        {
            *self.state.error.lock().unwrap() = Some("Terminal input queue is full".into());
        }
        self.state.dirty.store(true, Ordering::Release);
    }
}

/// The application registry owns this handle; a panel holds another Arc to it.
/// One worker owns the PTY, shell, parser and bounded nonblocking I/O.
pub struct TerminalRuntime {
    term: Arc<Mutex<Term<TerminalEvents>>>,
    state: Arc<State>,
    input: SyncSender<Input>,
    worker: Mutex<Option<JoinHandle<()>>>,
    process_id: u32,
}

impl TerminalRuntime {
    pub fn spawn(root: &Path) -> anyhow::Result<Arc<Self>> {
        Self::spawn_with_environment(root, &LoginEnvironment::current()?)
    }

    pub fn spawn_with_environment(
        root: &Path,
        environment: &LoginEnvironment,
    ) -> anyhow::Result<Arc<Self>> {
        let command = environment.command(root);
        #[cfg(unix)]
        anyhow::ensure!(
            Path::new(&command.get_shell()) == environment.shell,
            "The configured login shell is unavailable: {}",
            environment.shell.display()
        );
        Self::spawn_command(command)
    }

    fn spawn_command(command: CommandBuilder) -> anyhow::Result<Arc<Self>> {
        let size = TerminalSize::default();
        let pair = portable_pty::native_pty_system().openpty(size.pty())?;
        let mut reader = pair.master.try_clone_reader()?;
        let mut writer = pair.master.take_writer()?;
        #[cfg(unix)]
        {
            let fd = pair
                .master
                .as_raw_fd()
                .ok_or_else(|| anyhow::anyhow!("PTY has no Unix descriptor"))?;
            // Duplicates share these flags. Both read and write must stay nonblocking.
            let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
            anyhow::ensure!(
                flags != -1
                    && unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } != -1,
                "Could not set nonblocking PTY I/O: {}",
                std::io::Error::last_os_error()
            );
        }
        let mut child = OwnedChild(pair.slave.spawn_command(command)?);
        let process_id = child
            .process_id()
            .ok_or_else(|| anyhow::anyhow!("Login shell has no process identity"))?;
        drop(pair.slave);
        let (input, receive) = mpsc::sync_channel(128);
        let state = Arc::new(State {
            dirty: AtomicBool::new(true),
            closing: AtomicBool::new(false),
            title: Mutex::new(String::new()),
            error: Mutex::new(None),
            exited: AtomicBool::new(false),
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
        });
        let term = Arc::new(Mutex::new(Term::new(
            Config::default(),
            &size,
            TerminalEvents {
                state: state.clone(),
                input: input.clone(),
            },
        )));
        let worker_state = state.clone();
        let worker_term = term.clone();
        let worker = thread::Builder::new()
            .name(format!("terminal-{process_id}"))
            .spawn(move || {
                let mut parser: Processor = Processor::new();
                let mut pending = std::collections::VecDeque::new();
                let mut buffer = [0; 16 * 1024];
                let mut stopping = None;
                let mut escalated = false;
                let mut foreground = None;
                let mut shell_exited = false;
                loop {
                    if worker_state.closing.load(Ordering::Acquire) && stopping.is_none() {
                        stopping = Some(Instant::now());
                        #[cfg(unix)]
                        {
                            foreground = pair.master.process_group_leader();
                            signal_groups(
                                if shell_exited { 0 } else { process_id },
                                process_id,
                                foreground,
                                libc::SIGHUP,
                            );
                        }
                    }
                    if !escalated
                        && stopping.is_some_and(|start: Instant| {
                            start.elapsed() >= Duration::from_millis(500)
                        })
                    {
                        #[cfg(unix)]
                        signal_groups(
                            if shell_exited { 0 } else { process_id },
                            process_id,
                            foreground,
                            libc::SIGKILL,
                        );
                        if !shell_exited {
                            let _ = child.kill();
                        }
                        escalated = true;
                    }
                    for _ in 0..64 {
                        if pending.len() >= 1024 * 1024 {
                            break;
                        }
                        let Ok(command) = receive.try_recv() else {
                            break;
                        };
                        match command {
                            Input::Write(bytes) if stopping.is_none() => pending.extend(bytes),
                            Input::Resize(size) => {
                                if let Err(error) = pair.master.resize(size.pty()) {
                                    *worker_state.error.lock().unwrap() = Some(error.to_string());
                                } else {
                                    *worker_state.size.lock().unwrap() = size;
                                    worker_term.lock().unwrap().resize(size);
                                }
                                worker_state.dirty.store(true, Ordering::Release);
                            }
                            Input::Write(_) => {}
                        }
                    }
                    if !pending.is_empty() && stopping.is_none() {
                        match writer.write(pending.make_contiguous()) {
                            Ok(count) => {
                                pending.drain(..count);
                            }
                            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                            Err(error) => {
                                *worker_state.error.lock().unwrap() = Some(error.to_string());
                                pending.clear();
                            }
                        }
                    }
                    let mut eof = false;
                    // Bound each read turn so resize/input/close cannot starve behind output.
                    for _ in 0..16 {
                        match reader.read(&mut buffer) {
                            Ok(0) => {
                                eof = true;
                                break;
                            }
                            Ok(count) => {
                                parser.advance(&mut *worker_term.lock().unwrap(), &buffer[..count]);
                                worker_state.dirty.store(true, Ordering::Release);
                            }
                            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
                                continue;
                            }
                            Err(error) if error.raw_os_error() == Some(libc::EIO) => {
                                eof = true;
                                break;
                            }
                            Err(error) => {
                                *worker_state.error.lock().unwrap() = Some(error.to_string());
                                eof = true;
                                break;
                            }
                        }
                    }
                    if !shell_exited {
                        match child.try_wait() {
                            Ok(Some(_)) => {
                                shell_exited = true;
                            }
                            Ok(None) => {}
                            Err(error) => {
                                *worker_state.error.lock().unwrap() = Some(error.to_string());
                            }
                        }
                    }
                    if shell_exited && if stopping.is_some() { escalated } else { eof } {
                        break;
                    }
                    thread::sleep(Duration::from_millis(8));
                }
                worker_state.exited.store(true, Ordering::Release);
                worker_state.dirty.store(true, Ordering::Release);
            })?;
        Ok(Arc::new(Self {
            term,
            state,
            input,
            worker: Mutex::new(Some(worker)),
            process_id,
        }))
    }

    pub fn process_id(&self) -> u32 {
        self.process_id
    }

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

    pub fn cleanup_finished(&self) -> bool {
        self.worker
            .try_lock()
            .is_ok_and(|worker| worker.as_ref().is_none_or(JoinHandle::is_finished))
    }

    pub fn write(&self, bytes: Vec<u8>) -> Result<(), String> {
        if self.exited() || self.state.closing.load(Ordering::Acquire) {
            return Err("Terminal is closed".into());
        }
        if bytes.len() > 1024 * 1024 {
            return Err("Terminal paste exceeds 1 MiB".into());
        }
        self.input
            .try_send(Input::Write(bytes))
            .map_err(|_| "Terminal input queue is full".into())
    }

    pub fn resize(&self, size: TerminalSize) -> Result<(), String> {
        if size.rows < 2 || size.columns < 2 || self.exited() {
            return Ok(());
        }
        self.input
            .try_send(Input::Resize(size))
            .map_err(|_| "Terminal input queue is full".into())
    }

    pub fn request_shutdown(&self) {
        self.state.closing.store(true, Ordering::Release);
    }

    /// Call on a background thread. Keep the original handle on deadline failure.
    pub fn shutdown_until(&self, deadline: Instant) -> Result<(), String> {
        self.request_shutdown();
        let mut worker = self.worker.lock().unwrap();
        while worker.as_ref().is_some_and(|worker| !worker.is_finished()) {
            if Instant::now() >= deadline {
                return Err("Terminal did not stop before the close deadline".into());
            }
            thread::sleep(Duration::from_millis(5));
        }
        if let Some(worker) = worker.take() {
            worker
                .join()
                .map_err(|_| "Terminal worker panicked".to_owned())?;
        }
        Ok(())
    }
}

impl Drop for TerminalRuntime {
    fn drop(&mut self) {
        self.request_shutdown();
    }
}

#[cfg(unix)]
fn signal_groups(shell: u32, session: u32, foreground: Option<libc::pid_t>, signal: libc::c_int) {
    // The PTY child establishes its own session. Never signal the application group.
    if let Some(group) = foreground.filter(|group| {
        *group > 0
            && unsafe { libc::getsid(*group) } == session as i32
            && *group != unsafe { libc::getpgrp() }
    }) {
        unsafe {
            libc::kill(-group, signal);
        }
    }
    if shell > 0 && shell <= i32::MAX as u32 && shell as i32 != unsafe { libc::getpgrp() } {
        unsafe {
            libc::kill(-(shell as i32), signal);
        }
    }
}

struct OwnedChild(Box<dyn portable_pty::Child + Send + Sync>);
impl std::ops::Deref for OwnedChild {
    type Target = dyn portable_pty::Child + Send + Sync;
    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

impl std::ops::DerefMut for OwnedChild {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut *self.0
    }
}

impl Drop for OwnedChild {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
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

#[cfg(test)]
mod tests;
