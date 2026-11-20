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
fn archive_and_restore_an_observed_workspace_preserves_explicit_reacquisition() {
    let (connection, _daemon, key, _directory) = observed_workspace_fixture();
    let current = wait_model(&connection, |model| model.service.is_some());
    let editor = connection
        .editor(&key)
        .expect("the real editor has attached");
    let original_scope = current.files.scope.clone().unwrap();
    let first_service = current.service.clone();
    let service = current.registry_service.unwrap();
    connection
        .workspace_archive(
            current.request,
            service.clone(),
            Some((key.clone(), current.registry_version.unwrap(), true)),
        )
        .unwrap();
    let archived = wait_model(&connection, |model| {
        model.archive.rows.iter().any(|row| row.id == key.workspace) && model.workspaces.is_empty()
    });
    assert!(archived.selected.is_none());
    assert!(archived.service.is_none());
    assert_eq!(archived.archive.deselected.as_ref(), Some(&key));
    assert!(
        editor
            .open(
                original_scope,
                octarium_domain::workspace::WorkspaceFileId::new("file.txt").unwrap()
            )
            .is_err(),
        "old editor admission stays fenced"
    );

    connection
        .workspace_archive(
            archived.request,
            service,
            Some((key.clone(), archived.archive.version.unwrap(), false)),
        )
        .unwrap();
    let restored = wait_model(&connection, |model| {
        model.workspaces.iter().any(|row| row.key == key)
    });
    assert!(restored.selected.is_none());
    assert!(restored.service.is_none());
    assert!(restored.archive.rows.is_empty());

    let request = connection.select(key.clone()).unwrap();
    let reacquired = wait_model(&connection, |model| {
        model.request == request && model.service.is_some()
    });
    assert_ne!(reacquired.service, first_service);
    assert_eq!(reacquired.selected, Some(key));
    connection.stop();
}

#[test]
fn observation_close_withdraws_model_and_keeps_selection_for_explicit_reacquire() {
    let (connection, mut daemon, key, _directory) = observed_workspace_fixture();
    let observed = wait_model(&connection, |model| model.service.is_some());
    let request = observed.request;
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

fn observed_workspace_fixture() -> (Connection, DaemonGuard, WorkspaceKey, tempfile::TempDir) {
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
    let daemon = DaemonGuard(Some(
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
    connection.select(key.clone()).unwrap();
    (connection, daemon, key, directory)
}
