use octarium_domain::session::message::MessageRole;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use super::codec;

/// Pi role names are open; unknown strings and malformed values remain available.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum MessageRoleWire {
    Known(KnownMessageRoleWire),
    Unknown(Value),
}

impl<'de> Deserialize<'de> for MessageRoleWire {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Value::deserialize(deserializer)?;
        if raw.is_string()
            && let Ok(known) = serde_json::from_value(raw.clone())
        {
            return Ok(Self::Known(known));
        }
        Ok(Self::Unknown(raw))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KnownMessageRoleWire {
    System,
    User,
    Assistant,
    ToolResult,
    BashExecution,
    Custom,
    BranchSummary,
    CompactionSummary,
}

impl Default for MessageRoleWire {
    fn default() -> Self {
        Self::Unknown(Value::Null)
    }
}

impl MessageRoleWire {
    pub(crate) fn into_role(self, custom_type: Option<&str>) -> MessageRole {
        match self {
            Self::Known(KnownMessageRoleWire::System) => MessageRole::System,
            Self::Known(KnownMessageRoleWire::User) => MessageRole::User,
            Self::Known(KnownMessageRoleWire::Assistant) => MessageRole::Assistant,
            Self::Known(KnownMessageRoleWire::ToolResult) => MessageRole::ToolResult,
            Self::Known(KnownMessageRoleWire::BashExecution) => MessageRole::BashExecution,
            Self::Known(KnownMessageRoleWire::Custom) => {
                MessageRole::Custom(custom_type.unwrap_or("Extension").into())
            }
            Self::Known(KnownMessageRoleWire::BranchSummary) => MessageRole::BranchSummary,
            Self::Known(KnownMessageRoleWire::CompactionSummary) => MessageRole::CompactionSummary,
            Self::Unknown(value) => {
                MessageRole::Unknown(value.as_str().unwrap_or("unknown").into())
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MessageContentWire {
    Text(String),
    Blocks(Vec<Value>),
    Other(Value),
}

/// Known message fields are tolerant; the entrance adapter retains the original record.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageWire {
    #[serde(default)]
    pub role: MessageRoleWire,
    #[serde(default)]
    pub content: Option<MessageContentWire>,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub summary: Option<String>,
    #[serde(default)]
    pub display: Value,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub custom_type: Option<String>,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub tool_call_id: Option<String>,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub tool_name: Option<String>,
    #[serde(default, deserialize_with = "codec::optional_u64")]
    pub duration_ms: Option<u64>,
    /// Producer-reported creation instant, Unix epoch milliseconds.
    #[serde(default, deserialize_with = "codec::optional_u64")]
    pub timestamp: Option<u64>,
    #[serde(default, deserialize_with = "codec::bool_false")]
    pub is_error: bool,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub stop_reason: Option<String>,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub error_message: Option<String>,
    #[serde(default, deserialize_with = "codec::present_value")]
    pub details: Option<Value>,
}

#[cfg(test)]
mod tests;
