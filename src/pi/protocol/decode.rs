use super::event::PiEvent;
use super::rpc::{DecodedRecord, RpcResponse};
use crate::domain::session::message::{
    ContentBlock, ExtensionMethod, ExtensionNotificationLevel, ExtensionRequest, MessageDelta,
    MessageRole, MessageVisibility, NormalizedMessage,
};
use crate::pi::activity::{adapt_custom_message, adapt_tool_result};
use serde_json::Value;

pub fn decode_record(raw: Value) -> DecodedRecord {
    let Some(kind) = raw.get("type").and_then(Value::as_str).map(str::to_owned) else {
        return DecodedRecord::Unknown(raw);
    };

    if kind == "response" {
        return DecodedRecord::Response(RpcResponse {
            id: string_field(&raw, "id"),
            command: string_field(&raw, "command"),
            success: raw.get("success").and_then(Value::as_bool).unwrap_or(false),
            data: raw.get("data").cloned(),
            error: raw.get("error").and_then(|value| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| Some(value.to_string()))
            }),
            raw,
        });
    }

    DecodedRecord::Event(Box::new(decode_event(&kind, raw)))
}

fn decode_event(kind: &str, raw: Value) -> PiEvent {
    match kind {
        "session_info_changed" => match raw.get("name") {
            None | Some(Value::Null) => PiEvent::SessionInfoChanged { name: None },
            Some(Value::String(name)) => PiEvent::SessionInfoChanged {
                name: Some(name.clone()),
            },
            _ => PiEvent::Unknown(raw),
        },
        "thinking_level_changed" => match string_field(&raw, "level") {
            Some(level) => PiEvent::ThinkingLevelChanged {
                level: level.into(),
            },
            None => PiEvent::Unknown(raw),
        },
        "agent_start" => PiEvent::AgentStart,
        "agent_end" => PiEvent::AgentEnd {
            will_retry: bool_field(&raw, "willRetry"),
        },
        "agent_settled" => PiEvent::AgentSettled,
        "turn_start" => PiEvent::TurnStart,
        "turn_end" => PiEvent::TurnEnd { raw },
        "message_start" => PiEvent::MessageStart {
            message: normalize_message(raw.get("message").cloned().unwrap_or(Value::Null)),
        },
        "message_update" => PiEvent::MessageUpdate {
            delta: decode_delta(
                raw.get("assistantMessageEvent")
                    .cloned()
                    .unwrap_or(Value::Null),
            ),
        },
        "message_end" => PiEvent::MessageEnd {
            message: normalize_message(raw.get("message").cloned().unwrap_or(Value::Null)),
        },
        "tool_execution_start" => PiEvent::ToolStart {
            tool_call_id: string_field(&raw, "toolCallId").unwrap_or_default(),
            tool_name: string_field(&raw, "toolName").unwrap_or_else(|| "unknown tool".into()),
            args: raw.get("args").cloned().unwrap_or(Value::Null),
        },
        "tool_execution_update" => PiEvent::ToolUpdate {
            tool_call_id: string_field(&raw, "toolCallId").unwrap_or_default(),
            tool_name: string_field(&raw, "toolName").unwrap_or_else(|| "unknown tool".into()),
            partial_result: raw.get("partialResult").cloned().unwrap_or(Value::Null),
        },
        "tool_execution_end" => PiEvent::ToolEnd {
            tool_call_id: string_field(&raw, "toolCallId").unwrap_or_default(),
            tool_name: string_field(&raw, "toolName").unwrap_or_else(|| "unknown tool".into()),
            result: raw.get("result").cloned().unwrap_or(Value::Null),
            is_error: bool_field(&raw, "isError"),
        },
        "queue_update" => PiEvent::QueueUpdate {
            steering: string_array(&raw, "steering"),
            follow_up: string_array(&raw, "followUp"),
        },
        "auto_retry_start"
        | "summarization_retry_scheduled"
        | "summarization_retry_attempt_start" => PiEvent::RetryStart { raw },
        "auto_retry_end" => PiEvent::RetryEnd {
            success: raw.get("success").and_then(Value::as_bool).unwrap_or(true),
            raw,
        },
        "summarization_retry_finished" => PiEvent::RetryEnd { success: true, raw },
        "compaction_start" => PiEvent::CompactionStart { raw },
        "compaction_end" => PiEvent::CompactionEnd {
            result: raw.get("result").filter(|value| !value.is_null()).cloned(),
            aborted: bool_field(&raw, "aborted"),
            will_retry: bool_field(&raw, "willRetry"),
            error_message: string_field(&raw, "errorMessage"),
            raw,
        },
        "extension_ui_request" => normalize_extension_event(raw),
        "extension_error" => PiEvent::ExtensionError {
            message: string_field(&raw, "error")
                .or_else(|| string_field(&raw, "message"))
                .unwrap_or_else(|| "Extension error".into()),
            raw,
        },
        "bash_execution_update" => PiEvent::BashUpdate { raw },
        _ => PiEvent::Unknown(raw),
    }
}

fn decode_delta(raw: Value) -> MessageDelta {
    let kind = raw.get("type").and_then(Value::as_str).unwrap_or_default();
    let index = raw
        .get("contentIndex")
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
        .unwrap_or_default();
    match kind {
        "text_start" | "thinking_start" => {
            if kind == "text_start" {
                MessageDelta::Text {
                    index,
                    delta: String::new(),
                }
            } else {
                MessageDelta::Thinking {
                    index,
                    delta: String::new(),
                }
            }
        }
        "text_delta" => MessageDelta::Text {
            index,
            delta: string_field(&raw, "delta").unwrap_or_default(),
        },
        "text_end" => MessageDelta::TextEnd {
            index,
            content: string_field(&raw, "content").unwrap_or_default(),
        },
        "thinking_delta" => MessageDelta::Thinking {
            index,
            delta: string_field(&raw, "delta").unwrap_or_default(),
        },
        "thinking_end" => MessageDelta::ThinkingEnd {
            index,
            content: string_field(&raw, "content").unwrap_or_default(),
        },
        "toolcall_start" => MessageDelta::ToolStart {
            index,
            id: string_field(&raw, "id").unwrap_or_default(),
            name: string_field(&raw, "toolName").unwrap_or_else(|| "unknown tool".into()),
        },
        "toolcall_delta" => MessageDelta::ToolArguments {
            index,
            delta: string_field(&raw, "delta").unwrap_or_default(),
        },
        "toolcall_end" => MessageDelta::ToolEnd {
            index,
            block: normalize_block(raw.get("toolCall").cloned().unwrap_or(Value::Null)),
        },
        _ => MessageDelta::Unknown(raw),
    }
}

pub fn normalize_message(raw: Value) -> NormalizedMessage {
    let role_name = raw.get("role").and_then(Value::as_str).unwrap_or("unknown");
    let role = match role_name {
        "system" => MessageRole::System,
        "user" => MessageRole::User,
        "assistant" => MessageRole::Assistant,
        "toolResult" => MessageRole::ToolResult,
        "bashExecution" => MessageRole::BashExecution,
        "custom" => MessageRole::Custom(
            string_field(&raw, "customType").unwrap_or_else(|| "Extension".into()),
        ),
        "branchSummary" => MessageRole::BranchSummary,
        "compactionSummary" => MessageRole::CompactionSummary,
        other => MessageRole::Unknown(other.to_owned()),
    };

    let visibility = if role == MessageRole::System
        || raw.get("display").and_then(Value::as_bool) == Some(false)
    {
        MessageVisibility::Hidden
    } else {
        MessageVisibility::Visible
    };
    let blocks = match raw.get("content") {
        Some(Value::String(text)) => vec![ContentBlock::Text(text.clone())],
        Some(Value::Array(values)) => values.iter().cloned().map(normalize_block).collect(),
        _ => string_field(&raw, "summary")
            .map(ContentBlock::Text)
            .into_iter()
            .collect(),
    };

    let detached_tool = (role == MessageRole::ToolResult && !bool_field(&raw, "isError"))
        .then(|| adapt_tool_result(&raw, raw.get("toolCallId").and_then(Value::as_str)))
        .flatten();
    let detached_custom = adapt_custom_message(
        raw.get("customType").and_then(Value::as_str),
        raw.get("details"),
    );
    NormalizedMessage {
        detached_tool,
        detached_custom,
        role,
        visibility,
        blocks,
        tool_call_id: string_field(&raw, "toolCallId"),
        tool_name: string_field(&raw, "toolName"),
        is_error: bool_field(&raw, "isError"),
        stop_reason: string_field(&raw, "stopReason"),
        custom_type: string_field(&raw, "customType"),
        details: raw.get("details").cloned(),
        raw,
    }
}

fn normalize_block(raw: Value) -> ContentBlock {
    match raw.get("type").and_then(Value::as_str) {
        Some("text") => ContentBlock::Text(string_field(&raw, "text").unwrap_or_default()),
        Some("thinking") => {
            ContentBlock::Thinking(string_field(&raw, "thinking").unwrap_or_default())
        }
        Some("toolCall") => ContentBlock::ToolCall {
            id: string_field(&raw, "id").unwrap_or_default(),
            name: string_field(&raw, "name").unwrap_or_else(|| "unknown tool".into()),
            arguments: raw.get("arguments").cloned().unwrap_or(Value::Null),
            argument_buffer: String::new(),
        },
        Some("image") => ContentBlock::Image {
            mime_type: string_field(&raw, "mimeType"),
        },
        _ => ContentBlock::Unknown(raw),
    }
}

fn normalize_extension_event(raw: Value) -> PiEvent {
    let method_name = string_field(&raw, "method").unwrap_or_else(|| "unknown".into());
    let method = match method_name.as_str() {
        "select" => Some(ExtensionMethod::Select),
        "confirm" => Some(ExtensionMethod::Confirm),
        "input" => Some(ExtensionMethod::Input),
        "editor" => Some(ExtensionMethod::Editor),
        _ => None,
    };
    if let Some(method) = method {
        return PiEvent::ExtensionRequest(ExtensionRequest {
            id: string_field(&raw, "id").unwrap_or_default(),
            method,
            title: string_field(&raw, "title"),
            message: string_field(&raw, "message"),
            options: string_array(&raw, "options"),
            placeholder: string_field(&raw, "placeholder"),
            prefill: string_field(&raw, "prefill"),
            timeout_ms: raw.get("timeout").and_then(Value::as_u64),
            raw,
        });
    }

    match method_name.as_str() {
        "notify" => PiEvent::ExtensionNotification {
            message: string_field(&raw, "message").unwrap_or_default(),
            level: ExtensionNotificationLevel::from_notify_type(string_field(&raw, "notifyType")),
            raw,
        },
        "setStatus" => PiEvent::ExtensionStatus {
            key: string_field(&raw, "statusKey").unwrap_or_default(),
            text: string_field(&raw, "statusText"),
            raw,
        },
        "setWidget" => PiEvent::ExtensionWidget {
            key: string_field(&raw, "widgetKey").unwrap_or_default(),
            lines: raw
                .get("widgetLines")
                .and_then(Value::as_array)
                .map(|lines| {
                    lines
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                }),
            placement: string_field(&raw, "widgetPlacement"),
            raw,
        },
        "setTitle" => PiEvent::ExtensionTitle {
            title: string_field(&raw, "title").unwrap_or_default(),
            raw,
        },
        "set_editor_text" => PiEvent::ExtensionEditorText {
            text: string_field(&raw, "text").unwrap_or_default(),
            raw,
        },
        _ => PiEvent::Unknown(raw),
    }
}

fn string_field(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn bool_field(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn string_array(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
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
