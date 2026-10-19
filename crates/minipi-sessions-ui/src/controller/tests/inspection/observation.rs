use super::{answer, attach, discovery, draft_parity, open, probe, prompt_count, seed};
use crate::controller::{CommandFeedback, InspectionDispatchState};
use crate::{domain::SessionId, pi::protocol::PiEvent};
use base64::Engine as _;
use gpui_kit::{TestAppContext, VisualTestContext};
use minipi_domain::session::subagents::observation::{ObservationEvent, ObservationTarget};
use minipi_domain::session::subagents::{SubagentEvent, SubagentInspectionTarget};
use serde_json::json;

#[gpui_kit::test]
fn simultaneous_typed_readers_keep_independent_completions_and_cancel_only_the_selected_request(
    cx: &mut TestAppContext,
) {
    use super::super::super::typed_client::tests::CommandBackend;
    use minipi_api::{Command, CommandResult};
    let backend = CommandBackend::new(8);
    let (probe, cx) =
        super::super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("independent-readers");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(super::summary(&id.0), false, None);
    super::typed_seed(&backend, &probe, &id, cx);
    let target = typed_observed(&backend, &probe, &id, "epoch", cx);
    let first = probe
        .controller
        .borrow_mut()
        .begin_subagent_inspection(&id, &target, 100, cx)
        .unwrap();
    let first_command = backend.next();
    let second = probe
        .controller
        .borrow_mut()
        .begin_subagent_inspection(&id, &target, 100, cx)
        .unwrap();
    let second_command = backend.next();
    assert_ne!(first.request_id(), second.request_id());
    probe
        .controller
        .borrow_mut()
        .cancel_inspection(&id, first.request_id());
    let cancellation = backend.next();
    assert!(
        matches!(cancellation.payload, Command::CancelSubagentInspection { ref request_id, .. } if request_id == first.request_id())
    );
    let minipi_domain::session::subagents::SubagentInspectionRequest::Observation(first_request) =
        first
    else {
        panic!()
    };
    let minipi_domain::session::subagents::SubagentInspectionRequest::Observation(second_request) =
        second
    else {
        panic!()
    };
    first_command
        .completion
        .complete(Ok(CommandResult::ObservationInspectionDispatched {
            lease: backend.lease(&id.0, 41),
            request: first_request.clone(),
        }))
        .unwrap();
    second_command
        .completion
        .complete(Ok(CommandResult::ObservationInspectionDispatched {
            lease: backend.lease(&id.0, 41),
            request: second_request.clone(),
        }))
        .unwrap();
    cancellation
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    super::drain_all(&probe, cx);
    assert!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, &first_request.request_id)
            .is_none()
    );
    assert_eq!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, &second_request.request_id),
        Some(&InspectionDispatchState::Sent)
    );
    draft_parity(&probe, &id, cx);
    assert_eq!(prompt_count(&probe), 0);
}

#[gpui_kit::test]
fn child_control_and_receipt_query_keep_the_original_id_and_never_use_parent_delivery(
    cx: &mut TestAppContext,
) {
    use super::super::super::typed_client::tests::CommandBackend;
    use minipi_api::{Command, CommandResult};
    let backend = CommandBackend::new(8);
    let (probe, cx) =
        super::super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("typed-child-control");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(super::summary(&id.0), false, None);
    super::typed_seed(&backend, &probe, &id, cx);
    let SubagentInspectionTarget::Observation(target) =
        typed_observed(&backend, &probe, &id, "epoch", cx)
    else {
        panic!()
    };
    let request = probe
        .controller
        .borrow_mut()
        .begin_child_steering(&id, target, "  selected child 😀\n".into())
        .unwrap();
    let command = backend.next();
    assert!(
        matches!(command.payload,Command::SteerSubagentObservation {ref lease,request:ref actual} if lease == &backend.lease(&id.0,41) && actual == &request)
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .refresh_child_control_receipt(&id, &request),
        Err(CommandFeedback::Busy)
    );
    command
        .completion
        .complete(Ok(CommandResult::ChildSteeringDispatched {
            lease: backend.lease(&id.0, 41),
            request: request.clone(),
        }))
        .unwrap();
    super::drain_all(&probe, cx);
    probe
        .controller
        .borrow_mut()
        .refresh_child_control_receipt(&id, &request)
        .unwrap();
    let query = backend.next();
    assert!(
        matches!(query.payload,Command::SteerSubagentObservation {request:ref actual,..} if actual.receipt_only && actual.request_id == request.request_id && actual.target == request.target && actual.message == request.message)
    );
    draft_parity(&probe, &id, cx);
    assert_eq!(prompt_count(&probe), 0);
    assert_eq!(super::run_jobs(&probe), 0);
}

/// Reads the observed identity out of the retained conversation. The Backend
/// owns observation reduction, so this fills the exact snapshot it publishes.
fn observed_target(id: &SessionId, epoch: &str) -> SubagentInspectionTarget {
    let target: ObservationTarget = serde_json::from_value(json!({"ownerSessionUuid":id.0,"providerId":"pi-subagents","runId":"opaque run / 空格","nodeId":"child:0","epoch":epoch})).unwrap();
    SubagentInspectionTarget::Observation(target)
}

fn typed_observed(
    backend: &super::super::super::typed_client::tests::CommandBackend,
    probe: &super::Probe,
    id: &SessionId,
    epoch: &str,
    cx: &mut VisualTestContext,
) -> SubagentInspectionTarget {
    let target = observed_target(id, epoch);
    let SubagentInspectionTarget::Observation(ref observed) = target else {
        unreachable!()
    };
    let snapshot = serde_json::from_value(json!({"kind":"minipi.subagents.snapshot","version":1,"ownerSessionUuid":id.0,"epoch":epoch,"revision":1,
        "coverage":{"complete":false,"modes":[],"limitations":[]},"roots":[{"identity":observed.identity,"kind":"agent","label":"worker","state":"running","children":[]}],
        "activeExecutions":1,"omitted":{"roots":0,"nodes":0,"history":0}})).unwrap();
    backend.mutate_session(id, |session| {
        session
            .conversation
            .subagent_observation
            .apply(ObservationEvent::Snapshot(Some(Box::new(snapshot))));
    });
    for _ in 0..4 {
        super::drain_all(probe, cx);
    }
    target
}

/// Publishes one observed subagent snapshot through the runtime producer.
fn observed(
    probe: &super::Probe,
    id: &SessionId,
    epoch: &str,
    cx: &mut VisualTestContext,
) -> SubagentInspectionTarget {
    let target = observed_target(id, epoch);
    let identity = match &target {
        SubagentInspectionTarget::Observation(target) => target.identity.clone(),
        SubagentInspectionTarget::Legacy { .. } => unreachable!("observation target"),
    };
    let snapshot: minipi_domain::session::subagents::observation::ObservationSnapshot =
        serde_json::from_value(json!({"kind":"minipi.subagents.snapshot","version":1,"ownerSessionUuid":id.0,"epoch":epoch,"revision":1,
            "coverage":{"complete":false,"modes":[],"limitations":[]},"roots":[{"identity":identity,"kind":"agent","label":"worker","state":"running","children":[]}],
            "activeExecutions":1,"omitted":{"roots":0,"nodes":0,"history":0}}))
        .unwrap();
    super::push_event(
        probe,
        super::pi_event(
            id,
            super::generation(probe, id),
            PiEvent::Subagents(SubagentEvent::Observation(ObservationEvent::Snapshot(
                Some(Box::new(snapshot)),
            ))),
        ),
    );
    super::drain_all(probe, cx);
    for _ in 0..4 {
        super::drain_all(probe, cx);
    }
    target
}

#[gpui_kit::test]
fn observation_inspection_uses_typed_backend_completion_without_legacy_runtime_work(
    cx: &mut TestAppContext,
) {
    use super::super::super::typed_client::tests::CommandBackend;
    use minipi_api::{Command, CommandResult};
    use minipi_domain::session::subagents::SubagentInspectionRequest;
    let backend = CommandBackend::new(8);
    let (probe, cx) =
        super::super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("typed-observed-inspection");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(super::summary(&id.0), false, None);
    super::typed_seed(&backend, &probe, &id, cx);
    let target = typed_observed(&backend, &probe, &id, "epoch-a", cx);
    let request = probe
        .controller
        .borrow_mut()
        .begin_subagent_inspection(&id, &target, 100, cx)
        .unwrap();
    let SubagentInspectionRequest::Observation(expected) = request else {
        panic!("observation target chooses observation protocol");
    };
    let original = backend.next();
    assert!(
        matches!(original.payload, Command::InspectSubagentObservation {ref lease, request:ref actual} if lease == &backend.lease(&id.0, 41) && actual == &expected)
    );
    original
        .completion
        .complete(Ok(CommandResult::ObservationInspectionDispatched {
            lease: backend.lease(&id.0, 41),
            request: expected.clone(),
        }))
        .unwrap();
    super::drain_all(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, &expected.request_id),
        Some(&InspectionDispatchState::Sent)
    );
    draft_parity(&probe, &id, cx);
    assert_eq!(super::run_jobs(&probe), 0);
    assert_eq!(prompt_count(&probe), 0);
    assert!(probe.owner.runtime.lock().unwrap().commands.is_empty());
}

#[gpui_kit::test]
fn new_inspection_rechecks_epoch_and_extension_command_preserving_drafts(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("observed-inspection");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    seed(&probe, &id, cx);
    let target = observed(&probe, &id, "epoch-a", cx);
    let request = probe
        .controller
        .borrow_mut()
        .begin_subagent_inspection(&id, &target, 100, cx)
        .unwrap();
    for _ in 0..4 {
        super::drain_all(&probe, cx);
    }
    let rpc = discovery(&probe);
    observed(&probe, &id, "epoch-b", cx);
    answer(
        &probe,
        &id,
        &rpc,
        true,
        json!({"commands":[{"name":"minipi-subagents-inspect","source":"extension"}]}),
        cx,
    );
    assert_eq!(prompt_count(&probe), 0);
    assert_eq!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, request.request_id()),
        Some(&InspectionDispatchState::Unavailable(
            CommandFeedback::InvalidCommand
        ))
    );
    let target = observed(&probe, &id, "epoch-c", cx);
    probe
        .controller
        .borrow_mut()
        .begin_subagent_inspection(&id, &target, 100, cx)
        .unwrap();
    for _ in 0..4 {
        super::drain_all(&probe, cx);
    }
    let rpc = discovery(&probe);
    answer(
        &probe,
        &id,
        &rpc,
        true,
        json!({"commands":[{"name":"subagents-inspect-rpc","source":"extension"}]}),
        cx,
    );
    assert_eq!(
        prompt_count(&probe),
        0,
        "old command cannot accept the new target"
    );
    let request = probe
        .controller
        .borrow_mut()
        .begin_subagent_inspection(&id, &target, 100, cx)
        .unwrap();
    for _ in 0..4 {
        super::drain_all(&probe, cx);
    }
    let rpc = discovery(&probe);
    answer(
        &probe,
        &id,
        &rpc,
        true,
        json!({"commands":[{"name":"minipi-subagents-inspect","source":"extension"}]}),
        cx,
    );
    assert_eq!(prompt_count(&probe), 1);
    let command = probe.owner.runtime.lock().unwrap().last_command().clone();
    let encoded = command["message"]
        .as_str()
        .unwrap()
        .strip_prefix("/minipi-subagents-inspect ")
        .unwrap();
    let decoded: serde_json::Value = serde_json::from_slice(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(encoded)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(decoded["target"]["runId"], "opaque run / 空格");
    assert_eq!(decoded["target"]["epoch"], "epoch-c");
    assert_eq!(decoded["requestId"], request.request_id());
    assert!(command.get("streamingBehavior").is_none());
    draft_parity(&probe, &id, cx);
}

#[gpui_kit::test]
fn observation_query_cannot_start_dormant_runtime_or_query_foreign_target(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("observed-dormant");
    open(&probe, cx, &id.0);
    seed(&probe, &id, cx);
    let target = observed_target(&id, "epoch-a");
    let before = probe.owner.runtime.lock().unwrap().commands.len();
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .begin_subagent_inspection(&id, &target, 100, cx),
        Err(CommandFeedback::NotRunning)
    );
    assert_eq!(probe.owner.runtime.lock().unwrap().commands.len(), before);
    attach(&probe, cx, &id);
    seed(&probe, &id, cx);
    observed(&probe, &id, "epoch-a", cx);
    let SubagentInspectionTarget::Observation(mut foreign) = target else {
        unreachable!()
    };
    foreign.identity.owner_session_uuid = "other-session".into();
    assert_eq!(
        probe.controller.borrow_mut().begin_subagent_inspection(
            &id,
            &SubagentInspectionTarget::Observation(foreign),
            100,
            cx
        ),
        Err(CommandFeedback::InvalidCommand)
    );
    assert_eq!(prompt_count(&probe), 0);
    draft_parity(&probe, &id, cx);
}
