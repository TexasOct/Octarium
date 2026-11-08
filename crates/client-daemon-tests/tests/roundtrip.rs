//! Client/daemon round trip against the real daemon binary.
//!
//! The store, the socket and the workspace root all live in one temporary
//! directory: no test touches the caller's metadata, sessions or provider
//! credentials. Registration, workspace acquisition, queries and a save all go
//! through `octarium-client`, so the public adapter is what is exercised.
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use octarium_api::{
    BackendError, Command as ApiCommand, CommandResult, ErrorCode, FileKey, Query, QueryResult,
    RequestHandle, RequestPoll,
    files::{LineEnding, SaveTarget},
};
use octarium_client::{Connection, RemoteClient, RemoteWorkspace, hello_for_socket};
use octarium_domain::workspace::WorkspaceFileId;
use octarium_protocol::ClientIdentity;
use octarium_transport::connect_unix;
use octarium_wire::{
    OPERATION_REGISTRY_REGISTER_PROJECT, OPERATION_REGISTRY_REGISTER_WORKSPACE,
    WireProjectRegistered, WireWorkspaceRegistered,
};

#[path = "support/binaries.rs"]
mod binaries;
#[path = "support/process.rs"]
mod support;
use support::TestDaemon;

fn start(socket: &Path, store: &Path) -> TestDaemon {
    let mut command = Command::new(crate::binaries::daemon_binary());
    command
        .arg("--listen")
        .arg(socket)
        .env("OCTARIUM_UI_DATA_DIR", store)
        .env("OCTARIUM_SESSION_DIR", store.join("sessions"));
    TestDaemon::spawn(command)
}

/// Wait for evidence that the daemon accepts lanes, not merely that its socket
/// file exists: a bound path can exist before the accept loop runs.
fn wait_until_accepting(socket: &Path, daemon: &mut TestDaemon) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = daemon.try_wait().expect("the daemon status") {
            let stderr = daemon.diagnostics();
            panic!("the daemon exited with {status} before accepting lanes: {stderr}");
        }
        if connect_unix(socket).is_ok() {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the daemon did not accept lanes on {} within 10s",
            socket.display()
        );
        thread::sleep(Duration::from_millis(10));
    }
}

fn identity() -> ClientIdentity {
    ClientIdentity {
        name: "octarium-roundtrip-test".to_owned(),
        version: "0.0.0".to_owned(),
    }
}

fn canonical_root(directory: &tempfile::TempDir) -> PathBuf {
    let root = directory.path().join("project");
    std::fs::create_dir_all(&root).expect("the workspace root");
    root.canonicalize().expect("a canonical workspace root")
}

fn register(root: &Path, socket: &Path) -> (WireProjectRegistered, WireWorkspaceRegistered) {
    let lane = connect_unix(socket).expect("the daemon socket");
    let (client, _bootstrap) = RemoteClient::connect(
        lane,
        &hello_for_socket(socket, &identity().name, &identity().version).expect("the daemon token"),
    )
    .expect("the client handshake");
    let project = client
        .call(
            OPERATION_REGISTRY_REGISTER_PROJECT,
            serde_json::json!({
                "root": root.to_string_lossy(),
                "display_name": "Roundtrip",
            }),
        )
        .expect("project registration");
    let workspace = client
        .call(
            OPERATION_REGISTRY_REGISTER_WORKSPACE,
            serde_json::json!({
                "definition": {
                    "id": "ws-roundtrip",
                    "project": root.to_string_lossy(),
                    "name": "Roundtrip",
                    "sessions": [],
                }
            }),
        )
        .expect("workspace registration");
    (project, workspace)
}

fn wait<T: Clone>(handle: RequestHandle<T>) -> Result<T, BackendError> {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match handle.try_poll() {
            Ok(RequestPoll::Ready(result)) => return result,
            Ok(RequestPoll::Pending) => {
                assert!(
                    Instant::now() < deadline,
                    "the backend did not answer in 30s"
                );
            }
            // Busy from polling is lock contention inside the observer, not a
            // terminal answer. A completed Busy result is returned to the
            // caller, which owns the retry decision for admission contention.
            Err(error) if error.code == ErrorCode::Busy => {
                assert!(
                    Instant::now() < deadline,
                    "the backend observer stayed busy for 30s: {error:?}"
                );
            }
            Err(error) => return Err(error),
        }
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_remote_backend_registers_acquires_and_serves_business_operations() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = canonical_root(&directory);
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);
    let (project, workspace) = register(&root, &socket);
    assert_eq!(project.project.id.as_path(), root.as_path());
    assert_eq!(workspace.workspace.workspace, "ws-roundtrip");

    let remote = RemoteWorkspace::open(&socket, &root, identity()).expect("the remote workspace");
    let bootstrap = remote.bootstrap();
    assert!(
        bootstrap.capabilities.streaming,
        "the wire capability advertisement streams complete snapshots"
    );
    assert!(
        bootstrap
            .capabilities
            .queries
            .iter()
            .any(|name| name == "registry")
    );
    assert!(
        bootstrap
            .capabilities
            .commands
            .iter()
            .any(|name| name == "save_file")
    );
    let backend = remote.backend();

    let registry = wait(backend.query(Query::Registry).expect("a registry request"))
        .expect("the registry answer");
    match registry {
        QueryResult::Registry(snapshot) => {
            assert!(
                snapshot
                    .projects
                    .iter()
                    .any(|value| value.id.as_path() == root)
            );
            assert!(
                snapshot
                    .workspaces
                    .iter()
                    .any(|value| value.id.as_str() == "ws-roundtrip")
            );
        }
        other => panic!("expected a registry snapshot, got {other:?}"),
    }

    let agents =
        wait(backend.query(Query::Agents).expect("an agents request")).expect("the agents answer");
    match agents {
        QueryResult::Agents(options) => {
            assert!(options.iter().any(|option| option.key == "pi"));
        }
        other => panic!("expected agent options, got {other:?}"),
    }

    let file = FileKey {
        workspace: remote.key().clone(),
        file: WorkspaceFileId::new("notes.txt").expect("a relative file id"),
    };
    let saved = wait(
        backend
            .command(ApiCommand::SaveFile {
                file: file.clone(),
                generation: 0,
                text: Arc::new("written by the daemon\n".to_owned()),
                line_ending: LineEnding::Lf,
                target: SaveTarget::RecreateConfirmed,
            })
            .expect("a save request"),
    )
    .expect("the save receipt");
    match saved {
        CommandResult::FileSaved {
            generation,
            file: saved_file,
            ..
        } => {
            assert_eq!(generation, 1);
            assert_eq!(saved_file, file);
        }
        other => panic!("expected a file-saved receipt, got {other:?}"),
    }
    assert_eq!(
        std::fs::read_to_string(root.join("notes.txt")).expect("the saved file"),
        "written by the daemon\n"
    );

    let loaded = wait(
        backend
            .query(Query::LoadFile {
                file: file.clone(),
                generation: 1,
            })
            .expect("a load request"),
    )
    .expect("the load answer");
    match loaded {
        QueryResult::FileLoaded { generation, text } => {
            assert_eq!(generation, 1);
            assert_eq!(text.text, "written by the daemon\n");
        }
        other => panic!("expected a loaded file, got {other:?}"),
    }

    let listing = wait(
        backend
            .query(Query::ListDirectory {
                workspace: remote.key().clone(),
                path: None,
            })
            .expect("a directory request"),
    )
    .expect("the directory answer");
    match listing {
        QueryResult::Directory(entries) => {
            assert!(entries.iter().any(|entry| entry.name == "notes.txt"));
        }
        other => panic!("expected directory entries, got {other:?}"),
    }

    remote.shutdown().expect("workspace retirement");
    let _ = daemon.kill();
    let _ = daemon.wait();
}

#[test]
fn a_duplicate_operation_id_replays_the_original_result() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = canonical_root(&directory);
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);

    let lane = connect_unix(&socket).expect("the daemon socket");
    let mut connection = Connection::open(
        lane,
        &octarium_client::hello_for_socket(&socket, "replay", "0.0.0").expect("the daemon token"),
    )
    .expect("the handshake");
    let id = octarium_protocol::RequestId::new(
        connection.server().backend_id.clone(),
        connection.server().epoch,
        1,
    );
    let name = octarium_protocol::OperationName::new(OPERATION_REGISTRY_REGISTER_PROJECT)
        .expect("a valid operation name");
    let arguments = serde_json::json!({
        "root": root.to_string_lossy(),
        "display_name": "Replay",
    });
    let first = connection
        .request(id.clone(), name.clone(), arguments.clone())
        .expect("the first answer");
    let second = connection
        .request(id, name, arguments)
        .expect("the replayed answer");
    assert_eq!(first, second, "a duplicate id must replay, not re-execute");

    drop(connection);
    let _ = daemon.kill();
    let _ = daemon.wait();
}

#[test]
fn a_reconnected_client_shares_the_retained_workspace() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = canonical_root(&directory);
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);
    let (_, _) = register(&root, &socket);

    let first = RemoteWorkspace::open(&socket, &root, identity()).expect("the first client");
    let second = RemoteWorkspace::open(&socket, &root, identity()).expect("the second client");
    assert_eq!(first.key(), second.key());

    first.shutdown().expect("the first retirement");
    let answer = wait(
        second
            .backend()
            .query(Query::Registry)
            .expect("a registry request"),
    )
    .expect("the second client still answers");
    assert!(matches!(answer, QueryResult::Registry(_)));
    second.shutdown().expect("the last retirement");

    let _ = daemon.kill();
    let _ = daemon.wait();
}

#[test]
fn concurrent_queries_retry_busy_until_each_client_observes_an_answer() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = canonical_root(&directory);
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);
    let (_, _) = register(&root, &socket);

    // Open the clients one at a time: the regression is repeated concurrent
    // queries, not a race in workspace acquisition.
    let mut remotes = Vec::new();
    for index in 0..4 {
        remotes.push(
            RemoteWorkspace::open(
                &socket,
                &root,
                ClientIdentity {
                    name: format!("concurrent-{index}"),
                    version: "0.0.0".to_owned(),
                },
            )
            .expect("a concurrent remote workspace"),
        );
    }

    let mut clients = Vec::new();
    for remote in remotes {
        clients.push(thread::spawn(move || {
            let backend = remote.backend();
            let deadline = Instant::now() + Duration::from_secs(30);
            for _ in 0..5 {
                loop {
                    match wait(backend.query(Query::Registry).expect("a registry request")) {
                        Ok(answer) => {
                            assert!(
                                matches!(answer, QueryResult::Registry(_)),
                                "unexpected concurrent answer {answer:?}"
                            );
                            break;
                        }
                        Err(error) if error.code == ErrorCode::Busy => {
                            assert!(
                                Instant::now() < deadline,
                                "the backend stayed busy for 30s: {error:?}"
                            );
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("a concurrent registry answer failed: {error:?}"),
                    }
                }
            }
            remote.shutdown().expect("the concurrent retirement");
        }));
    }
    for client in clients {
        client.join().expect("a concurrent query client");
    }

    let _ = daemon.kill();
    let _ = daemon.wait();
}
