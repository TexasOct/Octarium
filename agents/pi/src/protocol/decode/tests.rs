use serde_json::json;

use super::*;

#[test]
fn title_eligibility_excludes_native_summary_fallback_and_preserves_original_source() {
    use octarium_domain::session::catalog::first_user_text;
    for content in [
        None,
        Some(Value::Null),
        Some(json!(42)),
        Some(json!({})),
        Some(json!(true)),
    ] {
        let mut raw = json!({"role":"user","summary":"fallback summary"});
        if let Some(content) = content {
            raw["content"] = content;
        }
        let message = normalize_message(raw.clone());
        assert_eq!(message.raw, raw);
        assert_eq!(message.plain_text(), "fallback summary");
        assert!(!message.title_eligible);
        assert_eq!(first_user_text(&message), None);
    }
    for content in [
        json!(" user text "),
        json!([{"type":"text","text":" user text "}]),
    ] {
        let raw = json!({"role":"user","content":content,"summary":"not the title"});
        let message = normalize_message(raw.clone());
        assert!(message.title_eligible);
        assert_eq!(first_user_text(&message).as_deref(), Some(" user text "));
        assert_eq!(message.raw, raw);
    }
}

#[test]
fn context_usage_prefers_positive_prompt_split_and_keeps_tolerant_total_fallback() {
    for (usage, expected) in [
        (
            json!({"input":256,"cacheRead":46976,"cacheWrite":0,"totalTokens":47598}),
            Some(47232),
        ),
        (json!({"totalTokens":900}), Some(900)),
        (json!({"input":0,"cacheRead":0,"totalTokens":7}), Some(7)),
        (
            json!({"input":-1,"cacheRead":"20","cacheWrite":0.5,"totalTokens":9}),
            Some(9),
        ),
        (json!({"input":-1,"cacheRead":"20","cacheWrite":0.5}), None),
        (
            json!({"input":u64::MAX,"cacheRead":1,"totalTokens":15}),
            Some(15),
        ),
        (json!({"input":u64::MAX,"cacheRead":1}), None),
        (json!({"input":u64::MAX}), Some(u64::MAX)),
        (json!({"totalTokens":0}), Some(0)),
        (json!(null), None),
    ] {
        let raw = json!({"role":"assistant","content":"reply","usage":usage});
        let message = normalize_message(raw.clone());
        assert_eq!(message.context_tokens, expected, "{usage}");
        assert_eq!(message.raw, raw);
    }
    assert_eq!(
        normalize_message(json!({"role":"user"})).context_tokens,
        None
    );
}

#[test]
fn retry_facts_are_decoded_at_pi_boundary_with_exact_unsigned_semantics() {
    use octarium_domain::session::event::{RetryInfo, SessionEvent};
    for kind in [
        "auto_retry_start",
        "summarization_retry_scheduled",
        "summarization_retry_attempt_start",
    ] {
        for (value, expected) in [
            (Some(json!(0)), Some(0)),
            (Some(json!(u64::MAX)), Some(u64::MAX)),
            (None, None),
            (Some(Value::Null), None),
            (Some(json!(-1)), None),
            (Some(json!(1.5)), None),
            (Some(json!("2")), None),
            (Some(json!(true)), None),
        ] {
            let mut raw = json!({"type":kind,"private":"retained evidence"});
            if let Some(value) = value {
                for key in ["attempt", "maxAttempts", "delayMs"] {
                    raw[key] = value.clone();
                }
            }
            let DecodedRecord::Event(event) = decode_record(raw.clone()) else {
                panic!("retry event");
            };
            let SessionEvent::RetryStart {
                retry,
                raw: original,
            } = SessionEvent::from(*event)
            else {
                panic!("normalized retry");
            };
            assert_eq!(
                retry,
                RetryInfo {
                    attempt: expected,
                    max_attempts: expected,
                    delay_ms: expected
                }
            );
            assert_eq!(original, raw);
        }
    }
}

#[test]
fn fallback_event_facts_are_adapted_without_discarding_native_evidence() {
    use octarium_domain::session::event::SessionEvent;
    for (raw, expected) in [
        (
            json!({"type":"future_kind","keep":[1]}),
            Some("future_kind"),
        ),
        (json!({"type":"","keep":[1]}), Some("")),
        (json!({"type":42,"keep":[1]}), None),
        (json!(["opaque"]), None),
    ] {
        let event = crate::protocol::unknown_session_event(raw.clone());
        assert!(
            matches!(event, SessionEvent::Unknown { event_type, raw: original }
            if event_type.as_deref() == expected && original == raw)
        );
    }
    for (id, expected) in [
        (Some(json!("original")), "original"),
        (Some(json!("")), ""),
        (Some(json!(42)), "direct-bash"),
        (None, "direct-bash"),
    ] {
        let mut raw = json!({"type":"bash_execution_update","preserve":true});
        if let Some(id) = id {
            raw["id"] = id;
        }
        let event = SessionEvent::from(PiEvent::BashUpdate { raw: raw.clone() });
        assert!(
            matches!(event, SessionEvent::BashUpdate { activity_id, raw: original }
            if activity_id == expected && original == raw)
        );
    }
    let raw = json!({"type":"extension_error","extra":"preserved"});
    let event = SessionEvent::from(PiEvent::ExtensionError {
        message: "failed".into(),
        raw: raw.clone(),
    });
    assert!(
        matches!(event, SessionEvent::ExtensionError { event_type: Some(kind), raw: original, .. }
        if kind == "extension_error" && original == raw)
    );
}

#[test]
fn standard_session_info_event_distinguishes_clears_and_malformed_values() {
    for raw in [
        json!({"type":"session_info_changed"}),
        json!({"type":"session_info_changed","name":null}),
        json!({"type":"session_info_changed","name":""}),
    ] {
        assert!(
            matches!(decode_record(raw), DecodedRecord::Event(event) if matches!(*event, PiEvent::SessionInfoChanged { .. }))
        );
    }
    for name in [json!(12), json!({}), json!([]), json!(true)] {
        let raw = json!({"type":"session_info_changed","name":name});
        assert!(
            matches!(decode_record(raw.clone()), DecodedRecord::Event(event) if matches!(*event, PiEvent::Unknown(ref value) if value == &raw))
        );
    }
}

#[test]
fn message_timestamp_is_decoded_as_reported_creation_instant() {
    use octarium_domain::session::message::MessageTimestamp;
    for (value, expected) in [
        (Some(json!(0)), Some(0)),
        (Some(json!(1_794_644_039_383u64)), Some(1_794_644_039_383)),
        (Some(json!(u64::MAX)), Some(u64::MAX)),
        (None, None),
        (Some(Value::Null), None),
        (Some(json!(-1)), None),
        (Some(json!(1.5)), None),
        (Some(json!("2")), None),
        (Some(json!(true)), None),
    ] {
        let mut raw = json!({"role":"user","content":"hello"});
        if let Some(value) = value {
            raw["timestamp"] = value;
        }
        let message = normalize_message(raw.clone());
        assert_eq!(
            message.reported_at.map(MessageTimestamp::as_millis),
            expected
        );
        assert_eq!(message.raw, raw);
    }
}
