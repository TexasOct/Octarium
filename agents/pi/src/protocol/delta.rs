use octarium_domain::session::message::MessageDelta;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{codec, normalize_block};

/// Known Pi streaming deltas, retaining start/delta/end wire distinctions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum MessageDeltaWire {
    #[serde(rename = "text_start")]
    TextStart {
        #[serde(
            rename = "contentIndex",
            default,
            deserialize_with = "codec::index_zero"
        )]
        index: usize,
    },
    #[serde(rename = "thinking_start")]
    ThinkingStart {
        #[serde(
            rename = "contentIndex",
            default,
            deserialize_with = "codec::index_zero"
        )]
        index: usize,
    },
    #[serde(rename = "text_delta")]
    TextDelta {
        #[serde(
            rename = "contentIndex",
            default,
            deserialize_with = "codec::index_zero"
        )]
        index: usize,
        #[serde(default, deserialize_with = "codec::optional_string")]
        delta: Option<String>,
    },
    #[serde(rename = "text_end")]
    TextEnd {
        #[serde(
            rename = "contentIndex",
            default,
            deserialize_with = "codec::index_zero"
        )]
        index: usize,
        #[serde(default, deserialize_with = "codec::optional_string")]
        content: Option<String>,
    },
    #[serde(rename = "thinking_delta")]
    ThinkingDelta {
        #[serde(
            rename = "contentIndex",
            default,
            deserialize_with = "codec::index_zero"
        )]
        index: usize,
        #[serde(default, deserialize_with = "codec::optional_string")]
        delta: Option<String>,
    },
    #[serde(rename = "thinking_end")]
    ThinkingEnd {
        #[serde(
            rename = "contentIndex",
            default,
            deserialize_with = "codec::index_zero"
        )]
        index: usize,
        #[serde(default, deserialize_with = "codec::optional_string")]
        content: Option<String>,
    },
    #[serde(rename = "toolcall_start")]
    ToolCallStart {
        #[serde(
            rename = "contentIndex",
            default,
            deserialize_with = "codec::index_zero"
        )]
        index: usize,
        #[serde(default, deserialize_with = "codec::optional_string")]
        id: Option<String>,
        #[serde(
            rename = "toolName",
            default,
            deserialize_with = "codec::optional_string"
        )]
        tool_name: Option<String>,
    },
    #[serde(rename = "toolcall_delta")]
    ToolCallDelta {
        #[serde(
            rename = "contentIndex",
            default,
            deserialize_with = "codec::index_zero"
        )]
        index: usize,
        #[serde(default, deserialize_with = "codec::optional_string")]
        delta: Option<String>,
    },
    #[serde(rename = "toolcall_end")]
    ToolCallEnd {
        #[serde(
            rename = "contentIndex",
            default,
            deserialize_with = "codec::index_zero"
        )]
        index: usize,
        #[serde(rename = "toolCall", default)]
        tool_call: Value,
    },
}

impl MessageDeltaWire {
    pub fn into_delta(self) -> MessageDelta {
        match self {
            Self::TextStart { index } => MessageDelta::Text {
                index,
                delta: String::new(),
            },
            Self::ThinkingStart { index } => MessageDelta::Thinking {
                index,
                delta: String::new(),
            },
            Self::TextDelta { index, delta } => MessageDelta::Text {
                index,
                delta: delta.unwrap_or_default(),
            },
            Self::TextEnd { index, content } => MessageDelta::TextEnd {
                index,
                content: content.unwrap_or_default(),
            },
            Self::ThinkingDelta { index, delta } => MessageDelta::Thinking {
                index,
                delta: delta.unwrap_or_default(),
            },
            Self::ThinkingEnd { index, content } => MessageDelta::ThinkingEnd {
                index,
                content: content.unwrap_or_default(),
            },
            Self::ToolCallStart {
                index,
                id,
                tool_name,
            } => MessageDelta::ToolStart {
                index,
                id: id.unwrap_or_default(),
                name: tool_name.unwrap_or_else(|| "unknown tool".into()),
            },
            Self::ToolCallDelta { index, delta } => MessageDelta::ToolArguments {
                index,
                delta: delta.unwrap_or_default(),
            },
            Self::ToolCallEnd { index, tool_call } => MessageDelta::ToolEnd {
                index,
                block: normalize_block(tool_call),
            },
        }
    }
}

pub(super) fn unknown_delta(raw: Value) -> MessageDelta {
    MessageDelta::Unknown {
        index: raw
            .get("contentIndex")
            .and_then(Value::as_u64)
            .and_then(|index| usize::try_from(index).ok()),
        raw,
    }
}

#[cfg(test)]
mod tests;
