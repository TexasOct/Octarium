use super::palette::{PRESET_PALETTES, PresetPalette};
use gpui_kit::{Hsla, rgb};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThemePreset {
    #[default]
    Teal,
    Cyan,
    Blue,
    Indigo,
    Violet,
    Rose,
    Amber,
    Green,
}

impl ThemePreset {
    pub const ALL: [Self; 8] = [
        Self::Teal,
        Self::Cyan,
        Self::Blue,
        Self::Indigo,
        Self::Violet,
        Self::Rose,
        Self::Amber,
        Self::Green,
    ];

    pub const fn label(self) -> &'static str {
        self.palette().label
    }

    pub const fn seed_hex(self) -> u32 {
        self.palette().seed
    }

    pub fn seed_color(self) -> Hsla {
        rgb(self.seed_hex()).into()
    }

    pub fn swatch_foreground(self) -> Hsla {
        let _ = self;
        rgb(0xFFFFFF).into()
    }

    pub(super) fn light_theme_name(self) -> String {
        format!("MiniPi Material {} Light", self.label())
    }

    pub(super) fn dark_theme_name(self) -> String {
        format!("MiniPi Material {} Dark", self.label())
    }

    pub(super) const fn palette(self) -> &'static PresetPalette {
        &PRESET_PALETTES[self as usize]
    }
}
