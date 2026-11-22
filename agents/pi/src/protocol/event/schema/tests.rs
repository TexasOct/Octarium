use octarium_domain::session::message::{MessageDelta, MessageVisibility};
use serde_json::json;

use super::*;
use crate::protocol::{DecodedRecord, decode_record};

fn event(raw: Value) -> PiEvent {
    let DecodedRecord::Event(event) = decode_record(raw) else {
        panic!("expected event")
    };
    *event
}

#[test]
fn event_wire_discriminators_and_retry_aliases() {
    for kind in [
        "session_info_changed",
        "thinking_level_changed",
        "agent_start",
        "agent_end",
        "agent_settled",
        "turn_start",
        "turn_end",
        "message_start",
        "message_update",
        "message_end",
        "tool_execution_start",
        "tool_execution_update",
        "tool_execution_end",
        "queue_update",
        "auto_retry_start",
        "auto_retry_end",
        "summarization_retry_scheduled",
        "summarization_retry_attempt_start",
        "summarization_retry_finished",
        "compaction_start",
        "compaction_end",
        "extension_ui_request",
        "extension_error",
        "bash_execution_update",
    ] {
        let raw = json!({"type":kind,"level":"future","method":"notify","extra":{"keep":[1]}});
        assert!(
            matches!(
                serde_json::from_value::<EventWire>(raw.clone()).unwrap(),
                EventWire::Known(_)
            ),
            "{kind}"
        );
        assert!(!matches!(event(raw), PiEvent::Unknown(_)), "{kind}");
    }
    for kind in [
        "auto_retry_start",
        "summarization_retry_scheduled",
        "summarization_retry_attempt_start",
    ] {
        let raw = json!({"type":kind,"extra":[1]});
        assert!(
            matches!(event(raw.clone()), PiEvent::RetryStart { raw: original } if original == raw)
        );
    }
    assert!(matches!(
        event(json!({"type":"summarization_retry_finished","success":false})),
        PiEvent::RetryEnd { success: true, .. }
    ));
    assert!(matches!(
        event(json!({"type":"auto_retry_end","success":false})),
        PiEvent::RetryEnd { success: false, .. }
    ));
}

#[test]
fn event_wire_malformed_fields_keep_semantic_defaults() {
    for bad in [Value::Null, json!(42), json!("true"), json!([]), json!({})] {
        assert!(matches!(
            event(json!({"type":"agent_end","willRetry":bad})),
            PiEvent::AgentEnd { will_retry: false }
        ));
        assert!(matches!(
            event(json!({"type":"auto_retry_end","success":bad})),
            PiEvent::RetryEnd { success: true, .. }
        ));
        assert!(
            matches!(event(json!({"type":"tool_execution_end","toolCallId":42,"toolName":42,"isError":bad})), PiEvent::ToolEnd { tool_call_id, tool_name, result: Value::Null, is_error: false, execution_duration: None } if tool_call_id.is_empty() && tool_name == "unknown tool")
        );
        let raw = json!({"type":"compaction_end","result":bad,"aborted":bad,"willRetry":bad,"errorMessage":42});
        assert!(
            matches!(event(raw.clone()), PiEvent::CompactionEnd { result, aborted: false, will_retry: false, error_message: None, raw: original } if result == (!bad.is_null()).then_some(bad) && original == raw)
        );
    }
    assert!(matches!(
        event(json!({"type":"auto_retry_end"})),
        PiEvent::RetryEnd { success: true, .. }
    ));
    assert!(matches!(
        event(json!({"type":"compaction_end"})),
        PiEvent::CompactionEnd { result: None, .. }
    ));
    assert!(
        matches!(event(json!({"type":"queue_update","steering":[3,"a",null,"b"],"followUp":false})), PiEvent::QueueUpdate { steering, follow_up } if steering == ["a", "b"] && follow_up.is_empty())
    );
    for (error, message, expected) in [
        (json!("first"), json!("second"), "first"),
        (json!(false), json!("second"), "second"),
        (json!(null), json!(42), "Extension error"),
        (json!(""), json!("second"), ""),
    ] {
        let raw = json!({"type":"extension_error","error":error,"message":message,"extra":true});
        assert!(
            matches!(event(raw.clone()), PiEvent::ExtensionError { message, raw: original } if message == expected && original == raw)
        );
    }
}

#[test]
fn event_wire_unknowns_and_nested_entrances_preserve_payloads() {
    for raw in [
        Value::Null,
        json!(false),
        json!([]),
        json!("event"),
        json!({}),
        json!({"type":42}),
        json!({"type":0}),
        json!({"type":"future","payload":[1]}),
    ] {
        let wire: EventWire = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(serde_json::to_value(&wire).unwrap(), raw);
        assert!(
            matches!(wire.into_event(raw.clone()), PiEvent::Unknown(original) if original == raw)
        );
        assert!(
            matches!(decode_record(raw.clone()), DecodedRecord::Unknown(original) if original == raw)
                || matches!(decode_record(raw.clone()), DecodedRecord::Event(event) if matches!(&*event, PiEvent::Unknown(original) if original == &raw))
        );
    }
    for raw in [
        json!({"type":"thinking_level_changed"}),
        json!({"type":"thinking_level_changed","level":42}),
        json!({"type":"session_info_changed","name":false}),
        json!({"type":"extension_ui_request","method":"future","payload":1}),
    ] {
        assert!(matches!(event(raw.clone()), PiEvent::Unknown(original) if original == raw));
    }
    for kind in ["message_start", "message_end"] {
        let message = json!({"role":"system","content":[{"type":"future","keep":1}],"extra":2});
        let decoded = event(json!({"type":kind,"message":message}));
        let (PiEvent::MessageStart {
            message: normalized,
        }
        | PiEvent::MessageEnd {
            message: normalized,
        }) = decoded
        else {
            panic!()
        };
        assert_eq!(normalized.raw, message);
        assert_eq!(normalized.visibility, MessageVisibility::Hidden);
    }
    let delta = json!({"type":"future","extra":1});
    assert!(
        matches!(event(json!({"type":"message_update","assistantMessageEvent":delta})), PiEvent::MessageUpdate { delta: MessageDelta::Unknown { raw: original, .. } } if original == delta)
    );
    let raw = json!({"type":"extension_ui_request","method":"notify","message":"ok","extra":1});
    assert!(
        matches!(event(raw.clone()), PiEvent::ExtensionNotification { message, raw: original, .. } if message == "ok" && original == raw)
    );
}
