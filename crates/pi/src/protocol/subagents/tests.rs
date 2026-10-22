use super::*;
use crate::protocol::{DecodedRecord, PiEvent, decode_record};
use minipi_domain::session::projection::{ConversationSnapshot, ConversationState};
use serde_json::json;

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
