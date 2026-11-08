//! Real socket evidence for grant authority and service-live payload takeover.
//! Cross-draft import atomicity and durable exactly-once remain out of scope.
use std::sync::Arc;

use octarium_client::{RemoteClient, RemoteError};
use octarium_wire::{
    OPERATION_COMMAND, OPERATION_RECOVERY_ACQUIRE, OPERATION_RECOVERY_RELEASE, WireCommand,
    WireCommandRequest, WireCommandResult, WireRecoveryAcquireRequest, WireRecoveryGrant,
    WireRecoveryReleaseRequest, WireRecoveryReleased, WireWorkspaceKey,
};

use super::*;

fn connect(socket: &Path, workspace: &WireWorkspaceKey) -> Arc<RemoteClient> {
    let hello =
        octarium_client::hello_for_socket(socket, &identity().name, &identity().version).unwrap();
    let (client, _) = RemoteClient::connect(connect_unix(socket).unwrap(), &hello).unwrap();
    client.acquire_workspace(workspace).unwrap();
    client
}

fn acquire(client: &RemoteClient, workspace: &WireWorkspaceKey) -> u64 {
    client
        .call::<WireRecoveryGrant>(
            OPERATION_RECOVERY_ACQUIRE,
            serde_json::json!(WireRecoveryAcquireRequest {
                schema: WIRE_SCHEMA_VERSION,
                workspace: workspace.clone(),
            }),
        )
        .unwrap()
        .grant
}

fn release(client: &RemoteClient, grant: u64) {
    let reply = client
        .call::<WireRecoveryReleased>(
            OPERATION_RECOVERY_RELEASE,
            serde_json::json!(WireRecoveryReleaseRequest {
                schema: WIRE_SCHEMA_VERSION,
                grant,
            }),
        )
        .unwrap();
    assert_eq!(reply.grant, grant);
}

fn claim(
    client: &RemoteClient,
    workspace: &WireWorkspaceKey,
    key: &octarium_api::commands::QueueRecoveryKey,
    grant: Option<u64>,
) -> ErrorCode {
    let mut request = WireCommandRequest::new(
        workspace.clone(),
        WireCommand::try_from(&ApiCommand::ClaimQueueRecovery { key: key.clone() }).unwrap(),
    );
    request.recovery_grant = grant;
    let Err(RemoteError::Operation(error)) =
        client.call::<WireCommandResult>(OPERATION_COMMAND, serde_json::to_value(request).unwrap())
    else {
        panic!("a synthetic transfer must not produce a payload");
    };
    error.code
}

fn recover(
    client: &RemoteClient,
    workspace: &WireWorkspaceKey,
    grant: u64,
    command: ApiCommand,
) -> Result<CommandResult, RemoteError> {
    let mut request =
        WireCommandRequest::new(workspace.clone(), WireCommand::try_from(&command).unwrap());
    request.recovery_grant = Some(grant);
    client
        .call::<WireCommandResult>(OPERATION_COMMAND, serde_json::to_value(request).unwrap())
        .map(|reply| reply.to_api().unwrap())
}

fn assert_denied(result: Result<CommandResult, RemoteError>) {
    assert!(
        matches!(result, Err(RemoteError::Operation(error)) if error.code == ErrorCode::Denied)
    );
}

#[test]
fn late_payload_survives_explicit_release_and_eof_with_only_matching_ack() {
    use octarium_api::commands::{QueuePayload, QueueRecoveryKey};
    use octarium_domain::session::PromptImage;
    use octarium_transport::Transport;

    let directory = tempfile::tempdir().unwrap();
    let marker = directory.path().join("clear-started");
    let release_file = directory.path().join("clear-release");
    let hold = format!("{}|{}", marker.display(), release_file.display());
    let mut fixture = open_fixture_with_environment(
        directory.path(),
        "ws-recovery-payload",
        &[
            ("OCTARIUM_DAEMON_FIXTURE_QUEUE_HOLD", hold.as_str()),
            ("OCTARIUM_DAEMON_FIXTURE_SETTINGS", "1"),
        ],
    );
    let backend = fixture.remote.backend();
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let snapshot = backend.snapshot_subscribe(vec![], None).unwrap().snapshot;
        if snapshot.sessions.iter().any(|s| {
            s.key == fixture.session
                && s.settings.operation.is_none()
                && !s.settings.pending
                && !s.settings.catalog_loading
        }) {
            break;
        }
        assert!(Instant::now() < until, "initial settings did not settle");
        thread::sleep(Duration::from_millis(5));
    }
    wait(
        backend
            .command(ApiCommand::Prompt {
                session: fixture.session.clone(),
                text: "keep the turn active".into(),
                mode: PromptMode::Prompt,
            })
            .unwrap(),
    )
    .unwrap();
    let image = PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("same.png".into()),
    };
    let expected = vec![
        QueuePayload {
            text: " duplicate caption \n".into(),
            images: vec![image.clone(), image.clone()],
            mode: PromptMode::Steer,
        },
        QueuePayload {
            text: String::new(),
            images: vec![image],
            mode: PromptMode::FollowUp,
        },
    ];
    for payload in &expected {
        wait(
            backend
                .command(ApiCommand::PromptWithImages {
                    session: fixture.session.clone(),
                    text: payload.text.clone(),
                    images: payload.images.clone(),
                    mode: payload.mode,
                })
                .unwrap(),
        )
        .unwrap();
    }
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let snapshot = backend.snapshot_subscribe(vec![], None).unwrap().snapshot;
        if snapshot
            .sessions
            .iter()
            .any(|s| s.key == fixture.session && s.queue.len() == expected.len())
        {
            break;
        }
        assert!(
            Instant::now() < until,
            "queued source inventory was not observed"
        );
        thread::sleep(Duration::from_millis(5));
    }
    let clear = backend
        .command(ApiCommand::ClearQueue {
            lease: fixture.lease.clone(),
        })
        .unwrap();
    // Exercise the production 30s deadline, not a test-only timeout override.
    let until = Instant::now() + Duration::from_secs(45);
    let terminal = loop {
        match clear.try_poll().unwrap() {
            RequestPoll::Ready(Ok(CommandResult::QueueControlled(receipt))) => {
                assert_eq!(
                    receipt.clear.as_ref().unwrap_err().code,
                    ErrorCode::DeadlineExceeded
                );
                break format!("{receipt:?}");
            }
            RequestPoll::Ready(other) => {
                panic!("expected the retained clear timeout, got {other:?}")
            }
            RequestPoll::Pending => {}
        }
        assert!(
            Instant::now() < until,
            "held clear did not reach its original deadline"
        );
        thread::sleep(Duration::from_millis(5));
    };
    assert!(marker.exists());
    assert!(
        backend
            .snapshot_subscribe(vec![], None)
            .unwrap()
            .snapshot
            .queue_recoveries
            .is_empty()
    );
    std::fs::write(&release_file, []).unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    let key: QueueRecoveryKey = loop {
        let snapshot = backend.snapshot_subscribe(vec![], None).unwrap().snapshot;
        if let [record] = snapshot.queue_recoveries.as_slice() {
            assert_eq!(record.key.lease, fixture.lease);
            assert_eq!(record.payloads, expected);
            break record.key.clone();
        }
        assert!(
            Instant::now() < until,
            "late clear payload was not published"
        );
        thread::sleep(Duration::from_millis(5));
    };
    let workspace = WireWorkspaceKey::from(fixture.remote.key());
    let socket = directory.path().join("daemon.sock");
    let first = connect(&socket, &workspace);
    let transport = connect_unix(&socket).unwrap();
    let mut disconnect = transport.try_clone().unwrap();
    let hello =
        octarium_client::hello_for_socket(&socket, &identity().name, &identity().version).unwrap();
    let (second, _) = RemoteClient::connect(transport, &hello).unwrap();
    second.acquire_workspace(&workspace).unwrap();
    let first_grant = acquire(&first, &workspace);
    let second_grant = acquire(&second, &workspace);
    let command = || ApiCommand::ClaimQueueRecovery { key: key.clone() };
    let CommandResult::QueueRecoveryClaimed {
        key: actual,
        claim: old_claim,
        payloads,
        ..
    } = recover(&first, &workspace, first_grant, command()).unwrap()
    else {
        panic!("first claim")
    };
    assert_eq!(actual, key);
    assert_eq!(payloads, expected);
    assert!(
        matches!(recover(&second, &workspace, second_grant, command()), Err(RemoteError::Operation(error)) if error.code == ErrorCode::Busy)
    );
    release(&first, first_grant);
    let CommandResult::QueueRecoveryClaimed {
        claim: second_claim,
        payloads,
        ..
    } = recover(&second, &workspace, second_grant, command()).unwrap()
    else {
        panic!("explicit release takeover")
    };
    assert_ne!(second_claim, old_claim);
    assert_eq!(payloads, expected);
    let CommandResult::QueueRecoveryClaimed {
        claim: repeated, ..
    } = recover(&second, &workspace, second_grant, command()).unwrap()
    else {
        panic!("stable claim retry")
    };
    assert_eq!(repeated, second_claim);
    let replacement_grant = acquire(&first, &workspace);
    assert_denied(recover(
        &first,
        &workspace,
        replacement_grant,
        ApiCommand::AcknowledgeQueueRecovery {
            key: key.clone(),
            claim: old_claim,
        },
    ));
    disconnect.shutdown().unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    let (fresh, payloads) = loop {
        match recover(&first, &workspace, replacement_grant, command()) {
            Ok(CommandResult::QueueRecoveryClaimed {
                claim, payloads, ..
            }) => break (claim, payloads),
            Err(RemoteError::Operation(error)) if error.code == ErrorCode::Busy => {}
            other => panic!("EOF takeover failed: {other:?}"),
        }
        assert!(
            Instant::now() < until,
            "EOF did not release the live payload claim"
        );
        thread::sleep(Duration::from_millis(5));
    };
    assert_ne!(fresh, second_claim);
    assert_eq!(payloads, expected);
    assert_denied(recover(
        &first,
        &workspace,
        replacement_grant,
        ApiCommand::AcknowledgeQueueRecovery {
            key: key.clone(),
            claim: second_claim,
        },
    ));
    assert_eq!(
        backend
            .snapshot_subscribe(vec![], None)
            .unwrap()
            .snapshot
            .queue_recoveries[0]
            .payloads,
        expected
    );
    for _ in 0..2 {
        let ack = recover(
            &first,
            &workspace,
            replacement_grant,
            ApiCommand::AcknowledgeQueueRecovery {
                key: key.clone(),
                claim: fresh.clone(),
            },
        )
        .unwrap();
        assert!(
            matches!(ack, CommandResult::QueueRecoveryAcknowledged { key: actual, claim, .. } if actual == key && claim == fresh)
        );
    }
    // The ACK connection and Backend observation bridge are independent. Wait
    // for the latter's resnapshot rather than assuming the reply is a cache barrier.
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if backend
            .snapshot_subscribe(vec![], None)
            .unwrap()
            .snapshot
            .queue_recoveries
            .is_empty()
        {
            break;
        }
        assert!(
            Instant::now() < until,
            "matching ACK did not retire the observed recovery payload"
        );
        thread::sleep(Duration::from_millis(5));
    }
    let RequestPoll::Ready(Ok(CommandResult::QueueControlled(receipt))) = clear.try_poll().unwrap()
    else {
        panic!("retained original receipt")
    };
    assert_eq!(format!("{receipt:?}"), terminal);
    release(&first, replacement_grant);
    fixture.daemon.kill().unwrap();
    fixture.daemon.wait().unwrap();
}

#[test]
fn recovery_grants_are_exact_connection_owned_and_released_without_disconnect() {
    let directory = tempfile::tempdir().unwrap();
    let mut fixture = open_fixture(directory.path(), "ws-recovery-ownership");
    let workspace = WireWorkspaceKey::from(fixture.remote.key());
    let socket = directory.path().join("daemon.sock");
    let first = connect(&socket, &workspace);
    let second = connect(&socket, &workspace);
    let key = octarium_api::commands::QueueRecoveryKey {
        operation: octarium_api::RequestId {
            service: fixture.lease.service.clone(),
            sequence: u64::MAX,
        },
        lease: fixture.lease.clone(),
    };
    let old = acquire(&first, &workspace);
    let foreign = acquire(&second, &workspace);
    release(&first, old);
    let current = acquire(&first, &workspace);
    for grant in [None, Some(old), Some(foreign)] {
        assert_eq!(claim(&first, &workspace, &key, grant), ErrorCode::Denied);
    }
    assert_eq!(
        claim(&second, &workspace, &key, Some(current)),
        ErrorCode::Denied
    );
    // Exact live grants reach service lookup. This is not a payload claim test.
    assert_eq!(
        claim(&first, &workspace, &key, Some(current)),
        ErrorCode::NotFound
    );
    release(&first, old);
    assert_eq!(
        claim(&first, &workspace, &key, Some(current)),
        ErrorCode::NotFound
    );
    release(&first, current);
    // Exceed the per-connection cap while both connections remain live.
    for _ in 0..270 {
        let grant = acquire(&first, &workspace);
        release(&first, grant);
    }
    assert_eq!(
        claim(&second, &workspace, &key, Some(foreign)),
        ErrorCode::NotFound
    );
    release(&second, foreign);
    fixture.daemon.kill().unwrap();
    fixture.daemon.wait().unwrap();
}

#[test]
fn recovery_grant_from_a_departed_connection_cannot_be_reused_after_reconnect() {
    use octarium_transport::Transport;
    let directory = tempfile::tempdir().unwrap();
    let mut fixture = open_fixture(directory.path(), "ws-recovery-reconnect");
    let workspace = WireWorkspaceKey::from(fixture.remote.key());
    let socket = directory.path().join("daemon.sock");
    let transport = connect_unix(&socket).unwrap();
    let mut disconnect = transport.try_clone().unwrap();
    let hello =
        octarium_client::hello_for_socket(&socket, &identity().name, &identity().version).unwrap();
    let (departing, _) = RemoteClient::connect(transport, &hello).unwrap();
    departing.acquire_workspace(&workspace).unwrap();
    let old = acquire(&departing, &workspace);
    let other = connect(&socket, &workspace);
    let other_grant = acquire(&other, &workspace);
    disconnect.shutdown().unwrap();
    let replacement = connect(&socket, &workspace);
    let fresh = acquire(&replacement, &workspace);
    assert_ne!(old, fresh);
    let key = octarium_api::commands::QueueRecoveryKey {
        operation: octarium_api::RequestId {
            service: fixture.lease.service.clone(),
            sequence: u64::MAX,
        },
        lease: fixture.lease.clone(),
    };
    assert_eq!(
        claim(&replacement, &workspace, &key, Some(old)),
        ErrorCode::Denied
    );
    assert_eq!(
        claim(&replacement, &workspace, &key, Some(fresh)),
        ErrorCode::NotFound
    );
    assert_eq!(
        claim(&other, &workspace, &key, Some(old)),
        ErrorCode::Denied
    );
    assert_eq!(
        claim(&other, &workspace, &key, Some(other_grant)),
        ErrorCode::NotFound
    );
    release(&replacement, fresh);
    release(&other, other_grant);
    fixture.daemon.kill().unwrap();
    fixture.daemon.wait().unwrap();
}
