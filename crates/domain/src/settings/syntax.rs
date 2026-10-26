//! Client view preferences. IDs are opaque resource IDs, not parser objects.
use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, de};

use crate::workspace::WorkspaceFileId;

/// Unknown but well-formed IDs survive resource removal and later reimport.
pub fn valid_resource_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 4096 && !value.chars().any(char::is_control)
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SyntaxThemePreferences {
    pub light: Option<String>,
    pub dark: Option<String>,
}

impl SyntaxThemePreferences {
    pub fn is_valid(&self) -> bool {
        [&self.light, &self.dark]
            .into_iter()
            .all(|id| id.as_deref().is_none_or(valid_resource_id))
    }
}

/// Each scheduled patch changes one appearance independently. `None` follows
/// the engine's built-in default for that appearance.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SyntaxThemePatch {
    Light(Option<String>),
    Dark(Option<String>),
}

impl SyntaxThemePatch {
    pub fn apply_to(&self, preferences: &mut SyntaxThemePreferences) {
        match self {
            Self::Light(id) => preferences.light = id.clone(),
            Self::Dark(id) => preferences.dark = id.clone(),
        }
    }
}

/// Canonical relative or external absolute keys, scoped by the workspace map.
/// Deserialization rejects normalization and duplicates rather than repairing
/// corrupt identities. Live callers must resolve through WorkspaceService.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub struct FileLanguageOverrides(BTreeMap<WorkspaceFileId, String>);

impl FileLanguageOverrides {
    pub fn get(&self, file: &WorkspaceFileId) -> Option<&str> {
        self.0.get(file).map(String::as_str)
    }

    pub fn set(&mut self, file: WorkspaceFileId, language: Option<String>) -> Result<(), String> {
        if !valid_file_key(&file) || language.as_deref().is_some_and(|id| !valid_resource_id(id)) {
            return Err("invalid file language preference".into());
        }
        if let Some(language) = language {
            self.0.insert(file, language);
        } else {
            self.0.remove(&file);
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

fn valid_file_key(file: &WorkspaceFileId) -> bool {
    if file.as_path().is_absolute()
        && crate::workspace::ProjectId::from_persisted_path(file.as_path()).is_err()
    {
        return false;
    }
    file.as_path().to_str().is_some_and(|path| {
        !path.is_empty() && path.len() <= 4096 && !path.chars().any(char::is_control)
    })
}

impl<'de> Deserialize<'de> for FileLanguageOverrides {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> de::Visitor<'de> for Visitor {
            type Value = FileLanguageOverrides;
            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("unique canonical editor file keys and language IDs")
            }
            fn visit_map<M: de::MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut result = FileLanguageOverrides::default();
                while let Some((path, language)) = map.next_entry::<String, String>()? {
                    let file: WorkspaceFileId =
                        serde_json::from_value(serde_json::Value::String(path.clone()))
                            .map_err(de::Error::custom)?;
                    if file.as_path().as_os_str() != std::ffi::OsStr::new(&path)
                        || result.0.contains_key(&file)
                    {
                        return Err(de::Error::custom("duplicate or noncanonical file key"));
                    }
                    result
                        .set(file, Some(language))
                        .map_err(de::Error::custom)?;
                }
                Ok(result)
            }
        }
        deserializer.deserialize_map(Visitor)
    }
}

#[cfg(test)]
mod tests;
