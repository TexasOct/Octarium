use std::path::PathBuf;

use super::*;

fn fixture() -> (tempfile::TempDir, Arc<TerminalRuntime>) {
    let home = tempfile::tempdir().unwrap();
    // macOS's bash is available without relying on the developer's shell config.
    std::fs::write(
        home.path().join(".bash_profile"),
        "export MINIPI_LOGIN_TEST=login_config_loaded\n. \"$HOME/.bashrc\"\n",
    )
    .unwrap();
    std::fs::write(
        home.path().join(".bashrc"),
        "export MINIPI_INTERACTIVE_TEST=interactive_config_loaded\n",
    )
    .unwrap();
    let environment = LoginEnvironment {
        shell: PathBuf::from("/bin/bash"),
        home: home.path().to_path_buf(),
        user: "terminal-fixture".into(),
    };
    let mut command = environment.command(home.path());
    command.env("MINIPI_INHERITED_TEST", "parent_environment_retained");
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
fn real_pty_loads_login_and_interactive_config_inherits_env_and_has_controlling_tty() {
    let (_home, runtime) = fixture();
    runtime.write(b"printf '%s|%s|%s|' \"$MINIPI_LOGIN_TEST\" \"$MINIPI_INTERACTIVE_TEST\" \"$MINIPI_INHERITED_TEST\"; shopt -q login_shell && [[ $- == *i* ]] && test -t 0 && printf 'pty_%s\\n' ready\r".to_vec()).unwrap();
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
