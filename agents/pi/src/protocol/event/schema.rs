use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use super::super::{ExtensionUiRequestWire, MessageDeltaWire, PiEvent, codec, normalize_message};

/// Open Pi events preserve unknown discriminators and malformed records.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum EventWire {
    Known(KnownEventWire),
    Unknown(Value),
}

impl<'de> Deserialize<'de> for EventWire {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Value::deserialize(deserializer)?;
        if raw.get("type").and_then(Value::as_str).is_some()
            && let Ok(known) = serde_json::from_value(raw.clone())
        {
            return Ok(Self::Known(known));
        }
        Ok(Self::Unknown(raw))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum KnownEventWire {
    #[serde(rename = "session_info_changed")]
    SessionInfoChanged {
        #[serde(default)]
        name: Value,
    },
    #[serde(rename = "thinking_level_changed")]
    ThinkingLevelChanged {
        #[serde(default, deserialize_with = "codec::optional_string")]
        level: Option<String>,
    },
    #[serde(rename = "agent_start")]
    AgentStart,
    #[serde(rename = "agent_end")]
    AgentEnd {
        #[serde(rename = "willRetry", default, deserialize_with = "codec::bool_false")]
        will_retry: bool,
    },
    #[serde(rename = "agent_settled")]
    AgentSettled,
    #[serde(rename = "turn_start")]
    TurnStart,
    #[serde(rename = "turn_end")]
    TurnEnd,
    #[serde(rename = "message_start")]
    MessageStart {
        #[serde(default)]
        message: Value,
    },
    #[serde(rename = "message_update")]
    MessageUpdate {
        #[serde(rename = "assistantMessageEvent", default)]
        delta: Value,
    },
    #[serde(rename = "message_end")]
    MessageEnd {
        #[serde(default)]
        message: Value,
    },
    #[serde(rename = "entry_appended")]
    EntryAppended { entry: Value },
    #[serde(rename = "tool_execution_start")]
    ToolStart {
        #[serde(
            rename = "toolCallId",
            default,
            deserialize_with = "codec::optional_string"
        )]
        tool_call_id: Option<String>,
        #[serde(
            rename = "toolName",
            default,
            deserialize_with = "codec::optional_string"
        )]
        tool_name: Option<String>,
        #[serde(default)]
        args: Value,
    },
    #[serde(rename = "tool_execution_update")]
    ToolUpdate {
        #[serde(
            rename = "toolCallId",
            default,
            deserialize_with = "codec::optional_string"
        )]
        tool_call_id: Option<String>,
        #[serde(
            rename = "toolName",
            default,
            deserialize_with = "codec::optional_string"
        )]
        tool_name: Option<String>,
        #[serde(rename = "partialResult", default)]
        partial_result: Value,
    },
    #[serde(rename = "tool_execution_end")]
    ToolEnd {
        #[serde(
            rename = "toolCallId",
            default,
            deserialize_with = "codec::optional_string"
        )]
        tool_call_id: Option<String>,
        #[serde(
            rename = "toolName",
            default,
            deserialize_with = "codec::optional_string"
        )]
        tool_name: Option<String>,
        #[serde(default)]
        result: Value,
        #[serde(rename = "isError", default, deserialize_with = "codec::bool_false")]
        is_error: bool,
        #[serde(
            rename = "durationMs",
            default,
            deserialize_with = "codec::optional_u64"
        )]
        duration_ms: Option<u64>,
    },
    #[serde(rename = "queue_update")]
    QueueUpdate {
        #[serde(default, deserialize_with = "codec::optional_strings")]
        steering: Option<Vec<String>>,
        #[serde(
            rename = "followUp",
            default,
            deserialize_with = "codec::optional_strings"
        )]
        follow_up: Option<Vec<String>>,
    },
    #[serde(
        rename = "auto_retry_start",
        alias = "summarization_retry_scheduled",
        alias = "summarization_retry_attempt_start"
    )]
    RetryStart,
    #[serde(rename = "auto_retry_end")]
    RetryEnd {
        #[serde(default)]
        success: Value,
    },
    #[serde(rename = "summarization_retry_finished")]
    SummarizationRetryFinished,
    #[serde(rename = "compaction_start")]
    CompactionStart,
    #[serde(rename = "compaction_end")]
    CompactionEnd {
        #[serde(default)]
        result: Value,
        #[serde(default, deserialize_with = "codec::bool_false")]
        aborted: bool,
        #[serde(rename = "willRetry", default, deserialize_with = "codec::bool_false")]
        will_retry: bool,
        #[serde(
            rename = "errorMessage",
            default,
            deserialize_with = "codec::optional_string"
        )]
        error_message: Option<String>,
    },
    #[serde(rename = "extension_ui_request")]
    ExtensionUiRequest {
        #[serde(flatten)]
        request: ExtensionUiRequestWire,
    },
    #[serde(rename = "extension_error")]
    ExtensionError {
        #[serde(default, deserialize_with = "codec::optional_string")]
        error: Option<String>,
        #[serde(default, deserialize_with = "codec::optional_string")]
        message: Option<String>,
    },
    #[serde(rename = "bash_execution_update")]
    BashUpdate,
}

impl EventWire {
    /// Supply the original record so retained event payloads remain exact.
    pub fn into_event(self, raw: Value) -> PiEvent {
        let Self::Known(wire) = self else {
            return PiEvent::Unknown(raw);
        };
        match wire {
            KnownEventWire::SessionInfoChanged { name } => match name {
                Value::Null => PiEvent::SessionInfoChanged { name: None },
                Value::String(name) => PiEvent::SessionInfoChanged { name: Some(name) },
                _ => PiEvent::Unknown(raw),
            },
            KnownEventWire::ThinkingLevelChanged { level: Some(level) } => {
                PiEvent::ThinkingLevelChanged {
                    level: level.into(),
                }
            }
            KnownEventWire::ThinkingLevelChanged { level: None } => PiEvent::Unknown(raw),
            KnownEventWire::AgentStart => PiEvent::AgentStart,
            KnownEventWire::AgentEnd { will_retry } => PiEvent::AgentEnd { will_retry },
            KnownEventWire::AgentSettled => PiEvent::AgentSettled,
            KnownEventWire::TurnStart => PiEvent::TurnStart,
            KnownEventWire::TurnEnd => PiEvent::TurnEnd { raw },
            KnownEventWire::MessageStart { message } => PiEvent::MessageStart {
                message: normalize_message(message),
            },
            KnownEventWire::MessageUpdate { delta } => {
                let original_delta = delta.clone();
                let delta = if delta.get("type").and_then(Value::as_str).is_some() {
                    serde_json::from_value::<MessageDeltaWire>(delta.clone())
                        .map(MessageDeltaWire::into_delta)
                        .unwrap_or_else(|_| super::super::delta::unknown_delta(delta))
                } else {
                    super::super::delta::unknown_delta(delta)
                };
                PiEvent::MessageUpdate {
                    delta: crate::tools::delta(&original_delta, delta),
                }
            }
            KnownEventWire::MessageEnd { message } => PiEvent::MessageEnd {
                message: normalize_message(message),
            },
            KnownEventWire::EntryAppended { entry }
                if entry
                    .get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|kind| !kind.is_empty())
                    && entry
                        .get("id")
                        .and_then(Value::as_str)
                        .is_some_and(|id| !id.trim().is_empty()) =>
            {
                PiEvent::EntryAppended {
                    entry: crate::history::entry::decode_session_entry(entry),
                }
            }
            KnownEventWire::EntryAppended { .. } => PiEvent::Unknown(raw),
            KnownEventWire::ToolStart {
                tool_call_id,
                tool_name,
                args,
            } => PiEvent::ToolStart {
                tool_call_id: tool_call_id.unwrap_or_default(),
                tool_name: tool_name.unwrap_or_else(|| "unknown tool".into()),
                args,
            },
            KnownEventWire::ToolUpdate {
                tool_call_id,
                tool_name,
                partial_result,
            } => PiEvent::ToolUpdate {
                tool_call_id: tool_call_id.unwrap_or_default(),
                tool_name: tool_name.unwrap_or_else(|| "unknown tool".into()),
                partial_result,
            },
            KnownEventWire::ToolEnd {
                tool_call_id,
                tool_name,
                result,
                is_error,
                duration_ms,
            } => PiEvent::ToolEnd {
                tool_call_id: tool_call_id.unwrap_or_default(),
                tool_name: tool_name.unwrap_or_else(|| "unknown tool".into()),
                result,
                is_error,
                execution_duration: duration_ms.map(std::time::Duration::from_millis),
            },
            KnownEventWire::QueueUpdate {
                steering,
                follow_up,
            } => PiEvent::QueueUpdate {
                steering: steering.unwrap_or_default(),
                follow_up: follow_up.unwrap_or_default(),
            },
            KnownEventWire::RetryStart => PiEvent::RetryStart { raw },
            KnownEventWire::RetryEnd { success } => PiEvent::RetryEnd {
                success: success.as_bool().unwrap_or(true),
                raw,
            },
            KnownEventWire::SummarizationRetryFinished => PiEvent::RetryEnd { success: true, raw },
            KnownEventWire::CompactionStart => PiEvent::CompactionStart { raw },
            KnownEventWire::CompactionEnd {
                result,
                aborted,
                will_retry,
                error_message,
            } => PiEvent::CompactionEnd {
                result: (!result.is_null()).then_some(result),
                aborted,
                will_retry,
                error_message,
                raw,
            },
            KnownEventWire::ExtensionUiRequest { request } => request.into_event(raw),
            KnownEventWire::ExtensionError { error, message } => PiEvent::ExtensionError {
                message: error
                    .or(message)
                    .unwrap_or_else(|| "Extension error".into()),
                raw,
            },
            KnownEventWire::BashUpdate => PiEvent::BashUpdate { raw },
        }
    }
}

#[cfg(test)]
mod tests;
