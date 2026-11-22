use serde_json::json;

use super::*;

fn event(raw: Value) -> PiEvent {
    serde_json::from_value::<ExtensionUiRequestWire>(raw.clone())
        .unwrap()
        .into_event(raw)
}

#[test]
fn extension_responses_have_flat_shapes() {
    for (payload, expected) in [
        (
            ExtensionUiResponsePayload::Value {
                value: "choice".into(),
            },
            json!({"value":"choice"}),
        ),
        (
            ExtensionUiResponsePayload::Confirm { confirmed: true },
            json!({"confirmed":true}),
        ),
        (
            ExtensionUiResponsePayload::Confirm { confirmed: false },
            json!({"confirmed":false}),
        ),
        (
            ExtensionUiResponsePayload::Cancelled { cancelled: true },
            json!({"cancelled":true}),
        ),
    ] {
        let response = ExtensionUiResponse::new("request", payload);
        let mut expected = expected;
        expected["type"] = json!("extension_ui_response");
        expected["id"] = json!("request");
        assert_eq!(serde_json::to_value(&response).unwrap(), expected);
        assert_eq!(
            serde_json::from_value::<ExtensionUiResponse>(expected).unwrap(),
            response
        );
    }
}

#[test]
fn extension_unknown_methods_and_nonobjects_preserve_raw() {
    for raw in [
        json!(null),
        json!([]),
        json!(7),
        json!({}),
        json!({"method":false}),
        json!({"method":0}),
        json!({"method":{"notify":null}}),
        json!({"method":"future", "payload":{"x":1}}),
    ] {
        assert!(matches!(event(raw.clone()), PiEvent::Unknown(value) if value == raw));
    }
}

#[test]
fn extension_blocking_fields_remain_tolerant() {
    for method in ["select", "confirm", "input", "editor"] {
        let raw = json!({"method":method,"id":3,"title":false,"message":[],
            "options":["one",null,4,"two"],"placeholder":{},"prefill":null,
            "timeout":u64::MAX,"future":{"retained":true}});
        let ExtensionUiRequestWire::Known(_) = serde_json::from_value(raw.clone()).unwrap() else {
            panic!()
        };
        let PiEvent::ExtensionRequest(request) = event(raw.clone()) else {
            panic!()
        };
        assert_eq!(request.raw, raw);
        assert_eq!(request.id, "");
        assert_eq!(request.options, ["one", "two"]);
        assert_eq!(request.timeout_ms, Some(u64::MAX));
        assert_eq!(
            (
                request.title,
                request.message,
                request.placeholder,
                request.prefill
            ),
            (None, None, None, None)
        );
    }
    for timeout in [json!(-1), json!(1.5), json!("1"), json!(null)] {
        let PiEvent::ExtensionRequest(request) =
            event(json!({"method":"input","timeout":timeout,"options":false}))
        else {
            panic!()
        };
        assert_eq!(request.timeout_ms, None);
        assert!(request.options.is_empty());
    }
}

#[test]
fn extension_widget_absence_and_filtered_arrays_differ() {
    for lines in [json!(null), json!(false), json!({}), json!("line")] {
        assert!(matches!(
            event(json!({"method":"setWidget","widgetLines":lines})),
            PiEvent::ExtensionWidget { lines: None, .. }
        ));
    }
    assert!(matches!(
        event(json!({"method":"setWidget"})),
        PiEvent::ExtensionWidget { lines: None, .. }
    ));
    let raw = json!({"method":"setWidget","widgetKey":7,"widgetLines":[false,"line"],"widgetPlacement":"future","extra":1});
    assert!(
        matches!(event(raw.clone()), PiEvent::ExtensionWidget { key, lines: Some(lines), placement: Some(placement), raw: original } if key.is_empty() && lines == ["line"] && placement == "future" && original == raw)
    );
    assert!(
        matches!(event(json!({"method":"setWidget","widgetLines":[false]})), PiEvent::ExtensionWidget { lines: Some(lines), .. } if lines.is_empty())
    );
}

#[test]
fn extension_notification_defaults_and_open_levels() {
    for (notify_type, expected) in [
        (json!(null), ExtensionNotificationLevel::Info),
        (json!(3), ExtensionNotificationLevel::Info),
        (json!("WaRnInG"), ExtensionNotificationLevel::Warning),
        (json!("ERROR"), ExtensionNotificationLevel::Error),
        (
            json!("Future"),
            ExtensionNotificationLevel::Unknown("Future".into()),
        ),
    ] {
        let raw = json!({"method":"notify","message":false,"notifyType":notify_type,"future":1});
        assert!(
            matches!(event(raw.clone()), PiEvent::ExtensionNotification { message, level, raw: original } if message.is_empty() && level == expected && original == raw)
        );
    }
    assert!(matches!(
        event(json!({"method":"notify"})),
        PiEvent::ExtensionNotification {
            level: ExtensionNotificationLevel::Info,
            ..
        }
    ));
    assert!(
        matches!(event(json!({"method":"setStatus","statusKey":false,"statusText":5})), PiEvent::ExtensionStatus { key, text: None, .. } if key.is_empty())
    );
    assert!(
        matches!(event(json!({"method":"setTitle","title":false})), PiEvent::ExtensionTitle { title, .. } if title.is_empty())
    );
    assert!(
        matches!(event(json!({"method":"set_editor_text","text":[]})), PiEvent::ExtensionEditorText { text, .. } if text.is_empty())
    );
}
