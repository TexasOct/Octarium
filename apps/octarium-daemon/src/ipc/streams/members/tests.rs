//! Member observation bootstraps behind its Open reply, then reports registry
//! topology changes once and without duplicating a workspace row.
use std::{
    num::NonZeroU64,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use octarium_api::{
    RequestId as ApiRequestId, WorkspaceKey,
    observe::{
        ConnectionGeneration, Control, Interest, InterestGeneration, Open, StreamId, SubscriptionId,
    },
};
use octarium_protocol::{
    FrameKind, Limits, OperationName, OperationRequest, OperationResult, Outcome, RequestId,
    decode_payload, deserialize,
};
use octarium_wire::{
    WIRE_SCHEMA_VERSION,
    lifecycle::{WireSubscriptionEvent, WireSubscriptionEventBody},
    observe::{
        OPERATION_OBSERVE_MEMBERS, WireBaseline, WireChange, WireControl, WireDelivery,
        WireWorkspaceChange,
    },
    registry::WireSetWorkspaceArchived,
};

use super::*;
use crate::ipc::control::writer::Writer;

const WAIT: Duration = Duration::from_secs(5);

fn fixture() -> (tempfile::TempDir, Arc<DaemonState>, WorkspaceKey) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let (dir, state, workspace) = crate::backend::state::tests::fixture_with_dependencies(
        dir,
        root,
        crate::agents::fixture_dependencies(),
    );
    (dir, Arc::new(state), workspace)
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap()
}

fn observation(state: &DaemonState, sequence: u64, subscription: u64) -> OperationRequest {
    let service = state
        .bootstrap()
        .service
        .to_api()
        .expect("daemon service identity");
    let nonce = NonZeroU64::new(subscription).expect("subscription ids start at one");
    let open = Open {
        request: ApiRequestId {
            service: service.clone(),
            sequence,
        },
        stream: StreamId {
            service: service.clone(),
            connection: ConnectionGeneration(nonce),
            subscription: SubscriptionId(nonce),
            interest_generation: InterestGeneration(nonce),
        },
        interest: Interest::MemberSummaries {
            backend: service.backend.clone(),
        },
    };
    OperationRequest {
        id: RequestId::new(
            state.info().backend_id.clone(),
            state.info().epoch,
            sequence,
        ),
        name: OperationName::new(OPERATION_OBSERVE_MEMBERS).expect("a validated operation name"),
        arguments: serde_json::to_value(
            WireControl::try_from(&Control::Open(open)).expect("a wire control"),
        )
        .expect("serialized control"),
    }
}

fn reply(receiver: &mpsc::Receiver<Vec<u8>>) -> OperationResult {
    let bytes = receiver.recv_timeout(WAIT).expect("the Open reply");
    let (header, payload) = decode_payload(&bytes, &Limits::default()).expect("a daemon frame");
    assert_eq!(header.kind, FrameKind::Result);
    deserialize(payload).expect("an operation result")
}

fn event(receiver: &mpsc::Receiver<Vec<u8>>) -> WireSubscriptionEvent {
    let bytes = receiver
        .recv_timeout(WAIT)
        .expect("a member observation event");
    let (header, payload) = decode_payload(&bytes, &Limits::default()).expect("a daemon frame");
    assert_eq!(header.kind, FrameKind::Event);
    deserialize(payload).expect("a subscription event")
}

fn archive(state: &DaemonState, workspace: &WorkspaceKey) {
    let version = state
        .registry_snapshot()
        .expect("the registry snapshot")
        .version
        .expect("a registry version");
    state
        .set_workspace_archived(
            1,
            WireSetWorkspaceArchived {
                schema: WIRE_SCHEMA_VERSION,
                service: state.bootstrap().service,
                workspace: workspace.into(),
                version,
                archived: true,
            },
        )
        .expect("the fixture workspace archives");
}

/// Wait for the removal of one workspace, ignoring unrelated frames.
fn removed(receiver: &mpsc::Receiver<Vec<u8>>, workspace: &WorkspaceKey) -> WireSubscriptionEvent {
    let expected = octarium_wire::ids::WireWorkspaceKey::from(workspace);
    let deadline = Instant::now() + WAIT;
    loop {
        assert!(
            Instant::now() < deadline,
            "no removal arrived for the archived workspace"
        );
        let event = event(receiver);
        let WireSubscriptionEventBody::MemberObservation { observation } = &event.event else {
            panic!("member observation event");
        };
        let WireDelivery::Change { value, .. } = &observation.delivery else {
            continue;
        };
        let WireChange::MemberSummaries(changes) = value.as_ref() else {
            continue;
        };
        if changes.iter().any(
            |change| matches!(change, WireWorkspaceChange::Remove { workspace } if *workspace == expected),
        ) {
            return event;
        }
    }
}

#[test]
fn member_observation_delivers_a_baseline_then_one_removal() {
    let (_dir, state, workspace) = fixture();
    let runtime = runtime();
    let _entered = runtime.enter();
    let (sender, frames) = mpsc::sync_channel(32);
    let writer = Writer::for_test(sender, Limits::default());
    let streams = StreamRegistry::new();
    assert!(
        streams
            .route(
                &state,
                1,
                observation(&state, 1, 1),
                &writer,
                &Limits::default()
            )
            .is_none()
    );
    let opened = reply(&frames);
    assert_eq!(opened.id.sequence, 1);
    assert!(matches!(opened.outcome, Outcome::Completed { .. }));
    let baseline = event(&frames);
    assert_eq!(baseline.subscription, 1);
    assert_eq!(baseline.revision, 0);
    let WireSubscriptionEventBody::MemberObservation { observation } = baseline.event else {
        panic!("member observation event");
    };
    let WireDelivery::Baseline { value, .. } = observation.delivery else {
        panic!("the first delivery is the baseline");
    };
    let WireBaseline::MemberSummaries(inventory) = *value else {
        panic!("a member summary baseline");
    };
    assert_eq!(
        inventory.workspaces.len(),
        1,
        "the baseline lists the fixture workspace once"
    );

    archive(&state, &workspace);
    let change = removed(&frames, &workspace);
    assert_eq!(change.revision, 1);
}

#[test]
fn a_second_member_observation_is_refused_and_the_first_keeps_publishing() {
    let (_dir, state, workspace) = fixture();
    let runtime = runtime();
    let _entered = runtime.enter();
    let (sender, frames) = mpsc::sync_channel(32);
    let writer = Writer::for_test(sender, Limits::default());
    let streams = StreamRegistry::new();
    assert!(
        streams
            .route(
                &state,
                1,
                observation(&state, 1, 1),
                &writer,
                &Limits::default()
            )
            .is_none()
    );
    assert!(matches!(reply(&frames).outcome, Outcome::Completed { .. }));
    let _baseline = event(&frames);

    assert!(
        streams
            .route(
                &state,
                2,
                observation(&state, 2, 2),
                &writer,
                &Limits::default()
            )
            .is_none()
    );
    let refused = reply(&frames);
    assert_eq!(refused.id.sequence, 2);
    let Outcome::Failed { error } = refused.outcome else {
        panic!("a second member observation must be refused");
    };
    assert_eq!(
        error.code,
        serde_json::to_value(WireErrorCode::Backpressure)
            .expect("an error code")
            .as_str()
            .expect("a code string")
    );

    // The refused opener never took the live observer's slot: the original
    // subscription still reports the next registry change.
    archive(&state, &workspace);
    let change = removed(&frames, &workspace);
    assert_eq!(change.subscription, 1);
}
