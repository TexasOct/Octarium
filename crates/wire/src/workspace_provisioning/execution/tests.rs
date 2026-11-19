use super::*;
use crate::{
    WIRE_SCHEMA_VERSION,
    workspace_provisioning::tests::{record, service},
};

fn execute() -> WireWorkspaceExecutionRequest {
    WireWorkspaceExecutionRequest {
        schema: WIRE_SCHEMA_VERSION,
        action: WireWorkspaceExecutionAction::Execute {
            expected_service: service(1),
            record: Box::new(record()),
        },
    }
}

#[test]
fn execution_request_roundtrips_exact_original_and_refuses_ambiguous_authority() {
    let request = execute();
    request.validate().unwrap();
    let value = serde_json::to_value(&request).unwrap();
    let decoded: WireWorkspaceExecutionRequest = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(decoded, request);
    for pointer in [
        "",
        "/action",
        "/action/record",
        "/action/record/original/intent/target",
    ] {
        let mut extra = value.clone();
        extra
            .pointer_mut(pointer)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert("unclaimed".into(), serde_json::json!(true));
        assert!(serde_json::from_value::<WireWorkspaceExecutionRequest>(extra).is_err());
    }
    let mut zero = request.clone();
    let WireWorkspaceExecutionAction::Execute {
        expected_service, ..
    } = &mut zero.action
    else {
        unreachable!()
    };
    expected_service.epoch = 0;
    assert!(zero.validate().is_err());
    let mut foreign = request;
    let WireWorkspaceExecutionAction::Execute {
        expected_service, ..
    } = &mut foreign.action
    else {
        unreachable!()
    };
    expected_service.backend.value = "different".into();
    assert!(foreign.validate().is_err());
    let mut old = execute();
    old.schema = WIRE_SCHEMA_VERSION - 1;
    assert!(old.validate().is_err());
}

#[test]
fn execution_reply_requires_original_coverage_and_exact_acceptance_correlation() {
    let record = record();
    let reply = WireWorkspaceExecutionReply {
        schema: WIRE_SCHEMA_VERSION,
        operation: record.original.intent.operation.clone(),
        execution: WireWorkspaceExecutionState::AcceptedInProcess {
            service: service(7),
            generation: 3,
            opening_incarnation: 9,
            request_id: "native-request".into(),
            dispatch_revision: record.revision + 1,
        },
        record: Some(record),
    };
    reply.validate().unwrap();
    assert_eq!(
        serde_json::from_value::<WireWorkspaceExecutionReply>(
            serde_json::to_value(&reply).unwrap()
        )
        .unwrap(),
        reply
    );
    for field in [
        "generation",
        "opening",
        "request",
        "control",
        "revision",
        "service",
        "backend",
    ] {
        let mut invalid = reply.clone();
        let WireWorkspaceExecutionState::AcceptedInProcess {
            service,
            generation,
            opening_incarnation,
            request_id,
            dispatch_revision,
        } = &mut invalid.execution
        else {
            unreachable!()
        };
        match field {
            "generation" => *generation = 0,
            "opening" => *opening_incarnation = 0,
            "request" => request_id.clear(),
            "control" => *request_id = "native\nrequest".into(),
            "revision" => *dispatch_revision = invalid.record.as_ref().unwrap().revision,
            "service" => service.epoch = 0,
            "backend" => service.backend.value = "foreign".into(),
            _ => unreachable!(),
        }
        assert!(
            invalid.validate().is_err(),
            "accepted {field} must correlate"
        );
    }
    let mut missing = reply.clone();
    missing.record = None;
    assert!(missing.validate().is_err());
    missing.execution = WireWorkspaceExecutionState::Missing;
    missing.validate().unwrap();
    let mut extra = reply.clone();
    extra.execution = WireWorkspaceExecutionState::Missing;
    assert!(extra.validate().is_err());
    let mut changed = reply;
    changed.operation = "f".repeat(48);
    assert!(changed.validate().is_err());
}
