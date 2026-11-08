use std::sync::Arc;

use octarium_client::{RemoteClient, RemoteError};
use octarium_wire::{
    OPERATION_COMMAND, OPERATION_PERMISSION_ACQUIRE, OPERATION_PERMISSION_RELEASE, WireCommand,
    WireCommandRequest, WireCommandResult, WirePermissionAcquireRequest, WirePermissionGrant,
    WirePermissionReleaseRequest, WirePermissionReleased, WireWorkspaceKey,
};

use super::*;

fn connect(socket: &Path, workspace: &WireWorkspaceKey) -> Arc<RemoteClient> {
    let hello = octarium_client::hello_for_socket(socket, &identity().name, &identity().version)
        .expect("an authenticated hello");
    let (client, _) = RemoteClient::connect(connect_unix(socket).unwrap(), &hello).unwrap();
    client
        .acquire_workspace(workspace)
        .expect("workspace observation");
    client
}

fn acquire(client: &RemoteClient, workspace: &WireWorkspaceKey) -> u64 {
    client
        .call::<WirePermissionGrant>(
            OPERATION_PERMISSION_ACQUIRE,
            serde_json::json!(WirePermissionAcquireRequest {
                schema: WIRE_SCHEMA_VERSION,
                workspace: workspace.clone()
            }),
        )
        .expect("a responding grant")
        .grant
}

fn release(client: &RemoteClient, grant: u64) {
    let reply = client
        .call::<WirePermissionReleased>(
            OPERATION_PERMISSION_RELEASE,
            serde_json::json!(WirePermissionReleaseRequest {
                schema: WIRE_SCHEMA_VERSION,
                grant
            }),
        )
        .expect("release acknowledgement");
    assert_eq!(reply.grant, grant);
}

#[test]
fn permission_decisions_require_the_exact_live_connection_grant() {
    let directory = tempfile::tempdir().unwrap();
    let mut fixture = open_fixture(directory.path(), "ws-permission-ownership");
    let workspace = WireWorkspaceKey::from(fixture.remote.key());
    let socket = directory.path().join("daemon.sock");
    let first = connect(&socket, &workspace);
    let second = connect(&socket, &workspace);
    let old = acquire(&first, &workspace);
    let foreign = acquire(&second, &workspace);
    release(&first, old);
    let current = acquire(&first, &workspace);
    assert_ne!(old, current);

    // Publish a genuine request. Rejected decisions must neither consume it
    // nor borrow the other connection's still-live responding interest.
    let backend = fixture.remote.backend();
    fixture_prompt(&backend, &fixture.session, "fixture-permission");
    wait_session(
        &backend,
        &mut fixture.subscription,
        &fixture.session,
        |_, permissions| {
            permissions
                .iter()
                .any(|request| request.id == "fixture-permission")
        },
    );
    let decide = |client: &RemoteClient, grant| {
        let command = ApiCommand::DecidePermission {
            lease: fixture.lease.clone(),
            request: "fixture-permission".into(),
            decision: PermissionDecision::Select("allow".into()),
        };
        let mut request =
            WireCommandRequest::new(workspace.clone(), WireCommand::try_from(&command).unwrap());
        request.permission_grant = grant;
        client.call::<WireCommandResult>(OPERATION_COMMAND, serde_json::to_value(request).unwrap())
    };
    for grant in [None, Some(old), Some(foreign)] {
        let Err(RemoteError::Operation(error)) = decide(&first, grant) else {
            panic!("a missing, withdrawn, or foreign grant must be denied");
        };
        assert_eq!(error.code, ErrorCode::Denied);
    }
    let Err(RemoteError::Operation(error)) = decide(&second, Some(current)) else {
        panic!("a live grant cannot cross connections");
    };
    assert_eq!(error.code, ErrorCode::Denied);
    decide(&first, Some(current)).expect("the exact current grant can respond");
    wait_session(
        &backend,
        &mut fixture.subscription,
        &fixture.session,
        |_, permissions| permissions.is_empty(),
    );

    // Release is idempotent; a duplicate old release cannot revoke a new epoch.
    release(&first, old);
    release(&first, current);
    release(&second, foreign);
    fixture.daemon.kill().unwrap();
    fixture.daemon.wait().unwrap();
}

#[test]
fn reconnect_cannot_reuse_the_departed_connections_permission_grant() {
    use octarium_transport::Transport;
    let directory = tempfile::tempdir().unwrap();
    let mut fixture = open_fixture(directory.path(), "ws-permission-reconnect");
    let workspace = WireWorkspaceKey::from(fixture.remote.key());
    let socket = directory.path().join("daemon.sock");
    let transport = connect_unix(&socket).unwrap();
    let mut disconnect = transport.try_clone().unwrap();
    let hello =
        octarium_client::hello_for_socket(&socket, &identity().name, &identity().version).unwrap();
    let (departing, _) = RemoteClient::connect(transport, &hello).unwrap();
    departing.acquire_workspace(&workspace).unwrap();
    let old = acquire(&departing, &workspace);
    // The second responder keeps the aggregate epoch alive across A's EOF.
    let other = connect(&socket, &workspace);
    let other_grant = acquire(&other, &workspace);
    disconnect.shutdown().unwrap();
    let replacement = connect(&socket, &workspace);
    let fresh = acquire(&replacement, &workspace);
    assert_ne!(old, fresh);
    let backend = fixture.remote.backend();
    fixture_prompt(&backend, &fixture.session, "fixture-permission");
    wait_session(
        &backend,
        &mut fixture.subscription,
        &fixture.session,
        |_, permissions| {
            permissions
                .iter()
                .any(|request| request.id == "fixture-permission")
        },
    );
    let command = ApiCommand::DecidePermission {
        lease: fixture.lease.clone(),
        request: "fixture-permission".into(),
        decision: PermissionDecision::Select("allow".into()),
    };
    let mut request = WireCommandRequest::new(workspace, WireCommand::try_from(&command).unwrap());
    request.permission_grant = Some(old);
    let result = replacement
        .call::<WireCommandResult>(OPERATION_COMMAND, serde_json::to_value(&request).unwrap());
    assert!(
        matches!(result, Err(RemoteError::Operation(error)) if error.code == ErrorCode::Denied)
    );
    request.permission_grant = Some(fresh);
    replacement
        .call::<WireCommandResult>(OPERATION_COMMAND, serde_json::to_value(request).unwrap())
        .unwrap();
    wait_session(
        &backend,
        &mut fixture.subscription,
        &fixture.session,
        |_, permissions| permissions.is_empty(),
    );
    release(&replacement, fresh);
    release(&other, other_grant);
    fixture.daemon.kill().unwrap();
    fixture.daemon.wait().unwrap();
}

#[test]
fn final_controller_guard_releases_while_both_clients_remain_connected() {
    let directory = tempfile::tempdir().unwrap();
    let mut fixture = open_fixture(directory.path(), "ws-permission-guard-drop");
    let backend = fixture.remote.backend();
    let observer = RemoteWorkspace::open_key(
        directory.path().join("daemon.sock"),
        fixture.remote.key().clone(),
        identity(),
    )
    .unwrap();
    let other_backend = observer.backend();
    let other = other_backend.permission_consumer(observer.key()).unwrap();
    // Exceed the daemon's per-connection grant capacity without closing this
    // observation. Only final-guard withdrawal can make every round succeed.
    for _ in 0..270 {
        let first = backend.permission_consumer(fixture.remote.key()).unwrap();
        let second = backend.permission_consumer(fixture.remote.key()).unwrap();
        drop(first);
        drop(second);
    }
    assert!(
        backend
            .command(ApiCommand::DecidePermission {
                lease: fixture.lease.clone(),
                request: "not-a-request".into(),
                decision: PermissionDecision::Select("allow".into()),
            })
            .is_err(),
        "another client's grant does not authorize this controller"
    );
    // Both connections and the independent responding owner remain usable.
    wait(
        backend
            .query(Query::Session {
                session: fixture.session.clone(),
            })
            .unwrap(),
    )
    .unwrap();
    wait(
        other_backend
            .query(Query::Session {
                session: fixture.session.clone(),
            })
            .unwrap(),
    )
    .unwrap();
    drop(other);
    observer.shutdown().expect("release the second observer");
    fixture.daemon.kill().unwrap();
    fixture.daemon.wait().unwrap();
}
