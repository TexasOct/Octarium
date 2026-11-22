use serde_json::{Value, json};

use super::RpcResponseWire;
use crate::protocol::{DecodedRecord, decode_record};

#[test]
fn clear_queue_semantics_filter_lists_without_changing_response_raw_or_presence() {
    for data in [
        None,
        Some(Value::Null),
        Some(json!(false)),
        Some(json!([])),
        Some(json!({})),
        Some(json!({"steering":null,"followUp":"wrong"})),
        Some(
            json!({"steering":["",42,"  \t\n",null,"後で 🦀","end"],"followUp":[{},"é\n",false,""]}),
        ),
    ] {
        let mut raw = json!({"type":"response","id":"real","command":"clear_queue","success":true,"future":{"retain":[null,42]}});
        if let Some(value) = data.clone() {
            raw["data"] = value;
        }
        let DecodedRecord::Response(response) = decode_record(raw.clone()) else {
            panic!("response routing");
        };
        let text = super::decode_cleared_queue(response.data.clone().unwrap_or(Value::Null));
        if data
            .as_ref()
            .is_some_and(|d| d.get("steering").is_some_and(Value::is_array))
        {
            assert_eq!(text.steering, vec!["", "  \t\n", "後で 🦀", "end"]);
            assert_eq!(text.follow_up, vec!["é\n", ""]);
        } else {
            assert_eq!(text, super::ClearedQueue::default());
        }
        assert_eq!(response.data, data);
        assert_eq!(response.raw, raw);
        assert_eq!(response.raw["future"], json!({"retain":[null,42]}));
    }
}

#[test]
fn response_wire_matches_existing_tolerant_fields_and_raw() {
    for fields in [
        json!({}),
        json!({"id":"r", "command":"future_command", "success":true, "data":null, "error":""}),
        json!({"id":null, "command":false, "success":"true", "data":{"nested":[null]}, "error":null}),
        json!({"id":[], "command":{}, "success":null, "data":false, "error":{"reason":"bad"}}),
        json!({"id":12, "command":[], "success":1, "data":[], "error":false}),
        json!({"error":[1,"x"]}),
        json!({"error":42}),
    ] {
        let mut raw = fields;
        raw["type"] = json!("response");
        raw["futureField"] = json!({"keep":[true,null]});
        let wire: RpcResponseWire = serde_json::from_value(raw.clone()).unwrap();
        let DecodedRecord::Response(response) = decode_record(raw.clone()) else {
            panic!("response was not routed");
        };
        assert_eq!(wire.into_response(raw.clone()), response);
        assert_eq!(
            response.id,
            raw.get("id").and_then(Value::as_str).map(str::to_owned)
        );
        assert_eq!(
            response.command,
            raw.get("command")
                .and_then(Value::as_str)
                .map(str::to_owned)
        );
        assert_eq!(
            response.success,
            raw.get("success").and_then(Value::as_bool).unwrap_or(false)
        );
        assert_eq!(response.data, raw.get("data").cloned());
        assert_eq!(
            response.error,
            raw.get("error").map(|value| value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| value.to_string()))
        );
        assert_eq!(response.raw, raw);
    }
}

#[test]
fn response_wire_rejects_other_tags_and_nonobjects_without_changing_routing() {
    for raw in [
        json!(null),
        json!(true),
        json!(42),
        json!("response"),
        json!([]),
        json!([{"type":"response"}]),
        json!({}),
        json!({"type":null}),
        json!({"type":false}),
    ] {
        assert!(serde_json::from_value::<RpcResponseWire>(raw.clone()).is_err());
        assert_eq!(decode_record(raw.clone()), DecodedRecord::Unknown(raw));
    }
    for raw in [json!({"type":"future"}), json!({"type":"agent_start"})] {
        assert!(serde_json::from_value::<RpcResponseWire>(raw.clone()).is_err());
        assert!(matches!(decode_record(raw), DecodedRecord::Event(_)));
    }
}
