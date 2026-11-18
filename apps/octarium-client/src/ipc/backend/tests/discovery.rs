//! Discovery and observation use one real daemon connection throughout.
use octarium_protocol::ClientIdentity;
use octarium_wire::{catalog::WireWorkspaceDefinition, ids::WirePath};

use super::*;
use crate::{LocalDaemon, RemoteWorkspace};

struct Daemon(Option<LocalDaemon>);
impl Drop for Daemon {
    fn drop(&mut self) {
        if let Some(daemon) = self.0.take() {
            daemon.shutdown();
        }
    }
}

fn complete<T: Clone>(request: RequestHandle<T>) -> T {
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        match request.try_poll() {
            Ok(octarium_api::RequestPoll::Ready(result)) => return result.unwrap(),
            Ok(octarium_api::RequestPoll::Pending) => {}
            // Retry observation of this receipt, never resubmit the operation.
            Err(error) if error.code == ErrorCode::Busy => {}
            Err(error) => panic!("request observation failed: {error:?}"),
        }
        assert!(std::time::Instant::now() < deadline, "request deadline");
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn unix_dormant_slash_discovery_keeps_workspace_observation_and_rpc_alive() {
    let directory = tempfile::Builder::new()
        .prefix("slash-")
        .tempdir_in("/tmp")
        .unwrap();
    let root = directory.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let socket = directory.path().join("d.sock");
    let daemon = Daemon(Some(
        LocalDaemon::start_with_environment(
            std::env::var_os("OCTARIUM_TEST_DAEMON")
                .expect("use scripts/test_client_daemon.py -- <test command>"),
            &socket,
            directory.path().join("data"),
            None,
            "slash-test",
            "test",
            &[
                ("OCTARIUM_DAEMON_FIXTURE_AGENT", "1"),
                ("HOME", directory.path().to_str().unwrap()),
            ],
        )
        .unwrap(),
    ));
    let control = daemon.0.as_ref().unwrap().control();
    control.register_project(&root, "Slash", None).unwrap();
    control.select_project_agent(&root, "fixture").unwrap();
    let definition = control
        .register_workspace(WireWorkspaceDefinition {
            id: "slash-test".into(),
            project: WirePath::from_path(&root).unwrap(),
            name: "Slash".into(),
            sessions: vec![],
        })
        .unwrap();
    let workspace = RemoteWorkspace::open_key(
        &socket,
        definition.workspace.to_api().unwrap(),
        ClientIdentity {
            name: "slash-test".into(),
            version: "test".into(),
        },
    )
    .unwrap();
    let backend = workspace.backend();
    let CommandResult::SessionCreated(session) = complete(
        backend
            .command(Command::CreateSession {
                workspace: workspace.key().clone(),
            })
            .unwrap(),
    ) else {
        panic!("created session")
    };
    complete(
        backend
            .command(Command::OpenSession {
                session: session.clone(),
            })
            .unwrap(),
    );
    let observer = backend.snapshot_subscribe(vec![], None).unwrap();
    let revision = observer.snapshot.cursor.revision;
    for _ in 0..3 {
        let CommandResult::SessionCommandsDiscovered { commands, .. } = complete(
            backend
                .command(Command::DiscoverSessionCommands {
                    session: session.clone(),
                })
                .unwrap(),
        ) else {
            panic!("discovered commands")
        };
        assert!(commands.is_empty());
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        loop {
            let cached = backend.snapshot_subscribe(vec![], None).unwrap().snapshot;
            if cached
                .sessions
                .iter()
                .any(|row| row.key == session && row.commands.is_some())
            {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "catalog event was not merged"
            );
            assert!(workspace.invalidation().is_none());
            thread::sleep(Duration::from_millis(2));
        }
        assert!(
            workspace.invalidation().is_none(),
            "{:?}",
            workspace.invalidation()
        );
        workspace.resnapshot().unwrap();
        assert!(matches!(
            complete(
                backend
                    .query(Query::SessionCommands {
                        session: session.clone()
                    })
                    .unwrap()
            ),
            QueryResult::SessionCommands(_)
        ));
    }
    let snapshot = backend.snapshot_subscribe(vec![], None).unwrap().snapshot;
    assert!(snapshot.cursor.revision > revision);
    assert!(
        snapshot
            .sessions
            .iter()
            .any(|snapshot| snapshot.key == session && snapshot.commands.is_some())
    );
    assert!(workspace.invalidation().is_none());
}
