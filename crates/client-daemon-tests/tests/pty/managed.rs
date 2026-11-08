use octarium_api::terminal_agents::{TerminalAgentKind, TerminalAgentLifecycle, TerminalAgentWork};
use octarium_domain::workspace::WorkspaceTerminalId;

use super::*;

fn wait_agent(
    pty: &RemotePty,
    work: Option<TerminalAgentWork>,
    lifecycle: TerminalAgentLifecycle,
) -> octarium_api::terminal_agents::TerminalAgentSnapshot {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let output = pty.read(0).expect("agent evidence");
        assert!(
            !matches!(output.status, PtyStatus::Failed { .. }),
            "agent failed: {:?}",
            output.status
        );
        if let Some(snapshot) = output.agent {
            let snapshot = snapshot.to_api().expect("typed agent snapshot");
            if snapshot.lifecycle == lifecycle && work.is_none_or(|work| snapshot.work == work) {
                return snapshot;
            }
        }
        assert!(Instant::now() < deadline, "terminal agent evidence timeout");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn daemon_owns_agent_configuration_observation_and_cleanup_across_reconnect() {
    let fixture = Fixture::with_fake_agent(true);
    let workspace = fixture.open();
    let terminal = WorkspaceTerminalId::parse("managed-fixture").expect("terminal identity");
    let pty = workspace
        .pty_opener()
        .open_agent(size(24, 80), &terminal, TerminalAgentKind::Pi, None)
        .expect("agent admission");
    let mut cursor = 0;
    let bytes = collect_until(&pty, &mut cursor, "FAKE_EXTENSION=");
    // Capture all startup output, including a potentially split extension line.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    while !text
        .lines()
        .any(|line| line.starts_with("FAKE_EXTENSION=") && line.trim().ends_with("pi.js"))
    {
        let output = pty.read(cursor).expect("startup output");
        cursor = output.next;
        text.push_str(&String::from_utf8_lossy(&output.bytes));
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(10));
    }
    let pid = text
        .lines()
        .find_map(|line| line.strip_prefix("FAKE_AGENT_PID="))
        .expect("fake pid")
        .trim()
        .parse::<i32>()
        .expect("pid");
    let extension = PathBuf::from(
        text.lines()
            .find_map(|line| line.strip_prefix("FAKE_EXTENSION="))
            .expect("extension path")
            .trim(),
    );
    assert!(
        extension.exists(),
        "configuration must be retained while child is alive"
    );
    pty.write(b"work\n").expect("fake work signal");
    let snapshot = wait_agent(
        &pty,
        Some(TerminalAgentWork::Working),
        TerminalAgentLifecycle::Alive,
    );
    assert_eq!(snapshot.run.terminal, terminal);
    let id = pty.id();
    drop(pty);
    drop(workspace);
    assert!(
        extension.exists(),
        "dropping the last observer must not discard live native configuration"
    );
    let workspace = fixture.open();
    let pty = workspace
        .pty_opener()
        .open_agent(size(24, 80), &terminal, TerminalAgentKind::Pi, None)
        .expect("named agent reconnect");
    assert_eq!(pty.id(), id, "reconnect must not launch a second agent");
    assert!(
        workspace
            .pty_opener()
            .open_terminal(size(24, 80), &terminal)
            .is_err(),
        "an existing agent terminal cannot be rebound to a shell"
    );
    assert_eq!(
        wait_agent(
            &pty,
            Some(TerminalAgentWork::Working),
            TerminalAgentLifecycle::Alive
        )
        .run,
        snapshot.run
    );
    pty.write(b"done\n").expect("fake completion");
    wait_agent(
        &pty,
        Some(TerminalAgentWork::Ready),
        TerminalAgentLifecycle::Alive,
    );
    pty.close().expect("explicit close");
    wait_agent(&pty, None, TerminalAgentLifecycle::Exited);
    assert!(
        !extension.exists(),
        "configuration released only after physical cleanup"
    );
    assert_eq!(
        unsafe { libc::kill(pid, 0) },
        -1,
        "fake child must be reaped"
    );
    assert_eq!(
        std::io::Error::last_os_error().raw_os_error(),
        Some(libc::ESRCH)
    );
}

#[test]
fn saved_managed_leaf_reattaches_current_native_selection_after_client_restart() {
    let fixture = Fixture::with_fake_agent(true);
    let workspace = fixture.open();
    let terminal = WorkspaceTerminalId::parse("saved-managed-fixture").expect("terminal identity");
    let pty = workspace
        .pty_opener()
        .open_agent(size(24, 80), &terminal, TerminalAgentKind::Pi, None)
        .expect("fresh agent");
    pty.write(b"done\n").expect("observe native selection");
    let initial = wait_agent(
        &pty,
        Some(TerminalAgentWork::Ready),
        TerminalAgentLifecycle::Alive,
    );
    let original = octarium_api::terminal_agents::TerminalAgentRestore::new(TerminalAgentKind::Pi)
        .with_locator(initial.resume_locator.clone());
    assert!(original.locator().is_some(), "native locator observed");
    let id = pty.id();
    drop(pty);
    drop(workspace);
    let socket = fixture._directory.path().join("daemon.sock");
    let client = ClientControl::connect_socket(&socket, "restarted-ui", "0.0.0")
        .expect("replacement client");
    let workspace = client
        .open_workspace_key(fixture.key.clone())
        .expect("replacement workspace");
    let pty = workspace
        .pty_opener()
        .open_agent(
            size(24, 80),
            &terminal,
            TerminalAgentKind::Pi,
            Some(&original),
        )
        .expect("saved leaf attaches instead of conflicting with original fresh launch");
    assert_eq!(pty.id(), id, "no duplicate native process");
    assert_eq!(
        wait_agent(
            &pty,
            Some(TerminalAgentWork::Ready),
            TerminalAgentLifecycle::Alive
        )
        .run,
        initial.run
    );
    pty.write(b"switch\n").expect("native session switch");
    let deadline = Instant::now() + Duration::from_secs(5);
    let switched = loop {
        let snapshot = wait_agent(&pty, None, TerminalAgentLifecycle::Alive);
        if snapshot.resume_locator.is_some() && snapshot.resume_locator != initial.resume_locator {
            break snapshot;
        }
        assert!(Instant::now() < deadline, "native selection did not change");
        thread::sleep(Duration::from_millis(10));
    };
    let saved = octarium_api::terminal_agents::TerminalAgentRestore::new(TerminalAgentKind::Pi)
        .with_locator(switched.resume_locator.clone());
    assert_eq!(
        workspace
            .pty_opener()
            .open_agent(
                size(24, 80),
                &terminal,
                TerminalAgentKind::Pi,
                Some(&original)
            )
            .err()
            .expect("stale saved target rejected")
            .code,
        ErrorCode::Rejected
    );
    assert!(
        workspace
            .pty_opener()
            .open_terminal(size(24, 80), &terminal)
            .is_err()
    );
    assert!(
        workspace
            .pty_opener()
            .open_agent(size(24, 80), &terminal, TerminalAgentKind::Codex, None)
            .is_err()
    );
    let reattached = workspace
        .pty_opener()
        .open_agent(size(24, 80), &terminal, TerminalAgentKind::Pi, Some(&saved))
        .expect("current native selection attaches");
    assert_eq!(reattached.id(), id);
    assert_eq!(
        wait_agent(&reattached, None, TerminalAgentLifecycle::Alive).run,
        initial.run
    );
    pty.close().expect("close original process");
    wait_closed(&pty);
}

#[test]
fn saved_managed_leaf_resumes_a_new_run_after_previous_pty_cleanup() {
    let fixture = Fixture::with_fake_agent(true);
    let workspace = fixture.open();
    let terminal = WorkspaceTerminalId::parse("closed-managed-fixture").expect("terminal identity");
    let pty = workspace
        .pty_opener()
        .open_agent(size(24, 80), &terminal, TerminalAgentKind::Pi, None)
        .expect("fresh agent");
    pty.write(b"done\n").expect("observe native selection");
    let initial = wait_agent(
        &pty,
        Some(TerminalAgentWork::Ready),
        TerminalAgentLifecycle::Alive,
    );
    let saved = octarium_api::terminal_agents::TerminalAgentRestore::new(TerminalAgentKind::Pi)
        .with_locator(initial.resume_locator.clone());
    assert!(saved.locator().is_some());
    pty.close().expect("normal UI close");
    wait_closed(&pty);
    drop(workspace);
    let workspace = fixture.open();
    let resumed = workspace
        .pty_opener()
        .open_agent(size(24, 80), &terminal, TerminalAgentKind::Pi, Some(&saved))
        .expect("resume saved leaf without waiting for retained output expiry");
    assert_ne!(
        resumed.id(),
        pty.id(),
        "closed mapping is not a live process"
    );
    resumed.write(b"done\n").expect("resumed process input");
    let snapshot = wait_agent(
        &resumed,
        Some(TerminalAgentWork::Ready),
        TerminalAgentLifecycle::Alive,
    );
    assert_ne!(snapshot.run, initial.run);
    assert_eq!(snapshot.resume_locator, initial.resume_locator);
    // Reopening an originally restored run must also allocate a new run after cleanup.
    resumed.close().expect("close restored run");
    wait_closed(&resumed);
    let reopened = workspace
        .pty_opener()
        .open_agent(size(24, 80), &terminal, TerminalAgentKind::Pi, Some(&saved))
        .expect("repeated restore");
    assert_ne!(reopened.id(), resumed.id());
    reopened
        .write(b"done\n")
        .expect("new restored process input");
    wait_agent(
        &reopened,
        Some(TerminalAgentWork::Ready),
        TerminalAgentLifecycle::Alive,
    );
    assert!(matches!(
        workspace
            .attach_pty(pty.id())
            .expect("retained old mapping")
            .read(0)
            .expect("old output retained")
            .status,
        PtyStatus::Exited { .. }
    ));
    reopened
        .write(b"switch\n")
        .expect("switch restored native session");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let snapshot = wait_agent(&reopened, None, TerminalAgentLifecycle::Alive);
        if snapshot.resume_locator.is_some() && snapshot.resume_locator != initial.resume_locator {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "restored native selection did not change"
        );
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        workspace
            .pty_opener()
            .open_agent(size(24, 80), &terminal, TerminalAgentKind::Pi, Some(&saved))
            .err()
            .expect("even the original restore cannot attach a different current session")
            .code,
        ErrorCode::Rejected
    );
    reopened.close().expect("close final restored run");
    wait_closed(&reopened);
}

#[test]
fn daemon_cancels_and_reaps_an_agent_still_in_its_version_probe() {
    let mut fixture = Fixture::with_fake_agent(true);
    let executable = fixture._directory.path().join("fake-pi");
    std::fs::write(executable.with_extension("slow"), "slow startup").expect("probe mode");
    let workspace = fixture.open();
    let terminal = WorkspaceTerminalId::parse("slow-managed-fixture").expect("terminal identity");
    let _pty = workspace
        .pty_opener()
        .open_agent(size(24, 80), &terminal, TerminalAgentKind::Pi, None)
        .expect("asynchronous agent admission");
    let deadline = Instant::now() + Duration::from_secs(5);
    let pid = loop {
        if let Ok(text) = std::fs::read_to_string(executable.with_extension("probe"))
            && let Ok(pid) = text.parse::<i32>()
        {
            break pid;
        }
        assert!(Instant::now() < deadline, "fixture probe never started");
        thread::sleep(Duration::from_millis(10));
    };
    let start = Instant::now();
    assert_eq!(
        unsafe { libc::kill(fixture.daemon.id() as i32, libc::SIGTERM) },
        0
    );
    loop {
        if let Some(status) = fixture.daemon.try_wait().expect("daemon status") {
            assert!(
                status.success(),
                "daemon shutdown: {}",
                fixture.daemon.diagnostics()
            );
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "slow probe held daemon shutdown"
        );
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        unsafe { libc::kill(pid, 0) },
        -1,
        "probe must be killed and reaped before daemon exit"
    );
    assert_eq!(
        std::io::Error::last_os_error().raw_os_error(),
        Some(libc::ESRCH)
    );
}
