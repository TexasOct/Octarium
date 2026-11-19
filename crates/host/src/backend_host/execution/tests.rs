use octarium_agent_protocol::RecordedSelection;
use octarium_api::BackendId;
use serde_json::json;

use super::*;

mod bounded_poll;

struct Trace {
    status: RuntimeStatus,
    starts: usize,
    stops: usize,
    commands: Vec<serde_json::Value>,
    raw_roots: Vec<PathBuf>,
    fail_start: bool,
    drain_io: bool,
}

struct Runtime(Arc<Mutex<Trace>>);
impl RuntimeAdapter for Runtime {
    fn status(&self, _: &SessionId) -> RuntimeStatus {
        self.0.lock().unwrap().status
    }
    fn start(
        &mut self,
        request: octarium_agent_protocol::AgentLaunchRequest,
    ) -> std::result::Result<
        octarium_agent_protocol::AgentStartResult,
        octarium_agent_protocol::AgentStartError,
    > {
        let native = crate::test_support::native_identity(&request);
        let root = request
            .storage_root
            .as_deref()
            .expect("fixture storage authority");
        (|| -> anyhow::Result<u64> {
            let mut trace = self.0.lock().unwrap();
            if let RuntimeStatus::Running { generation } = trace.status {
                return Ok(generation);
            }
            trace.starts += 1;
            let generation = trace.starts as u64 + 40;
            trace.status = RuntimeStatus::Running { generation };
            trace.raw_roots.push(root.to_path_buf());
            if trace.fail_start {
                bail!("startup failed after physical admission");
            }
            Ok(generation)
        })()
        .map(|generation| octarium_agent_protocol::AgentStartResult::new(generation, native))
        .map_err(
            |error| octarium_agent_protocol::AgentStartError::Transport {
                detail: error.to_string(),
                phase: "unknown",
                reason: "unknown",
            },
        )
    }
    fn send(
        &mut self,
        _: &SessionId,
        command: octarium_agent_protocol::SessionIntent,
    ) -> std::result::Result<octarium_agent_protocol::Receipt, RuntimeCommandError> {
        let command = crate::pi::agent::commands::encode_intent(command)?;

        self.0.lock().unwrap().commands.push(command);
        Ok(octarium_agent_protocol::Receipt::new("original-request"))
    }
    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: octarium_agent_protocol::ExtensionReply,
    ) -> std::result::Result<(), RuntimeCommandError> {
        panic!("test does not answer extensions")
    }
    fn stop(&mut self, session: &SessionId, _: Duration) -> RuntimeStopOutcome {
        let mut trace = self.0.lock().unwrap();
        trace.stops += 1;
        let RuntimeStatus::Running { generation } = trace.status else {
            panic!("only exact running generation is stopped");
        };
        trace.status = RuntimeStatus::Stopping { generation };
        RuntimeStopOutcome::Stopped {
            session_id: session.clone(),
            generation,
            code: Some(0),
        }
    }
    fn poll(&mut self) -> Vec<crate::runtime::RuntimeEvent> {
        let events: Vec<crate::pi::process::RuntimeEvent> = {
            let mut trace = self.0.lock().unwrap();
            if trace.drain_io && matches!(trace.status, RuntimeStatus::Stopping { .. }) {
                trace.status = RuntimeStatus::NotRunning;
            }
            vec![]
        };
        events.into_iter().map(Into::into).collect()
    }
}

fn runtime(reservations: &ExecutionReservations) -> (ReservedRuntime, Arc<Mutex<Trace>>) {
    let trace = Arc::new(Mutex::new(Trace {
        status: RuntimeStatus::NotRunning,
        starts: 0,
        stops: 0,
        commands: vec![],
        raw_roots: vec![],
        fail_start: false,
        drain_io: false,
    }));
    let service =
        crate::backend::try_allocate_service_id(BackendId::parse("reserved-application").unwrap())
            .unwrap();
    (
        ReservedRuntime::new(
            Box::new(Runtime(Arc::clone(&trace))),
            reservations.clone(),
            service,
        ),
        trace,
    )
}

fn workspace() -> (tempfile::TempDir, PathBuf, PathBuf, SessionId) {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir(&project).unwrap();
    let root = dir.path().join("sessions");
    (dir, project, root, SessionId::new("original-session"))
}

#[test]
fn unsaved_aliases_reserve_once_and_keep_the_raw_start_directory() {
    let (_dir, project, root, id) = workspace();
    let reservations = ExecutionReservations::default();
    let (mut first, first_trace) = runtime(&reservations);
    let (mut second, second_trace) = runtime(&reservations);
    let raw = root.parent().unwrap().join("missing/../sessions");
    assert_eq!(
        first
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: id.clone(),
                workspace: project.to_path_buf(),
                storage_root: Some(raw.to_path_buf()),
                resume: None,
                selection: RecordedSelection::default(),
            })
            .unwrap()
            .generation,
        41
    );
    assert!(
        second
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: id.clone(),
                workspace: project.to_path_buf(),
                storage_root: Some(root.to_path_buf()),
                resume: None,
                selection: RecordedSelection::default(),
            })
            .is_err()
    );
    assert_eq!(second_trace.lock().unwrap().starts, 0);
    assert_eq!(first_trace.lock().unwrap().raw_roots, vec![raw]);
    assert!(
        !root.exists(),
        "reservation cannot create an unsaved directory"
    );
    assert_eq!(
        first
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: id.clone(),
                workspace: project.to_path_buf(),
                storage_root: Some(root.to_path_buf()),
                resume: None,
                selection: RecordedSelection::default(),
            })
            .unwrap()
            .generation,
        41
    );
    assert_eq!(first_trace.lock().unwrap().starts, 1);
    assert!(matches!(
        first.stop(&id, Duration::from_millis(1)),
        RuntimeStopOutcome::Stopped { generation: 41, .. }
    ));
    assert!(
        second
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: id.clone(),
                workspace: project.to_path_buf(),
                storage_root: Some(root.to_path_buf()),
                resume: None,
                selection: RecordedSelection::default(),
            })
            .is_err()
    );
    first_trace.lock().unwrap().drain_io = true;
    first.poll();
    assert_eq!(
        second
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: id,
                workspace: project.to_path_buf(),
                storage_root: Some(root.to_path_buf()),
                resume: None,
                selection: RecordedSelection::default(),
            })
            .unwrap()
            .generation,
        41
    );
    assert_eq!(first_trace.lock().unwrap().stops, 1);
    assert_eq!(second_trace.lock().unwrap().starts, 1);
}

#[cfg(unix)]
#[test]
fn saved_symlinks_and_hardlinks_stay_reserved_until_physical_io_drains() {
    let (dir, project, root, id) = workspace();
    std::fs::create_dir(&root).unwrap();
    let file = root.join("saved.jsonl");
    std::fs::write(
        &file,
        format!("{}\n", json!({"type":"session", "id":id.0, "cwd":project})),
    )
    .unwrap();
    let alias = dir.path().join("alias");
    std::os::unix::fs::symlink(&root, &alias).unwrap();
    let other_root = dir.path().join("hardlinks");
    std::fs::create_dir(&other_root).unwrap();
    let hardlink = other_root.join("other-name.jsonl");
    std::fs::hard_link(&file, &hardlink).unwrap();
    let reservations = ExecutionReservations::default();
    let (mut first, first_trace) = runtime(&reservations);
    let (mut second, second_trace) = runtime(&reservations);
    first
        .start(octarium_agent_protocol::AgentLaunchRequest {
            fresh_membership_epoch: None,
            session: id.clone(),
            workspace: project.to_path_buf(),
            storage_root: Some(root.to_path_buf()),
            resume: Some(octarium_agent_protocol::NativeSessionRef::file(&file)),
            selection: RecordedSelection::default(),
        })
        .unwrap();
    for (directory, source) in [
        (&alias, alias.join("saved.jsonl")),
        (&other_root, hardlink.clone()),
    ] {
        assert!(
            second
                .start(octarium_agent_protocol::AgentLaunchRequest {
                    fresh_membership_epoch: None,
                    session: id.clone(),
                    workspace: project.to_path_buf(),
                    storage_root: Some(directory.to_path_buf()),
                    resume: Some(octarium_agent_protocol::NativeSessionRef::file(&source)),
                    selection: RecordedSelection::default(),
                })
                .is_err()
        );
    }
    first.stop(&id, Duration::from_millis(1));
    assert!(
        second
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: id.clone(),
                workspace: project.to_path_buf(),
                storage_root: Some(other_root.to_path_buf()),
                resume: Some(octarium_agent_protocol::NativeSessionRef::file(&hardlink)),
                selection: RecordedSelection::default(),
            })
            .is_err()
    );
    assert_eq!(second_trace.lock().unwrap().starts, 0);
    first_trace.lock().unwrap().drain_io = true;
    first.poll();
    assert_eq!(
        second
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: id,
                workspace: project.to_path_buf(),
                storage_root: Some(other_root.to_path_buf()),
                resume: Some(octarium_agent_protocol::NativeSessionRef::file(&hardlink)),
                selection: RecordedSelection::default(),
            })
            .unwrap()
            .generation,
        41
    );
}

#[test]
fn invalid_or_foreign_saved_headers_refuse_before_process_admission() {
    let (dir, project, root, id) = workspace();
    std::fs::create_dir(&root).unwrap();
    let other = dir.path().join("foreign-workspace");
    std::fs::create_dir(&other).unwrap();
    let file = root.join("saved.jsonl");
    let reservations = ExecutionReservations::default();
    let (mut runtime, trace) = runtime(&reservations);
    for raw in [
        json!(["session", id.0, project]),
        json!({"type":"session", "id":"foreign", "cwd":project}),
        json!({"type":"message", "id":id.0, "cwd":project}),
        json!({"type":"session", "id":id.0}),
        json!({"type":"session", "id":id.0, "cwd":other}),
        json!({"type":"session", "id":id.0, "cwd":project, "padding":"x".repeat(MAX_HEADER_BYTES as usize)}),
    ] {
        let bytes = format!("{raw}\n");
        std::fs::write(&file, &bytes).unwrap();
        assert!(
            runtime
                .start(octarium_agent_protocol::AgentLaunchRequest {
                    fresh_membership_epoch: None,
                    session: id.clone(),
                    workspace: project.to_path_buf(),
                    storage_root: Some(root.to_path_buf()),
                    resume: Some(octarium_agent_protocol::NativeSessionRef::file(&file)),
                    selection: RecordedSelection::default(),
                })
                .is_err()
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), bytes);
        assert_eq!(trace.lock().unwrap().starts, 0);
        assert!(reservations.0.lock().unwrap().claims.is_empty());
    }
}

#[test]
fn failed_admission_and_replacement_generation_cannot_receive_or_be_stopped() {
    let (_dir, project, root, id) = workspace();
    let reservations = ExecutionReservations::default();
    let (mut runtime, trace) = runtime(&reservations);
    trace.lock().unwrap().fail_start = true;
    assert!(
        runtime
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: id.clone(),
                workspace: project.to_path_buf(),
                storage_root: Some(root.to_path_buf()),
                resume: None,
                selection: RecordedSelection::default(),
            })
            .is_err()
    );
    assert!(matches!(
        runtime.status(&id),
        RuntimeStatus::Stopping { generation: 41 }
    ));
    assert!(
        runtime
            .send(
                &id,
                crate::pi::agent::commands::intent_from_command(
                    json!({"type":"prompt", "message":"refused"})
                )
                .unwrap()
            )
            .map(|receipt| receipt.0)
            .is_err()
    );
    assert!(trace.lock().unwrap().commands.is_empty());
    runtime.stop(&id, Duration::from_millis(1));
    trace.lock().unwrap().drain_io = true;
    runtime.poll();
    trace.lock().unwrap().fail_start = false;
    assert_eq!(
        runtime
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: id.clone(),
                workspace: project.to_path_buf(),
                storage_root: Some(root.to_path_buf()),
                resume: None,
                selection: RecordedSelection::default(),
            })
            .unwrap()
            .generation,
        42
    );
    trace.lock().unwrap().status = RuntimeStatus::Running { generation: 99 };
    assert!(
        runtime
            .send(
                &id,
                crate::pi::agent::commands::intent_from_command(
                    json!({"type":"prompt", "message":"stale"})
                )
                .unwrap()
            )
            .map(|receipt| receipt.0)
            .is_err()
    );
    assert!(matches!(
        runtime.stop(&id, Duration::from_millis(1)),
        RuntimeStopOutcome::TimedOut { generation: 42, .. }
    ));
    assert_eq!(trace.lock().unwrap().stops, 1);
    assert_eq!(reservations.0.lock().unwrap().claims.len(), 1);
}

#[test]
fn exhausted_execution_identity_refuses_without_a_process_or_directory() {
    let (_dir, project, root, id) = workspace();
    let reservations = ExecutionReservations::default();
    reservations.0.lock().unwrap().sequence = u64::MAX;
    let (mut runtime, trace) = runtime(&reservations);
    for _ in 0..2 {
        assert!(
            runtime
                .start(octarium_agent_protocol::AgentLaunchRequest {
                    fresh_membership_epoch: None,
                    session: id.clone(),
                    workspace: project.to_path_buf(),
                    storage_root: Some(root.to_path_buf()),
                    resume: None,
                    selection: RecordedSelection::default(),
                })
                .is_err()
        );
    }
    assert_eq!(trace.lock().unwrap().starts, 0);
    assert!(reservations.0.lock().unwrap().claims.is_empty());
    assert!(!root.exists());
}

#[test]
fn relative_directory_uses_process_workspace_and_preserves_raw_arguments() {
    let (_dir, project, _root, id) = workspace();
    let reservations = ExecutionReservations::default();
    let (mut first, first_trace) = runtime(&reservations);
    let (mut second, second_trace) = runtime(&reservations);
    let raw = Path::new("missing/../relative-sessions");
    assert_eq!(
        first
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: id.clone(),
                workspace: project.to_path_buf(),
                storage_root: Some(raw.to_path_buf()),
                resume: None,
                selection: RecordedSelection::default(),
            })
            .unwrap()
            .generation,
        41
    );
    assert!(
        second
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: id,
                workspace: project.to_path_buf(),
                storage_root: Some(project.join("relative-sessions").to_path_buf()),
                resume: None,
                selection: RecordedSelection::default(),
            })
            .is_err()
    );
    assert_eq!(first_trace.lock().unwrap().raw_roots, vec![raw]);
    assert_eq!(second_trace.lock().unwrap().starts, 0);
    assert!(!project.join("relative-sessions").exists());
}

#[test]
fn explicit_saved_source_survives_a_changed_creation_directory_policy() {
    let (dir, project, _root, id) = workspace();
    let old = dir.path().join("previous-session-store");
    std::fs::create_dir(&old).unwrap();
    let file = old.join("original.jsonl");
    let bytes = format!("{}\n", json!({"type":"session", "id":id.0, "cwd":project}));
    std::fs::write(&file, &bytes).unwrap();
    let reservations = ExecutionReservations::default();
    let (mut first, trace) = runtime(&reservations);
    let (mut second, competitor) = runtime(&reservations);
    let creation = dir.path().join("new-unsaved-session-store");
    assert_eq!(
        first
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: id.clone(),
                workspace: project.to_path_buf(),
                storage_root: Some(creation.to_path_buf()),
                resume: Some(octarium_agent_protocol::NativeSessionRef::file(&file)),
                selection: RecordedSelection::default(),
            })
            .unwrap()
            .generation,
        41
    );
    assert!(
        second
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: id,
                workspace: project.to_path_buf(),
                storage_root: Some(old.to_path_buf()),
                resume: Some(octarium_agent_protocol::NativeSessionRef::file(&file)),
                selection: RecordedSelection::default(),
            })
            .is_err()
    );
    assert!(
        second
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: SessionId::new("original-session"),
                workspace: project.to_path_buf(),
                storage_root: Some(old.to_path_buf()),
                resume: None,
                selection: RecordedSelection::default(),
            })
            .is_err()
    );
    assert_eq!(trace.lock().unwrap().raw_roots, vec![creation]);
    assert_eq!(competitor.lock().unwrap().starts, 0);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), bytes);
}
