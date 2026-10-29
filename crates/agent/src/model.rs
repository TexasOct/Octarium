//! Models, reasoning levels and the selection the product actually records.
//!
//! These are the *product's* vocabulary for what an agent runs. Implementations
//! map their own identifier schemes onto [`ModelIdentity`]; the product never
//! parses provider-specific model strings.

use serde::{Deserialize, Serialize, Serializer, de::Deserializer};
use serde_json::{Map, Value};

/// Stable model identity: provider namespace plus model id.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ModelIdentity {
    pub provider: String,
    #[serde(alias = "modelId", alias = "model")]
    pub id: String,
}

impl ModelIdentity {
    pub fn new(provider: impl Into<String>, id: impl Into<String>) -> Self {
        Self {
            provider: provider.into(),
            id: id.into(),
        }
    }
}

impl std::fmt::Display for ModelIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.provider, self.id)
    }
}

/// Reasoning effort. Unknown values round-trip so a newer agent keeps working
/// with an older UI.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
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

impl From<&str> for ThinkingLevel {
    fn from(value: &str) -> Self {
        match value {
            "off" => Self::Off,
            "minimal" => Self::Minimal,
            "low" => Self::Low,
            "medium" => Self::Medium,
            "high" => Self::High,
            "xhigh" => Self::Xhigh,
            "max" => Self::Max,
            other => Self::Unknown(other.to_owned()),
        }
    }
}

impl From<String> for ThinkingLevel {
    fn from(value: String) -> Self {
        Self::from(value.as_str())
    }
}

impl From<ThinkingLevel> for String {
    fn from(value: ThinkingLevel) -> Self {
        value.as_str().to_owned()
    }
}

impl std::fmt::Display for ThinkingLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for ThinkingLevel {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ThinkingLevel {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self::from(String::deserialize(deserializer)?))
    }
}

/// One selectable model as the agent reports it. Unrecognized metadata is kept
/// verbatim so a richer agent does not need an older UI to understand it.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct AvailableModel {
    pub provider: String,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub reasoning: bool,
    #[serde(flatten, default)]
    pub metadata: Map<String, Value>,
}

impl AvailableModel {
    pub fn identity(&self) -> ModelIdentity {
        ModelIdentity::new(self.provider.clone(), self.id.clone())
    }
}

/// Reasoning levels a specific model supports and the defaults around them.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelCapabilities {
    pub model: ModelIdentity,
    pub levels: Vec<ThinkingLevel>,
    pub default_thinking: ThinkingLevel,
    /// Level used when continuing a session that already has messages.
    pub continuation_thinking: ThinkingLevel,
    /// True when the entry is a synthetic/alias model rather than a real one.
    #[serde(rename = "isVirtual")]
    pub virtual_model: bool,
}

/// Session-free catalog. Implementations may read it from disk, a subprocess, a
/// network service or a cache; nothing above this type knows which.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct ModelCatalog {
    pub models: Vec<AvailableModel>,
    pub capabilities: Vec<ModelCapabilities>,
    pub default: ModelDefaults,
}

/// Agent-supplied defaults, independent of recorded and requested choices.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct ModelDefaults {
    pub model: Option<ModelIdentity>,
    pub thinking: Option<ThinkingLevel>,
}

/// Compatibility reader for clients that need only the session-free model catalog.
pub type ModelCatalogReader =
    std::sync::Arc<dyn Fn(&std::path::Path) -> Result<ModelCatalog, String> + Send + Sync>;

impl ModelCatalog {
    pub fn recorded_identity<'a>(
        capabilities: &[ModelCapabilities],
        recorded: Option<&'a RecordedSelection>,
    ) -> Option<&'a ModelIdentity> {
        recorded.and_then(|s| {
            s.preceding_model_change
                .as_ref()
                .filter(|marker| {
                    capabilities
                        .iter()
                        .any(|c| &c.model == *marker && c.virtual_model)
                })
                .or(s.model.as_ref())
        })
    }

    pub fn selection(
        models: &[AvailableModel],
        capabilities: &[ModelCapabilities],
        default: &ModelDefaults,
        recorded: Option<&RecordedSelection>,
        session: &str,
    ) -> SessionSelection {
        let recorded_identity = Self::recorded_identity(capabilities, recorded);
        let identity = recorded_identity.or(default.model.as_ref());
        let model = models
            .iter()
            .find(|m| Some(&m.identity()) == identity)
            .cloned();
        let capability = model
            .as_ref()
            .and_then(|m| capabilities.iter().find(|c| c.model == m.identity()));
        SessionSelection {
            session_id: session.to_owned(),
            model,
            thinking_level: recorded.and_then(|s| s.thinking.clone()).or_else(|| {
                if recorded.is_some_and(|s| s.has_messages) {
                    capability.map(|c| c.continuation_thinking.clone())
                } else if recorded_identity.is_some() {
                    capability.map(|c| c.default_thinking.clone())
                } else {
                    default.thinking.clone()
                }
            }),
            is_streaming: None,
            is_compacting: None,
            session_name: None,
            session_file: None,
        }
    }

    pub fn model(&self, identity: &ModelIdentity) -> Option<&AvailableModel> {
        self.models
            .iter()
            .find(|model| &model.identity() == identity)
    }

    pub fn capabilities_of(&self, identity: &ModelIdentity) -> Option<&ModelCapabilities> {
        self.capabilities
            .iter()
            .find(|capability| &capability.model == identity)
    }

    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }
}

/// A selection the product asks for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    pub model: Option<ModelIdentity>,
    pub thinking: Option<ThinkingLevel>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.model.is_none() && self.thinking.is_none()
    }
}

/// A selection recovered from an existing transcript rather than chosen now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordedSelection {
    pub model: Option<ModelIdentity>,
    pub thinking: Option<ThinkingLevel>,
    /// Marker preceding the latest physical reply. Catalog facts determine whether
    /// it still names a registered virtual model.
    pub preceding_model_change: Option<ModelIdentity>,
    pub has_messages: bool,
}

impl RecordedSelection {
    pub fn is_empty(&self) -> bool {
        self.model.is_none() && self.thinking.is_none()
    }
}

impl From<&Selection> for RecordedSelection {
    fn from(selection: &Selection) -> Self {
        Self {
            model: selection.model.clone(),
            thinking: selection.thinking.clone(),
            ..Self::default()
        }
    }
}

impl From<&RecordedSelection> for Selection {
    fn from(recorded: &RecordedSelection) -> Self {
        Self {
            model: recorded.model.clone(),
            thinking: recorded.thinking.clone(),
        }
    }
}

/// Confirmed runtime facts. Missing activity flags cannot establish idleness.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionSelection {
    pub session_id: String,
    pub model: Option<AvailableModel>,
    pub thinking_level: Option<ThinkingLevel>,
    pub session_name: Option<String>,
    pub session_file: Option<String>,
    pub is_streaming: Option<bool>,
    pub is_compacting: Option<bool>,
}

#[cfg(test)]
mod tests;
