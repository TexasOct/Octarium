use octarium_domain::session::message::{
    ExtensionMethod, ExtensionNotificationLevel, ExtensionRequest,
};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use super::{PiEvent, codec};

/// Open extension methods retain their entire original payload.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum ExtensionUiRequestWire {
    Known(Box<KnownExtensionMethodWire>),
    Unknown(Value),
}

impl<'de> Deserialize<'de> for ExtensionUiRequestWire {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Value::deserialize(deserializer)?;
        if raw.get("method").and_then(Value::as_str).is_some()
            && let Ok(known) = serde_json::from_value(raw.clone())
        {
            return Ok(Self::Known(known));
        }
        Ok(Self::Unknown(raw))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method")]
pub enum KnownExtensionMethodWire {
    #[serde(rename = "select")]
    Select(ExtensionFieldsWire),
    #[serde(rename = "confirm")]
    Confirm(ExtensionFieldsWire),
    #[serde(rename = "input")]
    Input(ExtensionFieldsWire),
    #[serde(rename = "editor")]
    Editor(ExtensionFieldsWire),
    #[serde(rename = "notify")]
    Notify(ExtensionFieldsWire),
    #[serde(rename = "setStatus")]
    SetStatus(ExtensionFieldsWire),
    #[serde(rename = "setWidget")]
    SetWidget(ExtensionFieldsWire),
    #[serde(rename = "setTitle")]
    SetTitle(ExtensionFieldsWire),
    #[serde(rename = "set_editor_text")]
    SetEditorText(ExtensionFieldsWire),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionFieldsWire {
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub message: Option<String>,
    #[serde(default, deserialize_with = "codec::optional_strings")]
    pub options: Option<Vec<String>>,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub placeholder: Option<String>,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub prefill: Option<String>,
    #[serde(default, deserialize_with = "codec::optional_u64")]
    pub timeout: Option<u64>,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub notify_type: Option<String>,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub status_key: Option<String>,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub status_text: Option<String>,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub widget_key: Option<String>,
    #[serde(default, deserialize_with = "codec::optional_strings")]
    pub widget_lines: Option<Vec<String>>,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub widget_placement: Option<String>,
    #[serde(default, deserialize_with = "codec::optional_string")]
    pub text: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl ExtensionUiRequestWire {
    pub(crate) fn into_event(self, raw: Value) -> PiEvent {
        use KnownExtensionMethodWire::*;
        let Self::Known(method) = self else {
            return PiEvent::Unknown(raw);
        };
        let (method, fields) = match *method {
            Select(fields) => (ExtensionMethod::Select, fields),
            Confirm(fields) => (ExtensionMethod::Confirm, fields),
            Input(fields) => (ExtensionMethod::Input, fields),
            Editor(fields) => (ExtensionMethod::Editor, fields),
            Notify(fields) => {
                return PiEvent::ExtensionNotification {
                    message: fields.message.unwrap_or_default(),
                    level: ExtensionNotificationLevel::from_notify_type(fields.notify_type),
                    raw,
                };
            }
            SetStatus(fields) => {
                if fields.status_key.as_deref() == Some(super::liveness::STATUS_KEY) {
                    return super::liveness::decode_status(fields.status_text.as_deref(), raw);
                }
                return PiEvent::ExtensionStatus {
                    key: fields.status_key.unwrap_or_default(),
                    text: fields.status_text,
                    raw,
                };
            }
            SetWidget(fields) => {
                if let Some(event) = super::subagents::decode_widget(&raw) {
                    return PiEvent::Subagents(event);
                }
                return PiEvent::ExtensionWidget {
                    key: fields.widget_key.unwrap_or_default(),
                    lines: fields.widget_lines,
                    placement: fields.widget_placement,
                    raw,
                };
            }
            SetTitle(fields) => {
                return PiEvent::ExtensionTitle {
                    title: fields.title.unwrap_or_default(),
                    raw,
                };
            }
            SetEditorText(fields) => {
                return PiEvent::ExtensionEditorText {
                    text: fields.text.unwrap_or_default(),
                    raw,
                };
            }
        };
        PiEvent::ExtensionRequest(ExtensionRequest {
            id: fields.id.unwrap_or_default(),
            method,
            title: fields.title,
            message: fields.message,
            options: fields.options.unwrap_or_default(),
            placeholder: fields.placeholder,
            prefill: fields.prefill,
            timeout_ms: fields.timeout,
            raw,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExtensionUiResponse {
    #[serde(rename = "type")]
    pub kind: ExtensionUiResponseKind,
    pub id: String,
    #[serde(flatten)]
    pub payload: ExtensionUiResponsePayload,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ExtensionUiResponseKind {
    #[serde(rename = "extension_ui_response")]
    ExtensionUiResponse,
}

/// Select, input and editor share the same flat value response shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ExtensionUiResponsePayload {
    Value { value: String },
    Confirm { confirmed: bool },
    Cancelled { cancelled: bool },
}

impl ExtensionUiResponse {
    pub fn new(id: impl Into<String>, payload: ExtensionUiResponsePayload) -> Self {
        Self {
            kind: ExtensionUiResponseKind::ExtensionUiResponse,
            id: id.into(),
            payload,
        }
    }
}

#[cfg(test)]
mod tests;
