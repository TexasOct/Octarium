use super::event::PiEvent;
use super::response::RpcResponseWire;
use super::rpc::DecodedRecord;
use crate::domain::session::message::{
    ContentBlock, MessageRole, MessageVisibility, NormalizedMessage,
};
use crate::pi::activity::{adapt_custom_message, adapt_tool_result};
use serde_json::Value;

pub fn decode_record(raw: Value) -> DecodedRecord {
    let Some(kind) = raw.get("type").and_then(Value::as_str).map(str::to_owned) else {
        return DecodedRecord::Unknown(raw);
    };

    if kind == "response" {
        return match serde_json::from_value::<RpcResponseWire>(raw.clone()) {
            Ok(wire) => DecodedRecord::Response(wire.into_response(raw)),
            Err(_) => DecodedRecord::Unknown(raw),
        };
    }

    DecodedRecord::Event(Box::new(decode_event(&kind, raw)))
}

fn decode_event(_kind: &str, raw: Value) -> PiEvent {
    serde_json::from_value::<super::EventWire>(raw.clone())
        .map(|wire| wire.into_event(raw.clone()))
        .unwrap_or(PiEvent::Unknown(raw))
}

pub fn normalize_message(raw: Value) -> NormalizedMessage {
    let wire = if raw.is_object() {
        serde_json::from_value::<super::MessageWire>(raw.clone()).unwrap_or_default()
    } else {
        super::MessageWire::default()
    };
    let role = wire.role.into_role(wire.custom_type.as_deref());

    let visibility = if role == MessageRole::System || wire.display.as_bool() == Some(false) {
        MessageVisibility::Hidden
    } else {
        MessageVisibility::Visible
    };
    let blocks = match wire.content {
        Some(super::MessageContentWire::Text(text)) => vec![ContentBlock::Text(text)],
        Some(super::MessageContentWire::Blocks(values)) => {
            values.into_iter().map(normalize_block).collect()
        }
        _ => wire.summary.map(ContentBlock::Text).into_iter().collect(),
    };

    let detached_custom = adapt_custom_message(wire.custom_type.as_deref(), wire.details.as_ref());
    let mut message = NormalizedMessage {
        detached_tool: None,
        detached_custom,
        role,
        visibility,
        blocks,
        tool_call_id: wire.tool_call_id,
        tool_name: wire.tool_name,
        is_error: wire.is_error,
        stop_reason: wire.stop_reason,
        error_message: wire.error_message,
        custom_type: wire.custom_type,
        details: wire.details,
        raw,
    };
    if message.role == MessageRole::ToolResult && !message.is_error && !message.was_failed() {
        message.detached_tool = adapt_tool_result(&message.raw, message.tool_call_id.as_deref());
    }
    message
}

fn normalize_block(raw: Value) -> ContentBlock {
    super::normalize_block(raw)
}

#[cfg(test)]
mod metadata_tests {
    use super::*;
    use serde_json::json;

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
}
