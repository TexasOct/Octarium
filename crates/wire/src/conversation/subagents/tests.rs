use super::*;

#[test]
fn subagent_snapshot_roundtrips_owned_values() {
    let snapshot = domain_subagents::SubagentSnapshot {
        kind: "subagents".into(),
        observation_companion: None,
        version: 3,
        generated_at: 12.5,
        caps: domain_subagents::SubagentCaps {
            max_runs: 4,
            max_children_per_node: 4,
            max_depth: 2,
            max_string_length: 1_024,
            max_serialized_bytes: 8_192,
        },
        omitted: domain_subagents::SubagentOmitted {
            runs: 0,
            children: 0,
            byte_limit_exceeded: false,
        },
        runs: Vec::new(),
    };
    let wire = WireSubagentSnapshot::from(&snapshot);
    let json = serde_json::to_value(&wire).unwrap();
    assert_eq!(json["generatedAt"], 12.5);
    assert_eq!(json["caps"]["maxDepth"], 2);
    let restored: domain_subagents::SubagentSnapshot = wire.into();
    assert_eq!(restored.version, 3);
}

#[test]
fn inspect_request_keeps_flattened_identity() {
    let wire = WireObservationInspectRequest {
        request_id: "request-1".into(),
        target: WireObservationTarget {
            identity: WireObservationIdentity {
                owner_session_uuid: "session-1".into(),
                provider_id: "provider-1".into(),
                run_id: "run-1".into(),
                node_id: "node-1".into(),
            },
            epoch: "epoch-1".into(),
        },
        limit: 20,
    };
    let json = serde_json::to_value(&wire).unwrap();
    assert_eq!(json["requestId"], "request-1");
    assert_eq!(json["target"]["ownerSessionUuid"], "session-1");
    assert_eq!(json["target"]["epoch"], "epoch-1");
}

#[test]
fn execution_owned_evidence_stays_off_the_wire() {
    let message = WireInspectionMessage {
        raw_message: None,
        tool_event: None,
        tool_call_id: None,
        content: None,
        phase: None,
        role: "assistant".into(),
        kind: WireInspectionMessageKind::Text,
        text: "hello".into(),
        name: None,
        is_error: None,
    };
    let json = serde_json::to_value(&message).unwrap();
    assert!(json.get("normalized").is_none());
}
