//! Real-daemon lifecycle coverage for the isolated socket API.
//!
//! Every test starts the actual `octarium-daemon` binary against a temporary
//! store, session root and workspace root. No test opens a provider session;
//! the fixture agents are the daemon's compiled-in registrations and are only
//! inspected through registry/query operations.
use std::{
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Barrier},
    thread,
    time::{Duration, Instant},
};

use octarium_api::{
    BackendError, Command as ApiCommand, CommandResult, ErrorCode, Query, QueryResult,
    RequestHandle, RequestPoll,
    commands::{PromptMode, SessionInitialState},
};
use octarium_client::{
    ClientControl, Connection, LocalDaemon, RemoteError, RemoteSubscription, RemoteWorkspace,
    SubscriptionFrame, hello_for_socket,
};
use octarium_domain::session::permission::PermissionDecision;
use octarium_protocol::{
    BackendInfo, ChannelId, ClientIdentity, Epoch, ErrorBody, FrameKind, OPERATION_BACKEND_INFO,
    OperationName, OperationRequest, Outcome, RequestId,
};
use octarium_transport::{UnixTransport, connect_unix};
use octarium_wire::{
    OPERATION_QUERY, OPERATION_REGISTRY_REGISTER_WORKSPACE, OPERATION_REQUEST_CANCEL,
    OPERATION_REQUEST_OUTCOME, OPERATION_WORKSPACE_ACQUIRE, WireCancellation, WirePath,
    WireQueryResult, WireRetainedOutcome, WireSubscriptionEventBody, WireSubscriptionResource,
    WireWorkspaceDefinition, WireWorkspaceKey, WireWorkspacePoll,
};

#[path = "support/binaries.rs"]
mod binaries;
#[path = "support/process.rs"]
mod support;
use support::{SpawnedDaemonGuard, TestDaemon};

fn start(socket: &Path, store: &Path) -> TestDaemon {
    let mut command = Command::new(crate::binaries::daemon_binary());
    command
        .arg("--listen")
        .arg(socket)
        .env("OCTARIUM_UI_DATA_DIR", store)
        .env("OCTARIUM_SESSION_DIR", store.join("sessions"));
    TestDaemon::spawn(command)
}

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

fn stop(mut daemon: TestDaemon) -> String {
    let _ = daemon.kill();
    let _ = daemon.wait();
    daemon.diagnostics()
}

fn connect_control(socket: &Path) -> ClientControl {
    ClientControl::connect_socket(socket, "octarium-lifecycle-test", "0.0.0")
        .expect("a control connection")
}

fn wait_backend<T: Clone>(handle: RequestHandle<T>) -> Result<T, BackendError> {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match handle.try_poll() {
            // Observation contention does not settle or replace the admitted
            // request. Continue polling its original completion, never replay.
            Err(error) if error.code == ErrorCode::Busy => {}
            Err(error) => return Err(error),
            Ok(RequestPoll::Pending) => {}
            Ok(RequestPoll::Ready(result)) => return result,
        }
        assert!(
            Instant::now() < deadline,
            "the backend request did not settle"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn make_root(directory: &tempfile::TempDir, name: &str) -> PathBuf {
    let root = directory.path().join(name);
    std::fs::create_dir_all(&root).expect("the workspace root");
    root.canonicalize().expect("a canonical workspace root")
}

fn register(control: &ClientControl, root: &Path, id: &str) -> WireWorkspaceKey {
    control
        .register_project(root, "Lifecycle", None)
        .expect("project registration");
    control
        .register_workspace(WireWorkspaceDefinition {
            id: id.to_owned(),
            project: WirePath::from_path(root).expect("a wire path"),
            name: "Lifecycle".to_owned(),
            sessions: Vec::new(),
        })
        .expect("workspace registration")
        .workspace
}

fn raw(socket: &Path) -> Connection {
    raw_with_timeout(socket, None, None)
}

fn raw_with_timeout(
    socket: &Path,
    read_timeout: Option<Duration>,
    write_timeout: Option<Duration>,
) -> Connection {
    let stream = UnixStream::connect(socket).expect("the daemon socket");
    stream
        .set_read_timeout(read_timeout)
        .expect("the raw read timeout");
    stream
        .set_write_timeout(write_timeout)
        .expect("the raw write timeout");
    Connection::open(
        UnixTransport::from_stream(stream),
        &hello_for_socket(socket, "octarium-lifecycle-raw", "0.0.0").expect("the daemon token"),
    )
    .expect("the raw handshake")
}

fn request_id(connection: &Connection, sequence: u64) -> RequestId {
    RequestId::new(
        connection.server().backend_id.clone(),
        connection.server().epoch,
        sequence,
    )
}

fn acquire_raw(connection: &mut Connection, sequence: u64, workspace: &WireWorkspaceKey) {
    let polled: WireWorkspacePoll = completed(
        connection
            .request(
                request_id(connection, sequence),
                OperationName::new(OPERATION_WORKSPACE_ACQUIRE).expect("the operation name"),
                serde_json::json!({
                    "schema": octarium_wire::WIRE_SCHEMA_VERSION,
                    "workspace": workspace,
                }),
            )
            .expect("the raw workspace acquisition")
            .outcome,
    );
    assert!(
        matches!(polled, WireWorkspacePoll::Ready { .. }),
        "a composed workspace must be ready immediately, got {polled:?}"
    );
}

fn completed<T: serde::de::DeserializeOwned>(outcome: Outcome) -> T {
    match outcome {
        Outcome::Completed { body } => serde_json::from_value(body).expect("the result body"),
        other => panic!("expected a completed operation, got {other:?}"),
    }
}

fn failed(outcome: Outcome) -> ErrorBody {
    match outcome {
        Outcome::Failed { error } => error,
        other => panic!("expected a failed operation, got {other:?}"),
    }
}

fn query_agents(control: &ClientControl, workspace: &WireWorkspaceKey) -> WireQueryResult {
    control
        .client()
        .call(
            OPERATION_QUERY,
            serde_json::json!({
                "schema": octarium_wire::WIRE_SCHEMA_VERSION,
                "workspace": workspace,
                "query": { "kind": "agents" },
            }),
        )
        .expect("the agents query")
}

fn wait_for_event(
    subscription: &RemoteSubscription,
    deadline: Instant,
) -> Option<SubscriptionFrame> {
    loop {
        if let Some(frame) = subscription.try_next() {
            return Some(frame);
        }
        if Instant::now() >= deadline {
            return None;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn malformed_workspace_definition_is_refused_without_panicking_the_daemon() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = make_root(&directory, "project");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);
    let control = connect_control(&socket);
    control
        .register_project(&root, "Lifecycle", None)
        .expect("project registration");

    let cases = [
        serde_json::json!({
            "schema": octarium_wire::WIRE_SCHEMA_VERSION,
            "definition": {
                "id": "two words",
                "project": root.to_string_lossy(),
                "name": "Bad",
                "sessions": [],
            },
        }),
        serde_json::json!({
            "schema": octarium_wire::WIRE_SCHEMA_VERSION,
            "definition": {
                "id": "ws-good",
                "project": root.join("..").join("project").to_string_lossy(),
                "name": "Bad",
                "sessions": [],
            },
        }),
    ];
    for arguments in cases {
        let error = control
            .client()
            .call::<serde_json::Value>(OPERATION_REGISTRY_REGISTER_WORKSPACE, arguments)
            .expect_err("a malformed definition must be refused");
        match error {
            RemoteError::Operation(error) => {
                assert_eq!(error.code, ErrorCode::InvalidInput, "{error:?}");
            }
            other => panic!("expected an operation failure, got {other:?}"),
        }
    }

    // The daemon must still answer on the same and on new connections.
    assert!(
        !control
            .registry()
            .expect("the registry query")
            .projects
            .is_empty()
    );
    let other = make_root(&directory, "other-project");
    control
        .register_project(&other, "Other", None)
        .expect("a later project registration");
    let second = connect_control(&socket);
    assert!(
        second
            .registry()
            .expect("the second registry query")
            .projects
            .iter()
            .any(|project| project.id.as_path() == other.as_path())
    );

    let stderr = stop(daemon);
    assert!(
        !stderr.contains("panicked at"),
        "the daemon panicked while refusing a malformed definition: {stderr}"
    );
}

#[test]
fn backend_info_and_bootstrap_describe_the_same_served_capabilities() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);
    let control = connect_control(&socket);

    let mut connection = raw(&socket);
    let info: BackendInfo = completed(
        connection
            .request(
                request_id(&connection, 1),
                OperationName::new(OPERATION_BACKEND_INFO).expect("the operation name"),
                serde_json::json!({}),
            )
            .expect("the backend.info result")
            .outcome,
    );
    let served = &control.bootstrap().capabilities;
    assert_eq!(info.capabilities.sessions, served.sessions);
    assert_eq!(info.capabilities.settings, served.settings);
    assert_eq!(info.capabilities.extensions, served.extensions);
    assert_eq!(info.capabilities.files, served.files);
    assert_eq!(info.capabilities.file_save, served.file_save);
    assert_eq!(
        info.capabilities.workspace_registry,
        served.workspace_registry
    );
    assert_eq!(
        u64::from(info.capabilities.request_capacity),
        served.request_capacity
    );
    assert_eq!(
        u64::from(info.capabilities.subscription_capacity),
        served.subscription_capacity
    );
    assert!(
        info.capabilities.sessions && info.capabilities.settings && info.capabilities.extensions,
        "the completed wire catalog claims the operations it actually serves"
    );
    assert!(info.capabilities.files);
    assert!(
        served.queries.iter().any(|name| name == "session"),
        "the completed catalog advertises session queries"
    );
    assert!(
        served.commands.iter().any(|name| name == "prompt"),
        "the completed catalog advertises prompt commands"
    );
    drop(daemon.kill());
    let _ = daemon.wait();
}

#[test]
fn concurrent_first_acquisition_shares_the_composed_workspace_scope() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = make_root(&directory, "project");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);
    let setup = connect_control(&socket);
    let workspace = register(&setup, &root, "ws-concurrent");
    let barrier = Arc::new(Barrier::new(2));

    let mut acquirers = Vec::new();
    for _ in 0..2 {
        let socket = socket.clone();
        let workspace = workspace.clone();
        let barrier = barrier.clone();
        acquirers.push(thread::spawn(move || {
            barrier.wait();
            let control = connect_control(&socket);
            control
                .acquire_workspace(&workspace)
                .expect("a concurrent acquisition");
            control
        }));
    }
    let first = acquirers.remove(0).join().expect("the first acquirer");
    let second = acquirers.remove(0).join().expect("the second acquirer");

    first
        .retire_workspace(&workspace)
        .expect("the first release");
    let agents = query_agents(&second, &workspace);
    assert!(matches!(agents, WireQueryResult::Agents(_)));
    second
        .retire_workspace(&workspace)
        .expect("the last release");
    drop(daemon.kill());
    let _ = daemon.wait();
}

#[test]
fn cancellation_and_retained_outcomes_are_typed_and_do_not_guess() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = make_root(&directory, "project");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);
    let control = connect_control(&socket);
    let workspace = register(&control, &root, "ws-retained");
    control
        .acquire_workspace(&workspace)
        .expect("the workspace acquisition");

    let unknown = control.cancel(900_001).expect("the cancel reply");
    assert_eq!(unknown.cancellation, WireCancellation::OutcomeUncertain);
    assert_eq!(
        control
            .request_outcome(900_001)
            .expect("the unknown outcome"),
        WireRetainedOutcome::Expired
    );

    let mut connection = raw(&socket);
    acquire_raw(&mut connection, 40, &workspace);
    let query: WireQueryResult = completed(
        connection
            .request(
                request_id(&connection, 41),
                OperationName::new(OPERATION_QUERY).expect("the operation name"),
                serde_json::json!({
                    "schema": octarium_wire::WIRE_SCHEMA_VERSION,
                    "workspace": workspace,
                    "query": { "kind": "agents" },
                }),
            )
            .expect("the agents query")
            .outcome,
    );
    assert!(matches!(query, WireQueryResult::Agents(_)));

    let retained: WireRetainedOutcome = completed(
        connection
            .request(
                request_id(&connection, 42),
                OperationName::new(OPERATION_REQUEST_OUTCOME).expect("the operation name"),
                serde_json::json!({
                    "schema": octarium_wire::WIRE_SCHEMA_VERSION,
                    "sequence": 41,
                }),
            )
            .expect("the retained outcome")
            .outcome,
    );
    match retained {
        WireRetainedOutcome::Query { result } => match result {
            octarium_wire::WireQueryOutcome::Completed { body } => {
                assert!(matches!(*body, WireQueryResult::Agents(_)));
            }
            other => panic!("expected a completed query outcome, got {other:?}"),
        },
        other => panic!("expected a retained query, got {other:?}"),
    }

    let cancel: octarium_wire::WireCancelReply = completed(
        connection
            .request(
                request_id(&connection, 43),
                OperationName::new(OPERATION_REQUEST_CANCEL).expect("the operation name"),
                serde_json::json!({
                    "schema": octarium_wire::WIRE_SCHEMA_VERSION,
                    "sequence": 41,
                }),
            )
            .expect("the cancel reply")
            .outcome,
    );
    assert_eq!(cancel.cancellation, WireCancellation::AlreadyCompleted);
    drop(daemon.kill());
    let _ = daemon.wait();
}

#[test]
fn stale_epoch_and_schema_mismatch_are_refused_before_execution() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = make_root(&directory, "project");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);
    let control = connect_control(&socket);
    let workspace = register(&control, &root, "ws-epoch");
    control
        .acquire_workspace(&workspace)
        .expect("the workspace acquisition");

    let mut connection = raw(&socket);
    let stale = RequestId::new(
        connection.server().backend_id.clone(),
        Epoch(connection.server().epoch.0.wrapping_add(1)),
        7,
    );
    let error = failed(
        connection
            .request(
                stale,
                OperationName::new(OPERATION_BACKEND_INFO).expect("the operation name"),
                serde_json::json!({}),
            )
            .expect("the stale result")
            .outcome,
    );
    assert_eq!(error.code, "stale_epoch");

    let served: BackendInfo = completed(
        connection
            .request(
                request_id(&connection, 7),
                OperationName::new(OPERATION_BACKEND_INFO).expect("the operation name"),
                serde_json::json!({}),
            )
            .expect("the current result")
            .outcome,
    );
    assert_eq!(served.backend_id, connection.server().backend_id);

    let error = control
        .client()
        .call::<serde_json::Value>(
            OPERATION_QUERY,
            serde_json::json!({
                "schema": 999,
                "workspace": workspace,
                "query": { "kind": "agents" },
            }),
        )
        .expect_err("a mismatched schema must be refused");
    match error {
        RemoteError::Operation(error) => assert_eq!(error.code, ErrorCode::Unsupported),
        other => panic!("expected an operation failure, got {other:?}"),
    }
    assert!(matches!(
        query_agents(&control, &workspace),
        WireQueryResult::Agents(_)
    ));
    drop(daemon.kill());
    let _ = daemon.wait();
}

#[test]
fn permission_interests_release_on_request_and_connection_close() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = make_root(&directory, "project");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);
    let control = connect_control(&socket);
    let workspace = register(&control, &root, "ws-permission");
    control
        .acquire_workspace(&workspace)
        .expect("the workspace acquisition");

    let lease = control
        .acquire_permission(&workspace)
        .expect("a permission interest");
    let grant = lease.grant().grant;
    assert!(grant > 0);
    assert_eq!(lease.release().expect("the explicit release").grant, grant);
    let again = control
        .acquire_permission(&workspace)
        .expect("a second interest after release");
    drop(again);
    let second = connect_control(&socket);
    second
        .acquire_workspace(&workspace)
        .expect("the second connection's workspace lease");
    let _second_lease = second
        .acquire_permission(&workspace)
        .expect("an interest after the first connection closed");
    drop(second);

    // Dropping a connection releases its workspace lease and grants; a fresh
    // connection can still acquire the composed backend explicitly.
    let third = connect_control(&socket);
    third
        .acquire_workspace(&workspace)
        .expect("the third connection's workspace lease");
    let _third_lease = third
        .acquire_permission(&workspace)
        .expect("an interest after every prior connection closed");
    assert!(matches!(
        query_agents(&third, &workspace),
        WireQueryResult::Agents(_)
    ));
    third
        .retire_workspace(&workspace)
        .expect("the workspace release");
    drop(daemon.kill());
    let _ = daemon.wait();
}

#[test]
fn workspace_leases_are_scoped_to_the_acquiring_connection() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = make_root(&directory, "project");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);
    let first = connect_control(&socket);
    let workspace = register(&first, &root, "ws-lease");
    first
        .acquire_workspace(&workspace)
        .expect("the first connection's lease");

    let second = connect_control(&socket);
    let denied = second
        .client()
        .call::<WireQueryResult>(
            OPERATION_QUERY,
            serde_json::json!({
                "schema": octarium_wire::WIRE_SCHEMA_VERSION,
                "workspace": workspace,
                "query": { "kind": "agents" },
            }),
        )
        .expect_err("an unleased connection must be refused");
    match denied {
        RemoteError::Operation(error) => {
            assert_eq!(error.code, ErrorCode::Denied);
            assert!(error.detail.contains("not leased to this connection"));
        }
        other => panic!("expected a denied operation, got {other:?}"),
    }

    second
        .acquire_workspace(&workspace)
        .expect("the second connection's explicit lease");
    first
        .retire_workspace(&workspace)
        .expect("releasing only the first connection's lease");
    assert!(matches!(
        query_agents(&second, &workspace),
        WireQueryResult::Agents(_)
    ));
    second
        .retire_workspace(&workspace)
        .expect("the last lease release");
    drop(daemon.kill());
    let _ = daemon.wait();
}

#[test]
fn a_subscription_only_receives_the_resources_it_requested() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = make_root(&directory, "project");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);
    let control = connect_control(&socket);
    let workspace = register(&control, &root, "ws-resource-filter");
    control
        .acquire_workspace(&workspace)
        .expect("the workspace acquisition");
    let (reply, subscription) = control
        .subscribe(&workspace, Vec::new())
        .expect("a snapshot-only subscription");
    assert!(matches!(
        reply.result,
        octarium_wire::WireSubscribeResult::Snapshot { .. }
    ));

    let later = make_root(&directory, "unrequested-project");
    control
        .register_project(&later, "Unrequested", None)
        .expect("a registry change that was not requested");
    assert!(
        wait_for_event(&subscription, Instant::now() + Duration::from_millis(300)).is_none(),
        "a subscription with no resources must not receive registry events"
    );
    drop(daemon.kill());
    let _ = daemon.wait();
}

#[test]
fn a_subscription_streams_a_snapshot_then_interleaved_events_without_dropping_replies() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = make_root(&directory, "project");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);
    let control = connect_control(&socket);
    let workspace = register(&control, &root, "ws-subscription");
    control
        .acquire_workspace(&workspace)
        .expect("the workspace acquisition");
    let (reply, subscription) = control
        .subscribe(&workspace, vec![WireSubscriptionResource::Registry])
        .expect("the subscription");
    let snapshot = match reply.result {
        octarium_wire::WireSubscribeResult::Snapshot { snapshot } => snapshot,
        other => panic!("expected a snapshot, got {other:?}"),
    };
    let snapshot_revision = snapshot.revision;

    let later = make_root(&directory, "later-project");
    control
        .register_project(&later, "Later", None)
        .expect("the interleaved project registration");
    // A normal request issued while events are in flight must still correlate.
    let registry = control.registry().expect("the interleaved registry query");
    assert!(
        registry
            .projects
            .iter()
            .any(|project| project.id.as_path() == later.as_path())
    );

    let frame = wait_for_event(&subscription, Instant::now() + Duration::from_secs(10))
        .expect("a registry event");
    match frame {
        SubscriptionFrame::Event(event) => {
            assert!(event.revision > snapshot_revision);
            assert_eq!(event.subscription, subscription.id());
            match event.event {
                WireSubscriptionEventBody::RegistryChanged { registry } => assert!(
                    registry
                        .projects
                        .iter()
                        .any(|project| project.id.as_path() == later.as_path())
                ),
                other => panic!("expected a registry change, got {other:?}"),
            }
        }
        other => panic!("expected an event, got {other:?}"),
    }

    // A consumer that does not drain is bounded and learns it must resync.
    for index in 0..80 {
        use octarium_wire::OPERATION_COMMAND;
        let _: octarium_wire::WireCommandResult = control
            .client()
            .call(
                OPERATION_COMMAND,
                serde_json::json!({
                    "schema": octarium_wire::WIRE_SCHEMA_VERSION,
                    "workspace": workspace,
                    "command": {
                        "kind": "update_project",
                        "project": {
                            "id": root.to_string_lossy(),
                            "display_name": format!("Lifecycle {index}"),
                        },
                    },
                }),
            )
            .expect("a registry change without a new project");
    }
    let mut saw_resync = false;
    let deadline = Instant::now() + Duration::from_secs(10);
    while let Some(frame) = wait_for_event(&subscription, deadline) {
        if matches!(frame, SubscriptionFrame::Resync(_)) {
            saw_resync = true;
            break;
        }
    }
    assert!(saw_resync, "an overflowing consumer must receive a resync");
    drop(daemon.kill());
    let _ = daemon.wait();
}

#[test]
fn disconnect_releases_connection_grants_but_keeps_the_daemon_serving() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = make_root(&directory, "project");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);
    let first = connect_control(&socket);
    let workspace = register(&first, &root, "ws-disconnect");
    first
        .acquire_workspace(&workspace)
        .expect("the workspace acquisition");
    let _lease = first
        .acquire_permission(&workspace)
        .expect("the permission interest");
    drop(first);

    let second = connect_control(&socket);
    // The disconnected connection's lease is gone even though its workspace
    // was still composed; the next connection must acquire it explicitly.
    second
        .acquire_workspace(&workspace)
        .expect("the workspace after the previous lease was released");
    assert!(matches!(
        query_agents(&second, &workspace),
        WireQueryResult::Agents(_)
    ));
    second
        .retire_workspace(&workspace)
        .expect("the last retained release");
    drop(daemon.kill());
    let _ = daemon.wait();
}

#[test]
fn a_restarted_daemon_closes_the_old_epoch_and_serves_a_fresh_client() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = make_root(&directory, "project");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);
    let control = connect_control(&socket);
    let workspace = register(&control, &root, "ws-restart");
    control
        .acquire_workspace(&workspace)
        .expect("the first epoch's acquisition");
    let first_epoch = control.client().server().epoch;
    assert!(matches!(
        query_agents(&control, &workspace),
        WireQueryResult::Agents(_)
    ));

    let stderr = stop(daemon);
    assert!(!stderr.contains("panicked"), "the daemon stderr: {stderr}");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match control.client().call::<WireQueryResult>(
            OPERATION_QUERY,
            serde_json::json!({
                "schema": octarium_wire::WIRE_SCHEMA_VERSION,
                "workspace": workspace,
                "query": { "kind": "agents" },
            }),
        ) {
            Err(RemoteError::Closed(reason)) => {
                assert!(!reason.is_empty());
                break;
            }
            Err(error) => panic!("expected a closed client, got {error:?}"),
            Ok(_) => assert!(
                Instant::now() < deadline,
                "the old client still answered after its daemon stopped"
            ),
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(matches!(
        control.client().call::<WireQueryResult>(
            OPERATION_QUERY,
            serde_json::json!({
                "schema": octarium_wire::WIRE_SCHEMA_VERSION,
                "workspace": workspace,
                "query": { "kind": "agents" },
            }),
        ),
        Err(RemoteError::Closed(_))
    ));

    let mut restarted = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut restarted);
    let fresh = connect_control(&socket);
    assert_ne!(fresh.client().server().epoch, first_epoch);
    fresh
        .acquire_workspace(&workspace)
        .expect("the restarted daemon's workspace acquisition");
    assert!(matches!(
        query_agents(&fresh, &workspace),
        WireQueryResult::Agents(_)
    ));
    drop(restarted.kill());
    let _ = restarted.wait();
}

#[test]
fn a_nonreading_peer_cannot_pin_the_daemon_or_its_other_connections() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = make_root(&directory, "project");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);
    let setup = connect_control(&socket);
    let workspace = register(&setup, &root, "ws-slow-reader");
    setup
        .acquire_workspace(&workspace)
        .expect("the workspace acquisition");

    let mut flood = raw_with_timeout(&socket, None, Some(Duration::from_millis(100)));
    for sequence in 1..=2_000 {
        let request = OperationRequest::new(
            request_id(&flood, sequence),
            OperationName::new(OPERATION_BACKEND_INFO).expect("the operation name"),
        );
        if flood
            .send(FrameKind::Request, ChannelId::CONTROL, &request)
            .is_err()
        {
            break;
        }
    }
    // The daemon's result delivery deadline is two seconds. Leave room for the
    // writer to close the lane before proving an independent peer still works.
    thread::sleep(Duration::from_millis(2_500));

    let deadline = Instant::now() + Duration::from_secs(20);
    let healthy = loop {
        let connection = connect_control(&socket);
        if connection.acquire_workspace(&workspace).is_ok()
            && matches!(
                query_agents(&connection, &workspace),
                WireQueryResult::Agents(_)
            )
        {
            break connection;
        }
        assert!(
            Instant::now() < deadline,
            "a nonreading peer starved an independent connection"
        );
        thread::sleep(Duration::from_millis(50));
    };
    assert!(matches!(
        query_agents(&healthy, &workspace),
        WireQueryResult::Agents(_)
    ));
    drop(daemon.kill());
    let _ = daemon.wait();
}

#[test]
fn control_reads_and_updates_project_agent_settings_before_a_workspace_exists() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("daemon.sock");
    let root = make_root(&directory, "project");
    let mut daemon = start(&socket, directory.path());
    wait_until_accepting(&socket, &mut daemon);
    let control = connect_control(&socket);
    control
        .register_project(&root, "Lifecycle", None)
        .expect("project registration");

    let settings = control
        .project_settings(&root, None)
        .expect("the project settings");
    assert!(!settings.agents.is_empty());
    let selected = settings
        .agents
        .iter()
        .find(|agent| agent.available)
        .expect("an available fixture agent")
        .key
        .clone();
    control
        .select_project_agent(&root, &selected)
        .expect("the agent selection");
    let updated = control
        .project_settings(&root, None)
        .expect("the updated project settings");
    assert_eq!(updated.selected_agent, selected);
    drop(daemon.kill());
    let _ = daemon.wait();
}

#[test]
fn local_daemon_startup_is_explicit_and_missing_sockets_are_actionable() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("started.sock");
    let data = directory.path().join("store");
    let sessions = directory.path().join("sessions");
    std::fs::create_dir_all(&data).expect("the data root");
    std::fs::create_dir_all(&sessions).expect("the session root");
    let daemon = LocalDaemon::start(
        crate::binaries::daemon_binary(),
        &socket,
        &data,
        Some(&sessions),
        "octarium-lifecycle-test",
        "0.0.0",
    )
    .expect("an explicitly started daemon");
    let mut cleanup = SpawnedDaemonGuard::new(daemon.pid().expect("the daemon pid"));
    assert!(
        daemon
            .control()
            .registry()
            .expect("the registry")
            .projects
            .is_empty()
    );
    daemon.shutdown();
    cleanup.disarm();

    let missing = directory.path().join("missing.sock");
    let error = match ClientControl::connect_socket(&missing, "octarium-lifecycle-test", "0.0.0") {
        Err(error) => error,
        Ok(_) => panic!("a missing socket must not be invented"),
    };
    match error {
        RemoteError::Management(error) => {
            assert_eq!(
                error.kind(),
                octarium_daemon_manager::FailureKind::Unavailable
            );
            assert!(
                error.detail().contains("external daemon is unavailable"),
                "{error}"
            );
        }
        other => panic!("expected an actionable startup error, got {other:?}"),
    }
}

#[test]
fn a_losing_starter_reconnects_to_the_daemon_that_owns_the_store() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("raced.sock");
    let data = directory.path().join("store");
    let sessions = directory.path().join("sessions");
    std::fs::create_dir_all(&data).expect("the data root");
    std::fs::create_dir_all(&sessions).expect("the session root");
    let first = LocalDaemon::start(
        crate::binaries::daemon_binary(),
        &socket,
        &data,
        Some(&sessions),
        "octarium-lifecycle-first",
        "0.0.0",
    )
    .expect("the first starter");
    let mut cleanup = SpawnedDaemonGuard::new(first.pid().expect("the first daemon pid"));
    let second = LocalDaemon::start(
        crate::binaries::daemon_binary(),
        &socket,
        &data,
        Some(&sessions),
        "octarium-lifecycle-second",
        "0.0.0",
    )
    .expect("a losing starter reconnects to the owning daemon");
    assert!(
        second
            .control()
            .registry()
            .expect("the shared registry")
            .projects
            .is_empty()
    );
    drop(second);
    // Dropping the losing handle must not kill the owner's process.
    assert!(
        first
            .control()
            .registry()
            .expect("the surviving registry")
            .projects
            .is_empty()
    );
    first.shutdown();
    cleanup.disarm();
}
#[test]
fn local_daemon_drop_detaches_live_execution_and_explicit_shutdown_reaps_it() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("detached.sock");
    let data = directory.path().join("store");
    let sessions = directory.path().join("sessions");
    std::fs::create_dir_all(&data).expect("the data root");
    std::fs::create_dir_all(&sessions).expect("the session root");
    let daemon = LocalDaemon::start_with_environment(
        crate::binaries::daemon_binary(),
        &socket,
        &data,
        Some(&sessions),
        "octarium-lifecycle-detach",
        "0.0.0",
        &[("OCTARIUM_DAEMON_FIXTURE_AGENT", "1")],
    )
    .expect("an explicitly started daemon");
    let pid = daemon.pid().expect("the spawned daemon pid");
    let mut cleanup = SpawnedDaemonGuard::new(pid);
    let root = make_root(&directory, "detached-project");
    let workspace = register(daemon.control(), &root, "ws-detached");
    assert_eq!(workspace.workspace, "ws-detached");

    let remote = RemoteWorkspace::open(
        &socket,
        &root,
        ClientIdentity {
            name: "octarium-lifecycle-observer".into(),
            version: "0.0.0".into(),
        },
    )
    .expect("the remote workspace");
    let backend = remote.backend();
    let created = wait_backend(
        backend
            .command(ApiCommand::CreateSessionInitialized {
                workspace: remote.key().clone(),
                initial: SessionInitialState {
                    agent: Some("fixture".into()),
                    name: Some("Detached".into()),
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
    let attached = wait_backend(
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
    let _interest = backend
        .permission_consumer(remote.key())
        .expect("a permission consumer interest");
    wait_backend(
        backend
            .command(ApiCommand::Prompt {
                session: session.clone(),
                text: "hello fixture".into(),
                mode: PromptMode::Prompt,
            })
            .expect("the prompt"),
    )
    .expect("the prompt receipt");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let queried = wait_backend(
            backend
                .query(Query::Session {
                    session: session.clone(),
                })
                .expect("a session query"),
        )
        .expect("the session snapshot");
        if let QueryResult::Session(snapshot) = queried
            && snapshot
                .permissions
                .iter()
                .any(|permission| permission.id == "fixture-permission")
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the fixture permission did not arrive"
        );
        thread::sleep(Duration::from_millis(10));
    }

    drop(daemon);
    assert_eq!(unsafe { libc::kill(pid as i32, 0) }, 0);
    assert!(
        RemoteWorkspace::open(
            &socket,
            &root,
            ClientIdentity {
                name: "octarium-lifecycle-after-drop".into(),
                version: "0.0.0".into(),
            },
        )
        .is_ok(),
        "the daemon must keep serving after its starter handle drops"
    );
    let decided = wait_backend(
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
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let queried = wait_backend(
            backend
                .query(Query::Session {
                    session: session.clone(),
                })
                .expect("a session query"),
        )
        .expect("the session snapshot");
        if let QueryResult::Session(snapshot) = queried
            && snapshot.permissions.is_empty()
            && format!("{:?}", snapshot.conversation.timeline).contains("fixture response")
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "daemon-owned execution did not finish after the starter dropped"
        );
        thread::sleep(Duration::from_millis(10));
    }

    assert_eq!(unsafe { libc::kill(pid as i32, libc::SIGTERM) }, 0);
    let deadline = Instant::now() + Duration::from_secs(20);
    while unsafe { libc::kill(pid as i32, 0) } == 0 {
        assert!(
            Instant::now() < deadline,
            "the detached daemon did not exit after graceful shutdown"
        );
        thread::sleep(Duration::from_millis(20));
    }
    cleanup.disarm();
}

#[test]
fn a_spawned_daemon_guard_reaps_local_daemon_after_unwind() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let socket = directory.path().join("guard.sock");
    let data = directory.path().join("store");
    let sessions = directory.path().join("sessions");
    std::fs::create_dir_all(&data).expect("the data root");
    std::fs::create_dir_all(&sessions).expect("the session root");
    let pid = {
        let daemon = LocalDaemon::start(
            crate::binaries::daemon_binary(),
            &socket,
            &data,
            Some(&sessions),
            "octarium-lifecycle-guard",
            "0.0.0",
        )
        .expect("an explicitly started daemon");
        let pid = daemon.pid().expect("the spawned daemon pid");
        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _daemon = daemon;
            let _cleanup = SpawnedDaemonGuard::new(pid);
            panic!("simulated failed assertion");
        }));
        assert!(unwound.is_err());
        pid
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while unsafe { libc::kill(pid as i32, 0) } == 0 {
        assert!(
            Instant::now() < deadline,
            "the test daemon guard did not stop the local daemon"
        );
        thread::sleep(Duration::from_millis(20));
    }
}
