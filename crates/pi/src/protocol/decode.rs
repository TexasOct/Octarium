use serde_json::Value;

use super::{event::PiEvent, response::RpcResponseWire, rpc::DecodedRecord};
use crate::{
    domain::session::message::{ContentBlock, MessageRole, MessageVisibility, NormalizedMessage},
    pi::activity::{adapt_custom_message, adapt_tool_result},
};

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
    let coverage = super::coverage::prepare(&raw, wire.details.as_ref(), &blocks, &role);
    let mut message = NormalizedMessage::new(role, blocks, raw);
    message.coverage = coverage;
    message.detached_custom = detached_custom;
    message.visibility = visibility;
    message.tool_call_id = wire.tool_call_id;
    message.tool_name = wire.tool_name;
    message.is_error = wire.is_error;
    message.stop_reason = wire.stop_reason;
    message.error_message = wire.error_message;
    message.custom_type = wire.custom_type;
    message.details = wire.details;
    if message.role == MessageRole::ToolResult && !message.is_error && !message.was_failed() {
        message.detached_tool = adapt_tool_result(&message.raw, message.tool_call_id.as_deref());
    }
    message
}

fn normalize_block(raw: Value) -> ContentBlock {
    super::normalize_block(raw)
}

#[cfg(test)]
mod tests;
