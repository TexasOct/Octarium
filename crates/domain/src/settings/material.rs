//! Client-owned exterior shell material choices. Native blur remains platform-owned.
use serde::{Deserialize, Serialize};

/// Shell tint coverage, in whole percentages from 0 (native material) to 100 (solid).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct MaterialIntensity(u8);

impl MaterialIntensity {
    pub const fn new(percent: u8) -> Option<Self> {
        if percent <= 100 {
            Some(Self(percent))
        } else {
            None
        }
    }

    pub const fn percent(self) -> u8 {
        self.0
    }
}

impl Default for MaterialIntensity {
    fn default() -> Self {
        Self(72)
    }
}

impl TryFrom<u8> for MaterialIntensity {
    type Error = &'static str;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        Self::new(value).ok_or("material intensity must be between 0 and 100")
    }
}

impl From<MaterialIntensity> for u8 {
    fn from(value: MaterialIntensity) -> Self {
        value.percent()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MaterialPreferences {
    pub enabled: bool,
    pub intensity: MaterialIntensity,
}

impl Default for MaterialPreferences {
    fn default() -> Self {
        Self {
            enabled: true,
            intensity: MaterialIntensity::default(),
        }
    }
}

#[cfg(test)]
mod tests;
