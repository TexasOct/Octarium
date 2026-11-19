//! Real worker/Unix/daemon failure seam, without mounting a native window.
use octarium_wire::{catalog::WireWorkspaceDefinition, ids::WirePath};

use super::*;
use crate::LocalDaemon;

struct DaemonGuard(Option<LocalDaemon>);
impl Drop for DaemonGuard {
    fn drop(&mut self) {
        if let Some(daemon) = self.0.take() {
            daemon.shutdown();
        }
    }
}

fn wait_model(connection: &Connection, predicate: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(model) = connection.take() {
            if predicate(&model) {
                return model;
            }
            assert!(
                model.error.is_none(),
                "unexpected worker failure: {:?}",
                model.error
            );
        }
        assert!(Instant::now() < deadline, "worker projection deadline");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn no_connection_even_for_queued_reconnect_before_local_settings_are_applied() {
    let directory = tempfile::Builder::new()
        .prefix("local-gate-")
        .tempdir_in("/tmp")
        .unwrap();
    let socket = directory.path().join("d.sock");
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    let ready = Arc::new(AtomicBool::new(false));
    let connection = Connection::start_in(
        octarium_daemon_manager::LocalProfile::attach(socket),
        directory.path().join("client"),
        ready.clone(),
    )
    .unwrap();
    connection.reconnect().unwrap();
    thread::sleep(Duration::from_millis(40));
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    ready.store(true, Ordering::Release);
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                connection.stop();
                drop(stream);
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(
                    Instant::now() < deadline,
                    "local settings gate did not release"
                );
                thread::sleep(Duration::from_millis(4));
            }
            Err(error) => panic!("{error}"),
        }
    }
}

#[test]
fn observation_close_withdraws_model_and_keeps_selection_for_explicit_reacquire() {
    let program = std::env::var_os("OCTARIUM_TEST_DAEMON")
        .expect("run through scripts/test_client_daemon.py -- <test command>");
    let directory = tempfile::Builder::new()
        .prefix("worker-")
        .tempdir_in("/tmp")
        .unwrap();
    let root = directory.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let socket = directory.path().join("d.sock");
    let mut daemon = DaemonGuard(Some(
        LocalDaemon::start(
            program,
            &socket,
            directory.path().join("data"),
            None,
            "worker-test",
            "test",
        )
        .unwrap(),
    ));
    let control = daemon.0.as_ref().unwrap().control();
    control.register_project(&root, "Worker", None).unwrap();
    let key = control
        .register_workspace(WireWorkspaceDefinition {
            id: "worker-test".into(),
            project: WirePath::from_path(&root).unwrap(),
            name: "Worker".into(),
            sessions: vec![],
        })
        .unwrap()
        .workspace
        .to_api()
        .unwrap();
    let connection = Connection::start_isolated(socket, directory.path().join("client")).unwrap();
    wait_model(&connection, |model| {
        model.connected && model.status == Status::SelectWorkspace
    });
    let request = connection.select(key.clone()).unwrap();
    let observed = wait_model(&connection, |model| {
        model.request == request && model.status == Status::Observing && model.service.is_some()
    });
    assert_eq!(observed.selected.as_ref(), Some(&key));
    assert!(observed.registry_service.is_some());
    assert!(observed.sessions.is_empty());

    // Stop only this fixture, never the user's daemon or a discovered process.
    daemon.0.take().unwrap().shutdown();
    let failed = wait_model(&connection, |model| {
        model.status == Status::ObservationUnavailable
    });
    assert_eq!(failed.request, request);
    assert_eq!(failed.selected.as_ref(), Some(&key));
    assert!(failed.error.is_some());
    assert!(failed.service.is_none());
    assert!(failed.registry_service.is_none());
    assert!(failed.registry_request.is_none());
    assert!(connection.terminals.lock().unwrap().current.is_empty());
    assert!(connection.terminal.lock().unwrap().is_none());
    connection.stop();
}
