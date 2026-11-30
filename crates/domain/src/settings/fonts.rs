//! Client-global font preferences. Missing families inherit without storing a fallback.
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub const MIN_TERMINAL_FONT_SIZE: u8 = 8;
pub const MAX_TERMINAL_FONT_SIZE: u8 = 32;

pub fn terminal_font_size(value: f64, fallback: f64) -> f64 {
    if value.is_nan() {
        fallback
    } else {
        value.clamp(
            f64::from(MIN_TERMINAL_FONT_SIZE),
            f64::from(MAX_TERMINAL_FONT_SIZE),
        )
    }
}

/// Relative to the face's natural line height, in exact 0.05 increments.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TerminalLineHeight(u8);

impl TerminalLineHeight {
    pub fn new(scale: f64) -> Self {
        Self(((scale.clamp(1.0, 1.5) - 1.0) * 20.0).round() as u8)
    }

    pub fn scale(self) -> f64 {
        1.0 + f64::from(self.0) / 20.0
    }
}

impl Serialize for TerminalLineHeight {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f64(self.scale())
    }
}

impl<'de> Deserialize<'de> for TerminalLineHeight {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self::new(
            serde_json::Value::deserialize(deserializer)?
                .as_f64()
                .unwrap_or(1.0),
        ))
    }
}

fn deserialize_terminal_size<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u8>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?
        .as_f64()
        .map(|value| terminal_font_size(value, 13.0).round() as u8))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontTarget {
    Unified,
    Ui,
    Terminal,
    File,
}

impl FontTarget {
    pub const ALL: [Self; 4] = [Self::Unified, Self::Ui, Self::Terminal, Self::File];
    pub const fn index(self) -> usize {
        match self {
            Self::Unified => 0,
            Self::Ui => 1,
            Self::Terminal => 2,
            Self::File => 3,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct FontPreferences {
    pub unified: Option<String>,
    pub ui: Option<String>,
    pub terminal: Option<String>,
    pub file: Option<String>,
    #[serde(
        deserialize_with = "deserialize_terminal_size",
        skip_serializing_if = "Option::is_none"
    )]
    pub terminal_font_size: Option<u8>,
    pub terminal_line_height_scale: TerminalLineHeight,
}

impl FontPreferences {
    pub fn terminal_size(&self, default: u8) -> u8 {
        self.terminal_font_size
            .unwrap_or(default)
            .clamp(MIN_TERMINAL_FONT_SIZE, MAX_TERMINAL_FONT_SIZE)
    }

    pub fn get(&self, target: FontTarget) -> Option<&str> {
        match target {
            FontTarget::Unified => &self.unified,
            FontTarget::Ui => &self.ui,
            FontTarget::Terminal => &self.terminal,
            FontTarget::File => &self.file,
        }
        .as_deref()
    }

    pub fn set(&mut self, target: FontTarget, family: Option<String>) {
        let family = family
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty());
        *match target {
            FontTarget::Unified => &mut self.unified,
            FontTarget::Ui => &mut self.ui,
            FontTarget::Terminal => &mut self.terminal,
            FontTarget::File => &mut self.file,
        } = family;
    }

    pub fn resolve(&self, target: FontTarget) -> Option<&str> {
        self.get(target).or(self.unified.as_deref())
    }

    pub fn is_valid(&self) -> bool {
        FontTarget::ALL.into_iter().all(|target| {
            self.get(target).is_none_or(|name| {
                !name.is_empty()
                    && name.len() <= 256
                    && name.trim() == name
                    && !name.chars().any(char::is_control)
            })
        })
    }
}

#[cfg(test)]
mod tests;
