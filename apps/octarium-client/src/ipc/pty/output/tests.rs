//! Real Unix listener, grant redemption, binary stream and consumer credit.
use super::*;

mod closed;
use std::{path::PathBuf, time::Instant};

use octarium_domain::workspace::WorkspaceTerminalId;
use octarium_protocol::ClientIdentity;

use crate::{LocalDaemon, RemoteWorkspace};

struct DaemonGuard(Option<LocalDaemon>);
impl Drop for DaemonGuard {
    fn drop(&mut self) {
        if let Some(daemon) = self.0.take() {
            daemon.shutdown();
        }
    }
}
struct Fixture {
    workspace: RemoteWorkspace,
    _daemon: DaemonGuard,
    _directory: tempfile::TempDir,
}
impl Fixture {
    fn new() -> Self {
        let program = std::env::var_os("OCTARIUM_TEST_DAEMON")
            .expect("run through scripts/test_client_daemon.py -- <test command>");
        let directory = tempfile::Builder::new()
            .prefix("tty-stream-")
            .tempdir_in("/tmp")
            .unwrap();
        let root = directory.path().join("project");
        std::fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let socket = directory.path().join("d.sock");
        let daemon = LocalDaemon::start_with_environment(
            PathBuf::from(program),
            &socket,
            directory.path().join("data"),
            None,
            "output-tests",
            "test",
            &[
                ("SHELL", "/bin/sh"),
                ("HOME", directory.path().to_str().unwrap()),
            ],
        )
        .unwrap();
        let daemon = DaemonGuard(Some(daemon));
        let control = daemon.0.as_ref().unwrap().control();
        control.register_project(&root, "Output", None).unwrap();
        let definition = control
            .register_workspace(WireWorkspaceDefinition {
                id: "output-test".into(),
                project: WirePath::from_path(&root).unwrap(),
                name: "Output".into(),
                sessions: vec![],
            })
            .unwrap();
        let workspace = RemoteWorkspace::open_key(
            &socket,
            definition.workspace.to_api().unwrap(),
            ClientIdentity {
                name: "output-tests".into(),
                version: "test".into(),
            },
        )
        .unwrap();
        Self {
            workspace,
            _daemon: daemon,
            _directory: directory,
        }
    }
    fn terminal(&self) -> super::super::RemotePty {
        self.workspace
            .pty_opener()
            .open_terminal(
                super::super::PtySize {
                    rows: 24,
                    columns: 80,
                    pixel_width: 640,
                    pixel_height: 480,
                },
                &WorkspaceTerminalId::new(),
            )
            .unwrap()
    }
}
fn wait(mut predicate: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !predicate() {
        assert!(Instant::now() < deadline, "binary output deadline");
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn unix_credit_blocks_at_parsed_window_and_preserves_exit_tail() {
    let fixture = Fixture::new();
    let remote = fixture.terminal();
    remote.write(b"stty -echo; dd if=/dev/zero bs=1024 count=600 2>/dev/null; printf '__OUTPUT_END__'; exit 0\n").unwrap();
    let output = remote.output.as_ref().unwrap();
    wait(|| output.shared.inbox.lock().unwrap().outstanding == OUTPUT_WINDOW_BYTES as usize);
    thread::sleep(Duration::from_millis(30));
    assert_eq!(
        output.shared.inbox.lock().unwrap().outstanding,
        OUTPUT_WINDOW_BYTES as usize
    );
    let mut zeros = 0;
    let mut tail = Vec::new();
    let mut ended = false;
    wait(|| {
        if let Some(event) = remote.try_pull().unwrap() {
            assert!(!event.gap, "600 KiB is within retained history");
            zeros += event.bytes.iter().filter(|&&byte| byte == 0).count();
            tail.extend_from_slice(&event.bytes);
            output.parsed(event.next).unwrap();
            ended = matches!(event.status, WirePtyStatus::Exited { code: 0 });
        }
        ended
    });
    assert_eq!(zeros, 600 * 1024);
    assert!(
        tail.windows(b"__OUTPUT_END__".len())
            .any(|bytes| bytes == b"__OUTPUT_END__")
    );
    assert_eq!(output.shared.inbox.lock().unwrap().outstanding, 0);
    remote.close().unwrap();
}

#[test]
fn unix_release_clears_queued_output_and_old_handles_stay_revoked_after_reacquire() {
    let fixture = Fixture::new();
    let opener = fixture.workspace.pty_opener();
    let remote = fixture.terminal();
    remote.write(b"printf '__OLD_QUEUED__'\n").unwrap();
    let output = remote.output.as_ref().unwrap();
    wait(|| output.shared.inbox.lock().unwrap().outstanding > 0);
    let client = remote.client.clone();
    let workspace = remote.target.workspace.clone();
    client.release_workspace(&workspace).unwrap();
    assert!(remote.try_pull().is_err());
    assert!(output.shared.inbox.lock().unwrap().queue.is_empty());
    assert!(output.parsed(remote.mapped_cursor()).is_err());
    let service = client.acquire_workspace(&workspace).unwrap();
    assert!(
        opener.attach(remote.id()).is_err(),
        "old opener must not follow reacquisition"
    );
    assert!(remote.write(b"printf SHOULD_NOT_RUN\n").is_err());
    let key = workspace.to_api().unwrap();
    let new_opener = super::super::PtyOpener::new(
        client.clone(),
        key.clone(),
        service,
        client.output_scopes.scope(&key),
    );
    let fresh = new_opener.attach(remote.id()).unwrap();
    fresh.write(b"printf '__NEW_OBSERVER__'\n").unwrap();
    let mut bytes = Vec::new();
    wait(|| {
        if let Some(event) = fresh.try_pull().unwrap() {
            bytes.extend_from_slice(&event.bytes);
            fresh.output.as_ref().unwrap().parsed(event.next).unwrap();
        }
        bytes
            .windows(b"__NEW_OBSERVER__".len())
            .any(|bytes| bytes == b"__NEW_OBSERVER__")
    });
    assert!(remote.try_pull().is_err());
    fresh.close().unwrap();
}

#[test]
fn unix_control_disconnect_revokes_output_before_buffer_can_be_pulled() {
    let fixture = Fixture::new();
    let remote = fixture.terminal();
    remote.write(b"printf '__QUEUED__'\n").unwrap();
    let output = remote.output.as_ref().unwrap();
    wait(|| output.shared.inbox.lock().unwrap().outstanding > 0);
    remote.client.disconnect("test control disconnect");
    assert!(remote.try_pull().is_err());
    assert!(output.shared.inbox.lock().unwrap().queue.is_empty());
    assert!(output.shared.inbox.lock().unwrap().stopping);
}

#[test]
fn unix_slow_observer_gets_explicit_gap_and_detach_does_not_close_process() {
    let fixture = Fixture::new();
    let remote = fixture.terminal();
    let id = remote.id();
    remote
        .write(
            b"stty -echo; dd if=/dev/zero bs=1024 count=2304 2>/dev/null; printf '__GAP_END__'\n",
        )
        .unwrap();
    // The daemon keeps producing into its bounded replay ring without credit.
    wait(|| remote.read(0).unwrap().first > OUTPUT_WINDOW_BYTES as u64);
    let mut gap = false;
    let mut tail = Vec::new();
    wait(|| {
        if let Some(event) = remote.try_pull().unwrap() {
            gap |= event.gap;
            tail.extend_from_slice(&event.bytes);
            remote.output.as_ref().unwrap().parsed(event.next).unwrap();
        }
        gap && tail
            .windows(b"__GAP_END__".len())
            .any(|bytes| bytes == b"__GAP_END__")
    });
    drop(remote);
    let reattached = fixture.workspace.pty_opener().attach(id).unwrap();
    reattached.write(b"printf '__STILL_ALIVE__'\n").unwrap();
    let mut bytes = Vec::new();
    wait(|| {
        if let Some(event) = reattached.try_pull().unwrap() {
            bytes.extend_from_slice(&event.bytes);
            reattached
                .output
                .as_ref()
                .unwrap()
                .parsed(event.next)
                .unwrap();
        }
        bytes
            .windows(b"__STILL_ALIVE__".len())
            .any(|bytes| bytes == b"__STILL_ALIVE__")
    });
    reattached.close().unwrap();
}
