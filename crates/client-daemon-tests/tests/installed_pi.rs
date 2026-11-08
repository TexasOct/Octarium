//! Explicit live-provider acceptance. Never part of offline validation.
//! Uses the caller's installed Pi/default model and native credentials; all
//! Octarium state, workspaces and runtime sockets belong to a temporary root.
use std::{
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use octarium_api::{
    BackendError, BackendHandle, Command as ApiCommand, CommandResult, Query, QueryResult,
    RequestHandle, RequestPoll, SessionKey,
    commands::{PromptMode, SessionInitialState},
    snapshots::{SessionSnapshot, SettingAction},
};
use octarium_client::{ClientControl, RemoteWorkspace};
use octarium_domain::session::conversation::{ConversationPhase, TimelineItem};
use octarium_protocol::ClientIdentity;
use octarium_transport::connect_unix;
use octarium_wire::{WirePath, WireWorkspaceDefinition};
#[path = "support/binaries.rs"]
mod binaries;
#[path = "support/process.rs"]
mod support;
use support::TestDaemon;

fn start(data: &Path, socket: &Path) -> TestDaemon {
    let mut command = Command::new(crate::binaries::daemon_binary());
    command
        .env("OCTARIUM_UI_DATA_DIR", data)
        .env("OCTARIUM_SESSION_DIR", data.join("sessions"))
        .env("OCTARIUM_LOG_DIR", data.join("logs"))
        .env_remove("OCTARIUM_DAEMON_FIXTURE_AGENT")
        .env_remove("OCTARIUM_DAEMON_FIXTURE_SETTINGS");
    let mut daemon = TestDaemon::spawn(command);
    let deadline = Instant::now() + Duration::from_secs(15);
    while connect_unix(socket).is_err() {
        if let Some(status) = daemon.try_wait().unwrap() {
            panic!(
                "daemon exited before ready: {status}; {}",
                daemon.diagnostics()
            );
        }
        assert!(Instant::now() < deadline, "daemon did not become ready");
        thread::sleep(Duration::from_millis(10));
    }
    daemon
}

fn identity() -> ClientIdentity {
    ClientIdentity {
        name: "octarium-installed-pi-test".into(),
        version: "0.0.0".into(),
    }
}

fn wait<T: Clone>(request: RequestHandle<T>) -> Result<T, BackendError> {
    let deadline = Instant::now() + Duration::from_secs(150);
    loop {
        match request.try_poll() {
            Ok(RequestPoll::Ready(result)) => return result,
            Ok(RequestPoll::Pending) => {}
            Err(error) if error.code == octarium_api::ErrorCode::Busy => {}
            Err(error) => return Err(error),
        }
        assert!(
            Instant::now() < deadline,
            "original request did not settle: {:?}",
            request.id()
        );
        thread::sleep(Duration::from_millis(10));
    }
}

fn snapshot(backend: &BackendHandle, session: &SessionKey) -> Box<SessionSnapshot> {
    let QueryResult::Session(snapshot) = wait(
        backend
            .query(Query::Session {
                session: session.clone(),
            })
            .unwrap(),
    )
    .unwrap() else {
        panic!("expected session snapshot");
    };
    snapshot
}

fn until(
    backend: &BackendHandle,
    session: &SessionKey,
    description: &str,
    predicate: impl Fn(&SessionSnapshot) -> bool,
) -> Box<SessionSnapshot> {
    let deadline = Instant::now() + Duration::from_secs(150);
    loop {
        let current = snapshot(backend, session);
        if predicate(&current) {
            return current;
        }
        assert!(
            Instant::now() < deadline,
            "timed out: {description}; phase={:?}, settings_pending={}, catalog_loading={}, failure={:?}",
            current.conversation.phase,
            current.settings.pending,
            current.settings.catalog_loading,
            current.settings.failure.as_ref().map(|error| error.code)
        );
        thread::sleep(Duration::from_millis(150));
    }
}

fn assistant_has(snapshot: &SessionSnapshot, marker: &str) -> bool {
    snapshot
        .conversation
        .timeline
        .iter()
        .any(|item| match item {
            TimelineItem::Message(message) | TimelineItem::HistoryMessage(message) => {
                message.role == octarium_domain::session::message::MessageRole::Assistant
                    && message.plain_text().contains(marker)
            }
            _ => false,
        })
}

fn prompt(backend: &BackendHandle, session: &SessionKey, marker: &str) {
    let request = backend.command(ApiCommand::Prompt {
        session: session.clone(), mode: PromptMode::Prompt,
        text: format!("Reply with exactly {marker}. Do not call any tools or read files. This is a transport smoke test."),
    }).unwrap();
    let original = request.id().clone();
    let CommandResult::Delivered(receipt) = wait(request).expect("real prompt delivery") else {
        panic!("expected Delivered");
    };
    assert_eq!(
        receipt.request, original,
        "command result disagrees with its original request"
    );
    until(
        backend,
        session,
        "real assistant answer and settlement",
        |snapshot| {
            snapshot.conversation.phase == ConversationPhase::Settled
                && assistant_has(snapshot, marker)
        },
    );
}

fn stop(daemon: &mut TestDaemon) {
    assert_eq!(unsafe { libc::kill(daemon.id() as i32, libc::SIGTERM) }, 0);
    let deadline = Instant::now() + Duration::from_secs(15);
    while daemon.try_wait().unwrap().is_none() {
        assert!(
            Instant::now() < deadline,
            "daemon did not shut down gracefully"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "uses installed Pi, native credentials and a live model; explicit operator approval required"]
fn real_pi_project_session_controls_repeated_prompts_and_restart() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let socket = data.join("run/daemon.sock");
    let root = temp.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let mut daemon = start(&data, &socket);
    let control =
        ClientControl::connect_socket(&socket, identity().name, identity().version).unwrap();
    control
        .register_project(&root, "Installed Pi", None)
        .unwrap();
    control
        .register_workspace(WireWorkspaceDefinition {
            id: "installed-pi".into(),
            project: WirePath::from_path(&root).unwrap(),
            name: "Installed Pi".into(),
            sessions: Vec::new(),
        })
        .unwrap();
    let remote = RemoteWorkspace::open(&socket, &root, identity()).unwrap();
    let backend = remote.backend();
    let CommandResult::SessionCreated(session) = wait(
        backend
            .command(ApiCommand::CreateSessionInitialized {
                workspace: remote.key().clone(),
                initial: SessionInitialState {
                    agent: Some("pi".into()),
                    name: Some("Installed Pi acceptance".into()),
                    ..Default::default()
                },
            })
            .unwrap(),
    )
    .unwrap() else {
        panic!("expected SessionCreated");
    };
    wait(
        backend
            .command(ApiCommand::EnsureSessionRuntime {
                session: session.clone(),
            })
            .unwrap(),
    )
    .unwrap();
    let current = until(
        &backend,
        &session,
        "backend-owned Pi controls",
        |snapshot| {
            snapshot.settings.controls.agent.is_some()
                && snapshot
                    .settings
                    .controls
                    .model
                    .as_ref()
                    .is_some_and(|model| !model.choices.is_empty())
                && !snapshot.settings.pending
                && !snapshot.settings.catalog_loading
        },
    );
    let model = current.settings.controls.model.as_ref().unwrap();
    assert!(model.choices.iter().any(|choice| choice.selected));
    // Send the exact advertised selection, never reconstruct provider/level payloads.
    let action = model
        .choices
        .iter()
        .find(|choice| choice.selected && choice.enabled)
        .expect("advertised current model")
        .action
        .clone();
    let SettingAction::Settings(intent) = action else {
        panic!("expected advertised settings intent");
    };
    wait(
        backend
            .command(ApiCommand::Settings {
                session: session.clone(),
                intent,
            })
            .unwrap(),
    )
    .unwrap();
    until(
        &backend,
        &session,
        "settings operation completes",
        |snapshot| !snapshot.settings.pending && snapshot.settings.operation.is_none(),
    );
    prompt(&backend, &session, "OCTARIUM_FIRST_OK");
    prompt(&backend, &session, "OCTARIUM_SECOND_OK");
    control
        .registry_command(&ApiCommand::FlushPersistence)
        .unwrap();
    let old_service = backend.identity();
    stop(&mut daemon);
    drop(remote);
    drop(control);
    drop(daemon);
    assert!(
        data.join("activation-v1.json").is_file(),
        "daemon activation is persisted"
    );
    let mut restarted = start(&data, &socket);
    let control =
        ClientControl::connect_socket(&socket, identity().name, identity().version).unwrap();
    let registry = control.registry().unwrap().to_api().unwrap();
    assert!(
        registry
            .workspaces
            .iter()
            .any(|workspace| workspace.session_ids.contains(&session.session)),
        "session membership survives restart"
    );
    let remote = RemoteWorkspace::open(&socket, &root, identity()).unwrap();
    let backend = remote.backend();
    assert_ne!(backend.identity(), old_service);
    wait(
        backend
            .command(ApiCommand::OpenSession {
                session: session.clone(),
            })
            .unwrap(),
    )
    .unwrap();
    until(
        &backend,
        &session,
        "saved assistant history after restart",
        |snapshot| assistant_has(snapshot, "OCTARIUM_SECOND_OK"),
    );
    prompt(&backend, &session, "OCTARIUM_RESTART_OK");
    stop(&mut restarted);
}
