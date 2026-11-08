//! Installed Git runs only inside the real daemon, against a disposable local
//! repository. No network, provider process or developer repository is touched.
use std::{
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

use octarium_api::{Command as ApiCommand, ErrorCode, WorkspaceKey, git::*};
use octarium_client::{
    ClientControl, GitCancellation, RemoteError, RemoteGit, RemoteGitOperation, RemoteGitResult,
};
use octarium_domain::workspace::{ProjectId, WorkspaceDefinition, WorkspaceId};
use octarium_wire::*;
#[path = "support/binaries.rs"]
mod binaries;
#[path = "support/process.rs"]
mod support;
use support::TestDaemon;
struct Fixture {
    _directory: tempfile::TempDir,
    _daemon: TestDaemon,
    control: ClientControl,
    socket: PathBuf,
    root: PathBuf,
    key: WorkspaceKey,
}
impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().expect("fixture directory");
        let root = directory.path().join("repo");
        std::fs::create_dir(&root).expect("fixture repository");
        let root = root.canonicalize().expect("canonical fixture root");
        git(&root, &["init", "--quiet"]);
        git(&root, &["config", "user.name", "Daemon fixture"]);
        git(&root, &["config", "user.email", "daemon@example.invalid"]);
        std::fs::write(root.join("file.txt"), "committed\n").expect("fixture file");
        git(&root, &["add", "--", "file.txt"]);
        git(&root, &["commit", "--quiet", "-m", "fixture commit"]);
        let socket = directory.path().join("daemon.sock");
        let mut command = Command::new(crate::binaries::daemon_binary());
        command
            .arg("--listen")
            .arg(&socket)
            .env("OCTARIUM_UI_DATA_DIR", directory.path().join("store"))
            .env("OCTARIUM_SESSION_DIR", directory.path().join("sessions"))
            .env("OCTARIUM_DAEMON_FIXTURE_AGENT", "1");
        let mut daemon = TestDaemon::spawn(command);
        let deadline = Instant::now() + Duration::from_secs(10);
        let control = loop {
            if let Some(status) = daemon.try_wait().expect("daemon status") {
                panic!("daemon exited {status}: {}", daemon.diagnostics());
            }
            if let Ok(control) = ClientControl::connect_socket(&socket, "git-fixture", "0.0.0") {
                break control;
            }
            assert!(Instant::now() < deadline, "daemon did not become ready");
            thread::sleep(Duration::from_millis(10));
        };
        control
            .registry_command(&ApiCommand::RegisterProject {
                root: root.clone(),
                display_name: "Git fixture".into(),
                description: None,
            })
            .expect("register project remotely");
        let id = WorkspaceId::parse("git-fixture").expect("fixture workspace id");
        control
            .registry_command(&ApiCommand::RegisterWorkspace {
                definition: WorkspaceDefinition {
                    id: id.clone(),
                    project_id: ProjectId::from_persisted_path(&root).expect("project identity"),
                    name: "Git fixture".into(),
                    session_ids: Vec::new(),
                },
            })
            .expect("register workspace remotely");
        let key = WorkspaceKey {
            backend: control
                .bootstrap()
                .service
                .backend
                .to_api()
                .expect("backend identity"),
            workspace: id,
        };
        Self {
            _directory: directory,
            _daemon: daemon,
            control,
            socket,
            root,
            key,
        }
    }
}
fn git(root: &Path, arguments: &[&str]) -> Vec<u8> {
    let output = Command::new("git")
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(arguments)
        .output()
        .expect("installed Git");
    assert!(
        output.status.success(),
        "fixture Git failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}
fn observe(remote: &RemoteGit) -> GitObservation<GitSnapshot> {
    match remote
        .execute(RemoteGitOperation::Observe, &GitCancellation::default())
        .expect("daemon Git operation")
    {
        RemoteGitResult::Snapshot {
            mutation: None,
            observation,
        } => observation.expect("daemon Git snapshot"),
        _ => panic!("wrong observation result"),
    }
}
#[test]
fn git_observation_mutation_and_immutable_commit_reads_roundtrip_through_daemon() {
    let fixture = Fixture::new();
    let workspace = fixture
        .control
        .open_workspace_key(fixture.key.clone())
        .expect("acquired workspace");
    let remote = workspace.git();
    let first = observe(&remote);
    assert_eq!(first.workspace, fixture.key);
    assert_eq!(first.repository.workspace_root, fixture.root);
    assert_eq!(first.value.log.len(), 1);
    let target = GitCommitTarget {
        service: first.service.clone(),
        workspace: first.workspace.clone(),
        repository: first.repository.clone(),
        commit: first.value.log[0].clone(),
    };
    let changes = match remote
        .execute(
            RemoteGitOperation::CommitChanges(target.clone()),
            &GitCancellation::default(),
        )
        .expect("immutable changes")
    {
        RemoteGitResult::CommitChanges(value) => value,
        _ => panic!("wrong immutable changes result"),
    };
    assert_eq!(changes.value.files.len(), 1);
    let diff = match remote
        .execute(
            RemoteGitOperation::CommitDiff(target.clone(), changes.value.files[0].clone()),
            &GitCancellation::default(),
        )
        .expect("immutable diff")
    {
        RemoteGitResult::CommitDiff(value) => value,
        _ => panic!("wrong immutable diff result"),
    };
    assert_eq!(diff.value.oid, target.commit.oid);
    std::fs::write(fixture.root.join("file.txt"), "modified\n").expect("change fixture bytes");
    match remote
        .execute(
            RemoteGitOperation::Mutate(GitMutation::Stage {
                paths: vec![GitPath::new(b"file.txt".to_vec()).expect("Git path")],
            }),
            &GitCancellation::default(),
        )
        .expect("daemon stage")
    {
        RemoteGitResult::Snapshot {
            mutation: Some(receipt),
            observation,
        } => {
            let receipt = receipt.expect("independent mutation receipt");
            let snapshot = observation.expect("follow-up observation");
            assert_eq!(receipt.service, first.service);
            assert_eq!(receipt.workspace, fixture.key);
            assert!(snapshot.revision > receipt.revision);
        }
        _ => panic!("wrong mutation result"),
    }
    assert_eq!(git(&fixture.root, &["show", ":file.txt"]), b"modified\n");
    // Releasing the last observer does not discard the daemon Git controller.
    drop(remote);
    drop(workspace);
    let reopened = fixture
        .control
        .open_workspace_key(fixture.key.clone())
        .expect("reopened workspace");
    let next = observe(&reopened.git());
    assert_eq!(next.service, first.service);
    assert!(next.revision > first.revision);
    let mut wrong_target = target;
    wrong_target.workspace.workspace = WorkspaceId::parse("unrelated").expect("another identity");
    assert!(
        reopened
            .git()
            .execute(
                RemoteGitOperation::CommitChanges(wrong_target),
                &GitCancellation::default()
            )
            .is_err()
    );
}
#[test]
fn git_reservations_are_origin_scoped_cancelled_once_and_never_replayed() {
    let fixture = Fixture::new();
    let workspace = WireWorkspaceKey::from(&fixture.key);
    // Root knowledge is not workspace authority on a control-only connection.
    let denied: Result<WireGitJob, _> = fixture.control.client().call(
        OPERATION_GIT_BEGIN,
        serde_json::json!({"schema": WIRE_SCHEMA_VERSION, "workspace": workspace}),
    );
    assert!(
        matches!(denied, Err(RemoteError::Operation(error)) if error.code == ErrorCode::NotOpen)
    );
    fixture
        .control
        .acquire_workspace(&workspace)
        .expect("control lane lease");
    let job: WireGitJob = fixture
        .control
        .client()
        .call(
            OPERATION_GIT_BEGIN,
            serde_json::json!({"schema": WIRE_SCHEMA_VERSION, "workspace": workspace}),
        )
        .expect("job reservation");
    let other = ClientControl::connect_socket(&fixture.socket, "other-git-observer", "0.0.0")
        .expect("second connection");
    let denied: Result<bool, _> = other.client().call(
        OPERATION_GIT_CANCEL,
        serde_json::json!({"schema": WIRE_SCHEMA_VERSION, "job": job.job}),
    );
    assert!(
        matches!(denied, Err(RemoteError::Operation(error)) if error.code == ErrorCode::Denied)
    );
    let denied: Result<WireGitResult, _> = other.client().call(OPERATION_GIT_RUN, serde_json::json!({"schema": WIRE_SCHEMA_VERSION, "job": job.job, "operation": WireGitOperation::Mutate { mutation: WireGitMutation::CreateBranch { name: "must-not-exist".into(), start_point: None } }}));
    assert!(
        matches!(denied, Err(RemoteError::Operation(error)) if error.code == ErrorCode::Denied)
    );
    let cancelled: bool = fixture
        .control
        .client()
        .call(
            OPERATION_GIT_CANCEL,
            serde_json::json!({"schema": WIRE_SCHEMA_VERSION, "job": job.job}),
        )
        .expect("cancel exact reservation");
    assert!(cancelled);
    let cancelled: Result<WireGitResult, _> = fixture.control.client().call(OPERATION_GIT_RUN, serde_json::json!({"schema": WIRE_SCHEMA_VERSION, "job": job.job, "operation": WireGitOperation::Mutate { mutation: WireGitMutation::CreateBranch { name: "must-not-exist".into(), start_point: None } }}));
    assert!(
        matches!(cancelled, Err(RemoteError::Operation(error)) if error.code == ErrorCode::Cancelled)
    );
    let replay: Result<WireGitResult, _> = fixture.control.client().call(OPERATION_GIT_RUN, serde_json::json!({"schema": WIRE_SCHEMA_VERSION, "job": job.job, "operation": WireGitOperation::Observe}));
    assert!(
        matches!(replay, Err(RemoteError::Operation(error)) if error.code == ErrorCode::NotFound)
    );
    assert!(git(&fixture.root, &["branch", "--list", "must-not-exist"]).is_empty());
    let remote = fixture
        .control
        .open_workspace_key(fixture.key.clone())
        .expect("another acquired lane");
    let token = GitCancellation::default();
    token.cancel();
    assert_eq!(
        remote
            .git()
            .execute(RemoteGitOperation::Observe, &token)
            .err()
            .expect("pre-admission cancellation")
            .code,
        ErrorCode::Cancelled
    );
    assert_eq!(
        remote
            .git()
            .execute(RemoteGitOperation::Observe, &token)
            .err()
            .expect("token cannot be reused")
            .code,
        ErrorCode::InvalidInput
    );
    observe(&remote.git()); // The rejected calls leave the lane usable.
}
