use std::{path::PathBuf, time::Duration};

use octarium_ui_terminal::runtime::TerminalRuntime as _;

use super::*;

mod latency;

#[test]
fn adapter_shutdown_waits_for_real_pty_cleanup() {
    let root = std::env::current_dir().unwrap();
    let runtime = LocalTerminalFactory.spawn(&root).unwrap();
    runtime
        .resize(TerminalSize {
            rows: 30,
            columns: 100,
            ..TerminalSize::default()
        })
        .unwrap();
    let resize_deadline = Instant::now() + Duration::from_secs(5);
    let dimensions = loop {
        let dimensions = runtime.with_term(|term| {
            use alacritty_terminal::grid::Dimensions;
            (term.screen_lines(), term.columns())
        });
        if dimensions == (30, 100) || Instant::now() >= resize_deadline {
            break dimensions;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    runtime.request_shutdown();
    runtime
        .shutdown_until(Instant::now() + Duration::from_secs(5))
        .unwrap();
    assert!(runtime.cleanup_finished());
    assert_eq!(dimensions, (30, 100));
}

fn fixture() -> (tempfile::TempDir, Arc<TerminalRuntime>) {
    let home = tempfile::tempdir().unwrap();
    // macOS's bash is available without relying on the developer's shell config.
    std::fs::write(
        home.path().join(".bash_profile"),
        "export OCTARIUM_LOGIN_TEST=login_config_loaded\n. \"$HOME/.bashrc\"\n",
    )
    .unwrap();
    std::fs::write(
        home.path().join(".bashrc"),
        "export OCTARIUM_INTERACTIVE_TEST=interactive_config_loaded\n",
    )
    .unwrap();
    let environment = LoginEnvironment {
        shell: PathBuf::from("/bin/bash"),
        home: home.path().to_path_buf(),
        user: "terminal-fixture".into(),
    };
    let mut command = environment.command(home.path());
    command.env("OCTARIUM_INHERITED_TEST", "parent_environment_retained");
    let runtime = TerminalRuntime::spawn_command(command).unwrap();
    runtime.write(b"stty -echo\r".to_vec()).unwrap();
    (home, runtime)
}

fn visible(runtime: &TerminalRuntime) -> String {
    runtime.with_term(|term| {
        term.renderable_content()
            .display_iter
            .map(|cell| cell.cell.c)
            .collect()
    })
}

fn wait_for(runtime: &TerminalRuntime, expected: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !visible(runtime).contains(expected) {
        assert!(
            Instant::now() < deadline,
            "Missing {expected:?}; screen={:?}, error={:?}",
            visible(runtime),
            runtime.error()
        );
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn real_pty_delivers_native_mouse_press_drag_wheel_and_release_bytes_unchanged() {
    let directory = tempfile::tempdir().unwrap();
    let reports = b"\x1b[<0;4;3M\x1b[<32;5;4M\x1b[<64;5;4M\x1b[<0;5;4m";
    let received = directory.path().join("mouse-reports");
    let mut command = portable_pty::CommandBuilder::new("/bin/sh");
    command.args([
        "-c",
        r#"stty raw -echo; printf '\033[?1049h\033[?1002h\033[?1006hmouse-ready'; dd bs=1 count="$1" of="$2" 2>/dev/null; printf '\r\nmouse-received'; sleep 30"#,
        "mouse-fixture",
    ]);
    command.arg(reports.len().to_string());
    command.arg(&received);
    command.cwd(directory.path());
    let runtime = TerminalRuntime::spawn_command(command).unwrap();
    wait_for(&runtime, "mouse-ready");
    assert!(runtime.with_term(|term| term.mode().contains(
        alacritty_terminal::term::TermMode::ALT_SCREEN
            | alacritty_terminal::term::TermMode::MOUSE_DRAG
            | alacritty_terminal::term::TermMode::SGR_MOUSE
    )));
    runtime.write(reports.to_vec()).unwrap();
    wait_for(&runtime, "mouse-received");
    assert_eq!(std::fs::read(received).unwrap(), reports);
    runtime
        .shutdown_until(Instant::now() + Duration::from_secs(2))
        .unwrap();
    assert!(runtime.cleanup_finished());
}

#[test]
fn real_pty_loads_login_and_interactive_config_inherits_env_and_has_controlling_tty() {
    let (_home, runtime) = fixture();
    runtime.write(b"printf '%s|%s|%s|' \"$OCTARIUM_LOGIN_TEST\" \"$OCTARIUM_INTERACTIVE_TEST\" \"$OCTARIUM_INHERITED_TEST\"; shopt -q login_shell && [[ $- == *i* ]] && test -t 0 && printf 'pty_%s\\n' ready\r".to_vec()).unwrap();
    wait_for(
        &runtime,
        "login_config_loaded|interactive_config_loaded|parent_environment_retained|pty_ready",
    );
    runtime
        .shutdown_until(Instant::now() + Duration::from_secs(2))
        .unwrap();
    assert!(runtime.exited());
}

#[test]
fn account_login_command_preserves_parent_environment_and_sets_account_and_terminal_identity() {
    let home = tempfile::tempdir().unwrap();
    let environment = LoginEnvironment::current().unwrap();
    let command = environment.command(home.path());
    assert!(environment.shell.is_absolute());
    assert!(command.get_env("SHELL") == Some(environment.shell.as_os_str()));
    assert!(command.get_env("HOME") == Some(environment.home.as_os_str()));
    assert!(command.get_env("USER") == Some(std::ffi::OsStr::new(&environment.user)));
    assert!(command.get_env("TERM") == Some(std::ffi::OsStr::new("xterm-256color")));
    for (name, value) in std::env::vars_os() {
        if [
            "SHELL",
            "HOME",
            "USER",
            "LOGNAME",
            "PWD",
            "TERM",
            "COLORTERM",
            "TERM_PROGRAM",
            "TERM_PROGRAM_VERSION",
        ]
        .iter()
        .any(|key| name == *key)
        {
            continue;
        }
        assert!(
            command.get_env(&name) == Some(value.as_os_str()),
            "parent environment entry was not inherited: {}",
            name.to_string_lossy()
        );
    }
}

#[test]
fn hidden_pty_keeps_process_variables_output_and_resize_without_ui_observation() {
    let (_home, runtime) = fixture();
    let pid = runtime.process_id();
    runtime
        .write(
            b"export RETAINED_VALUE=retained_variable; sleep 0.1; printf 'hidden_%s\\n' complete\r"
                .to_vec(),
        )
        .unwrap();
    // No GPUI/frame/poll owner drives intake while this terminal is hidden.
    wait_for(&runtime, "hidden_complete");
    runtime
        .resize(TerminalSize {
            rows: 30,
            columns: 100,
            ..TerminalSize::default()
        })
        .unwrap();
    runtime
        .write(b"printf '%s|' \"$RETAINED_VALUE\"; stty size\r".to_vec())
        .unwrap();
    wait_for(&runtime, "retained_variable|30 100");
    assert_eq!(runtime.process_id(), pid);
    runtime
        .shutdown_until(Instant::now() + Duration::from_secs(2))
        .unwrap();
}

#[test]
fn natural_exit_drains_output_and_shutdown_reaps_foreground_work() {
    let (_home, runtime) = fixture();
    runtime
        .write(b"printf 'final_%s\\n' output; exit\r".to_vec())
        .unwrap();
    wait_for(&runtime, "final_output");
    runtime
        .shutdown_until(Instant::now() + Duration::from_secs(2))
        .unwrap();
    assert!(runtime.exited());
    assert!(runtime.write(b"late".to_vec()).is_err());

    let (_home, busy) = fixture();
    busy.write(b"sleep 60\r".to_vec()).unwrap();
    thread::sleep(Duration::from_millis(60));
    busy.shutdown_until(Instant::now() + Duration::from_secs(2))
        .unwrap();
    assert!(busy.exited());
    assert_eq!(unsafe { libc::kill(busy.process_id() as i32, 0) }, -1);
}

#[test]
fn close_escalates_foreground_work_that_ignores_hangup_after_shell_exit() {
    let (_directory, runtime) = fixture();
    runtime.write(b"/bin/bash -c 'trap \"\" HUP; printf \"\\nforeground-%s-ready\\n\" \"$$\"; exec sleep 60'\r".to_vec()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let foreground = loop {
        if let Some(pid) = visible(&runtime).split("foreground-").find_map(|part| {
            part.split_once("-ready")
                .and_then(|(pid, _)| pid.parse::<libc::pid_t>().ok())
        }) {
            break pid;
        }
        assert!(
            Instant::now() < deadline,
            "foreground command did not become ready"
        );
        thread::sleep(Duration::from_millis(10));
    };
    assert_ne!(foreground as u32, runtime.process_id());
    runtime
        .shutdown_until(Instant::now() + Duration::from_secs(3))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while unsafe { libc::kill(foreground, 0) } == 0 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    let alive = unsafe { libc::kill(foreground, 0) } == 0;
    if alive && unsafe { libc::getsid(foreground) } == runtime.process_id() as libc::pid_t {
        unsafe {
            libc::kill(foreground, libc::SIGKILL);
        }
    }
    assert!(!alive, "foreground work survived terminal cleanup");
    assert!(runtime.exited());
}

#[test]
fn logged_pty_lifecycle_and_typed_spawn_failure_preserve_context_and_privacy() {
    let logs = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let guard = octarium_logging::start(
        octarium_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_filter("octarium=debug")
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    let context = octarium_logging::LogContext::new().with_reference(
        octarium_logging::IdentityKind::Operation,
        logger
            .reference(
                octarium_logging::IdentityKind::Operation,
                None,
                "PRIVATE_TERMINAL_SENTINEL",
            )
            .unwrap(),
    );
    let mut command = portable_pty::CommandBuilder::new("/bin/sh");
    command.args(["-c", "printf 'PRIVATE_TERMINAL_CONTENT_SENTINEL'; exit 0"]);
    command.cwd(root.path());
    let runtime =
        TerminalRuntime::spawn_command_logged(command, Some(logger.clone()), context.clone())
            .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while !runtime.cleanup_finished() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    runtime.shutdown_until(deadline).unwrap();
    runtime.shutdown_until(deadline).unwrap();
    let missing =
        portable_pty::CommandBuilder::new(root.path().join("PRIVATE_MISSING_SHELL_SENTINEL"));
    let failure =
        TerminalRuntime::spawn_command_logged(missing, Some(logger.clone()), context.clone())
            .err()
            .unwrap();
    let typed = failure
        .downcast_ref::<TerminalStartFailure>()
        .expect("concrete stage beforeString");
    assert_eq!(typed.stage, "spawn");
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
    let expected = serde_json::to_value(context).unwrap();
    let mut records = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "jsonl" || e == "log") {
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(!text.contains("PRIVATE_"));
            if path.extension().unwrap() == "jsonl" {
                records.extend(
                    text.lines()
                        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
                );
            }
        }
    }
    for name in [
        "terminal.process.started",
        "terminal.process.exited",
        "terminal.cleanup.completed",
    ] {
        let own: Vec<_> = records.iter().filter(|r| r["event"] == name).collect();
        assert_eq!(own.len(), 1);
        assert_eq!(own[0]["context"], expected);
    }
    let exit = records
        .iter()
        .find(|r| r["event"] == "terminal.process.exited")
        .unwrap();
    assert_eq!(exit["fields"]["exit_code"], 0);
    assert_eq!(exit["fields"]["expected_close"], false);
}

#[test]
fn actual_pty_worker_failures_keep_original_context_once_and_cleanup_custody() {
    for stage in [
        "read", "write", "wait", "poll", "resize", "join", "deadline",
    ] {
        let root = tempfile::tempdir().unwrap();
        let logs = tempfile::tempdir().unwrap();
        let guard = octarium_logging::start(
            octarium_logging::LoggingOptions::new()
                .with_directory(logs.path())
                .unwrap()
                .with_filter("octarium=debug")
                .unwrap()
                .with_stderr(false),
        )
        .unwrap();
        let logger = guard.logger();
        let directory = logger.directory().unwrap().to_path_buf();
        let workspace = logger
            .reference(
                octarium_logging::IdentityKind::Workspace,
                None,
                "PRIVATE_WORKSPACE",
            )
            .unwrap();
        let terminal = logger
            .reference(
                octarium_logging::IdentityKind::Operation,
                Some(&workspace),
                "PRIVATE_TERMINAL",
            )
            .unwrap();
        let context = octarium_logging::LogContext::new()
            .with_reference(octarium_logging::IdentityKind::Workspace, workspace)
            .with_reference(octarium_logging::IdentityKind::Operation, terminal);
        let faults = Arc::new(WorkerIoFaults::default());
        let mut command = portable_pty::CommandBuilder::new("/bin/sh");
        command.args(["-c", "while :; do sleep 1; done"]);
        command.cwd(root.path());
        let runtime = TerminalRuntime::spawn_command_with_io(
            command,
            Some(logger.clone()),
            context.clone(),
            Some(faults.clone()),
        )
        .unwrap();
        if stage == "join" {
            faults.cleanup_panic.store(true, Ordering::Release);
        } else if stage != "deadline" {
            *faults.stage.lock().unwrap() = Some(stage);
        }
        if stage == "write" {
            runtime.write(b"PRIVATE_INPUT".to_vec()).unwrap();
        }
        if stage == "resize" {
            runtime
                .resize(TerminalSize {
                    columns: 90,
                    rows: 30,
                    ..Default::default()
                })
                .unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(4);
        if !matches!(stage, "join" | "deadline") {
            while faults.stage.lock().unwrap().is_some() {
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(2));
            }
            while runtime.error().is_none() {
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(2));
            }
            assert!(runtime.error().unwrap().contains("PRIVATE_PTY_IO_SENTINEL"));
        }
        let outcome = if stage == "deadline" {
            let first = runtime.shutdown_until(Instant::now());
            assert!(first.is_err());
            assert!(!runtime.cleanup_finished());
            while !runtime.cleanup_finished() {
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(2));
            }
            runtime.shutdown_until(deadline).unwrap();
            first
        } else {
            runtime.shutdown_until(deadline)
        };
        assert_eq!(outcome.is_err(), matches!(stage, "join" | "deadline"));
        runtime.shutdown_until(deadline).unwrap();
        assert!(runtime.cleanup_finished());
        assert_eq!(logger.health().invalid_fields(), 0);
        assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
        let mut records = Vec::new();
        for entry in std::fs::read_dir(directory).unwrap().flatten() {
            if entry
                .path()
                .extension()
                .is_some_and(|e| e == "jsonl" || e == "log")
            {
                let text = std::fs::read_to_string(entry.path()).unwrap();
                assert!(!text.contains("PRIVATE"));
                if entry.path().extension().unwrap() == "jsonl" {
                    records.extend(
                        text.lines()
                            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
                    );
                }
            }
        }
        let event = if stage == "resize" {
            "terminal.resize.degraded"
        } else if matches!(stage, "join" | "deadline") {
            "terminal.cleanup.failed"
        } else {
            "terminal.io.failed"
        };
        let own: Vec<_> = records.iter().filter(|r| r["event"] == event).collect();
        assert_eq!(own.len(), 1, "{stage}");
        assert_eq!(own[0]["context"], serde_json::to_value(&context).unwrap());
        assert_eq!(own[0]["fields"]["stage"], stage);
        assert_eq!(
            own[0]["fields"]["reason"],
            match stage {
                "join" => "worker_failed",
                "deadline" => "deadline_exceeded",
                _ => "denied",
            }
        );
        let cleanup: Vec<_> = records
            .iter()
            .filter(|r| {
                r["event"]
                    .as_str()
                    .unwrap()
                    .starts_with("terminal.cleanup.")
            })
            .collect();
        assert_eq!(cleanup.len(), 1);
        assert_eq!(
            cleanup[0]["context"],
            serde_json::to_value(context).unwrap()
        );
    }
}

#[test]
fn concrete_setup_failures_retain_typed_stage_and_original_display_before_string() {
    for stage in [
        "openpty",
        "reader",
        "writer",
        "pipe_setup",
        "spawn",
        "process_identity",
        "worker",
    ] {
        let fault = Arc::new(WorkerIoFaults::default());
        *fault.stage.lock().unwrap() = Some(stage);
        let mut command = portable_pty::CommandBuilder::new("/bin/sh");
        command.args(["-c", "exit 0"]);
        let error = TerminalRuntime::spawn_command_with_io(
            command,
            None,
            octarium_logging::LogContext::new(),
            Some(fault),
        )
        .err()
        .unwrap();
        let typed = error.downcast_ref::<TerminalStartFailure>().unwrap();
        assert_eq!(typed.stage, stage);
        assert_eq!(typed.reason, "denied");
        assert_eq!(error.to_string(), "PRIVATE_PTY_IO_SENTINEL");
        assert!(std::error::Error::source(typed).is_some());
    }
    let root = tempfile::tempdir().unwrap();
    let environment = LoginEnvironment {
        shell: root.path().join("PRIVATE_MISSING_SHELL"),
        home: root.path().into(),
        user: "PRIVATE_USER".into(),
    };
    let error = TerminalRuntime::spawn_with_environment(root.path(), &environment)
        .err()
        .unwrap();
    let typed = error.downcast_ref::<TerminalStartFailure>().unwrap();
    assert_eq!(typed.stage, "environment");
    assert_eq!(typed.reason, "missing");
    assert_eq!(
        error.to_string(),
        format!(
            "The configured login shell is unavailable: {}",
            environment.shell.display()
        )
    );
}
