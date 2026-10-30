use base64::Engine as _;
use minipi_domain::{ConversationState, session::event::SessionEvent};
use serde_json::json;

use super::*;

#[test]
fn independent_session_observer_retains_its_namespace_and_partial_coverage() {
    let value = json!({"kind": OBSERVATION_KIND, "version":1, "ownerSessionUuid":"owner",
        "epoch":"epoch", "revision":1, "inventoryMode":"independent-companion",
        "coverage":{"complete":false,"modes":["native-session"],"limitations":["No inferred run identities"]},
        "roots":[{"identity":{"ownerSessionUuid":"owner","providerId":"pi-session-observer","runId":"session","nodeId":"capture"},
            "kind":"agent","label":"Observed Pi session","state":"paused","freshness":"disconnected","children":[]}],
        "activeExecutions":0,"omitted":{"roots":0,"nodes":0,"history":0}});
    let snapshot: ObservationSnapshot = serde_json::from_value(value).unwrap();
    super::snapshot(&snapshot).unwrap();
    assert!(!snapshot.coverage.complete);
    let mut foreign = snapshot;
    foreign.roots[0].identity.provider_id = "unregistered-provider".into();
    assert!(super::snapshot(&foreign).is_err());
}

#[test]
fn stream_capture_decodes_exact_ids_and_rejects_unbounded_or_uncommitted_identity() {
    let value = json!({"kind": OBSERVATION_INSPECTION_KIND, "version":1,"requestId":"inspect",
        "target":{"epoch":"epoch","ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"run","nodeId":"attempt-node"},
        "revision":2,"messages":[],"fields":{"task":"absent","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},
        "stream":{"attempt":"attempt","sequence":4,"sessionId":"child","committedThrough":"record",
          "messages":[{"key":"message:0","role":"assistant","kind":"text","text":"increment","phase":"complete","canonicalId":"record"}]}});
    let decode = |value: &Value| {
        decode_widget(&json!({"widgetKey": OBSERVATION_INSPECT_WIDGET_KEY,
            "widgetLines":[format!("{OBSERVATION_INSPECT_WIDGET_PREFIX}{value}")]}))
        .unwrap()
    };
    let SubagentEvent::Observation(ObservationEvent::Inspection(Some(inspection))) = decode(&value)
    else {
        panic!("expected a bounded stream inspection");
    };
    assert_eq!(
        inspection.reply.stream.as_ref().unwrap().messages[0]
            .canonical_id
            .as_deref(),
        Some("record")
    );
    assert!(inspection.source.contains("increment"));
    let mut bad = value.clone();
    bad["stream"]["messages"][0]["phase"] = json!("streaming");
    assert!(matches!(decode(&bad), SubagentEvent::Malformed { .. }));
    bad = value.clone();
    bad["stream"]["messages"][0]["text"] = json!("😀".repeat(MAX_CONTENT_BYTES / 4 + 1));
    assert!(matches!(decode(&bad), SubagentEvent::Malformed { .. }));
    bad = value.clone();
    bad["stream"]["messages"] = json!(vec![value["stream"]["messages"][0].clone(); 33]);
    assert!(matches!(decode(&bad), SubagentEvent::Malformed { .. }));
    bad = value.clone();
    bad["stream"]["sequence"] = json!(9_007_199_254_740_992_u64);
    assert!(matches!(decode(&bad), SubagentEvent::Malformed { .. }));
    bad = value.clone();
    bad["stream"]["messages"][0]["messageKey"] = json!("message");
    assert!(
        matches!(decode(&bad), SubagentEvent::Malformed { .. }),
        "grouping needs an original offset"
    );
    bad["stream"]["messages"][0]["blockOffset"] = json!(0);
    let mut duplicate = bad["stream"]["messages"][0].clone();
    duplicate["key"] = json!("different-display-key");
    bad["stream"]["messages"]
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    assert!(
        matches!(decode(&bad), SubagentEvent::Malformed { .. }),
        "display keys cannot conceal duplicate message slots"
    );
    let mut legacy = value;
    legacy.as_object_mut().unwrap().remove("stream");
    assert!(!matches!(decode(&legacy), SubagentEvent::Malformed { .. }));
}

#[test]
fn execution_boundary_failure_and_recoverable_loss_are_optional_bounded_evidence() {
    let mut value = json!({"kind":OBSERVATION_INSPECTION_KIND,"version":1,"requestId":"inspect",
        "target":{"epoch":"epoch","ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"run","nodeId":"node"},
        "revision":1,"executionError":"Subagent timed out after 1800000ms.",
        "history":{"version":1,"sessionId":"child","leafId":null,"executionLeafId":"final-A","entries":[],
            "truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}},
        "fields":{"task":"absent","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},
        "stream":{"attempt":"attempt","sequence":1,"sessionId":"child",
            "contentLoss":{"canonicalIds":["actual-record"],"unidentified":false},"messages":[]}});
    let decode = |v: &Value| {
        decode_widget(&json!({"widgetKey":OBSERVATION_INSPECT_WIDGET_KEY,
        "widgetLines":[format!("{OBSERVATION_INSPECT_WIDGET_PREFIX}{v}")]}))
        .unwrap()
    };
    let SubagentEvent::Observation(ObservationEvent::Inspection(Some(inspection))) = decode(&value)
    else {
        panic!("new optional evidence decodes");
    };
    assert_eq!(
        inspection
            .reply
            .history
            .unwrap()
            .execution_leaf_id
            .as_deref(),
        Some("final-A")
    );
    assert_eq!(
        inspection.reply.execution_error.as_deref(),
        Some("Subagent timed out after 1800000ms.")
    );
    value["stream"]["contentLoss"]["canonicalIds"] = json!(["same", "same"]);
    assert!(matches!(decode(&value), SubagentEvent::Malformed { .. }));
    value["stream"]["contentLoss"]["canonicalIds"] = json!([]);
    value["history"]["executionLeafId"] = json!("");
    assert!(matches!(decode(&value), SubagentEvent::Malformed { .. }));
    value["history"]
        .as_object_mut()
        .unwrap()
        .remove("executionLeafId");
    value.as_object_mut().unwrap().remove("executionError");
    value["stream"]
        .as_object_mut()
        .unwrap()
        .remove("contentLoss");
    assert!(
        !matches!(decode(&value), SubagentEvent::Malformed { .. }),
        "old producer remains readable"
    );
}

// A receipt alone is not native provenance. Bind its exact bytes and the audited
// producer, SDK, bridge and scripted fixture before decoding. The script/trace
// still need independent review; self-reported consumed/liveness JSON is not
// proof of native execution.
fn native_evidence(variable: &str, scenario: &str) -> Value {
    let file = std::env::var_os(variable).expect("source-bound native capture receipt");
    let verifier = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tools/native-fixtures/native-evidence.mjs");
    let result = std::process::Command::new(
        std::env::var_os("MINIPI_NODE_PATH").unwrap_or_else(|| "node".into()),
    )
    .arg(verifier)
    .arg("verify")
    .arg(&file)
    .arg(scenario)
    .output()
    .expect("run native capture provenance verifier");
    assert!(
        result.status.success(),
        "native capture provenance failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
}

#[test]
#[ignore = "requires a source-bound native producer and bridge frame receipt"]
fn actual_native_producer_bridge_frames_decode_with_exact_six_inspections() {
    let value = native_evidence("MINIPI_OBSERVER_NATIVE_WIRE_EVIDENCE", "wire");
    let mut state = ConversationState::default();
    let mut inspection_emits = 0;
    let mut inspection_retractions = 0;
    for raw in value["frames"].as_array().unwrap() {
        if raw["widgetKey"] == OBSERVATION_INSPECT_WIDGET_KEY {
            if raw["widgetLines"].is_array() {
                inspection_emits += 1;
            } else {
                inspection_retractions += 1;
            }
        }
        let event = decode_widget(raw).expect("dedicated app-owned observation frame");
        assert!(
            !matches!(event, SubagentEvent::Malformed { .. }),
            "{event:?}"
        );
        state.apply(SessionEvent::Subagents(event));
        assert!(!state.has_retained_extension_work());
    }
    assert_eq!(inspection_emits, 6);
    assert_eq!(inspection_retractions, 6);
    let snapshot = state.subagent_observation.snapshot.as_ref().unwrap();
    assert_eq!(
        snapshot.owner_session_uuid,
        value["ownerSessionUuid"].as_str().unwrap()
    );
    fn count(nodes: &[ObservationNode]) -> usize {
        nodes
            .iter()
            .map(|node| {
                usize::from(node.kind == ObservationNodeKind::Agent) + count(&node.children)
            })
            .sum()
    }
    assert_eq!(
        count(&snapshot.roots),
        value["expectedExecutions"].as_u64().unwrap() as usize
    );
    assert_eq!(count(&snapshot.roots), 6, "six native executions required");
    assert_eq!(snapshot.active_executions, 0);
    fn contains(nodes: &[ObservationNode], identity: &ObservationIdentity) -> bool {
        nodes.iter().any(|node| {
            (node.kind == ObservationNodeKind::Agent && &node.identity == identity)
                || contains(&node.children, identity)
        })
    }
    let mut request_ids = std::collections::HashSet::new();
    let mut targets = std::collections::HashSet::new();
    for detail in &state.subagent_observation.inspections {
        assert!(request_ids.insert(detail.reply.request_id.clone()));
        assert!(targets.insert(serde_json::to_string(&detail.reply.target).unwrap()));
        assert!(contains(&snapshot.roots, &detail.reply.target.identity));
        assert_eq!(detail.reply.target.epoch, snapshot.epoch);
        assert_eq!(
            detail.reply.target.identity.owner_session_uuid,
            snapshot.owner_session_uuid
        );
    }
    let mut outputs = state
        .subagent_observation
        .inspections
        .iter()
        .map(|detail| {
            detail
                .reply
                .final_output
                .clone()
                .expect("canonical native execution output")
        })
        .collect::<Vec<_>>();
    outputs.sort();
    let mut expected = value["expectedOutputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect::<Vec<_>>();
    expected.sort();
    assert_eq!(outputs.len(), 6);
    assert_eq!(outputs, expected);
    assert!(
        !state.has_retained_extension_work(),
        "the observation feed does not grant retirement authority"
    );
}

#[test]
#[ignore = "requires a source-bound native child control and bridge receipt"]
fn actual_native_child_control_frames_keep_exact_receipt_and_grant_no_liveness() {
    let value = native_evidence("MINIPI_NATIVE_CONTROL_EVIDENCE", "control");
    let mut state = ConversationState::default();
    let mut controls = 0;
    for raw in value["frames"].as_array().unwrap() {
        let event = decode_widget(raw).expect("app-owned frame");
        assert!(
            !matches!(event, SubagentEvent::Malformed { .. }),
            "{event:?}"
        );
        if matches!(
            &event,
            SubagentEvent::Observation(ObservationEvent::Control(Some(_)))
        ) {
            controls += 1;
            let SubagentEvent::Observation(ObservationEvent::Control(Some(receipt))) = &event
            else {
                unreachable!()
            };
            assert_eq!(receipt.request_id, "native-explicit-steer");
            assert_eq!(
                serde_json::to_value(&receipt.target).unwrap(),
                value["target"]
            );
        }
        state.apply(SessionEvent::Subagents(event));
        assert!(!state.has_retained_extension_work());
    }
    assert_eq!(controls, 2);
    let receipt = state.subagent_observation.control_receipts.back().unwrap();
    assert_eq!(receipt.request_id, "native-explicit-steer");
    assert_eq!(receipt.state, ControlDeliveryState::Delivered);
    assert_eq!(
        serde_json::to_value(&receipt.target).unwrap(),
        value["target"]
    );
    assert_eq!(value["consumed"][0]["text"], value["message"]);
    assert_eq!(value["consumed"].as_array().unwrap().len(), 1);
    assert_eq!(
        state
            .subagent_observation
            .snapshot
            .as_ref()
            .unwrap()
            .active_executions,
        0
    );
    assert!(!state.has_retained_extension_work());
}

#[test]
#[ignore = "requires a source-bound native RPC outliving receipt"]
fn actual_native_rpc_parent_settles_while_child_activity_and_output_decode() {
    let value = native_evidence("MINIPI_NATIVE_OUTLIVE_EVIDENCE", "outlive");
    assert_eq!(value["parentState"]["isStreaming"], false);
    assert_eq!(value["liveness"]["active"], true);
    assert_eq!(value["liveness"]["subagentsRegistered"], true);
    let mut state = ConversationState::default();
    let mut live_seen = false;
    for raw in value["frames"].as_array().unwrap() {
        let Some(event) = decode_widget(raw) else {
            continue;
        };
        assert!(
            !matches!(event, SubagentEvent::Malformed { .. }),
            "native frame failed to decode: {event:?}"
        );
        state.apply(SessionEvent::Subagents(event));
        live_seen |= state
            .subagent_observation
            .snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.active_executions > 0);
        assert!(
            !state.has_retained_extension_work(),
            "observer activity does not supply the registered liveness authority"
        );
    }
    assert!(live_seen);
    assert_eq!(
        state
            .subagent_observation
            .snapshot
            .as_ref()
            .unwrap()
            .active_executions,
        0
    );
    for (key, expected) in [
        ("detail", "OUTLIVING_NATIVE_DESCENDANT_OUTPUT"),
        ("nestedDetail", "EXACT_NATIVE_GRANDCHILD_OUTPUT"),
    ] {
        let request_id = value[key]["requestId"]
            .as_str()
            .expect("direct and nested execution details are required");
        let detail = state
            .subagent_observation
            .inspections
            .iter()
            .find(|detail| detail.reply.request_id == request_id)
            .expect("exact native request remains in the retained inspection ledger");
        assert_eq!(detail.reply.final_output.as_deref(), Some(expected));
        assert_eq!(
            serde_json::to_value(&detail.reply.target).unwrap(),
            value[key]["target"]
        );
        assert_eq!(
            detail.reply.target.identity.owner_session_uuid,
            value["parentState"]["sessionId"].as_str().unwrap()
        );
    }
}

fn fixture() -> Value {
    json!({"kind":OBSERVATION_KIND,"version":1,"ownerSessionUuid":"owner","epoch":"epoch-a","revision":2,
        "coverage":{"complete":false,"modes":["single","delegated"],"limitations":["Fixture coverage"]},
        "roots":[{"identity":{"ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"one","nodeId":"root"},
            "kind":"run","label":"single","state":"complete","children":[
                {"identity":{"ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"one","nodeId":"child:0"},
                 "parent":{"ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"one","nodeId":"root"},
                 "kind":"agent","label":"worker","state":"complete","children":[]}
            ]}],"activeExecutions":0,"omitted":{"roots":0,"nodes":0,"history":0}})
}
fn frame(value: &Value) -> SubagentEvent {
    decode_widget(&json!({"widgetKey":OBSERVATION_WIDGET_KEY,"widgetLines":[format!("{OBSERVATION_WIDGET_PREFIX}{value}")]})).unwrap()
}
fn apply(state: &mut ConversationState, value: &Value) {
    state.apply(SessionEvent::Subagents(frame(value)));
}

#[test]
fn observation_revisions_epochs_and_disconnect_retain_facts_without_retirement_authority() {
    let mut state = ConversationState::default();
    let mut value = fixture();
    value["roots"][0]["children"][0]["state"] = json!("running");
    value["activeExecutions"] = json!(1);
    apply(&mut state, &value);
    assert!(state.subagent_observation.connected);
    assert!(
        !state.has_retained_extension_work(),
        "Observation is not the registered liveness provider"
    );
    value["revision"] = json!(1);
    value["roots"][0]["label"] = json!("obsolete");
    apply(&mut state, &value);
    assert_eq!(
        state
            .subagent_observation
            .snapshot
            .as_ref()
            .unwrap()
            .revision,
        2
    );
    value["epoch"] = json!("replacement");
    apply(&mut state, &value);
    value["epoch"] = json!("epoch-a");
    value["revision"] = json!(99);
    apply(&mut state, &value);
    assert_eq!(
        state.subagent_observation.snapshot.as_ref().unwrap().epoch,
        "replacement"
    );
    state.apply(SessionEvent::Subagents(SubagentEvent::Observation(
        ObservationEvent::Snapshot(None),
    )));
    assert!(!state.subagent_observation.connected);
    let retained = &state.subagent_observation.snapshot.as_ref().unwrap().roots[0].children[0];
    assert_eq!(retained.freshness, Some(ObservationFreshness::Disconnected));
    assert_eq!(
        retained.state,
        minipi_domain::session::subagents::SubagentState::Running
    );
}

#[test]
fn identities_parents_duplicate_nodes_and_oversize_frames_are_validated_at_pi_boundary() {
    for mutate in 0..7 {
        let mut value = fixture();
        match mutate {
            0 => {
                value["roots"][0]["children"][0]["identity"]["ownerSessionUuid"] = json!("foreign")
            }
            1 => value["roots"][0]["children"][0]["parent"]["nodeId"] = json!("wrong"),
            2 => {
                let duplicate = value["roots"][0]["children"][0].clone();
                value["roots"][0]["children"]
                    .as_array_mut()
                    .unwrap()
                    .push(duplicate);
            }
            3 => value["revision"] = json!(MAX_REVISION + 1),
            4 => value["future"] = json!("x".repeat(MAX_INSPECTION_BYTES)),
            5 => value["omitted"]["history"] = json!(MAX_REVISION + 1),
            _ => value["activeExecutions"] = json!(MAX_REVISION + 1),
        }
        assert!(
            matches!(frame(&value), SubagentEvent::Malformed { .. }),
            "case {mutate}"
        );
    }
    let mut value = fixture();
    value["future"] = json!({"compatible":true});
    assert!(matches!(
        frame(&value),
        SubagentEvent::Observation(ObservationEvent::Snapshot(Some(_)))
    ));
}

#[test]
fn encoded_command_preserves_opaque_identifiers_and_inspection_retraction_preserves_exact_source() {
    let request = ObservationInspectRequest {
        request_id: "inspect_42".into(),
        limit: 100,
        target: ObservationTarget {
            epoch: "epoch-a".into(),
            identity: ObservationIdentity {
                owner_session_uuid: "owner".into(),
                provider_id: "pi-subagents".into(),
                run_id: "opaque --id / 空格".into(),
                node_id: "child:0".into(),
            },
        },
    };
    let command = inspection_command(&request).unwrap();
    let encoded = command["message"]
        .as_str()
        .unwrap()
        .strip_prefix("/minipi-subagents-inspect ")
        .unwrap();
    assert!(!encoded.contains(char::is_whitespace));
    let decoded: ObservationInspectRequest = serde_json::from_slice(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(encoded)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(request, decoded);
    let detail = json!({"kind":OBSERVATION_INSPECTION_KIND,"version":1,"requestId":request.request_id,"target":request.target,
        "revision":2,"nodeKind":"agent","task":"任务\nexact","messages":[],"finalOutput":"output",
        "fields":{"task":"available","transcript":"absent","output":"available"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},"future":{"original":true}});
    let source = serde_json::to_string_pretty(&detail).unwrap();
    let event = decode_widget(&json!({"widgetKey":OBSERVATION_INSPECT_WIDGET_KEY,"widgetLines":[format!("{OBSERVATION_INSPECT_WIDGET_PREFIX}{source}")]})).unwrap();
    let mut state = ConversationState::default();
    apply(&mut state, &fixture());
    state.apply(SessionEvent::Subagents(event));
    state.apply(SessionEvent::Subagents(
        decode_widget(&json!({"widgetKey":OBSERVATION_INSPECT_WIDGET_KEY})).unwrap(),
    ));
    assert_eq!(state.subagent_observation.inspections.len(), 1);
    let received = state.subagent_observation.inspections.back().unwrap();
    assert_eq!(received.source, source);
    assert!(request.matches(&received.reply));
}

#[test]
fn child_control_command_preserves_text_and_bounds_the_actual_frame() {
    let target: ObservationTarget = serde_json::from_value(json!({"ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"same name / 空格","nodeId":"child:0","epoch":"epoch-a"})).unwrap();
    let request = new_steer_request(target.clone(), "  exact 😀\n".into()).unwrap();
    let command = steer_command(&request).unwrap();
    let encoded = command["message"]
        .as_str()
        .unwrap()
        .strip_prefix("/minipi-subagents-steer ")
        .unwrap();
    let decoded: ObservationSteerRequest = serde_json::from_slice(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(encoded)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(decoded, request);
    assert!(serde_json::to_vec(&command).unwrap().len() < MAX_INSPECTION_BYTES);
    for text in [" \n".to_owned(), "😀".repeat(2049), "\0".repeat(8000)] {
        assert!(new_steer_request(target.clone(), text).is_err());
    }
}

#[test]
fn control_receipts_are_correlated_and_retraction_does_not_clear_or_grant_liveness() {
    let mut state = ConversationState::default();
    apply(&mut state, &fixture());
    let target = json!({"ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"one","nodeId":"child:0","epoch":"epoch-a"});
    let receipt = json!({"kind":OBSERVATION_CONTROL_KIND,"version":1,"requestId":"control-42","target":target,"state":"queued"});
    let event = decode_widget(&json!({"widgetKey":OBSERVATION_CONTROL_WIDGET_KEY,"widgetLines":[format!("{OBSERVATION_CONTROL_WIDGET_PREFIX}{receipt}")]})).unwrap();
    state.apply(SessionEvent::Subagents(event));
    state.apply(SessionEvent::Subagents(
        decode_widget(&json!({"widgetKey":OBSERVATION_CONTROL_WIDGET_KEY})).unwrap(),
    ));
    assert_eq!(state.subagent_observation.control_receipts.len(), 1);
    assert_eq!(
        state.subagent_observation.control_receipts[0].state,
        ControlDeliveryState::Queued
    );
    let mut foreign = receipt;
    foreign["target"]["epoch"] = json!("wrong");
    foreign["state"] = json!("delivered");
    state.apply(SessionEvent::Subagents(decode_widget(&json!({"widgetKey":OBSERVATION_CONTROL_WIDGET_KEY,"widgetLines":[format!("{OBSERVATION_CONTROL_WIDGET_PREFIX}{foreign}")]})).unwrap()));
    assert_eq!(
        state.subagent_observation.control_receipts[0].state,
        ControlDeliveryState::Queued
    );
    assert!(!state.has_retained_extension_work());
}

#[test]
fn observed_external_history_selects_active_branch_and_copy_records() {
    let entries = json!([
        {"type":"message","id":"u","parentId":null,"message":{"role":"user","content":"task"}},
        {"type":"message","id":"a","parentId":"u","message":{"role":"assistant","content":"abandoned"}},
        {"type":"custom","id":"b","parentId":"u","opaque":{"kept":true}}
    ]);
    let detail = json!({"kind":OBSERVATION_INSPECTION_KIND,"version":1,"requestId":"inspect","target":{"epoch":"epoch-a","ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"run","nodeId":"node"},"revision":2,"nodeKind":"agent","messages":[],"fields":{"task":"absent","transcript":"available","output":"absent"},"truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},"history":{"version":1,"leafId":"b","entries":entries,"truncated":{"earlier":false,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}}});
    let event = decode_widget(&json!({"widgetKey":OBSERVATION_INSPECT_WIDGET_KEY,"widgetLines":[format!("{OBSERVATION_INSPECT_WIDGET_PREFIX}{detail}")]})).unwrap();
    let SubagentEvent::Observation(ObservationEvent::Inspection(Some(child))) = event else {
        panic!("{event:?}")
    };
    assert_eq!(
        child.reply.history.unwrap().entries,
        vec![entries[0].clone(), entries[2].clone()]
    );
    let expected = crate::history::entry::decode_history_batch(
        json!({"leafId":"b","entries":[entries[0],entries[2]]}),
    );
    assert_eq!(child.history, Some(expected));
}

#[test]
fn structured_tool_identity_content_and_legacy_decode_with_bounded_evidence() {
    let mut value = json!({"kind":OBSERVATION_INSPECTION_KIND,"version":1,"requestId":"inspect",
    "target":{"epoch":"epoch","ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"run","nodeId":"node"},
    "revision":1,"messages":[],"fields":{"task":"absent","transcript":"available","output":"absent"},
    "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},
    "stream":{"attempt":"attempt","sequence":1,"sessionId":"child","messages":[
        {"key":"display-key","role":"assistant","kind":"toolCall","name":"bash","text":"{}","toolCallId":"actual-call","content":[{"type":"toolCall","id":"actual-call","name":"bash","arguments":{}}],"phase":"streaming"}
    ]}});
    let decode = |value: &Value| {
        decode_widget(&json!({"widgetKey":OBSERVATION_INSPECT_WIDGET_KEY,"widgetLines":[format!("{OBSERVATION_INSPECT_WIDGET_PREFIX}{value}")]})).unwrap()
    };
    let SubagentEvent::Observation(ObservationEvent::Inspection(Some(inspection))) = decode(&value)
    else {
        panic!("structured reply");
    };
    let message = &inspection.reply.stream.unwrap().messages[0];
    assert_eq!(message.tool_call_id.as_deref(), Some("actual-call"));
    assert_eq!(message.content.as_ref().unwrap()[0]["id"], "actual-call");
    let mut bad = value.clone();
    bad["stream"]["messages"][0]["toolCallId"] = json!("");
    assert!(matches!(decode(&bad), SubagentEvent::Malformed { .. }));
    bad = value.clone();
    bad["stream"]["messages"][0]["content"] =
        json!([{"type":"text","text":"x".repeat(MAX_CONTENT_BYTES)}]);
    assert!(matches!(decode(&bad), SubagentEvent::Malformed { .. }));
    value["stream"]["messages"][0]
        .as_object_mut()
        .unwrap()
        .remove("toolCallId");
    value["stream"]["messages"][0]
        .as_object_mut()
        .unwrap()
        .remove("content");
    assert!(!matches!(decode(&value), SubagentEvent::Malformed { .. }));
}

#[test]
fn long_detail_keeps_structured_content_and_does_not_expand_inventory_budget() {
    let value = json!({"kind": OBSERVATION_INSPECTION_KIND, "version":1,"requestId":"inspect",
        "target":{"epoch":"epoch","ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"run","nodeId":"node"},
        "revision":1,"messages":[],"fields":{"task":"absent","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},
        "stream":{"attempt":"attempt","sequence":1,"sessionId":"child","messages":[
          {"key":"message:1","blockOffset":1,"role":"assistant","kind":"text","text":"文".repeat(24000),"phase":"streaming",
           "content":[{"type":"thinking","thinking":"文".repeat(24000)}]}]}});
    let source = value.to_string();
    assert!(source.len() > MAX_INSPECTION_BYTES);
    let SubagentEvent::Observation(ObservationEvent::Inspection(Some(inspection))) = decode_widget(&json!({
        "widgetKey":OBSERVATION_INSPECT_WIDGET_KEY,"widgetLines":[format!("{OBSERVATION_INSPECT_WIDGET_PREFIX}{source}")]
    })).unwrap() else { panic!("long structured observation must decode"); };
    assert_eq!(
        inspection.reply.stream.as_ref().unwrap().messages[0].block_offset,
        Some(1)
    );
    assert_eq!(inspection.source, source);
    assert!(matches!(
        decode_widget(&json!({"widgetKey":OBSERVATION_WIDGET_KEY,
        "widgetLines":[format!("{OBSERVATION_WIDGET_PREFIX}{source}")]})),
        Some(SubagentEvent::Malformed { .. })
    ));
}

#[test]
fn native_companion_mode_is_explicitly_supported_without_claiming_full_inventory() {
    let mut value = fixture();
    value["inventoryMode"] = json!("native-tree-companion");
    let SubagentEvent::Observation(ObservationEvent::Snapshot(Some(snapshot))) = frame(&value)
    else {
        panic!("native companion must decode");
    };
    assert!(!snapshot.coverage.complete);
    assert_eq!(
        snapshot.inventory_mode.as_deref(),
        Some("native-tree-companion")
    );
    value["inventoryMode"] = json!("guess-a-tree");
    assert!(matches!(frame(&value), SubagentEvent::Malformed { .. }));
}

#[test]
fn original_child_envelopes_are_bounded_correlated_and_backward_compatible() {
    let mut value = json!({"kind":OBSERVATION_INSPECTION_KIND,"version":1,"requestId":"inspect",
    "target":{"epoch":"epoch","ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"run","nodeId":"node"},
    "revision":1,"messages":[],"fields":{"task":"absent","transcript":"available","output":"absent"},
    "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},
    "stream":{"attempt":"attempt","sequence":1,"sessionId":"child","messages":[
        {"key":"tool","role":"toolResult","kind":"toolResult","toolCallId":"actual","name":"read","text":"output","phase":"complete",
         "rawMessage":{"role":"toolResult","toolCallId":"actual","toolName":"read","content":[{"type":"text","text":"output"}],"details":{"keep":true},"durationMs":1200}}
    ]}});
    let decode = |value: &Value| {
        decode_widget(&json!({"widgetKey":OBSERVATION_INSPECT_WIDGET_KEY,"widgetLines":[format!("{OBSERVATION_INSPECT_WIDGET_PREFIX}{value}")]})).unwrap()
    };
    let SubagentEvent::Observation(ObservationEvent::Inspection(Some(detail))) = decode(&value)
    else {
        panic!("original envelope")
    };
    assert_eq!(
        detail.reply.stream.as_ref().unwrap().messages[0]
            .raw_message
            .as_ref()
            .unwrap()["details"]["keep"],
        true
    );
    value["stream"]["messages"][0]["rawMessage"]["role"] = json!("assistant");
    assert!(matches!(decode(&value), SubagentEvent::Malformed { .. }));
    value["stream"]["messages"][0]
        .as_object_mut()
        .unwrap()
        .remove("rawMessage");
    value["stream"]["messages"][0]["toolEvent"] = json!({"type":"tool_execution_update","toolCallId":"actual","toolName":"read","partialResult":{"content":[{"type":"text","text":"partial"}],"details":{"keep":true}}});
    assert!(
        matches!(decode(&value), SubagentEvent::Malformed { .. }),
        "progress event cannot claim completion"
    );
    value["stream"]["messages"][0]["phase"] = json!("streaming");
    assert!(!matches!(decode(&value), SubagentEvent::Malformed { .. }));
    value["stream"]["messages"][0]["rawMessage"] =
        json!({"role":"toolResult","toolCallId":"actual","content":[]});
    assert!(
        matches!(decode(&value), SubagentEvent::Malformed { .. }),
        "one projection cannot carry two contradictory originals"
    );
    value["stream"]["messages"][0]
        .as_object_mut()
        .unwrap()
        .remove("rawMessage");
    value["stream"]["messages"][0]["toolEvent"]["toolCallId"] = json!("foreign");
    assert!(matches!(decode(&value), SubagentEvent::Malformed { .. }));
    value["stream"]["messages"][0]["toolEvent"]["toolCallId"] = json!("actual");
    value["stream"]["messages"][0]["toolEvent"]["isError"] = json!(true);
    assert!(
        matches!(decode(&value), SubagentEvent::Malformed { .. }),
        "outer success cannot contradict original failure"
    );
    value["stream"]["messages"][0]["isError"] = json!(true);
    value["stream"]["messages"][0]["content"] = json!([{"type":"text","text":"wrong payload"}]);
    assert!(
        matches!(decode(&value), SubagentEvent::Malformed { .. }),
        "outer content cannot contradict original output"
    );
    value["stream"]["messages"][0]
        .as_object_mut()
        .unwrap()
        .remove("content");
    value["stream"]["messages"][0]["toolEvent"]["partialResult"]["huge"] =
        json!("x".repeat(MAX_CONTENT_BYTES));
    assert!(matches!(decode(&value), SubagentEvent::Malformed { .. }));
    value["stream"]["messages"][0]
        .as_object_mut()
        .unwrap()
        .remove("toolEvent");
    assert!(
        !matches!(decode(&value), SubagentEvent::Malformed { .. }),
        "older bounded producers still decode"
    );
}
