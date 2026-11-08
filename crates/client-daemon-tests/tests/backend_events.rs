//! Real daemon + fixture agent through the production `Backend` adapter.
//!
//! The daemon is the actual binary, the store/socket/workspace roots are
//! temporary and the agent is the deterministic in-process fixture selected by
//! `OCTARIUM_DAEMON_FIXTURE_AGENT`. Nothing here opens a provider, and every
//! assertion goes through `RemoteWorkspace`'s Backend trait object.
use std::{
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use octarium_api::{
    BackendError, Command as ApiCommand, CommandResult, ErrorCode, Query, QueryResult,
    RequestHandle, RequestPoll, SessionKey, SnapshotSubscription, SubscriptionPoll,
    commands::{PromptMode, SessionInitialState},
    events::BackendEvent,
    identity::RuntimeLease,
};
use octarium_client::{ClientControl, Connection, InvalidationReason, RemoteWorkspace};
use octarium_domain::session::{
    permission::PermissionDecision,
    subagents::{
        SubagentInspectionRequest, SubagentInspectionTarget,
        observation::{ObservationIdentity, ObservationTarget},
    },
};
use octarium_protocol::{
    CancelRequest, ChannelId, ChunkFrame, ChunkTarget, ClientIdentity, FrameKind, Hello, Limits,
    MAX_CHUNKED_BYTES, OPERATION_BACKEND_INFO, OperationName, OperationRequest, OperationResult,
    Outcome, PROTOCOL_VERSION, RequestId, deserialize, serialize,
};
use octarium_transport::{connect_unix, read_token};
use octarium_wire::{
    OPERATION_REQUEST_CANCEL, WIRE_SCHEMA_VERSION, WirePath, WireRequestCancelRequest,
    WireWorkspaceDefinition, WireWorkspaceRegistered,
};

#[path = "support/binaries.rs"]
mod binaries;
#[path = "support/process.rs"]
mod support;
use support::TestDaemon;
#[path = "backend_events/close_ownership.rs"]
mod close_ownership;
#[path = "backend_events/permission_ownership.rs"]
mod permission_ownership;
#[path = "backend_events/recovery_ownership.rs"]
mod recovery_ownership;
#[path = "backend_events/request_identity.rs"]
mod request_identity;
#[path = "backend_events/session_commands.rs"]
mod session_commands;
#[path = "backend_events/settings_controls.rs"]
mod settings_controls;

fn identity() -> ClientIdentity {
    ClientIdentity {
        name: "octarium-backend-events-test".to_owned(),
        version: "0.0.0".to_owned(),
    }
}

fn start(socket: &Path, store: &Path) -> TestDaemon {
    start_with_environment(socket, store, &[])
}

fn start_with_environment(socket: &Path, store: &Path, environment: &[(&str, &str)]) -> TestDaemon {
    let mut command = Command::new(crate::binaries::daemon_binary());
    command
        .arg("--listen")
        .arg(socket)
        .env("OCTARIUM_UI_DATA_DIR", store)
        .env("OCTARIUM_SESSION_DIR", store.join("sessions"))
        .env("OCTARIUM_DAEMON_FIXTURE_AGENT", "1");
    for (name, value) in environment {
        command.env(name, value);
    }
    TestDaemon::spawn(command)
}

fn wait_until_accepting(socket: &Path, daemon: &mut TestDaemon) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = daemon.try_wait().expect("the daemon status") {
            let stderr = daemon.diagnostics();
            panic!("the daemon exited with {status}: {stderr}");
        }
        if connect_unix(socket).is_ok() {
            return;
        }
        assert!(Instant::now() < deadline, "the daemon did not accept lanes");
        thread::sleep(Duration::from_millis(10));
    }
}

fn wait<T: Clone>(handle: RequestHandle<T>) -> Result<T, BackendError> {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match handle.try_poll() {
            Ok(RequestPoll::Ready(result)) => return result,
            Ok(RequestPoll::Pending) => {}
            Err(error) if error.code == ErrorCode::Busy => {}
            Err(error) => return Err(error),
        }
        assert!(Instant::now() < deadline, "the backend did not answer");
        thread::sleep(Duration::from_millis(5));
    }
}

struct ObserverChurn {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl ObserverChurn {
    fn join(mut self) -> thread::Result<()> {
        self.stop();
        self.thread.take().expect("the observer thread").join()
    }

    fn stop(&self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
    }
}

impl Drop for ObserverChurn {
    fn drop(&mut self) {
        self.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn wait_observer<T: Clone>(
    handle: RequestHandle<T>,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<Option<T>, BackendError> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if stop.load(std::sync::atomic::Ordering::Acquire) {
            return Ok(None);
        }
        match handle.try_poll() {
            Ok(RequestPoll::Ready(result)) => return result.map(Some),
            Ok(RequestPoll::Pending) => {}
            Err(error) if error.code == ErrorCode::Busy => {}
            Err(error) => return Err(error),
        }
        if Instant::now() >= deadline {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "the observer request did not settle",
            ));
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn wait_session(
    backend: &octarium_api::BackendHandle,
    subscription: &mut SnapshotSubscription,
    session: &SessionKey,
    until: impl Fn(
        &octarium_domain::session::projection::ConversationSnapshot,
        &[octarium_domain::session::permission::PermissionRequest],
    ) -> bool,
) -> octarium_api::snapshots::SessionSnapshot {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match subscription.subscription.try_poll() {
            Ok(SubscriptionPoll::Empty) => {}
            Ok(SubscriptionPoll::ResyncRequired { .. }) => {
                // A resync barrier is not an event. Replace the lagged listener
                // with an authoritative snapshot captured at the next cursor,
                // validate that snapshot, then continue on the fresh listener.
                let fresh = backend
                    .snapshot_subscribe(
                        vec![octarium_api::identity::ResourceKey::Session(
                            session.clone(),
                        )],
                        None,
                    )
                    .expect("a fresh snapshot after a resync barrier");
                let initial = fresh
                    .snapshot
                    .sessions
                    .iter()
                    .find(|snapshot| snapshot.key == *session)
                    .filter(|snapshot| until(&snapshot.conversation, &snapshot.permissions))
                    .map(|snapshot| snapshot.as_ref().clone());
                *subscription = fresh;
                if let Some(snapshot) = initial {
                    return snapshot;
                }
            }
            Ok(SubscriptionPoll::Closed) => panic!("the backend subscription closed"),
            Ok(SubscriptionPoll::Event(event)) => match event.value {
                BackendEvent::SessionChanged(snapshot)
                    if snapshot.key == *session
                        && until(&snapshot.conversation, &snapshot.permissions) =>
                {
                    return snapshot.as_ref().clone();
                }
                _ => {}
            },
            Err(error) if error.code == ErrorCode::Busy => {}
            Err(error) => panic!("subscription polling failed: {error:?}"),
        }
        assert!(
            Instant::now() < deadline,
            "the session did not reach the expected state"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn timeline_has_text(
    conversation: &octarium_domain::session::projection::ConversationSnapshot,
    expected: &str,
) -> bool {
    conversation.timeline.iter().any(|item| {
        let message = match item {
            octarium_domain::session::conversation::TimelineItem::Message(message)
            | octarium_domain::session::conversation::TimelineItem::HistoryMessage(message) => message,
            _ => return false,
        };
        message.content_blocks().iter().any(
            |block| matches!(block, octarium_domain::session::message::ContentBlock::Text(text) if text == expected),
        )
    })
}

fn timeline_has_image(
    conversation: &octarium_domain::session::projection::ConversationSnapshot,
    expected_mime: &str,
    expected_data: &str,
) -> bool {
    conversation.timeline.iter().any(|item| {
        let message = match item {
            octarium_domain::session::conversation::TimelineItem::Message(message)
            | octarium_domain::session::conversation::TimelineItem::HistoryMessage(message) => {
                message
            }
            _ => return false,
        };
        message.content_blocks().iter().any(|block| {
            matches!(
                block,
                octarium_domain::session::message::ContentBlock::Image {
                    mime_type: Some(mime_type),
                    data: Some(data),
                } if mime_type == expected_mime && data == expected_data
            )
        })
    })
}

#[test]
fn backend_prompt_permission_and_cancel_use_the_real_daemon() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = directory.path().join("project");
    std::fs::create_dir_all(&root).expect("the workspace root");
    let root = root.canonicalize().expect("a canonical root");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);

    let control = ClientControl::connect_socket(&socket, identity().name, identity().version)
        .expect("the control client");
    control
        .register_project(&root, "Backend events", None)
        .expect("project registration");
    let WireWorkspaceRegistered { workspace } = control
        .register_workspace(WireWorkspaceDefinition {
            id: "ws-backend-events".into(),
            project: WirePath::new(root.to_str().expect("a UTF-8 root")).expect("a non-empty path"),
            name: "Backend events".into(),
            sessions: Vec::new(),
        })
        .expect("workspace registration");
    assert_eq!(workspace.workspace, "ws-backend-events");

    let remote = RemoteWorkspace::open(&socket, &root, identity()).expect("the remote workspace");
    let backend = remote.backend();
    let created = wait(
        backend
            .command(ApiCommand::CreateSessionInitialized {
                workspace: remote.key().clone(),
                initial: SessionInitialState {
                    agent: Some("fixture".into()),
                    name: Some("Events".into()),
                    ..Default::default()
                },
            })
            .expect("a create-session request"),
    )
    .expect("the session creation");
    let session = match created {
        CommandResult::SessionCreated(session) => session,
        other => panic!("expected SessionCreated, got {other:?}"),
    };

    let mut subscription = backend
        .snapshot_subscribe(
            vec![octarium_api::identity::ResourceKey::Workspace(
                remote.key().clone(),
            )],
            None,
        )
        .expect("a backend subscription");

    let attached = wait(
        backend
            .command(ApiCommand::EnsureSessionRuntime {
                session: session.clone(),
            })
            .expect("an ensure-runtime request"),
    )
    .expect("the runtime attachment");
    let lease = match attached {
        CommandResult::RuntimeAttached { lease } => lease,
        other => panic!("expected RuntimeAttached, got {other:?}"),
    };

    let prompt = wait(
        backend
            .command(ApiCommand::Prompt {
                session: session.clone(),
                text: "hello fixture".into(),
                mode: PromptMode::Prompt,
            })
            .expect("a prompt request"),
    )
    .expect("the prompt receipt");
    assert!(matches!(prompt, CommandResult::Delivered(_)));

    let snapshot = wait_session(
        &backend,
        &mut subscription,
        &session,
        |conversation, permissions| {
            permissions
                .iter()
                .any(|request| request.id == "fixture-permission")
                && format!("{:?}", conversation.timeline).contains("fixture response")
        },
    );
    assert_eq!(snapshot.generation, Some(lease.generation));

    // The guard is the explicit responding interest; without it the decision
    // below is not a legal presentation path.
    let _interest = backend
        .permission_consumer(remote.key())
        .expect("permission consumer interest");
    let decided = wait(
        backend
            .command(ApiCommand::DecidePermission {
                lease: lease.clone(),
                request: "fixture-permission".into(),
                decision: PermissionDecision::Select("allow".into()),
            })
            .expect("a permission decision"),
    )
    .expect("the permission receipt");
    assert!(matches!(decided, CommandResult::Applied { .. }));
    wait_session(&backend, &mut subscription, &session, |_, permissions| {
        permissions.is_empty()
    });

    // A second prompt is cancelled by its own observer-held request id.
    let cancelled = backend
        .command(ApiCommand::Prompt {
            session: session.clone(),
            text: "cancel me".into(),
            mode: PromptMode::Prompt,
        })
        .expect("a cancellable prompt");
    let id = cancelled.id().clone();
    // The fixture holds this prompt for a short deterministic window, so the
    // operation is admitted while this cancellation is addressed.
    thread::sleep(Duration::from_millis(50));
    let cancellation = backend.cancel(&id).expect("the cancellation request");
    assert!(
        matches!(
            cancellation,
            octarium_api::Cancellation::CancelledBeforeExecution
                | octarium_api::Cancellation::TooLate
                | octarium_api::Cancellation::OutcomeUncertain
                | octarium_api::Cancellation::AlreadyCompleted
        ),
        "the cancellation answer must be one of the neutral outcomes: {cancellation:?}"
    );
    drop(cancelled);

    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let outcome = wait(
            backend
                .query(Query::RequestOutcome {
                    request: id.clone(),
                })
                .expect("an outcome query"),
        )
        .expect("the retained outcome");
        match outcome {
            QueryResult::RequestOutcome(octarium_api::requests::RetainedOutcome::Pending(_)) => {}
            QueryResult::RequestOutcome(other) => {
                let rendered = format!("{other:?}");
                assert!(
                    rendered.contains("Cancelled")
                        || rendered.contains("Applied")
                        || rendered.contains("Delivered")
                        || rendered.contains("Expired")
                        || rendered.contains("Unknown"),
                    "unexpected retained outcome: {other:?}"
                );
                break;
            }
            other => panic!("expected a retained outcome, got {other:?}"),
        }
        assert!(
            Instant::now() < deadline,
            "the cancelled request never settled"
        );
        thread::sleep(Duration::from_millis(10));
    }

    let released = wait(
        backend
            .command(ApiCommand::ReleaseSession {
                lease: lease.clone(),
            })
            .expect("a session release"),
    )
    .expect("the release receipt");
    assert!(matches!(released, CommandResult::Released { .. }));

    // Closing this observer must not stop backend work: a fresh subscription
    // still reads the live session and revision.
    drop(subscription);
    let later = backend
        .snapshot_subscribe(Vec::new(), None)
        .expect("a later subscription");
    let _ = wait(
        backend
            .query(Query::Session {
                session: session.clone(),
            })
            .expect("a session query"),
    )
    .expect("the session snapshot");
    drop(later);
    let _ = released;

    // The cancelled prompt still finishes its fixture-delayed delivery; retire
    // only after the daemon reports no in-flight work for this workspace.
    thread::sleep(Duration::from_millis(500));
    remote.shutdown().expect("workspace retirement");
    let _ = daemon.kill();
    let _ = daemon.wait();
}

#[test]
fn backend_transports_large_session_events_and_query_results() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = directory.path().join("project");
    std::fs::create_dir_all(&root).expect("the workspace root");
    let root = root.canonicalize().expect("a canonical root");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);

    let control = ClientControl::connect_socket(&socket, identity().name, identity().version)
        .expect("the control client");
    control
        .register_project(&root, "Large payload", None)
        .expect("project registration");
    let WireWorkspaceRegistered { workspace } = control
        .register_workspace(WireWorkspaceDefinition {
            id: "ws-large-payload".into(),
            project: WirePath::new(root.to_str().expect("a UTF-8 root")).expect("a non-empty path"),
            name: "Large payload".into(),
            sessions: Vec::new(),
        })
        .expect("workspace registration");
    assert_eq!(workspace.workspace, "ws-large-payload");

    let remote = RemoteWorkspace::open(&socket, &root, identity()).expect("the remote workspace");
    let backend = remote.backend();
    let created = wait(
        backend
            .command(ApiCommand::CreateSessionInitialized {
                workspace: remote.key().clone(),
                initial: SessionInitialState {
                    agent: Some("fixture".into()),
                    name: Some("Large".into()),
                    ..Default::default()
                },
            })
            .expect("a create-session request"),
    )
    .expect("the session creation");
    let session = match created {
        CommandResult::SessionCreated(session) => session,
        other => panic!("expected SessionCreated, got {other:?}"),
    };
    let mut subscription = backend
        .snapshot_subscribe(
            vec![octarium_api::identity::ResourceKey::Workspace(
                remote.key().clone(),
            )],
            None,
        )
        .expect("a backend subscription");

    let observer = RemoteWorkspace::open(
        &socket,
        &root,
        ClientIdentity {
            name: "octarium-backend-events-observer".to_owned(),
            version: "0.0.0".to_owned(),
        },
    )
    .expect("the observer workspace");
    let observer_stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let observer_thread = {
        let observer_stop = observer_stop.clone();
        thread::spawn(move || {
            while !observer_stop.load(std::sync::atomic::Ordering::Acquire) {
                let request = loop {
                    if observer_stop.load(std::sync::atomic::Ordering::Acquire) {
                        observer.shutdown().expect("the observer retirement");
                        return;
                    }
                    match observer.backend().query(Query::Registry) {
                        Ok(request) => break request,
                        Err(error) if error.code == ErrorCode::Busy => {
                            thread::sleep(Duration::from_millis(10));
                        }
                        Err(error) => panic!("an observer registry request: {error:?}"),
                    }
                };
                let answer = match wait_observer(request, &observer_stop) {
                    Ok(Some(answer)) => answer,
                    Ok(None) => {
                        observer.shutdown().expect("the observer retirement");
                        return;
                    }
                    Err(error) if error.code == ErrorCode::Busy => {
                        thread::sleep(Duration::from_millis(10));
                        continue;
                    }
                    Err(error) => panic!("the observer registry answer: {error:?}"),
                };
                assert!(matches!(answer, QueryResult::Registry(_)));
                thread::sleep(Duration::from_millis(10));
            }
            observer.shutdown().expect("the observer retirement");
        })
    };
    let observer_churn = ObserverChurn {
        stop: observer_stop,
        thread: Some(observer_thread),
    };
    let attached = wait(
        backend
            .command(ApiCommand::EnsureSessionRuntime {
                session: session.clone(),
            })
            .expect("an ensure-runtime request"),
    )
    .expect("the runtime attachment");
    let lease = match attached {
        CommandResult::RuntimeAttached { lease } => lease,
        other => panic!("expected RuntimeAttached, got {other:?}"),
    };

    let _ = wait(
        backend
            .command(ApiCommand::Prompt {
                session: session.clone(),
                text: "fixture-large".into(),
                mode: PromptMode::Prompt,
            })
            .expect("a large prompt request"),
    )
    .expect("the prompt receipt");

    // Require a delivered event here: wait_session intentionally recovers via
    // fresh snapshots on resync, which could conceal a broken large-event path.
    let event_deadline = Instant::now() + Duration::from_secs(30);
    let expected_large_text = "fixture large response ".repeat(800_000);
    let snapshot = loop {
        match subscription.subscription.try_poll() {
            Ok(SubscriptionPoll::Event(event)) => {
                if let BackendEvent::SessionChanged(snapshot) = event.value
                    && snapshot.key == session
                    && timeline_has_text(&snapshot.conversation, &expected_large_text)
                {
                    break snapshot;
                }
            }
            Ok(SubscriptionPoll::Empty) => {}
            Err(error) if error.code == ErrorCode::Busy => {}
            other => panic!("expected a complete large session event, got {other:?}"),
        }
        assert!(
            Instant::now() < event_deadline,
            "the large event did not arrive"
        );
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(snapshot.generation, Some(lease.generation));
    let large_event = format!("{:?}", snapshot.conversation);
    assert!(
        large_event.len() > 35_511_094,
        "the chunked event should carry the complete conversation, got {} bytes",
        large_event.len()
    );

    let queried = wait(
        backend
            .query(Query::Session {
                session: session.clone(),
            })
            .expect("a session query"),
    )
    .expect("the session snapshot");
    let large_result = match queried {
        QueryResult::Session(snapshot) => format!("{:?}", snapshot.conversation),
        other => panic!("expected Session, got {other:?}"),
    };
    observer_churn.join().expect("the observer thread");
    assert!(
        large_result.len() > 35_511_094,
        "the chunked query result should be complete, got {} bytes",
        large_result.len()
    );

    let large_snapshot = backend
        .snapshot_subscribe(
            vec![octarium_api::identity::ResourceKey::Session(
                session.clone(),
            )],
            None,
        )
        .expect("a snapshot subscription after the large result");
    let snapshot_bytes = format!("{:?}", large_snapshot.snapshot);
    assert!(
        snapshot_bytes.len() > 35_511_094,
        "the chunked subscription snapshot should be complete, got {} bytes",
        snapshot_bytes.len()
    );
    drop(large_snapshot);

    // A >1 MiB inbound prompt crosses the same lane through chunked request
    // upload; an unrelated query immediately afterwards proves the upload did
    // not close or poison the connection.
    let inbound = "inbound chunked prompt "
        .repeat(60_000)
        .trim_end()
        .to_owned();
    assert!(inbound.len() > 1_000_000);
    let _ = wait(
        backend
            .command(ApiCommand::Prompt {
                session: session.clone(),
                text: inbound.clone(),
                mode: PromptMode::Prompt,
            })
            .expect("a large inbound prompt request"),
    )
    .expect("the large prompt receipt");
    let echoed = wait_session(&backend, &mut subscription, &session, |conversation, _| {
        timeline_has_text(conversation, &inbound)
    });
    assert!(
        timeline_has_text(&echoed.conversation, &inbound),
        "the complete large prompt must survive the chunked upload"
    );
    let after_upload = wait(
        backend
            .query(Query::Session {
                session: session.clone(),
            })
            .expect("a session query after a chunked upload"),
    )
    .expect("the session snapshot after a chunked upload");
    match after_upload {
        QueryResult::Session(snapshot) => assert!(
            timeline_has_text(&snapshot.conversation, &inbound),
            "the chunked prompt text must be read back unchanged"
        ),
        other => panic!("expected Session, got {other:?}"),
    }

    let image_data = "A".repeat(1_500_000);
    let image = octarium_domain::session::PromptImage {
        mime_type: "image/png".into(),
        data: image_data.clone().into(),
        display_name: Some("large.png".into()),
    };
    let _ = wait(
        backend
            .command(ApiCommand::PromptWithImages {
                session: session.clone(),
                text: "inbound image".into(),
                images: vec![image],
                mode: PromptMode::Prompt,
            })
            .expect("a large inbound image request"),
    )
    .expect("the large image receipt");
    let echoed_image = wait_session(&backend, &mut subscription, &session, |conversation, _| {
        timeline_has_image(conversation, "image/png", &image_data)
    });
    assert!(
        timeline_has_image(&echoed_image.conversation, "image/png", &image_data),
        "the complete large image must survive the chunked upload"
    );
    let after_image = wait(
        backend
            .query(Query::Session {
                session: session.clone(),
            })
            .expect("a session query after a chunked image upload"),
    )
    .expect("the session snapshot after a chunked image upload");
    match after_image {
        QueryResult::Session(snapshot) => assert!(
            timeline_has_image(&snapshot.conversation, "image/png", &image_data),
            "the chunked image bytes must be read back unchanged"
        ),
        other => panic!("expected Session, got {other:?}"),
    }

    // Initial session state is an ordinary request argument too; this one
    // exceeds the control-frame limit and must cross as a chunked upload.
    let initial_name = "initial ".repeat(150_000);
    assert!(initial_name.len() > 1_000_000);
    let initialized = wait(
        backend
            .command(ApiCommand::CreateSessionInitialized {
                workspace: remote.key().clone(),
                initial: SessionInitialState {
                    agent: Some("fixture".into()),
                    name: Some(initial_name.clone()),
                    ..Default::default()
                },
            })
            .expect("a large initial-state request"),
    )
    .expect("the large initial-state receipt");
    let initialized_session = match initialized {
        CommandResult::SessionCreated(session) => session,
        other => panic!("expected SessionCreated, got {other:?}"),
    };
    let initialized_snapshot = wait(
        backend
            .query(Query::Session {
                session: initialized_session.clone(),
            })
            .expect("the initialized session query"),
    )
    .expect("the initialized session snapshot");
    let name = match initialized_snapshot {
        QueryResult::Session(snapshot) => snapshot.summary.name,
        other => panic!("expected Session, got {other:?}"),
    };
    assert_eq!(name.as_deref(), Some(initial_name.trim_end()));

    drop(subscription);
    let released = wait(
        backend
            .command(ApiCommand::ReleaseSession {
                lease: lease.clone(),
            })
            .expect("a session release"),
    )
    .expect("the release receipt");
    assert!(matches!(released, CommandResult::Released { .. }));
    remote.shutdown().expect("workspace retirement");
    let _ = daemon.kill();
    let _ = daemon.wait();
}

#[test]
fn backend_reports_oversized_server_results_and_keeps_the_lane_usable() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = directory.path().join("project");
    std::fs::create_dir_all(&root).expect("the workspace root");
    let root = root.canonicalize().expect("a canonical root");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);

    let control = ClientControl::connect_socket(&socket, identity().name, identity().version)
        .expect("the control client");
    control
        .register_project(&root, "Oversized result", None)
        .expect("project registration");
    let WireWorkspaceRegistered { workspace } = control
        .register_workspace(WireWorkspaceDefinition {
            id: "ws-oversized-result".into(),
            project: WirePath::new(root.to_str().expect("a UTF-8 root")).expect("a non-empty path"),
            name: "Oversized result".into(),
            sessions: Vec::new(),
        })
        .expect("workspace registration");
    assert_eq!(workspace.workspace, "ws-oversized-result");

    let remote = RemoteWorkspace::open(&socket, &root, identity()).expect("the remote workspace");
    let backend = remote.backend();
    let created = wait(
        backend
            .command(ApiCommand::CreateSessionInitialized {
                workspace: remote.key().clone(),
                initial: SessionInitialState {
                    agent: Some("fixture".into()),
                    name: Some("Oversized".into()),
                    ..Default::default()
                },
            })
            .expect("a create-session request"),
    )
    .expect("the session creation");
    let session = match created {
        CommandResult::SessionCreated(session) => session,
        other => panic!("expected SessionCreated, got {other:?}"),
    };
    let attached = wait(
        backend
            .command(ApiCommand::EnsureSessionRuntime {
                session: session.clone(),
            })
            .expect("an ensure-runtime request"),
    )
    .expect("the runtime attachment");
    let lease = match attached {
        CommandResult::RuntimeAttached { lease } => lease,
        other => panic!("expected RuntimeAttached, got {other:?}"),
    };

    let prompted = wait(
        backend
            .command(ApiCommand::Prompt {
                session: session.clone(),
                text: "fixture-oversized".into(),
                mode: PromptMode::Prompt,
            })
            .expect("an oversized-result prompt"),
    )
    .expect("the prompt receipt");
    assert!(matches!(prompted, CommandResult::Delivered(_)));

    let deadline = Instant::now() + Duration::from_secs(60);
    let oversized = loop {
        match wait(
            backend
                .query(Query::Session {
                    session: session.clone(),
                })
                .expect("an oversized session query"),
        ) {
            Ok(QueryResult::Session(_)) => {}
            Ok(other) => panic!("expected Session or Oversized, got {other:?}"),
            Err(error) if error.code == ErrorCode::Oversized => break error,
            Err(error) => panic!("the oversized result was not typed: {error:?}"),
        }
        assert!(
            Instant::now() < deadline,
            "the oversized result never reached the object ceiling"
        );
        thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(
        oversized.code,
        ErrorCode::Oversized,
        "the server-side over-budget result must be typed: {oversized:?}"
    );

    // Reusing the same subscription ID must fail for the payload size both
    // times, never because the first undeliverable snapshot leaked its poller.
    let mut connection = Connection::open(
        connect_unix(&socket).expect("the raw daemon socket"),
        &raw_hello(&socket),
    )
    .expect("the raw handshake");
    let backend_id = connection.server().backend_id.clone();
    let epoch = connection.server().epoch;
    let acquisition = connection
        .request(
            RequestId::new(backend_id.clone(), epoch, 80_001),
            OperationName::new(octarium_wire::OPERATION_WORKSPACE_ACQUIRE)
                .expect("acquire operation"),
            serde_json::json!({ "schema": WIRE_SCHEMA_VERSION, "workspace": &workspace }),
        )
        .expect("raw workspace acquisition");
    match acquisition.outcome {
        Outcome::Completed { body } => assert!(matches!(
            serde_json::from_value::<octarium_wire::WireWorkspacePoll>(body)
                .expect("acquisition reply"),
            octarium_wire::WireWorkspacePoll::Ready { .. }
        )),
        other => panic!("expected workspace acquisition, got {other:?}"),
    }
    for sequence in [80_002, 80_003] {
        let refused = connection
            .request(
                RequestId::new(backend_id.clone(), epoch, sequence),
                OperationName::new(octarium_wire::OPERATION_SUBSCRIBE)
                    .expect("subscribe operation"),
                serde_json::json!({
                    "schema": WIRE_SCHEMA_VERSION,
                    "workspace": &workspace,
                    "subscription": 1,
                    "resources": [octarium_wire::WireSubscriptionResource::Session(
                        octarium_wire::WireSessionKey::from(&session)
                    )],
                }),
            )
            .expect("an oversized snapshot reply");
        match refused.outcome {
            Outcome::Failed { error } => assert_eq!(error.code, "oversized"),
            other => panic!("expected a typed oversized snapshot, got {other:?}"),
        }
    }
    drop(connection);

    let follow_up = wait(
        backend
            .query(Query::Registry)
            .expect("a follow-up registry query"),
    )
    .expect("the same lane must remain usable after an oversized result");
    assert!(matches!(follow_up, QueryResult::Registry(_)));

    let released = wait(
        backend
            .command(ApiCommand::ReleaseSession { lease })
            .expect("a session release"),
    )
    .expect("the release receipt");
    assert!(matches!(released, CommandResult::Released { .. }));
    remote.shutdown().expect("workspace retirement");
    let _ = daemon.kill();
    let _ = daemon.wait();
}

fn raw_hello(socket: &Path) -> Hello {
    Hello {
        version: PROTOCOL_VERSION,
        client: identity(),
        limits: Limits::default(),
        credential: Some(read_token(socket).expect("the daemon token")),
    }
}

fn receive_result_with_timeout(connection: &mut Connection, timeout: Duration) -> OperationResult {
    let deadline = Instant::now() + timeout;
    loop {
        let received = connection.receive_timeout(Duration::from_millis(100));
        let (header, payload) = match received {
            Ok(frame) => frame,
            Err(octarium_client::ConnectionError::Transport(
                octarium_transport::TransportError::Timeout,
            )) => {
                assert!(Instant::now() < deadline, "the daemon did not answer");
                continue;
            }
            Err(error) => panic!("a daemon frame: {error}"),
        };
        if header.kind == FrameKind::Result {
            return deserialize(&payload).expect("an operation result");
        }
        assert!(Instant::now() < deadline, "the daemon did not answer");
    }
}

fn receive_result(connection: &mut Connection) -> OperationResult {
    receive_result_with_timeout(connection, Duration::from_secs(10))
}

fn two_chunk_frames(target: ChunkTarget, transfer: u64, bytes: &[u8]) -> [ChunkFrame; 2] {
    let middle = bytes.len() / 2;
    assert!(middle > 0 && middle < bytes.len());
    [
        ChunkFrame {
            target: target.clone(),
            transfer,
            index: 0,
            total: 2,
            total_bytes: bytes.len() as u64,
            data: bytes[..middle].to_vec(),
        },
        ChunkFrame {
            target,
            transfer,
            index: 1,
            total: 2,
            total_bytes: bytes.len() as u64,
            data: bytes[middle..].to_vec(),
        },
    ]
}

#[test]
fn chunk_upload_errors_are_typed_and_leave_the_lane_usable() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);

    let connected = connect_unix(&socket).expect("the daemon socket");
    let mut connection = Connection::open(connected, &raw_hello(&socket)).expect("the handshake");
    let backend = connection.server().backend_id.clone();
    let epoch = connection.server().epoch;

    let oversized = RequestId::new(backend.clone(), epoch, 90_001);
    connection
        .send(
            FrameKind::Chunk,
            ChannelId::CONTROL,
            &ChunkFrame {
                target: ChunkTarget::Request(oversized.clone()),
                transfer: 90_001,
                index: 0,
                total: 2,
                total_bytes: MAX_CHUNKED_BYTES + 1,
                data: vec![0; 1],
            },
        )
        .expect("the oversized upload frame");
    let refused = receive_result(&mut connection);
    assert_eq!(refused.id, oversized);
    match refused.outcome {
        Outcome::Failed { error } => assert_eq!(error.code, "oversized"),
        other => panic!("expected a typed oversized failure, got {other:?}"),
    }

    let missing = RequestId::new(backend.clone(), epoch, 90_002);
    for (index, total, code) in [
        (1, 2, "invalid_input"),
        (0, 0, "invalid_input"),
        (2, 2, "invalid_input"),
    ] {
        connection
            .send(
                FrameKind::Chunk,
                ChannelId::CONTROL,
                &ChunkFrame {
                    target: ChunkTarget::Request(missing.clone()),
                    transfer: 90_002,
                    index,
                    total,
                    total_bytes: 4,
                    data: vec![0; 1],
                },
            )
            .expect("a malformed upload frame");
        let refused = receive_result(&mut connection);
        assert_eq!(refused.id, missing);
        match refused.outcome {
            Outcome::Failed { error } => assert_eq!(error.code, code),
            other => panic!("expected a typed malformed failure, got {other:?}"),
        }
    }

    let duplicate = RequestId::new(backend.clone(), epoch, 90_003);
    let first = ChunkFrame {
        target: ChunkTarget::Request(duplicate.clone()),
        transfer: 90_003,
        index: 0,
        total: 2,
        total_bytes: 4,
        data: vec![0; 2],
    };
    connection
        .send(FrameKind::Chunk, ChannelId::CONTROL, &first)
        .expect("the first upload frame");
    connection
        .send(FrameKind::Chunk, ChannelId::CONTROL, &first)
        .expect("the duplicate upload frame");
    let refused = receive_result(&mut connection);
    assert_eq!(refused.id, duplicate);
    match refused.outcome {
        Outcome::Failed { error } => assert_eq!(error.code, "invalid_input"),
        other => panic!("expected a typed duplicate failure, got {other:?}"),
    }

    let upload = RequestId::new(backend.clone(), epoch, 90_005);
    connection
        .send(
            FrameKind::Chunk,
            ChannelId::CONTROL,
            &ChunkFrame {
                target: ChunkTarget::Request(upload.clone()),
                transfer: 90_005,
                index: 0,
                total: 2,
                total_bytes: 4,
                data: vec![0; 2],
            },
        )
        .expect("the partial upload to cancel");
    let cancel = RequestId::new(backend.clone(), epoch, 90_006);
    let cancel_request = OperationRequest::new(
        cancel.clone(),
        OperationName::new(OPERATION_REQUEST_CANCEL).expect("a valid cancel operation"),
    )
    .with_arguments(
        serde_json::to_value(WireRequestCancelRequest {
            schema: WIRE_SCHEMA_VERSION,
            sequence: 90_005,
        })
        .expect("the cancel arguments"),
    );
    connection
        .send(FrameKind::Request, ChannelId::CONTROL, &cancel_request)
        .expect("the cancel request");
    let cancelled = receive_result(&mut connection);
    assert_eq!(cancelled.id, cancel);
    connection
        .send(
            FrameKind::Chunk,
            ChannelId::CONTROL,
            &ChunkFrame {
                target: ChunkTarget::Request(upload.clone()),
                transfer: 90_005,
                index: 1,
                total: 2,
                total_bytes: 4,
                data: vec![0; 2],
            },
        )
        .expect("the chunk after cancellation");
    let discarded = receive_result(&mut connection);
    assert_eq!(discarded.id, upload);
    match discarded.outcome {
        Outcome::Failed { error } => assert_eq!(error.code, "invalid_input"),
        other => panic!("expected the discarded upload to fail, got {other:?}"),
    }

    let frame_cancelled = RequestId::new(backend.clone(), epoch, 90_008);
    connection
        .send(
            FrameKind::Chunk,
            ChannelId::CONTROL,
            &ChunkFrame {
                target: ChunkTarget::Request(frame_cancelled.clone()),
                transfer: 90_008,
                index: 0,
                total: 2,
                total_bytes: 4,
                data: vec![0; 2],
            },
        )
        .expect("the partial upload cancelled by frame");
    connection
        .send(
            FrameKind::Cancel,
            ChannelId::CONTROL,
            &CancelRequest::new(frame_cancelled.clone()),
        )
        .expect("the cancel frame");
    connection
        .send(
            FrameKind::Chunk,
            ChannelId::CONTROL,
            &ChunkFrame {
                target: ChunkTarget::Request(frame_cancelled.clone()),
                transfer: 90_008,
                index: 1,
                total: 2,
                total_bytes: 4,
                data: vec![0; 2],
            },
        )
        .expect("the chunk after the cancel frame");
    let discarded = receive_result(&mut connection);
    assert_eq!(discarded.id, frame_cancelled);
    match discarded.outcome {
        Outcome::Failed { error } => assert_eq!(error.code, "invalid_input"),
        other => panic!("expected the frame-cancelled upload to fail, got {other:?}"),
    }

    let target = RequestId::new(backend.clone(), epoch, 90_009);
    let mismatched = RequestId::new(backend.clone(), epoch, 90_010);
    let mismatched_request = OperationRequest::new(
        mismatched,
        OperationName::new(OPERATION_BACKEND_INFO).expect("a valid operation name"),
    );
    let bytes = serialize(&mismatched_request).expect("the uploaded request bytes");
    connection
        .send(
            FrameKind::Chunk,
            ChannelId::CONTROL,
            &ChunkFrame {
                target: ChunkTarget::Request(target.clone()),
                transfer: 90_009,
                index: 0,
                total: 1,
                total_bytes: bytes.len() as u64,
                data: bytes,
            },
        )
        .expect("the mismatched upload");
    let refused = receive_result(&mut connection);
    assert_eq!(refused.id, target);
    match refused.outcome {
        Outcome::Failed { error } => assert_eq!(error.code, "invalid_input"),
        other => panic!("expected a mismatched upload failure, got {other:?}"),
    }

    let result_target = RequestId::new(backend.clone(), epoch, 90_011);
    connection
        .send(
            FrameKind::Chunk,
            ChannelId::CONTROL,
            &ChunkFrame {
                target: ChunkTarget::Result(result_target.clone()),
                transfer: 90_011,
                index: 0,
                total: 1,
                total_bytes: 0,
                data: Vec::new(),
            },
        )
        .expect("the result-target upload");
    let refused = receive_result(&mut connection);
    assert_eq!(refused.id, result_target);
    match refused.outcome {
        Outcome::Failed { error } => assert_eq!(error.code, "invalid_input"),
        other => panic!("expected a result-target upload failure, got {other:?}"),
    }

    // Two uploads interleave on the same authenticated lane: each target keeps
    // its own ordering and each operation still completes.
    let first_upload = RequestId::new(backend.clone(), epoch, 90_012);
    let second_upload = RequestId::new(backend.clone(), epoch, 90_013);
    let first_request = OperationRequest::new(
        first_upload.clone(),
        OperationName::new(OPERATION_BACKEND_INFO).expect("a valid operation name"),
    );
    let second_request = OperationRequest::new(
        second_upload.clone(),
        OperationName::new(OPERATION_BACKEND_INFO).expect("a valid operation name"),
    );
    let first_frames = two_chunk_frames(
        ChunkTarget::Request(first_upload.clone()),
        90_012,
        &serialize(&first_request).expect("the first request bytes"),
    );
    let second_frames = two_chunk_frames(
        ChunkTarget::Request(second_upload.clone()),
        90_013,
        &serialize(&second_request).expect("the second request bytes"),
    );
    for frame in [
        &first_frames[0],
        &second_frames[0],
        &first_frames[1],
        &second_frames[1],
    ] {
        connection
            .send(FrameKind::Chunk, ChannelId::CONTROL, frame)
            .expect("an interleaved upload frame");
    }
    let mut interleaved = [
        receive_result(&mut connection),
        receive_result(&mut connection),
    ];
    interleaved.sort_by_key(|result| result.id.sequence);
    assert_eq!(interleaved[0].id, first_upload);
    assert_eq!(interleaved[1].id, second_upload);
    for result in interleaved {
        assert!(
            matches!(result.outcome, Outcome::Completed { .. }),
            "both interleaved uploads must complete, got {:?}",
            result.outcome
        );
    }

    let query = RequestId::new(backend, epoch, 90_007);
    let request = OperationRequest::new(
        query.clone(),
        OperationName::new(OPERATION_BACKEND_INFO).expect("a valid operation name"),
    );
    connection
        .send(FrameKind::Request, ChannelId::CONTROL, &request)
        .expect("the follow-up operation");
    let answer = receive_result(&mut connection);
    assert_eq!(answer.id, query);
    assert!(
        matches!(answer.outcome, Outcome::Completed { .. }),
        "the lane must stay usable after chunk errors, got {:?}",
        answer.outcome
    );

    let _ = daemon.kill();
    let _ = daemon.wait();
}

#[test]
fn an_idle_partial_upload_expires_and_cleans_up() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);

    let connected = connect_unix(&socket).expect("the daemon socket");
    let mut connection = Connection::open(connected, &raw_hello(&socket)).expect("the handshake");
    let id = RequestId::new(
        connection.server().backend_id.clone(),
        connection.server().epoch,
        91_001,
    );
    connection
        .send(
            FrameKind::Chunk,
            ChannelId::CONTROL,
            &ChunkFrame {
                target: ChunkTarget::Request(id.clone()),
                transfer: 91_001,
                index: 0,
                total: 2,
                total_bytes: 8,
                data: vec![0; 4],
            },
        )
        .expect("the partial upload frame");

    let expired = receive_result_with_timeout(&mut connection, Duration::from_secs(40));
    assert_eq!(expired.id, id);
    match expired.outcome {
        Outcome::Failed { error } => assert_eq!(error.code, "deadline_exceeded"),
        other => panic!("expected an expiry failure, got {other:?}"),
    }

    let _ = daemon.kill();
    let _ = daemon.wait();
}

struct Fixture {
    daemon: TestDaemon,
    remote: RemoteWorkspace,
    session: SessionKey,
    lease: RuntimeLease,
    subscription: SnapshotSubscription,
}

fn open_fixture(directory: &Path, id: &str) -> Fixture {
    open_fixture_with_environment(directory, id, &[])
}

fn open_fixture_with_environment(
    directory: &Path,
    id: &str,
    environment: &[(&str, &str)],
) -> Fixture {
    let socket = directory.join("daemon.sock");
    let root = directory.join("project");
    std::fs::create_dir_all(&root).expect("the workspace root");
    let root = root.canonicalize().expect("a canonical root");
    let mut daemon = start_with_environment(&socket, directory, environment);
    wait_until_accepting(&socket, &mut daemon);
    let control = ClientControl::connect_socket(&socket, identity().name, identity().version)
        .expect("the control client");
    control
        .register_project(&root, "Backend events", None)
        .expect("project registration");
    let WireWorkspaceRegistered { workspace } = control
        .register_workspace(WireWorkspaceDefinition {
            id: id.into(),
            project: WirePath::new(root.to_str().expect("a UTF-8 root")).expect("a non-empty path"),
            name: "Backend events".into(),
            sessions: Vec::new(),
        })
        .expect("workspace registration");
    assert_eq!(workspace.workspace, id);
    let remote = RemoteWorkspace::open(&socket, &root, identity()).expect("the remote workspace");
    let backend = remote.backend();
    let created = wait(
        backend
            .command(ApiCommand::CreateSessionInitialized {
                workspace: remote.key().clone(),
                initial: SessionInitialState {
                    agent: Some("fixture".into()),
                    name: Some(id.into()),
                    ..Default::default()
                },
            })
            .expect("a create-session request"),
    )
    .expect("the session creation");
    let session = match created {
        CommandResult::SessionCreated(session) => session,
        other => panic!("expected SessionCreated, got {other:?}"),
    };
    let subscription = backend
        .snapshot_subscribe(Vec::new(), None)
        .expect("a backend subscription");
    let attached = wait(
        backend
            .command(ApiCommand::EnsureSessionRuntime {
                session: session.clone(),
            })
            .expect("an ensure-runtime request"),
    )
    .expect("the runtime attachment");
    let lease = match attached {
        CommandResult::RuntimeAttached { lease } => lease,
        other => panic!("expected RuntimeAttached, got {other:?}"),
    };
    Fixture {
        daemon,
        remote,
        session,
        lease,
        subscription,
    }
}

fn wait_until(mut condition: impl FnMut() -> bool, description: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {description}"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

fn fixture_target(session: &SessionKey) -> ObservationTarget {
    ObservationTarget {
        identity: ObservationIdentity {
            owner_session_uuid: session.session.0.clone(),
            provider_id: "fixture".into(),
            run_id: "fixture-run".into(),
            node_id: "fixture-child".into(),
        },
        epoch: "fixture-epoch".into(),
    }
}

fn fixture_prompt(backend: &octarium_api::BackendHandle, session: &SessionKey, text: &str) {
    wait(
        backend
            .command(ApiCommand::Prompt {
                session: session.clone(),
                text: text.into(),
                mode: PromptMode::Prompt,
            })
            .expect("a fixture prompt"),
    )
    .expect("the fixture prompt receipt");
}

#[test]
fn second_session_bootstrap_tracks_events_and_keeps_both_sessions_live() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let mut fixture = open_fixture(directory.path(), "ws-second-session");
    let backend = fixture.remote.backend();
    let created = wait(
        backend
            .command(ApiCommand::CreateSessionInitialized {
                workspace: fixture.remote.key().clone(),
                initial: SessionInitialState {
                    agent: Some("fixture".into()),
                    name: Some("Second session".into()),
                    ..Default::default()
                },
            })
            .expect("a second create-session request"),
    )
    .expect("the second session creation");
    let second = match created {
        CommandResult::SessionCreated(session) => session,
        other => panic!("expected SessionCreated, got {other:?}"),
    };
    assert_ne!(fixture.session, second);

    // Match the UI's refresh after consuming an event for the newly opened
    // page. A snapshot containing that page must carry at least this cursor.
    let mut observed = None;
    wait_until(
        || {
            match fixture.subscription.subscription.try_poll() {
                Ok(SubscriptionPoll::Event(event)) => {
                    if matches!(event.value, BackendEvent::SessionChanged(ref snapshot) if snapshot.key == second)
                    {
                        observed = Some(event.cursor);
                    }
                }
                Ok(SubscriptionPoll::Empty) => {}
                Ok(other) => panic!("unexpected second-session subscription state: {other:?}"),
                Err(error) if error.code == ErrorCode::Busy => {}
                Err(error) => panic!("second-session polling failed: {error:?}"),
            }
            observed.is_some()
        },
        "the second session event",
    );
    let observed = observed.unwrap();
    let bootstrap = || {
        let mut fresh = None;
        wait_until(
            || {
                match backend.snapshot_subscribe(Vec::new(), None) {
                    Ok(snapshot) => fresh = Some(snapshot),
                    Err(error) if error.code == ErrorCode::Busy => {}
                    Err(error) => panic!("second-session bootstrap failed: {error:?}"),
                }
                fresh.is_some()
            },
            "the second session bootstrap",
        );
        fresh.unwrap()
    };
    let mut fresh = bootstrap();
    assert_eq!(fresh.snapshot.cursor.service, observed.service);
    assert!(
        fresh.snapshot.cursor.revision >= observed.revision,
        "snapshot cursor regressed after second-session event: fresh={:?}, observed={observed:?}",
        fresh.snapshot.cursor,
    );
    for session in [&fixture.session, &second] {
        assert!(
            fresh
                .snapshot
                .sessions
                .iter()
                .any(|snapshot| snapshot.key == *session)
        );
    }
    let attached = wait(
        backend
            .command(ApiCommand::EnsureSessionRuntime {
                session: second.clone(),
            })
            .expect("a second ensure-runtime request"),
    )
    .expect("the second runtime attachment");
    assert!(matches!(attached, CommandResult::RuntimeAttached { .. }));

    for session in [&fixture.session, &second] {
        fixture_prompt(&backend, session, "fixture-live");
        wait_session(&backend, &mut fresh, session, |conversation, _| {
            conversation.phase == octarium_domain::session::conversation::ConversationPhase::Settled
                && timeline_has_text(conversation, "fixture response")
        });
    }

    // A replacement stream uses the same commit barrier and leaves both
    // sessions available to observers installed after the resnapshot.
    fixture.remote.resnapshot().expect("a full resnapshot");
    let replacement = bootstrap();
    assert!(replacement.snapshot.cursor.revision >= observed.revision);
    for session in [&fixture.session, &second] {
        let snapshot = replacement
            .snapshot
            .sessions
            .iter()
            .find(|snapshot| snapshot.key == *session)
            .expect("both sessions survive resnapshot");
        assert!(timeline_has_text(
            &snapshot.conversation,
            "fixture response"
        ));
    }
    fixture.remote.shutdown().expect("the workspace retirement");
    let _ = fixture.daemon.kill();
    let _ = fixture.daemon.wait();
}

#[test]
fn backend_correlates_fixture_subagent_inspection_and_steering() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let mut fixture = open_fixture(directory.path(), "ws-subagents");
    let backend = fixture.remote.backend();
    fixture_prompt(&backend, &fixture.session, "fixture-live");
    wait_session(
        &backend,
        &mut fixture.subscription,
        &fixture.session,
        |conversation, _| {
            conversation.subagent_observation.connected
                && conversation.phase
                    == octarium_domain::session::conversation::ConversationPhase::Settled
                && timeline_has_text(conversation, "fixture response")
        },
    );
    let target = fixture_target(&fixture.session);
    let SubagentInspectionRequest::Observation(inspect_request) = backend
        .new_subagent_inspection(SubagentInspectionTarget::Observation(target.clone()), 20)
        .expect("a typed inspection request");
    let inspect_id = inspect_request.request_id.clone();
    let dispatched = wait(
        backend
            .command(ApiCommand::InspectSubagentObservation {
                lease: fixture.lease.clone(),
                request: inspect_request.clone(),
            })
            .expect("an inspection command"),
    )
    .expect("the original inspection dispatch receipt");
    match dispatched {
        CommandResult::ObservationInspectionDispatched { request, .. } => {
            assert_eq!(request.request_id, inspect_id);
            assert_eq!(request.target, target);
        }
        other => panic!("expected an inspection dispatch, got {other:?}"),
    }
    wait_session(
        &backend,
        &mut fixture.subscription,
        &fixture.session,
        |conversation, _| {
            conversation
                .subagent_observation
                .inspections
                .iter()
                .any(|inspection| {
                    inspection.reply.request_id == inspect_id
                        && inspection.reply.task.as_deref() == Some("fixture child task")
                })
        },
    );

    let steer_request = backend
        .new_subagent_steering(target.clone(), "continue the fixture".into())
        .expect("a typed steering request");
    let steer_id = steer_request.request_id.clone();
    let steered = wait(
        backend
            .command(ApiCommand::SteerSubagentObservation {
                lease: fixture.lease.clone(),
                request: steer_request.clone(),
            })
            .expect("a steering command"),
    )
    .expect("the steering dispatch receipt");
    match steered {
        CommandResult::ChildSteeringDispatched { request, .. } => {
            assert_eq!(request.request_id, steer_id);
            assert_eq!(request.target, target);
        }
        other => panic!("expected a steering dispatch, got {other:?}"),
    }
    wait_session(
        &backend,
        &mut fixture.subscription,
        &fixture.session,
        |conversation, _| {
            conversation
                .subagent_observation
                .control_receipts
                .iter()
                .any(|receipt| {
                    receipt.request_id == steer_id && format!("{:?}", receipt.state) == "Delivered"
                })
        },
    );

    let released = fixture
        .remote
        .backend()
        .command(ApiCommand::ReleaseSession {
            lease: fixture.lease.clone(),
        })
        .expect("a session release");
    let _ = wait(released);
    fixture.remote.shutdown().expect("the workspace retirement");
    let _ = fixture.daemon.kill();
    let _ = fixture.daemon.wait();
}

#[test]
fn backend_wrong_correlation_does_not_settle_inspection_without_cancellation() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let mut fixture = open_fixture(directory.path(), "ws-wrong-correlation");
    let backend = fixture.remote.backend();
    fixture_prompt(&backend, &fixture.session, "fixture-wrong-correlation");
    wait_session(
        &backend,
        &mut fixture.subscription,
        &fixture.session,
        |conversation, _| {
            conversation.subagent_observation.connected
                && conversation.phase
                    == octarium_domain::session::conversation::ConversationPhase::Settled
                && timeline_has_text(conversation, "fixture response")
        },
    );

    let target = fixture_target(&fixture.session);
    let SubagentInspectionRequest::Observation(request) = backend
        .new_subagent_inspection(SubagentInspectionTarget::Observation(target), 20)
        .expect("a typed inspection request");
    let request_id = request.request_id.clone();
    let admission_deadline = Instant::now() + Duration::from_secs(10);
    let handle = loop {
        match backend.command(ApiCommand::InspectSubagentObservation {
            lease: fixture.lease.clone(),
            request: request.clone(),
        }) {
            Ok(handle) => break handle,
            Err(error) if error.code == ErrorCode::Busy && Instant::now() < admission_deadline => {
                // No handle exists yet, so this request was not admitted.
                thread::sleep(Duration::from_millis(20));
            }
            Err(error) => panic!("an inspection command: {error:?}"),
        }
    };
    // Poll the original admitted handle even if observing it is briefly Busy.
    // A terminal Busy is still a settlement failure: never submit a replacement
    // inspection to hide it. Wrong discovery receipts must not settle this one.
    for _ in 0..40 {
        match handle.try_poll() {
            Ok(RequestPoll::Pending) => {}
            Err(error) if error.code == ErrorCode::Busy => {}
            other => panic!("the wrong-correlation inspection settled early: {other:?}"),
        }
        thread::sleep(Duration::from_millis(10));
    }
    let no_content = backend
        .query(Query::Session {
            session: fixture.session.clone(),
        })
        .and_then(wait)
        .map(|result| match result {
            QueryResult::Session(snapshot) => !snapshot
                .conversation
                .subagent_observation
                .inspections
                .iter()
                .any(|inspection| inspection.reply.request_id == request_id),
            _ => false,
        })
        .expect("the session query");
    assert!(
        no_content,
        "wrong discovery must never deliver inspection content"
    );

    let _ = fixture.daemon.kill();
    let _ = fixture.daemon.wait();
}

#[test]
fn the_last_observer_release_keeps_the_daemon_runtime_and_exact_workspace() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let Fixture {
        mut daemon,
        remote,
        session,
        lease,
        mut subscription,
    } = open_fixture(directory.path(), "ws-last-observer");
    let backend = remote.backend();
    let service = backend.identity();
    fixture_prompt(&backend, &session, "fixture-live");
    wait_session(&backend, &mut subscription, &session, |conversation, _| {
        timeline_has_text(conversation, "fixture response")
    });
    let key = remote.key().clone();
    drop(subscription);
    drop(backend);
    remote.shutdown().expect("release the last observer");

    let socket = directory.path().join("daemon.sock");
    let replacement = RemoteWorkspace::open_key(&socket, key.clone(), identity())
        .expect("reconnect to the daemon-owned runtime");
    assert_eq!(replacement.key(), &key);
    assert_eq!(
        replacement.backend().identity(),
        service,
        "disconnect must not recompose the runtime"
    );
    let snapshot = wait(
        replacement
            .backend()
            .query(Query::Session {
                session: session.clone(),
            })
            .expect("the session query"),
    )
    .expect("the retained session");
    assert!(matches!(snapshot, QueryResult::Session(ref snapshot)
        if timeline_has_text(&snapshot.conversation, "fixture response")));
    wait(
        replacement
            .backend()
            .command(ApiCommand::ReleaseSession { lease })
            .expect("release the original lease"),
    )
    .expect("the original runtime lease remains valid");
    replacement.retire().expect("explicit retirement");
    let _ = daemon.kill();
    let _ = daemon.wait();
}

#[test]
fn a_second_client_observer_drop_does_not_stop_live_fixture_execution() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let mut fixture = open_fixture(directory.path(), "ws-observer-drop");
    let backend = fixture.remote.backend();
    fixture_prompt(&backend, &fixture.session, "hello fixture");
    wait_session(
        &backend,
        &mut fixture.subscription,
        &fixture.session,
        |_, permissions| {
            permissions
                .iter()
                .any(|permission| permission.id == "fixture-permission")
        },
    );

    let socket = directory.path().join("daemon.sock");
    let root = directory.path().join("project");
    let root = root.canonicalize().expect("a canonical root");
    let observer_identity = ClientIdentity {
        name: "octarium-backend-events-observer".into(),
        version: "0.0.0".into(),
    };
    let observer = RemoteWorkspace::open(&socket, &root, observer_identity)
        .expect("the distinct observer connection");
    let observer_backend = observer.backend();
    wait_until(
        || {
            observer_backend
                .query(Query::Session {
                    session: fixture.session.clone(),
                })
                .and_then(wait)
                .map(|result| match result {
                    QueryResult::Session(snapshot) => snapshot
                        .permissions
                        .iter()
                        .any(|permission| permission.id == "fixture-permission"),
                    _ => false,
                })
                .unwrap_or(false)
        },
        "the observer's permission snapshot",
    );
    // This is a distinct client connection, not a second subscription on the
    // first client. Dropping it must not cancel the execution owned by daemon.
    observer.shutdown().expect("the observer retirement");

    let _interest = backend
        .permission_consumer(fixture.remote.key())
        .expect("responding interest");
    let decided = wait(
        backend
            .command(ApiCommand::DecidePermission {
                lease: fixture.lease.clone(),
                request: "fixture-permission".into(),
                decision: PermissionDecision::Select("allow".into()),
            })
            .expect("a permission decision"),
    )
    .expect("the permission receipt");
    assert!(matches!(decided, CommandResult::Applied { .. }));
    wait_session(
        &backend,
        &mut fixture.subscription,
        &fixture.session,
        |conversation, permissions| {
            permissions.is_empty() && timeline_has_text(conversation, "fixture response")
        },
    );

    let released = wait(
        backend
            .command(ApiCommand::ReleaseSession {
                lease: fixture.lease.clone(),
            })
            .expect("a session release"),
    )
    .expect("the session release receipt");
    assert!(matches!(released, CommandResult::Released { .. }));
    fixture.remote.shutdown().expect("the workspace retirement");
    let _ = fixture.daemon.kill();
    let _ = fixture.daemon.wait();
}

fn wait_closed(subscription: &mut SnapshotSubscription) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match subscription.subscription.try_poll() {
            Ok(SubscriptionPoll::Closed) => return,
            Ok(SubscriptionPoll::Empty) | Ok(SubscriptionPoll::ResyncRequired { .. }) => {}
            Ok(SubscriptionPoll::Event(_)) => {}
            Err(error) if error.code == ErrorCode::Busy => {}
            Err(error) => panic!("subscription polling failed: {error:?}"),
        }
        assert!(
            Instant::now() < deadline,
            "the backend subscription did not wake on EOF"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn backend_eof_wakes_readers_with_a_typed_invalidation_and_unknown_outcome() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let mut fixture = open_fixture(directory.path(), "ws-eof");
    let backend = fixture.remote.backend();
    let prompt = backend
        .command(ApiCommand::Prompt {
            session: fixture.session.clone(),
            text: "fixture-slow".into(),
            mode: PromptMode::Prompt,
        })
        .expect("the slow prompt");
    thread::sleep(Duration::from_millis(50));
    let pid = fixture.daemon.id();
    assert_eq!(unsafe { libc::kill(pid as i32, libc::SIGKILL) }, 0);

    wait_closed(&mut fixture.subscription);
    let invalidation = fixture
        .remote
        .invalidation()
        .expect("the connection invalidation");
    assert_eq!(invalidation.reason, InvalidationReason::EndOfStream);
    let in_flight = match wait(prompt) {
        Ok(result) => panic!("the in-flight prompt unexpectedly completed: {result:?}"),
        Err(error) => error,
    };
    assert_eq!(in_flight.code, ErrorCode::UnknownOutcome);
    let late = backend
        .command(ApiCommand::Prompt {
            session: fixture.session.clone(),
            text: "fixture response".into(),
            mode: PromptMode::Prompt,
        })
        .expect("the command queue accepts a local handle");
    let late = match wait(late) {
        Ok(result) => panic!("a command after EOF must not be admitted: {result:?}"),
        Err(error) => error,
    };
    assert_eq!(late.code, ErrorCode::Closed);

    let _ = fixture.daemon.wait();
    let old_epoch = fixture.remote.bootstrap().service.epoch;
    let mut replacement_daemon = start(&directory.path().join("daemon.sock"), directory.path());
    wait_until_accepting(
        &directory.path().join("daemon.sock"),
        &mut replacement_daemon,
    );
    let replacement = fixture
        .remote
        .replacement()
        .expect("a fresh connection replaces invalidated read state");
    assert_eq!(replacement.key(), fixture.remote.key());
    assert_ne!(replacement.bootstrap().service.epoch, old_epoch);
    replacement
        .resnapshot()
        .expect("a fresh resnapshot on the replacement connection");
    let created = wait(
        replacement
            .backend()
            .command(ApiCommand::CreateSessionInitialized {
                workspace: replacement.key().clone(),
                initial: SessionInitialState {
                    agent: Some("fixture".into()),
                    name: Some("Replacement".into()),
                    ..Default::default()
                },
            })
            .expect("a replacement create-session request"),
    )
    .expect("the replacement session creation");
    let replacement_session = match created {
        CommandResult::SessionCreated(session) => session,
        other => panic!("expected SessionCreated, got {other:?}"),
    };
    let queried = replacement
        .backend()
        .query(Query::Session {
            session: replacement_session,
        })
        .and_then(wait)
        .expect("the replacement session snapshot");
    assert!(matches!(queried, QueryResult::Session(_)));
    replacement.shutdown().expect("the replacement retirement");
    let _ = replacement_daemon.kill();
    let _ = replacement_daemon.wait();
}

#[test]
fn slow_workspace_retirement_keeps_independent_acquisition_responsive() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let marker = directory.path().join("shutdown-started");
    let release = directory.path().join("shutdown-release");
    let hold = format!("{}|{}", marker.display(), release.display());
    let fixture = open_fixture_with_environment(
        directory.path(),
        "ws-retirement",
        &[("OCTARIUM_DAEMON_FIXTURE_SHUTDOWN_HOLD", hold.as_str())],
    );
    wait(
        fixture
            .remote
            .backend()
            .command(ApiCommand::ReleaseSession {
                lease: fixture.lease.clone(),
            })
            .expect("the session release"),
    )
    .expect("the session release receipt");

    let independent_root = directory.path().join("independent");
    std::fs::create_dir_all(&independent_root).expect("the independent root");
    let independent_root = independent_root.canonicalize().expect("a canonical root");
    let control = ClientControl::connect_socket(&socket, identity().name, identity().version)
        .expect("the control client");
    control
        .register_project(&independent_root, "Independent", None)
        .expect("the independent project");
    control
        .register_workspace(WireWorkspaceDefinition {
            id: "ws-independent".into(),
            project: WirePath::new(independent_root.to_str().expect("a UTF-8 independent root"))
                .expect("a non-empty path"),
            name: "Independent".into(),
            sessions: Vec::new(),
        })
        .expect("the independent workspace");

    let Fixture {
        daemon,
        remote,
        subscription: _subscription,
        ..
    } = fixture;
    let (done, finished) = std::sync::mpsc::channel();
    let retiring = std::thread::spawn(move || {
        let result = remote.retire();
        let _ = done.send(result);
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while !marker.exists() {
        if let Ok(result) = finished.try_recv() {
            panic!("retirement finished before the held worker shutdown: {result:?}");
        }
        assert!(
            Instant::now() < deadline,
            "the fixture host did not enter its held shutdown"
        );
        thread::sleep(Duration::from_millis(5));
    }

    let started = Instant::now();
    let independent = RemoteWorkspace::open(&socket, &independent_root, identity())
        .expect("an independent acquisition during retirement");
    let elapsed = started.elapsed();
    println!("independent acquisition completed in {elapsed:?} during held retirement");
    std::fs::write(&release, b"release").expect("release the held fixture shutdown");
    retiring.join().expect("the retirement thread");
    assert!(finished.recv().expect("the retirement result").is_ok());
    assert!(
        elapsed < Duration::from_millis(200),
        "independent acquisition stalled for {elapsed:?} behind workspace retirement"
    );
    independent.shutdown().expect("the independent retirement");
    let mut daemon = daemon;
    let _ = daemon.kill();
    let _ = daemon.wait();
}
