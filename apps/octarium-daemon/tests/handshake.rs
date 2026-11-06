//! End-to-end handshake against the real daemon binary.
//!
//! The test owns the process boundary: it starts `octarium-daemon` on a temporary
//! socket, connects with the client crate over the same code path production
//! uses, and checks the keepalive round trip before stopping the daemon.

use std::{
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use octarium_client::Connection;
use octarium_protocol::{ChannelId, ClientIdentity, FrameKind, Hello, Limits, PROTOCOL_VERSION};
use octarium_transport::connect_unix;

/// Start the daemon against a throwaway store, so the test never touches the
/// caller's ui-metadata or session directories.
fn start(socket: &Path, store: &Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_octarium-daemon"))
        .arg("--listen")
        .arg(socket)
        .env("OCTARIUM_UI_DATA_DIR", store)
        .env("OCTARIUM_SESSION_DIR", store.join("sessions"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the daemon process")
}

fn wait_for_socket(socket: &Path) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if socket.exists() {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("the daemon did not bind {} in time", socket.display());
}

fn hello() -> Hello {
    Hello {
        version: PROTOCOL_VERSION,
        client: ClientIdentity {
            name: "octarium-daemon-test".to_owned(),
            version: "0.0.0".to_owned(),
        },
        limits: Limits::default(),
    }
}

#[test]
fn the_daemon_completes_a_handshake_and_answers_a_ping() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let mut daemon = start(&socket, directory.path());
    wait_for_socket(&socket);

    let lane = connect_unix(&socket).expect("the daemon socket");
    let mut connection = Connection::open(lane, &hello()).expect("the handshake");

    assert!(!connection.server().backend_id.is_empty());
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
fn the_daemon_serves_the_backend_info_operation() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let mut daemon = start(&socket, directory.path());
    wait_for_socket(&socket);

    let lane = connect_unix(&socket).expect("the daemon socket");
    let mut connection = Connection::open(lane, &hello()).expect("the handshake");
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
            octarium_protocol::RequestId::new("local", connection.server().epoch, 2),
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
    wait_for_socket(&socket);

    // A connected client must not keep a terminating daemon alive.
    let lane = connect_unix(&socket).expect("the daemon socket");
    let _connection = Connection::open(lane, &hello()).expect("the handshake");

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
