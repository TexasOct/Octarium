//! Typed selection payloads. Unknown model metadata and future levels survive decoding.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub struct ModelIdentity {
    pub provider: String,
    #[serde(rename = "modelId", alias = "id")]
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AvailableModel {
    pub provider: String,
    pub id: String,
    pub name: String,
    pub reasoning: bool,
    #[serde(flatten)]
    pub metadata: serde_json::Map<String, Value>,
}

impl AvailableModel {
    pub fn identity(&self) -> ModelIdentity {
        ModelIdentity {
            provider: self.provider.clone(),
            id: self.id.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(from = "String", into = "String")]
pub enum ThinkingLevel {
    Off,
    Minimal,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
    Unknown(String),
}

impl ThinkingLevel {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Off => "off",
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Xhigh => "xhigh",
            Self::Max => "max",
            Self::Unknown(value) => value,
        }
    }
    pub fn is_known(&self) -> bool {
        !matches!(self, Self::Unknown(_))
    }
}
impl From<String> for ThinkingLevel {
    fn from(value: String) -> Self {
        match value.as_str() {
            "off" => Self::Off,
            "minimal" => Self::Minimal,
            "low" => Self::Low,
            "medium" => Self::Medium,
            "high" => Self::High,
            "xhigh" => Self::Xhigh,
            "max" => Self::Max,
            _ => Self::Unknown(value),
        }
    }
}
impl From<ThinkingLevel> for String {
    fn from(value: ThinkingLevel) -> Self {
        value.as_str().to_owned()
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionSnapshot {
    pub session_id: String,
    pub model: Option<AvailableModel>,
    pub thinking_level: Option<ThinkingLevel>,
    #[serde(default)]
    pub is_streaming: Option<bool>,
    #[serde(default)]
    pub is_compacting: Option<bool>,
    pub session_name: Option<String>,
    pub session_file: Option<String>,
}

pub fn decode_selection(data: Value) -> Result<SelectionSnapshot, String> {
    serde_json::from_value(data).map_err(|error| error.to_string())
}
pub fn decode_model(data: Value) -> Result<AvailableModel, String> {
    serde_json::from_value(data).map_err(|error| error.to_string())
}
pub fn decode_models(data: Value) -> Result<Vec<AvailableModel>, String> {
    #[derive(Deserialize)]
    struct Catalog {
        models: Vec<AvailableModel>,
    }
    serde_json::from_value::<Catalog>(data)
        .map(|v| v.models)
        .map_err(|e| e.to_string())
}
pub fn decode_levels(data: Value) -> Result<Vec<ThinkingLevel>, String> {
    #[derive(Deserialize)]
    struct Levels {
        levels: Vec<ThinkingLevel>,
    }
    serde_json::from_value::<Levels>(data)
        .map(|v| v.levels)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::{ThinkingLevel, decode_levels, decode_model, decode_models, decode_selection};
    use serde_json::json;
    #[test]
    fn exact_payload_shapes_and_future_values() {
        let model = json!({"provider":"p","id":"m","name":"M","reasoning":true,"future":{"x":1}});
        assert!(
            decode_model(model.clone())
                .unwrap()
                .metadata
                .contains_key("future")
        );
        assert_eq!(
            decode_models(json!({"models":[model.clone()]}))
                .unwrap()
                .len(),
            1
        );
        assert!(decode_model(json!({"model":model})).is_err());
        assert!(decode_levels(json!({"levels":[false]})).is_err());
        assert_eq!(
            decode_levels(json!({"levels":["xhigh","max","future"]})).unwrap(),
            vec![
                ThinkingLevel::Xhigh,
                ThinkingLevel::Max,
                ThinkingLevel::Unknown("future".into())
            ]
        );
        assert!(
            decode_selection(json!({"sessionId":"s","thinkingLevel":"off"}))
                .unwrap()
                .model
                .is_none()
        );
    }
    #[test]
    fn live_thinking_feedback_has_no_recorded_marker_or_cursor() {
        let decoded =
            super::super::decode_record(json!({"type":"thinking_level_changed","level":"max"}));
        let super::super::DecodedRecord::Event(event) = decoded else {
            panic!("typed event")
        };
        let mut state = crate::domain::ConversationState::default();
        state.apply(*event);
        assert_eq!(state.current_thinking_level.as_deref(), Some("max"));
        assert!(state.timeline.is_empty());
        assert!(state.last_entry_id.is_none());
        assert!(
            matches!(super::super::decode_record(json!({"type":"thinking_level_changed"})),super::super::DecodedRecord::Event(e) if matches!(*e,super::super::PiEvent::Unknown(_)))
        );
    }
}
