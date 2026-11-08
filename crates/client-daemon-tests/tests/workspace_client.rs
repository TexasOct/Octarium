//! Desktop-style workspace ownership over the real daemon, without a UI or a
//! live provider. All stores, sockets and roots belong to this fixture.
use std::{
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use octarium_api::{BackendHandle, Command as ApiCommand, CommandResult, ErrorCode, WorkspaceKey};
use octarium_client::{
    ClientControl, OwnerShutdownPoll, WorkspaceAcquirePoll, WorkspaceAcquireToken,
    WorkspaceBinding, WorkspaceClient,
};
use octarium_domain::workspace::{ProjectId, WorkspaceDefinition, WorkspaceId};
use octarium_transport::connect_unix;

#[path = "support/binaries.rs"]
mod binaries;
#[path = "support/process.rs"]
mod support;
use support::TestDaemon;

fn control(socket: &Path, store: &Path) -> (TestDaemon, ClientControl) {
    let mut command = Command::new(crate::binaries::daemon_binary());
    command
        .arg("--listen")
        .arg(socket)
        .env("OCTARIUM_UI_DATA_DIR", store)
        .env("OCTARIUM_SESSION_DIR", store.join("sessions"))
        .env("OCTARIUM_DAEMON_FIXTURE_AGENT", "1");
    let mut daemon = TestDaemon::spawn(command);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = daemon.try_wait().expect("the daemon status") {
            panic!("daemon exited: {status}: {}", daemon.diagnostics());
        }
        if connect_unix(socket).is_ok() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "daemon did not accept connections"
        );
        thread::sleep(Duration::from_millis(5));
    }
    let control = ClientControl::connect_socket(socket, "workspace-client-test", "0.0.0")
        .expect("the control connection");
    (daemon, control)
}

fn acquire(
    owner: &mut WorkspaceClient,
    token: &WorkspaceAcquireToken,
) -> (WorkspaceBinding, BackendHandle) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match owner.poll_workspace(token).expect("a current acquisition") {
            WorkspaceAcquirePoll::Ready { binding, handle } => return (binding, handle),
            WorkspaceAcquirePoll::Failed(error) => panic!("acquisition failed: {error}"),
            WorkspaceAcquirePoll::Pending => {}
        }
        assert!(
            Instant::now() < deadline,
            "workspace connection did not finish"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn release(owner: &mut WorkspaceClient, token: &WorkspaceAcquireToken) {
    let deadline = Instant::now() + Duration::from_secs(10);
    owner
        .begin_workspace_retirement(token, deadline)
        .expect("release admission");
    loop {
        match owner
            .poll_workspace_retirement(token)
            .expect("the original release")
        {
            OwnerShutdownPoll::Complete => return,
            OwnerShutdownPoll::Failed(error) => panic!("release failed: {error}"),
            OwnerShutdownPoll::Pending => {}
        }
        assert!(Instant::now() < deadline, "release did not finish");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn preselection_registry_and_exact_workspace_observations_stay_remote() {
    let directory = tempfile::tempdir().expect("a fixture directory");
    let root = directory.path().join("project");
    std::fs::create_dir(&root).expect("the project root");
    let root = root.canonicalize().expect("a canonical project root");
    let (_daemon, control) = control(&directory.path().join("daemon.sock"), directory.path());
    let mut owner = WorkspaceClient::new(control.clone()).expect("the client owner");
    assert!(owner.workspace_tokens().is_empty());
    assert!(matches!(
        control
            .registry_command(&ApiCommand::RegisterProject {
                root: root.clone(),
                display_name: "Client-only registry view".into(),
                description: None,
            })
            .expect("register before acquiring any workspace"),
        CommandResult::ProjectRegistered(_)
    ));
    for id in ["first", "second"] {
        control
            .registry_command(&ApiCommand::RegisterWorkspace {
                definition: WorkspaceDefinition {
                    id: WorkspaceId::parse(id).expect("a workspace id"),
                    project_id: ProjectId::from_persisted_path(&root).expect("a project id"),
                    name: id.into(),
                    session_ids: Vec::new(),
                },
            })
            .expect("register a workspace through the daemon");
    }
    // Choosing a second workspace at the same root must not silently acquire
    // the first root match. Desktop navigation owns a stable workspace key.
    let key = WorkspaceKey {
        backend: owner.backend_id().clone(),
        workspace: WorkspaceId::parse("second").expect("a workspace id"),
    };
    let token = owner
        .acquire_workspace(key.clone())
        .expect("workspace admission");
    assert_eq!(
        owner
            .acquire_workspace(key.clone())
            .expect("idempotent retained acquisition"),
        token
    );
    let (binding, handle) = acquire(&mut owner, &token);
    assert_eq!(binding.workspace(), Some(&key));
    assert_eq!(binding.service(), Some(&handle.identity()));
    let service = handle.identity();
    drop(handle);
    let fence = owner
        .hold_shutdown_admission(Instant::now() + Duration::from_secs(10))
        .expect("close admission fence");
    assert_eq!(
        owner
            .acquire_workspace(key.clone())
            .expect_err("fenced admission")
            .code,
        ErrorCode::Closed
    );
    assert!(owner.cancel_shutdown_admission(&fence));
    assert!(!owner.cancel_shutdown_admission(&fence));
    release(&mut owner, &token);
    assert!(owner.workspace_tokens().is_empty());
    assert!(
        matches!(owner.poll_workspace(&token), Err(error) if error.code == ErrorCode::StaleService)
    );
    let replacement = owner
        .acquire_workspace(key)
        .expect("new observation incarnation");
    assert_ne!(replacement, token);
    let (_, handle) = acquire(&mut owner, &replacement);
    assert_eq!(
        handle.identity(),
        service,
        "view release must not retire the daemon runtime"
    );
    drop(handle);
    release(&mut owner, &replacement);
    // Destructive removal has a separate captured-authority workflow. The
    // preselection endpoint must never expose an unfenced removal shortcut.
    assert!(
        matches!(control.registry_command(&ApiCommand::RemoveProject {
        project: ProjectId::from_persisted_path(&root).expect("a project id"),
    }), Err(octarium_client::RemoteError::Operation(error)) if error.code == ErrorCode::Unsupported)
    );
}

#[test]
fn workspace_tokens_and_close_admission_are_scoped_to_one_client_owner() {
    let directory = tempfile::tempdir().expect("a fixture directory");
    let root = directory.path().join("project");
    std::fs::create_dir(&root).expect("the project root");
    let root = root.canonicalize().expect("a canonical root");
    let (_daemon, control) = control(&directory.path().join("daemon.sock"), directory.path());
    control
        .register_project(&root, "Ownership", None)
        .expect("a project");
    let registered = control
        .register_workspace(octarium_wire::WireWorkspaceDefinition {
            id: "ownership".into(),
            project: octarium_wire::WirePath::from_path(&root).expect("a wire path"),
            name: "Ownership".into(),
            sessions: Vec::new(),
        })
        .expect("a workspace");
    let key = registered.workspace.to_api().expect("the workspace key");
    let mut first = WorkspaceClient::new(control.clone()).expect("the first owner");
    let mut second = WorkspaceClient::new(control).expect("the second owner");
    let token = first
        .acquire_workspace(key.clone())
        .expect("first admission");
    let (_, handle) = acquire(&mut first, &token);
    let service = handle.identity();
    drop(handle);
    assert!(
        matches!(second.poll_workspace(&token), Err(error) if error.code == ErrorCode::StaleService)
    );
    let first_fence = first
        .hold_shutdown_admission(Instant::now() + Duration::from_secs(5))
        .expect("the first close fence");
    assert!(!second.cancel_shutdown_admission(&first_fence));
    let second_token = second
        .acquire_workspace(key)
        .expect("independent owner admission");
    let (_, handle) = acquire(&mut second, &second_token);
    assert_eq!(handle.identity(), service);
    let deadline = Instant::now() + Duration::from_secs(10);
    first
        .begin_shutdown_until(deadline)
        .expect("first client close");
    loop {
        match first.poll_shutdown().expect("the original close") {
            OwnerShutdownPoll::Complete => break,
            OwnerShutdownPoll::Failed(error) => panic!("client close failed: {error}"),
            OwnerShutdownPoll::Pending => {}
        }
        assert!(Instant::now() < deadline, "client close did not finish");
        thread::sleep(Duration::from_millis(5));
    }
    assert!(!first.shutdown_workers_pending());
    assert_eq!(handle.identity(), service);
    assert!(second.workspace_handle(second_token.workspace()).is_ok());
    drop(handle);
    release(&mut second, &second_token);
}

#[test]
fn reacquisition_after_daemon_restart_replaces_only_observation_incarnation() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let root = directory.path().join("project");
    std::fs::create_dir(&root).expect("project directory");
    let root = root.canonicalize().expect("canonical root");
    let socket = directory.path().join("daemon.sock");
    let (mut daemon, connection) = control(&socket, directory.path());
    connection
        .register_project(&root, "Restart fixture", None)
        .expect("project");
    let registered = connection
        .register_workspace(octarium_wire::WireWorkspaceDefinition {
            id: "restart-observation".into(),
            project: octarium_wire::WirePath::from_path(&root).expect("path"),
            name: "Restart".into(),
            sessions: Vec::new(),
        })
        .expect("workspace");
    let key = registered.workspace.to_api().expect("key");
    let retained_control = connection.clone();
    let old_control_epoch = retained_control.client().server().epoch;
    let mut owner = WorkspaceClient::new(connection).expect("owner");
    let original_token = owner
        .acquire_workspace(key.clone())
        .expect("first acquisition");
    let (_, original) = acquire(&mut owner, &original_token);
    let service = original.identity();
    assert_eq!(unsafe { libc::kill(daemon.id() as i32, libc::SIGTERM) }, 0);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = daemon.try_wait().expect("daemon status") {
            assert!(status.success(), "{}", daemon.diagnostics());
            break;
        }
        assert!(Instant::now() < deadline, "daemon did not stop");
        thread::sleep(Duration::from_millis(5));
    }
    drop(daemon);
    let deadline = Instant::now() + Duration::from_secs(3);
    while owner.workspace_handle(&key).is_ok() {
        assert!(
            Instant::now() < deadline,
            "old observation was not invalidated"
        );
        thread::sleep(Duration::from_millis(5));
    }
    let (_replacement_daemon, replacement_control) = control(&socket, directory.path());
    let deadline = Instant::now() + Duration::from_secs(3);
    while retained_control.client().closed_reason().is_none() {
        assert!(Instant::now() < deadline, "old control lane remained live");
        thread::sleep(Duration::from_millis(5));
    }
    let readers: Vec<_> = (0..4)
        .map(|_| {
            let control = retained_control.clone();
            thread::spawn(move || {
                let deadline = Instant::now() + Duration::from_secs(3);
                loop {
                    match control.registry_authority() {
                        Ok(authority) => return authority,
                        // Pure reads may observe concurrent registry readers.
                        Err(octarium_client::RemoteError::Operation(error))
                            if error.code == ErrorCode::Busy && Instant::now() < deadline =>
                        {
                            thread::sleep(Duration::from_millis(2));
                        }
                        Err(error) => panic!("refreshed authority: {error}"),
                    }
                }
            })
        })
        .collect();
    for reader in readers {
        assert_eq!(
            reader.join().expect("registry reader").backend_id,
            key.backend
        );
    }
    retained_control
        .project_settings(&root, None)
        .expect("settings use the refreshed control lane");
    retained_control
        .registry_command(&ApiCommand::FlushPersistence)
        .expect("new registry command uses the refreshed control lane");
    assert_eq!(retained_control.client().server().epoch, old_control_epoch);
    assert!(
        retained_control.request_outcome(1).is_err(),
        "old sequence outcomes never migrate to a new connection"
    );
    let replacement_token = owner
        .acquire_workspace(key.clone())
        .expect("exact-key reconnect");
    assert_ne!(
        replacement_token, original_token,
        "a new observer incarnation is required"
    );
    assert!(
        matches!(owner.poll_workspace(&original_token), Err(error) if error.code == ErrorCode::StaleService)
    );
    let (binding, replacement) = acquire(&mut owner, &replacement_token);
    assert_eq!(binding.workspace(), Some(&key));
    assert_ne!(
        replacement.identity(),
        service,
        "daemon restart changes its service epoch"
    );
    assert_eq!(
        original.identity(),
        service,
        "old handles never silently rebind"
    );
    let snapshot = retained_control
        .registry()
        .expect("registry after reconnect on the retained control");
    assert_eq!(
        snapshot.workspaces.len(),
        replacement_control
            .registry()
            .expect("new control registry")
            .workspaces
            .len()
    );
    let definition = snapshot
        .to_api()
        .expect("typed registry")
        .workspaces
        .into_iter()
        .find(|definition| definition.id == key.workspace)
        .expect("persisted workspace");
    assert!(
        definition.session_ids.is_empty(),
        "reconnect must not replay a create or prompt command"
    );
    drop(original);
    drop(replacement);
    release(&mut owner, &replacement_token);
}

#[test]
fn retained_control_refuses_another_backend_at_the_same_socket_before_mutation() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let original_store = directory.path().join("first-store");
    let replacement_store = directory.path().join("other-store");
    std::fs::create_dir_all(&original_store).unwrap();
    std::fs::create_dir_all(&replacement_store).unwrap();
    let socket = directory.path().join("daemon.sock");
    let (mut daemon, retained) = control(&socket, &original_store);
    let original_backend = retained.bootstrap().service.backend.to_api().unwrap();
    assert_eq!(unsafe { libc::kill(daemon.id() as i32, libc::SIGTERM) }, 0);
    let deadline = Instant::now() + Duration::from_secs(5);
    while daemon.try_wait().expect("daemon status").is_none() {
        assert!(Instant::now() < deadline, "daemon did not stop");
        thread::sleep(Duration::from_millis(5));
    }
    drop(daemon);
    let deadline = Instant::now() + Duration::from_secs(3);
    while retained.client().closed_reason().is_none() {
        assert!(Instant::now() < deadline, "old lane did not close");
        thread::sleep(Duration::from_millis(5));
    }
    let (_replacement_daemon, replacement) = control(&socket, &replacement_store);
    assert_ne!(
        replacement.bootstrap().service.backend.to_api().unwrap(),
        original_backend
    );
    let root = directory.path().join("must-not-register");
    std::fs::create_dir(&root).unwrap();
    assert!(
        matches!(retained.register_project(&root, "Must not mutate", None), Err(octarium_client::RemoteError::Management(error)) if error.kind() == octarium_daemon_manager::FailureKind::WrongBackend)
    );
    assert!(
        replacement
            .registry()
            .expect("replacement registry")
            .projects
            .is_empty()
    );
}
