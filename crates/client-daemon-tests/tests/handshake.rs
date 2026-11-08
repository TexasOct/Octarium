//! End-to-end handshake against the real daemon binary.
//!
//! The test owns the process boundary: it starts `octarium-daemon` on a temporary
//! socket, connects with the client crate over the same code path production
//! uses, and checks the keepalive round trip before stopping the daemon.

use std::{
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use octarium_client::Connection;
use octarium_protocol::{
    ChannelId, ClientIdentity, FrameKind, Hello, Limits, PROTOCOL_VERSION, RefusalReason,
};
use octarium_transport::{connect_unix, read_token};

#[path = "support/binaries.rs"]
mod binaries;
#[path = "support/process.rs"]
mod support;
use support::TestDaemon;

/// Start the daemon against a throwaway store, so the test never touches the
/// caller's ui-metadata or session directories.
fn start(socket: &Path, store: &Path) -> TestDaemon {
    let mut command = Command::new(crate::binaries::daemon_binary());
    command
        .arg("--listen")
        .arg(socket)
        .env("OCTARIUM_UI_DATA_DIR", store)
        .env("OCTARIUM_SESSION_DIR", store.join("sessions"));
    TestDaemon::spawn(command)
}

/// Wait for evidence that the daemon is serving, not merely that its socket
/// path exists: a path can exist before the accept loop accepts and answers a
/// handshake. A child that died is reported with its stderr.
fn wait_until_ready(socket: &Path, daemon: &mut TestDaemon) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = daemon.try_wait().expect("the daemon status") {
            let stderr = daemon.diagnostics();
            panic!("the daemon exited with {status} before serving: {stderr}");
        }
        if let Ok(lane) = connect_unix(socket)
            && Connection::open(lane, &hello(socket)).is_ok()
        {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the daemon did not answer a handshake on {} within 10s",
            socket.display()
        );
        thread::sleep(Duration::from_millis(10));
    }
}

fn hello(socket: &Path) -> Hello {
    Hello {
        version: PROTOCOL_VERSION,
        client: ClientIdentity {
            name: "octarium-daemon-test".to_owned(),
            version: "0.0.0".to_owned(),
        },
        limits: Limits::default(),
        credential: Some(read_token(socket).expect("the daemon token")),
    }
}

#[test]
fn the_daemon_completes_a_handshake_and_answers_a_ping() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let mut daemon = start(&socket, directory.path());
    wait_until_ready(&socket, &mut daemon);

    let lane = connect_unix(&socket).expect("the daemon socket");
    let mut connection = Connection::open(lane, &hello(&socket)).expect("the handshake");

    assert!(!connection.server().backend_id.is_empty());
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        std::fs::metadata(&socket)
            .expect("the socket metadata")
            .permissions()
            .mode()
            & 0o777,
        0o600,
        "the daemon socket must be owner-only"
    );
    assert_ne!(connection.server().epoch, octarium_protocol::Epoch(0));

    connection
        .send(FrameKind::Ping, ChannelId::CONTROL, &())
        .expect("the ping");
    let (header, payload) = connection.receive().expect("the pong");
    assert_eq!(header.kind, FrameKind::Pong);
    assert_eq!(payload, b"null");

    let _ = daemon.kill();
    let _ = daemon.wait();
}

#[test]
fn a_version_one_peer_is_refused_before_chunking_can_start() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let mut daemon = start(&socket, directory.path());
    wait_until_ready(&socket, &mut daemon);

    let mut old = hello(&socket);
    old.version = 1;
    let lane = connect_unix(&socket).expect("the daemon socket");
    match Connection::open(lane, &old) {
        Ok(_) => panic!("a version-one peer must not pass a version-two handshake"),
        Err(octarium_transport::HandshakeError::Refused(refusal)) => {
            assert!(matches!(
                refusal.reason,
                RefusalReason::VersionMismatch {
                    supported_min: 2,
                    supported_max: 2,
                    received: 1,
                }
            ))
        }
        Err(other) => panic!("expected a version refusal, got {other:?}"),
    }

    let _ = daemon.kill();
    let _ = daemon.wait();
}

#[test]
fn a_second_daemon_refuses_the_same_store() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let first_socket = directory.path().join("first.sock");
    let second_socket = directory.path().join("second.sock");
    let mut first = start(&first_socket, directory.path());
    wait_until_ready(&first_socket, &mut first);

    let mut second = start(&second_socket, directory.path());
    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        if let Some(status) = second.try_wait().expect("the second daemon status") {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "a second daemon must refuse the store instead of running"
        );
        thread::sleep(Duration::from_millis(10));
    };
    let stderr = second.diagnostics();
    assert!(
        !status.success(),
        "the second daemon must exit unsuccessfully"
    );
    assert!(
        stderr.contains("already owns the store"),
        "the refusal must name the cause; stderr was: {stderr}"
    );

    let _ = first.kill();
    let _ = first.wait();
}

#[test]
fn the_daemon_publishes_a_private_token_and_refuses_missing_or_wrong_credentials() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let mut daemon = start(&socket, directory.path());
    wait_until_ready(&socket, &mut daemon);

    let token = octarium_transport::token_path(&socket);
    let mode = std::fs::metadata(&token)
        .expect("the published token")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600, "the daemon token must stay owner-only");

    let mut missing = hello(&socket);
    missing.credential = None;
    let lane = connect_unix(&socket).expect("the daemon socket");
    match Connection::open(lane, &missing) {
        Ok(_) => panic!("a missing token must be refused"),
        Err(octarium_transport::HandshakeError::Refused(refusal)) => {
            assert_eq!(refusal.reason, RefusalReason::Unauthorized)
        }
        Err(other) => panic!("expected an unauthorized refusal, got {other:?}"),
    }

    let mut wrong = hello(&socket);
    wrong.credential = Some("0".repeat(64));
    let lane = connect_unix(&socket).expect("the daemon socket");
    match Connection::open(lane, &wrong) {
        Ok(_) => panic!("a wrong token must be refused"),
        Err(octarium_transport::HandshakeError::Refused(refusal)) => {
            assert_eq!(refusal.reason, RefusalReason::Unauthorized)
        }
        Err(other) => panic!("expected an unauthorized refusal, got {other:?}"),
    }

    let _ = daemon.kill();
    let _ = daemon.wait();
}

#[test]
fn the_daemon_serves_the_backend_info_operation() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let mut daemon = start(&socket, directory.path());
    wait_until_ready(&socket, &mut daemon);

    let lane = connect_unix(&socket).expect("the daemon socket");
    let mut connection = Connection::open(lane, &hello(&socket)).expect("the handshake");
    let id = octarium_protocol::RequestId::new(
        connection.server().backend_id.clone(),
        connection.server().epoch,
        1,
    );
    let name = octarium_protocol::OperationName::new(octarium_protocol::OPERATION_BACKEND_INFO)
        .expect("a valid operation name");

    let result = connection
        .request(id.clone(), name, serde_json::Value::Null)
        .expect("the backend info result");
    assert_eq!(result.id, id);
    let body = match result.outcome {
        octarium_protocol::Outcome::Completed { body } => body,
        other => panic!("expected a completion, got {other:?}"),
    };
    let info: octarium_protocol::BackendInfo =
        serde_json::from_value(body).expect("the info payload");
    assert_eq!(info.backend_id, connection.server().backend_id);
    assert_eq!(info.epoch, connection.server().epoch);
    assert!(info.capabilities.sessions);
    assert!(info.capabilities.files);
    assert!(info.capabilities.request_capacity > 0);
    assert!(info.capabilities.subscription_capacity > 0);
    assert_eq!(info.capabilities.lifetime.idle_grace_ms, 5_000);

    let unknown = octarium_protocol::OperationName::new("session.submit").expect("a valid name");
    let refused = connection
        .request(
            octarium_protocol::RequestId::new(
                connection.server().backend_id.clone(),
                connection.server().epoch,
                2,
            ),
            unknown,
            serde_json::Value::Null,
        )
        .expect("a refusal result");
    match refused.outcome {
        octarium_protocol::Outcome::Failed { error } => {
            assert_eq!(error.code, "unsupported_operation")
        }
        other => panic!("expected a failure, got {other:?}"),
    }

    let _ = daemon.kill();
    let _ = daemon.wait();
}

#[test]
fn the_daemon_shuts_the_backend_down_on_sigterm() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let mut daemon = start(&socket, directory.path());
    wait_until_ready(&socket, &mut daemon);

    // A connected client must not keep a terminating daemon alive.
    let lane = connect_unix(&socket).expect("the daemon socket");
    let _connection = Connection::open(lane, &hello(&socket)).expect("the handshake");

    let pid = libc::pid_t::try_from(daemon.id()).expect("a process id");
    unsafe {
        libc::kill(pid, libc::SIGTERM);
    }

    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(status) = daemon.try_wait().expect("the daemon status") {
            assert!(status.success(), "the daemon exited with {status}");
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the daemon did not stop within its deadline"
        );
        thread::sleep(Duration::from_millis(20));
    }
    assert!(!socket.exists(), "the daemon left its socket behind");
}

#[test]
fn a_daemon_guard_reaps_its_child_when_the_test_unwinds() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("guard.sock");
    let mut daemon = start(&socket, directory.path());
    wait_until_ready(&socket, &mut daemon);
    let pid = daemon.id();
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _owned = daemon;
        panic!("simulated failed assertion");
    }));
    assert!(unwound.is_err());
    let deadline = Instant::now() + Duration::from_secs(10);
    while unsafe { libc::kill(pid as i32, 0) } == 0 {
        assert!(
            Instant::now() < deadline,
            "the dropped daemon guard did not reap its child"
        );
        thread::sleep(Duration::from_millis(10));
    }
}
