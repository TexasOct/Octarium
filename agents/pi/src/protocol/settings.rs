//! Typed selection payloads. Unknown model metadata and future levels survive decoding.
use serde::{Deserialize, Serialize, de::DeserializeOwned};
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

// Both Serde's wire names and borrowed API names come from the variant spelling.
const fn lowercase<const N: usize>(name: &[u8]) -> [u8; N] {
    let mut bytes = [0; N];
    let mut i = 0;
    while i < N {
        bytes[i] = name[i].to_ascii_lowercase();
        i += 1;
    }
    bytes
}

macro_rules! thinking_levels {
    ($($variant:ident),+ $(,)?) => {
        #[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
        #[serde(from = "String", into = "String")]
        pub enum ThinkingLevel {
            $($variant,)+
            Unknown(String),
        }

        #[derive(Deserialize)]
        #[serde(rename_all = "lowercase")]
        enum KnownThinkingLevel {
            $($variant,)+
        }

        impl ThinkingLevel {
            pub fn as_str(&self) -> &str {
                match self {
                    $(Self::$variant => {
                        const NAME: &[u8] = &lowercase::<{ stringify!($variant).len() }>(
                            stringify!($variant).as_bytes(),
                        );
                        std::str::from_utf8(NAME).expect("ASCII thinking variant")
                    },)+
                    Self::Unknown(value) => value,
                }
            }
        }

        impl From<String> for ThinkingLevel {
            fn from(value: String) -> Self {
                match KnownThinkingLevel::deserialize(
                    serde::de::value::StrDeserializer::<serde::de::value::Error>::new(&value),
                ) {
                    $(Ok(KnownThinkingLevel::$variant) => Self::$variant,)+
                    Err(_) => Self::Unknown(value),
                }
            }
        }
    };
}

thinking_levels!(Off, Minimal, Low, Medium, High, Xhigh, Max);

impl ThinkingLevel {
    pub fn is_known(&self) -> bool {
        !matches!(self, Self::Unknown(_))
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

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ModelCatalog {
    pub models: Vec<AvailableModel>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ThinkingLevels {
    pub levels: Vec<ThinkingLevel>,
}

pub fn decode_payload<T: DeserializeOwned>(data: Value) -> Result<T, String> {
    serde_json::from_value(data).map_err(|error| error.to_string())
}
pub fn decode_selection(data: Value) -> Result<SelectionSnapshot, String> {
    decode_payload(data)
}
pub fn decode_model(data: Value) -> Result<AvailableModel, String> {
    decode_payload(data)
}
pub fn decode_models(data: Value) -> Result<Vec<AvailableModel>, String> {
    decode_payload::<ModelCatalog>(data).map(|v| v.models)
}
pub fn decode_levels(data: Value) -> Result<Vec<ThinkingLevel>, String> {
    decode_payload::<ThinkingLevels>(data).map(|v| v.levels)
}

#[cfg(test)]
mod tests;
