use minipi_domain::session::projection::{ConversationSnapshot, ConversationState};
use serde_json::json;

use super::*;
use crate::protocol::{DecodedRecord, PiEvent, decode_record};

#[test]
fn inventory_requires_extension_source_and_request_ids_survive_recreation() {
    assert_eq!(
        has_inspection_command(
            &json!({"commands":[{"name":"subagents-inspect-rpc","source":"extension","future":true}]})
        ),
        Ok(true)
    );
    assert_eq!(
        has_inspection_command(
            &json!({"commands":[{"name":"subagents-inspect-rpc","source":"skill"}]})
        ),
        Ok(false)
    );
    assert!(
        has_inspection_command(&json!({"commands":[{"name":7,"source":"extension"}]})).is_err()
    );
    assert!(has_inspection_command(&json!({"commands":null})).is_err());
    let mut ids = std::collections::HashSet::new();
    for _ in 0..512 {
        let request = new_inspection_request("run".into(), None, 100).unwrap();
        assert!(ids.insert(request.request_id));
    }
}

fn snapshot() -> Value {
    json!({"kind":STATUS_KIND,"version":1,"generatedAt":1,
        "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,"maxStringLength":160,"maxSerializedBytes":32768},
        "omitted":{"runs":2,"children":3,"byteLimitExceeded":true},
        "runs":[{"id":"run","kind":"workflow","label":"build","state":"running","activity":{"currentTool":"read","turnCount":1},
          "children":[{"id":"step:0","kind":"host-step","label":"CI","state":"complete",
            "hostStep":{"kind":"ci","state":"done","verdict":"pass","stale":false,"report":"report.json"}}]}]})
}

#[test]
fn full_inventory_companion_links_are_typed_and_fail_closed() {
    let mut value = snapshot();
    value["observationCompanion"] = json!({"version":1,"ownerSessionUuid":"owner","epoch":"epoch"});
    value["runs"][0]["observationTarget"] = json!({"ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"opaque run","nodeId":"exact child","epoch":"epoch"});
    let PiEvent::Subagents(SubagentEvent::Snapshot(Some(decoded))) =
        widget(STATUS_WIDGET_KEY, Some(&value))
    else {
        panic!("valid companion");
    };
    assert_eq!(
        decoded.runs[0]
            .observation_target
            .as_ref()
            .unwrap()
            .identity
            .node_id,
        "exact child"
    );
    for (field, bad) in [
        ("ownerSessionUuid", "foreign"),
        ("epoch", "old"),
        ("providerId", "unknown"),
        ("nodeId", ""),
    ] {
        let mut bad_value = value.clone();
        bad_value["runs"][0]["observationTarget"][field] = json!(bad);
        malformed(STATUS_WIDGET_KEY, &bad_value);
    }
    value["observationCompanion"]["version"] = json!(2);
    malformed(STATUS_WIDGET_KEY, &value);
}
fn reply() -> Value {
    json!({"kind":INSPECT_KIND,"version":1,"requestId":"request","asyncId":"run","childId":"step:0",
        "messages":[{"role":"assistant","kind":"text","text":"answer\nsource"}],"finalOutput":"exact\noutput", "future":{"kept":true}})
}
fn widget(key: &str, payload: Option<&Value>) -> PiEvent {
    let prefix = if key == STATUS_WIDGET_KEY {
        STATUS_WIDGET_PREFIX
    } else {
        INSPECT_WIDGET_PREFIX
    };
    let lines = payload.map(|value| vec![format!("{prefix}{value}")]);
    let raw = json!({"type":"extension_ui_request","method":"setWidget","widgetKey":key,"widgetLines":lines});
    let DecodedRecord::Event(event) = decode_record(raw) else {
        panic!("event expected")
    };
    *event
}
fn malformed(key: &str, payload: &Value) {
    assert!(matches!(
        widget(key, Some(payload)),
        PiEvent::Subagents(SubagentEvent::Malformed { .. })
    ));
}

#[test]
fn valid_recursive_snapshot_keeps_activity_host_and_omission() {
    let mut value = snapshot();
    value["future"] = json!([1, 2, 3]);
    let PiEvent::Subagents(SubagentEvent::Snapshot(Some(value))) =
        widget(STATUS_WIDGET_KEY, Some(&value))
    else {
        panic!()
    };
    assert_eq!(value.omitted.runs, 2);
    assert_eq!(value.omitted.children, 3);
    assert!(value.omitted.byte_limit_exceeded);
    assert_eq!(
        value.runs[0]
            .activity
            .as_ref()
            .unwrap()
            .current_tool
            .as_deref(),
        Some("read")
    );
    assert_eq!(
        value.runs[0].children[0]
            .host_step
            .as_ref()
            .unwrap()
            .verdict,
        Some(HostMonitorVerdict::Pass)
    );
    for kind in ["subagent", "workflow", "step"] {
        for state in [
            "queued", "running", "complete", "failed", "partial", "paused", "stopped", "rejected",
        ] {
            let mut value = snapshot();
            value["runs"][0]["kind"] = json!(kind);
            value["runs"][0]["state"] = json!(state);
            assert!(matches!(
                widget(STATUS_WIDGET_KEY, Some(&value)),
                PiEvent::Subagents(SubagentEvent::Snapshot(Some(_)))
            ));
        }
    }
}

#[test]
fn rejects_malformed_unsupported_and_overbounded_status() {
    for (key, value) in [
        ("version", json!(2)),
        ("kind", json!("future")),
        ("generatedAt", json!("now")),
        ("caps", Value::Null),
    ] {
        let mut payload = snapshot();
        payload[key] = value;
        malformed(STATUS_WIDGET_KEY, &payload);
    }
    let mut payload = snapshot();
    payload["runs"][0]["label"] = json!("a".repeat(161));
    malformed(STATUS_WIDGET_KEY, &payload);
    let mut payload = snapshot();
    payload["caps"]["maxRuns"] = json!(0);
    malformed(STATUS_WIDGET_KEY, &payload);
    let mut payload = snapshot();
    payload["caps"]["maxDepth"] = json!(0);
    malformed(STATUS_WIDGET_KEY, &payload);
    let mut payload = snapshot();
    payload["runs"][0]["children"][0]["hostStep"] = Value::Null;
    malformed(STATUS_WIDGET_KEY, &payload);
    let mut payload = snapshot();
    payload["future"] = json!("a".repeat(MAX_INSPECTION_BYTES));
    malformed(STATUS_WIDGET_KEY, &payload);
    let raw = json!({"widgetKey":STATUS_WIDGET_KEY,"widgetLines":[false,format!("{STATUS_WIDGET_PREFIX}{}", snapshot())]});
    assert!(matches!(
        decode_widget(&raw),
        Some(SubagentEvent::Malformed { .. })
    ));
    for lines in [
        json!(false),
        json!("bad"),
        json!(["no-prefix"]),
        json!([format!("{STATUS_WIDGET_PREFIX}{{")]),
    ] {
        assert!(matches!(
            decode_widget(&json!({"widgetKey":STATUS_WIDGET_KEY,"widgetLines":lines})),
            Some(SubagentEvent::Malformed { .. })
        ));
    }
}

#[test]
fn inspection_caps_optional_task_and_exact_unknown_source() {
    let PiEvent::Subagents(SubagentEvent::Inspection(Some(inspection))) =
        widget(INSPECT_WIDGET_KEY, Some(&reply()))
    else {
        panic!()
    };
    assert!(inspection.reply.task.is_none());
    assert_eq!(
        inspection.reply.final_output.as_deref(),
        Some("exact\noutput")
    );
    assert_eq!(
        serde_json::from_str::<Value>(&inspection.source).unwrap()["future"],
        json!({"kept":true})
    );
    let mut payload = reply();
    payload["messages"] = json!(vec![json!({"role":"user","kind":"text","text":"x"}); 200]);
    assert!(matches!(
        widget(INSPECT_WIDGET_KEY, Some(&payload)),
        PiEvent::Subagents(SubagentEvent::Inspection(Some(_)))
    ));
    payload["messages"]
        .as_array_mut()
        .unwrap()
        .push(json!({"role":"user","kind":"text","text":"x"}));
    malformed(INSPECT_WIDGET_KEY, &payload);
    for (key, value) in [
        ("version", json!(0)),
        ("requestId", json!("bad id")),
        ("task", json!("x".repeat(2001))),
        ("finalOutput", json!("x".repeat(8001))),
    ] {
        let mut payload = reply();
        payload[key] = value;
        malformed(INSPECT_WIDGET_KEY, &payload);
    }
}

#[test]
fn emit_retract_batch_retains_bounded_replies_without_stream_widgets() {
    let mut state = ConversationState::default();
    state.drafts.prompt = "draft".into();
    state.apply(widget(STATUS_WIDGET_KEY, Some(&snapshot())));
    for index in 0..12 {
        let mut payload = reply();
        payload["requestId"] = json!(format!("request-{index}"));
        state.apply(widget(INSPECT_WIDGET_KEY, Some(&payload)));
        state.apply(widget(INSPECT_WIDGET_KEY, None));
    }
    assert_eq!(state.subagent_inspections.len(), MAX_RETAINED_INSPECTIONS);
    assert_eq!(
        state.subagent_inspections.front().unwrap().reply.request_id,
        "request-4"
    );
    assert!(state.extension_widgets.is_empty());
    assert!(state.timeline.is_empty());
    assert_eq!(state.drafts.prompt, "draft");
    let projection = ConversationSnapshot::from(&state);
    assert_eq!(projection.subagent_inspections, state.subagent_inspections);
    assert_eq!(projection.subagents, state.subagents);
    state.apply(widget(STATUS_WIDGET_KEY, None));
    assert!(state.subagents.is_none());
    let raw = json!({"type":"extension_ui_request","method":"setWidget","widgetKey":"custom","widgetLines":["plain"],"widgetPlacement":"belowEditor"});
    let DecodedRecord::Event(event) = decode_record(raw) else {
        panic!()
    };
    state.apply(*event);
    assert_eq!(state.extension_widgets["custom"].lines, ["plain"]);
    malformed(INSPECT_WIDGET_KEY, &json!({}));
    state.apply(widget(INSPECT_WIDGET_KEY, Some(&json!({}))));
    assert!(state.subagent_protocol_error.is_some());
    assert_eq!(state.timeline.len(), 1);
    assert_eq!(state.extension_widgets.len(), 1);
}

#[test]
fn command_uses_installed_parser_and_rejects_ambiguous_tokens() {
    let mut request = SubagentInspectRequest {
        request_id: "request".into(),
        async_id: "run".into(),
        child_id: Some("step:0".into()),
        lines: 200,
    };
    assert_eq!(
        inspection_command(&request).unwrap(),
        json!({"type":"prompt","message":"/subagents-inspect-rpc request run step:0 --lines 200"})
    );
    for id in [
        "",
        "--lines",
        "two tokens",
        "line\nfeed",
        "unicode\u{feff}space",
        "\0",
    ] {
        request.async_id = id.into();
        assert!(inspection_command(&request).is_err(), "{id:?}");
    }
    request.async_id = "run".into();
    request.lines = 201;
    assert!(inspection_command(&request).is_err());
    request.lines = 0;
    assert!(inspection_command(&request).is_err());
}

#[test]
fn request_correlation_rejects_foreign_child_run_and_old_request() {
    let request = SubagentInspectRequest {
        request_id: "request".into(),
        async_id: "run".into(),
        child_id: Some("step:0".into()),
        lines: 100,
    };
    let mut response: SubagentInspectReply = serde_json::from_value(reply()).unwrap();
    assert!(request.matches(&response));
    response.request_id = "old".into();
    assert!(!request.matches(&response));
    response.request_id = "request".into();
    response.child_id = None;
    assert!(!request.matches(&response));
    response.child_id = Some("step:0".into());
    response.async_id = Some("foreign".into());
    assert!(!request.matches(&response));
    response.async_id = None;
    assert!(!request.matches(&response));
    response.error = Some(InspectionError {
        code: InspectionErrorCode::NotFound,
        message: "not found".into(),
    });
    assert!(request.matches(&response));
}

#[test]
fn full_snapshot_accepts_large_tree_and_rejects_omission_and_errors() {
    let mut value = snapshot();
    value["projection"] = json!("full");
    value["omitted"] = json!({"runs":0,"children":0,"byteLimitExceeded":false});
    value["runs"] = json!((0..1100).map(|i| json!({"id":format!("r{i}"),"label":"x".repeat(100),"kind":"subagent","state":"running"})).collect::<Vec<_>>());
    assert!(matches!(
        widget(STATUS_WIDGET_KEY, Some(&value)),
        PiEvent::Subagents(SubagentEvent::Snapshot(Some(_)))
    ));
    value["omitted"]["runs"] = json!(1);
    malformed(STATUS_WIDGET_KEY, &value);
    value["omitted"]["runs"] = json!(0);
    value["projectionError"] = json!("overflow");
    malformed(STATUS_WIDGET_KEY, &value);
}

#[test]
fn full_depth_bound_is_root_zero_and_inspection_bound_is_unchanged() {
    let mut value = snapshot();
    value["projection"] = json!("full");
    value["omitted"] = json!({"runs":0,"children":0,"byteLimitExceeded":false});
    let leaf = json!({"id":"deep","kind":"step","label":"deep","state":"running"});
    let mut node = leaf.clone();
    for _ in 0..48 {
        node = json!({"id":"parent","kind":"step","label":"parent","state":"running","children":[node]});
    }
    value["runs"] = json!([node]);
    assert!(matches!(
        widget(STATUS_WIDGET_KEY, Some(&value)),
        PiEvent::Subagents(SubagentEvent::Snapshot(Some(_)))
    ));
    value["runs"][0] = json!({"id":"overflow","kind":"step","label":"parent","state":"running","children":[value["runs"][0].clone()]});
    malformed(STATUS_WIDGET_KEY, &value);
    let mut detail = reply();
    detail["future"] = json!("x".repeat(65536));
    malformed(INSPECT_WIDGET_KEY, &detail);
    value["projection"] = json!("other");
    malformed(STATUS_WIDGET_KEY, &value);
}

#[test]
fn child_history_uses_parent_decoder_and_preserves_raw_entries() {
    let entries = json!([
        {"type":"message","id":"u","parentId":null,"timestamp":"2026-10-23T00:00:00Z","message":{"role":"user","content":[{"type":"text","text":"**hello**"},{"type":"image","mimeType":"image/png","data":"aGVsbG8="}]}},
        {"type":"message","id":"a","parentId":"u","message":{"role":"assistant","content":[{"type":"thinking","thinking":"reason"},{"type":"text","text":"```rust\nlet a=1;\n```"},{"type":"toolCall","id":"call","name":"read","arguments":{"path":"a"}}]}},
        {"type":"message","id":"t","parentId":"a","message":{"role":"toolResult","toolCallId":"call","toolName":"read","isError":true,"details":{"x":1},"content":[{"type":"text","text":"failure"}]}},
        {"type":"future","id":"f","parentId":"t","opaque":{"kept":true}}
    ]);
    let mut value = reply();
    value["history"] = json!({"version":1,"sessionId":"child","leafId":"f","entries":entries,"truncated":{"earlier":false,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}});
    let PiEvent::Subagents(SubagentEvent::Inspection(Some(child))) =
        widget(INSPECT_WIDGET_KEY, Some(&value))
    else {
        panic!("inspection")
    };
    let expected =
        crate::pi::history::entry::decode_history_batch(json!({"entries":entries,"leafId":"f"}));
    assert_eq!(child.history.as_ref(), Some(&expected));
    let mut parent = ConversationState::default();
    let mut actual = ConversationState::default();
    let _ = parent.apply_history_batch(expected, minipi_domain::HistoryApplyMode::Full);
    let _ = actual.apply_history_batch(
        child.history.unwrap(),
        minipi_domain::HistoryApplyMode::Full,
    );
    assert_eq!(parent.timeline, actual.timeline);
    assert_eq!(parent.history_entries, actual.history_entries);
    value["history"]["version"] = json!(2);
    malformed(INSPECT_WIDGET_KEY, &value);
}

#[test]
fn unsupported_history_differs_from_successful_empty_history() {
    let value = reply();
    let PiEvent::Subagents(SubagentEvent::Inspection(Some(unsupported))) =
        widget(INSPECT_WIDGET_KEY, Some(&value))
    else {
        panic!("inspection")
    };
    assert!(unsupported.history.is_none());
    let mut value = value;
    value["history"] = json!({"version":1,"sessionId":"child","leafId":null,"entries":[],"truncated":{"earlier":false,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}});
    let PiEvent::Subagents(SubagentEvent::Inspection(Some(empty))) =
        widget(INSPECT_WIDGET_KEY, Some(&value))
    else {
        panic!("inspection")
    };
    assert!(empty.history.unwrap().entries.is_empty());
    value["history"]["entries"] =
        json!([{"type":"message","message":{"role":"assistant","content":"no original id"}}]);
    malformed(INSPECT_WIDGET_KEY, &value);
}

#[test]
fn child_history_selects_exact_active_branch_before_parent_replay() {
    let mut value = reply();
    let root = json!({"type":"message","id":"u","parentId":null,"message":{"role":"user","content":"task"}});
    let abandoned = json!({"type":"message","id":"a","parentId":"u","message":{"role":"assistant","content":[{"type":"toolCall","id":"wrong","name":"read","arguments":{}}]}});
    let leaf = json!({"type":"message","id":"b","parentId":"u","message":{"role":"toolResult","toolCallId":"wrong","content":"replacement"}});
    value["history"] = json!({"version":1,"leafId":"b","entries":[root,abandoned,leaf],"truncated":{"earlier":false,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}});
    let PiEvent::Subagents(SubagentEvent::Inspection(Some(child))) =
        widget(INSPECT_WIDGET_KEY, Some(&value))
    else {
        panic!("inspection")
    };
    let expected = crate::pi::history::entry::decode_history_batch(
        json!({"leafId":"b","entries":[root,leaf]}),
    );
    assert_eq!(child.history.as_ref(), Some(&expected));
    let mut actual = ConversationState::default();
    let mut parent = ConversationState::default();
    actual.apply_history_batch(
        child.history.unwrap(),
        minipi_domain::HistoryApplyMode::Full,
    );
    parent.apply_history_batch(expected, minipi_domain::HistoryApplyMode::Full);
    assert_eq!(actual.timeline, parent.timeline);
    assert_eq!(actual.history_entries, parent.history_entries);
}

#[test]
fn child_ancestry_unknown_partial_metadata_and_invalid_graphs() {
    let base = json!({"version":1,"leafId":"leaf","entries":[],"truncated":{"earlier":false,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}});
    let parse = |entries: Value, leaf: Value| {
        let mut value = base.clone();
        value["entries"] = entries;
        value["leafId"] = leaf;
        serde_json::from_value::<ChildSessionHistory>(value).unwrap()
    };
    let suffix =
        json!({"type":"custom","id":"leaf","parentId":"missing","opaque":{"original":true}});
    let mut partial = parse(json!([suffix]), json!("leaf"));
    let batch = decode_child_history(Some(&mut partial)).unwrap().unwrap();
    assert_eq!(batch.entries[0].meta.raw, suffix);
    assert!(partial.truncated.earlier);
    for leaf in [Value::Null, json!("absent")] {
        let mut unknown = parse(json!([suffix]), leaf);
        assert!(
            decode_child_history(Some(&mut unknown))
                .unwrap()
                .unwrap()
                .entries
                .is_empty()
        );
        assert!(unknown.error.is_some());
    }
    for entries in [
        json!([suffix, suffix]),
        json!([{"type":"custom","id":"leaf","parentId":"leaf"}]),
        json!([{"type":"custom","id":"leaf","parentId":42}]),
        json!([{"type":"custom","id":"leaf"}]),
    ] {
        assert!(decode_child_history(Some(&mut parse(entries, json!("leaf")))).is_err());
    }
    let entries = json!([
        {"type":"session","id":"header"},
        {"type":"message","id":"root","parentId":null,"message":{"role":"user","content":"root"}},
        {"type":"message","id":"abandoned","parentId":"root","message":{"role":"assistant","content":"WRONG"}},
        {"type":"branch_summary","id":"branch","parentId":"root","summary":"selected"},
        {"type":"compaction","id":"compaction","parentId":"branch","summary":"compacted","firstKeptEntryId":"root"},
        {"type":"future","id":"leaf","parentId":"compaction","opaque":true}
    ]);
    let batch = decode_child_history(Some(&mut parse(entries.clone(), json!("leaf"))))
        .unwrap()
        .unwrap();
    assert_eq!(
        batch
            .entries
            .iter()
            .map(|entry| entry.meta.raw.clone())
            .collect::<Vec<_>>(),
        vec![
            entries[1].clone(),
            entries[3].clone(),
            entries[4].clone(),
            entries[5].clone()
        ]
    );
}
