//! Physical PTY compatibility harness. Never compiled into the normal client.
use super::*;

#[cfg(feature = "legacy-test-support")]
fn io_failure_reason(error: &anyhow::Error) -> &'static str {
    error
        .downcast_ref::<std::io::Error>()
        .map(|error| match error.kind() {
            std::io::ErrorKind::PermissionDenied => "denied",
            std::io::ErrorKind::NotFound => "missing",
            _ => "io",
        })
        .unwrap_or("unknown")
}
#[cfg(feature = "legacy-test-support")]
fn start_failure(error: impl Into<anyhow::Error>, stage: &'static str) -> anyhow::Error {
    let error = error.into();
    if error.downcast_ref::<TerminalStartFailure>().is_some() {
        return error;
    }
    let reason = io_failure_reason(&error);
    anyhow::Error::new(TerminalStartFailure {
        stage,
        reason,
        error,
    })
}
#[cfg(feature = "legacy-test-support")]
pub(super) fn start_failure_reason(
    error: anyhow::Error,
    stage: &'static str,
    reason: &'static str,
) -> anyhow::Error {
    anyhow::Error::new(TerminalStartFailure {
        stage,
        reason,
        error,
    })
}

#[cfg(all(test, feature = "legacy-test-support"))]
#[derive(Default)]
pub(super) struct WorkerIoFaults {
    pub(super) stage: Mutex<Option<&'static str>>,
    pub(super) cleanup_panic: AtomicBool,
    pub(super) poll_failed: AtomicBool,
    pub(super) poll_calls: std::sync::atomic::AtomicUsize,
    pub(super) intake_paused: AtomicBool,
    pub(super) intake_parked: AtomicBool,
}
#[cfg(all(test, feature = "legacy-test-support"))]
impl WorkerIoFaults {
    fn check(&self, stage: &'static str) -> std::io::Result<()> {
        if stage == "poll" {
            self.poll_calls.fetch_add(1, Ordering::Relaxed);
            if self.poll_failed.load(Ordering::Acquire) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "PRIVATE_PTY_IO_SENTINEL",
                ));
            }
        }
        let mut armed = self.stage.lock().unwrap();
        if *armed == Some(stage) {
            *armed = None;
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "PRIVATE_PTY_IO_SENTINEL",
            ))
        } else {
            Ok(())
        }
    }
}
#[cfg(feature = "legacy-test-support")]
impl TerminalRuntime {
    pub fn spawn(root: &Path) -> anyhow::Result<Arc<Self>> {
        Self::spawn_with_environment(
            root,
            &LoginEnvironment::current().map_err(|error| start_failure(error, "environment"))?,
        )
    }

    pub fn spawn_with_environment(
        root: &Path,
        environment: &LoginEnvironment,
    ) -> anyhow::Result<Arc<Self>> {
        let command = environment.command(root);
        #[cfg(unix)]
        if Path::new(&command.get_shell()) != environment.shell {
            return Err(start_failure_reason(
                anyhow::anyhow!(
                    "The configured login shell is unavailable: {}",
                    environment.shell.display()
                ),
                "environment",
                "missing",
            ));
        }
        Self::spawn_command(command)
    }

    pub(super) fn spawn_command(command: CommandBuilder) -> anyhow::Result<Arc<Self>> {
        Self::spawn_command_logged(command, None, octarium_logging::LogContext::new())
    }
    pub fn spawn_logged(
        root: &Path,
        logger: Option<octarium_logging::Logger>,
        context: octarium_logging::LogContext,
    ) -> anyhow::Result<Arc<Self>> {
        let environment =
            LoginEnvironment::current().map_err(|error| start_failure(error, "environment"))?;
        let command = environment.command(root);
        #[cfg(unix)]
        if Path::new(&command.get_shell()) != environment.shell {
            return Err(start_failure_reason(
                anyhow::anyhow!("The configured login shell is unavailable"),
                "environment",
                "missing",
            ));
        }
        Self::spawn_command_logged(command, logger, context)
    }
    /// Starts a program directly in the existing PTY owner, without shell evaluation.
    pub fn spawn_program_logged(
        root: &Path,
        executable: &Path,
        arguments: &[std::ffi::OsString],
        environment: &[(std::ffi::OsString, std::ffi::OsString)],
        logger: Option<octarium_logging::Logger>,
        context: octarium_logging::LogContext,
    ) -> anyhow::Result<Arc<Self>> {
        anyhow::ensure!(
            executable.is_absolute(),
            "terminal executable must be absolute"
        );
        let mut command = CommandBuilder::new(executable);
        command.args(arguments);
        command.cwd(root);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        for (key, value) in environment {
            command.env(key, value);
        }
        Self::spawn_command_logged(command, logger, context)
    }

    pub(super) fn spawn_command_logged(
        command: CommandBuilder,
        logger: Option<octarium_logging::Logger>,
        context: octarium_logging::LogContext,
    ) -> anyhow::Result<Arc<Self>> {
        Self::spawn_command_with_io(
            command,
            logger,
            context,
            #[cfg(test)]
            None,
        )
    }
    pub(super) fn spawn_command_with_io(
        command: CommandBuilder,
        logger: Option<octarium_logging::Logger>,
        context: octarium_logging::LogContext,
        #[cfg(test)] faults: Option<Arc<WorkerIoFaults>>,
    ) -> anyhow::Result<Arc<Self>> {
        let size = TerminalSize::default();
        #[cfg(test)]
        if let Some(fault) = &faults {
            fault
                .check("openpty")
                .map_err(|error| start_failure(error, "openpty"))?;
        }
        let pair = portable_pty::native_pty_system()
            .openpty(pty_size(size))
            .map_err(|error| start_failure(error, "openpty"))?;
        #[cfg(test)]
        if let Some(fault) = &faults {
            fault
                .check("reader")
                .map_err(|error| start_failure(error, "reader"))?;
        }
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|error| start_failure(error, "reader"))?;
        #[cfg(test)]
        if let Some(fault) = &faults {
            fault
                .check("writer")
                .map_err(|error| start_failure(error, "writer"))?;
        }
        let mut writer = pair
            .master
            .take_writer()
            .map_err(|error| start_failure(error, "writer"))?;
        #[cfg(test)]
        if let Some(fault) = &faults {
            fault
                .check("pipe_setup")
                .map_err(|error| start_failure(error, "pipe_setup"))?;
        }
        #[cfg(unix)]
        (|| -> anyhow::Result<()> {
            let fd = pair.master.as_raw_fd().ok_or_else(|| {
                start_failure_reason(
                    anyhow::anyhow!("PTY has no Unix descriptor"),
                    "pipe_setup",
                    "unavailable",
                )
            })?;
            // Duplicates share these flags. Both read and write must stay nonblocking.
            let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
            if flags == -1
                || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } == -1
            {
                let cause = std::io::Error::last_os_error();
                let reason = if cause.kind() == std::io::ErrorKind::PermissionDenied {
                    "denied"
                } else {
                    "io"
                };
                return Err(start_failure_reason(
                    anyhow::anyhow!("Could not set nonblocking PTY I/O: {}", cause),
                    "pipe_setup",
                    reason,
                ));
            }
            Ok(())
        })()
        .map_err(|error| start_failure(error, "pipe_setup"))?;
        #[cfg(test)]
        if let Some(fault) = &faults {
            fault
                .check("spawn")
                .map_err(|error| start_failure(error, "spawn"))?;
        }
        let mut child = OwnedChild(
            pair.slave
                .spawn_command(command)
                .map_err(|error| start_failure(error, "spawn"))?,
        );
        if let Some(logger) = &logger {
            logger.emit(&instrumentation::PROCESS_STARTED, &context, |f| {
                f.label("stage", "spawn");
            });
        }
        #[cfg(test)]
        if let Some(fault) = &faults {
            fault
                .check("process_identity")
                .map_err(|error| start_failure(error, "process_identity"))?;
        }
        let process_id = child.process_id().ok_or_else(|| {
            start_failure_reason(
                anyhow::anyhow!("Login shell has no process identity"),
                "process_identity",
                "unavailable",
            )
        })?;
        drop(pair.slave);
        let (queue, receive) = mpsc::sync_channel(128);
        let (wake, mut readiness) =
            wait::channel().map_err(|error| start_failure(error, "pipe_setup"))?;
        let input = InputSender { queue, wake };
        let state = Arc::new(State {
            logger,
            log_context: context,
            io_failure_logged: AtomicBool::new(false),
            cleanup_logged: AtomicBool::new(false),
            dirty: AtomicBool::new(true),
            closing: AtomicBool::new(false),
            title: Mutex::new(String::new()),
            error: Mutex::new(None),
            exited: AtomicBool::new(false),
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
        });
        let term = Arc::new(Mutex::new(Term::new(
            Config::default(),
            &size,
            TerminalEvents {
                state: state.clone(),
                replies: ReplySink::Queued(input.clone()),
            },
        )));
        let worker_state = state.clone();
        let worker_term = term.clone();
        #[cfg(test)]
        if let Some(fault) = &faults {
            fault
                .check("worker")
                .map_err(|error| start_failure(error, "worker"))?;
        }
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
                let mut eof = false;
                let mut intake_pending = false;
                let mut poll_failed = false;
                loop {
                    if worker_state.closing.load(Ordering::Acquire) && stopping.is_none() {
                        stopping = Some(Instant::now());
                        pending.clear();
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
                    #[cfg(test)]
                    if let Some(fault) = &faults {
                        while fault.intake_paused.load(Ordering::Acquire)
                            && !worker_state.closing.load(Ordering::Acquire)
                        {
                            fault.intake_parked.store(true, Ordering::Release);
                            thread::sleep(Duration::from_millis(1));
                        }
                        fault.intake_parked.store(false, Ordering::Release);
                    }
                    let mut commands = 0;
                    for _ in 0..64 {
                        if pending.len() >= 1024 * 1024 {
                            intake_pending = true;
                            break;
                        }
                        let Ok(command) = receive.try_recv() else {
                            intake_pending = false;
                            break;
                        };
                        commands += 1;
                        match command {
                            Input::Write(bytes) if stopping.is_none() => pending.extend(bytes),
                            Input::Resize(size) => {
                                #[cfg(test)]
                                let resized = faults
                                    .as_ref()
                                    .map_or(Ok(()), |fault| fault.check("resize"))
                                    .map_err(anyhow::Error::from)
                                    .and_then(|()| pair.master.resize(pty_size(size)));
                                #[cfg(not(test))]
                                let resized = pair.master.resize(pty_size(size));
                                if let Err(error) = resized {
                                    if let Some(logger) = &worker_state.logger {
                                        logger.emit(
                                            &instrumentation::RESIZE_DEGRADED,
                                            &worker_state.log_context,
                                            |f| {
                                                f.label("stage", "resize");
                                                f.label("reason", io_failure_reason(&error));
                                            },
                                        );
                                    }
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
                    if commands == 64 {
                        intake_pending = true;
                    }
                    if !pending.is_empty() && stopping.is_none() {
                        #[cfg(test)]
                        let written = faults
                            .as_ref()
                            .map_or(Ok(()), |fault| fault.check("write"))
                            .and_then(|()| writer.write(pending.make_contiguous()));
                        #[cfg(not(test))]
                        let written = writer.write(pending.make_contiguous());
                        match written {
                            Ok(0) => {
                                let error = std::io::Error::new(
                                    std::io::ErrorKind::WriteZero,
                                    "Terminal write made no progress",
                                );
                                worker_state.log_io_failure("write", &error);
                                *worker_state.error.lock().unwrap() = Some(error.to_string());
                                pending.clear();
                            }
                            Ok(count) => {
                                pending.drain(..count);
                            }
                            Err(error)
                                if matches!(
                                    error.kind(),
                                    std::io::ErrorKind::WouldBlock
                                        | std::io::ErrorKind::Interrupted
                                ) => {}
                            Err(error) => {
                                worker_state.log_io_failure("write", &error);
                                *worker_state.error.lock().unwrap() = Some(error.to_string());
                                pending.clear();
                            }
                        }
                    }
                    // Bound each read turn so resize/input/close cannot starve behind output.
                    for _ in 0..if eof { 0 } else { 16 } {
                        #[cfg(test)]
                        let read = faults
                            .as_ref()
                            .map_or(Ok(()), |fault| fault.check("read"))
                            .and_then(|()| reader.read(&mut buffer));
                        #[cfg(not(test))]
                        let read = reader.read(&mut buffer);
                        match read {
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
                                worker_state.log_io_failure("read", &error);
                                *worker_state.error.lock().unwrap() = Some(error.to_string());
                                eof = true;
                                break;
                            }
                        }
                    }
                    if !shell_exited {
                        #[cfg(test)]
                        let waited = faults
                            .as_ref()
                            .map_or(Ok(()), |fault| fault.check("wait"))
                            .and_then(|()| child.try_wait());
                        #[cfg(not(test))]
                        let waited = child.try_wait();
                        match waited {
                            Ok(Some(status)) => {
                                *worker_state.exit_code.lock().unwrap() = Some(status.exit_code());
                                if let Some(logger) = &worker_state.logger {
                                    logger.emit(
                                        &instrumentation::PROCESS_EXITED,
                                        &worker_state.log_context,
                                        |f| {
                                            f.boolean(
                                                "expected_close",
                                                worker_state.closing.load(Ordering::Acquire),
                                            );
                                            f.boolean("has_exit_status", true);
                                            f.unsigned("exit_code", status.exit_code() as u64);
                                        },
                                    );
                                }
                                shell_exited = true;
                            }
                            Ok(None) => {}
                            Err(error) => {
                                worker_state.log_io_failure("wait", &error);
                                *worker_state.error.lock().unwrap() = Some(error.to_string());
                            }
                        }
                    }
                    // Sync deadlines are independent of subsequent PTY output,
                    // and must also run during continuous readiness. Flush final
                    // buffered output before retiring the parser on EOF.
                    if parser
                        .sync_timeout()
                        .sync_timeout()
                        .is_some_and(|deadline| eof || Instant::now() >= deadline)
                    {
                        parser.stop_sync(&mut *worker_term.lock().unwrap());
                        worker_state.dirty.store(true, Ordering::Release);
                    }
                    if shell_exited && if stopping.is_some() { escalated } else { eof } {
                        break;
                    }
                    // Draining wake bytes does not mean the bounded command turn
                    // emptied the queue. Interleave reads, then continue intake.
                    if intake_pending && pending.len() < 1024 * 1024 {
                        continue;
                    }
                    // Child::try_wait has no portable readiness handle. Its low-
                    // frequency deadline is separate from PTY/input readiness.
                    let mut deadline = Instant::now() + Duration::from_millis(100);
                    if let Some(sync) = parser.sync_timeout().sync_timeout() {
                        deadline = deadline.min(sync);
                    }
                    if let Some(start) = stopping.filter(|_| !escalated) {
                        deadline = deadline.min(start + Duration::from_millis(500));
                    }
                    if poll_failed {
                        // Do not repeatedly poll a failed descriptor (POLLNVAL
                        // is level-triggered). Only exceptional teardown uses a
                        // bounded fallback; normal input/output is event-driven.
                        thread::sleep(
                            deadline
                                .saturating_duration_since(Instant::now())
                                .min(Duration::from_millis(10)),
                        );
                        continue;
                    }
                    #[cfg(test)]
                    let ready = faults
                        .as_ref()
                        .map_or(Ok(()), |fault| fault.check("poll"))
                        .and_then(|()| {
                            readiness.wait(
                                #[cfg(unix)]
                                pair.master.as_raw_fd().expect("validated PTY descriptor"),
                                !eof,
                                !pending.is_empty() && stopping.is_none(),
                                deadline,
                            )
                        });
                    #[cfg(not(test))]
                    let ready = readiness.wait(
                        #[cfg(unix)]
                        pair.master.as_raw_fd().expect("validated PTY descriptor"),
                        !eof,
                        !pending.is_empty() && stopping.is_none(),
                        deadline,
                    );
                    if let Err(error) = ready {
                        worker_state.log_io_failure("poll", &error);
                        *worker_state.error.lock().unwrap() = Some(error.to_string());
                        worker_state.dirty.store(true, Ordering::Release);
                        worker_state.closing.store(true, Ordering::Release);
                        poll_failed = true;
                        eof = true;
                        pending.clear();
                    }
                }
                #[cfg(test)]
                if faults
                    .as_ref()
                    .is_some_and(|fault| fault.cleanup_panic.load(Ordering::Acquire))
                {
                    panic!("PRIVATE_PTY_CLEANUP_SENTINEL");
                }
                worker_state.exited.store(true, Ordering::Release);
                worker_state.dirty.store(true, Ordering::Release);
            })
            .map_err(|error| start_failure(error, "worker"))?;
        Ok(Arc::new(Self {
            term,
            state,
            input,
            worker: Mutex::new(Some(worker)),
            remote_observer: None,
            process_id,
        }))
    }

    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "read by the PTY lifecycle tests")
    )]
    pub fn process_id(&self) -> u32 {
        self.process_id
    }
}
#[cfg(all(unix, feature = "legacy-test-support"))]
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

#[cfg(feature = "legacy-test-support")]
struct OwnedChild(Box<dyn portable_pty::Child + Send + Sync>);
#[cfg(feature = "legacy-test-support")]
impl std::ops::Deref for OwnedChild {
    type Target = dyn portable_pty::Child + Send + Sync;
    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

#[cfg(feature = "legacy-test-support")]
impl std::ops::DerefMut for OwnedChild {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut *self.0
    }
}

#[cfg(feature = "legacy-test-support")]
impl Drop for OwnedChild {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[cfg(feature = "legacy-test-support")]
pub(super) struct PreparedAgent(pub(super) octarium_terminal_agents::PreparedAgent);
#[cfg(feature = "legacy-test-support")]
impl PreparedTerminalAgent for PreparedAgent {
    fn executable(&self) -> &Path {
        self.0.executable()
    }
    fn arguments(&self) -> &[std::ffi::OsString] {
        self.0.arguments()
    }
    fn environment(&self) -> &[(std::ffi::OsString, std::ffi::OsString)] {
        self.0.environment()
    }
    fn supported(&self) -> bool {
        self.0.supported()
    }
    fn drain(&mut self) -> Vec<octarium_api::terminal_agents::TerminalAgentObservation> {
        self.0.drain()
    }
}
