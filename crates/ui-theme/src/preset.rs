use gpui_kit::{Hsla, rgb};
pub use octarium_domain::settings::appearance::ThemePreset;

use super::palette::{PRESET_PALETTES, PresetPalette};

pub trait ThemePresetExt {
    fn label(self) -> &'static str;
    fn seed_hex(self) -> u32;
    fn seed_color(self) -> Hsla;
    fn swatch_foreground(self) -> Hsla;
    fn light_theme_name(self) -> String;
    fn dark_theme_name(self) -> String;
}

impl ThemePresetExt for ThemePreset {
    fn label(self) -> &'static str {
        palette(self).label
    }

    fn seed_hex(self) -> u32 {
        palette(self).seed
    }

    fn seed_color(self) -> Hsla {
        rgb(self.seed_hex()).into()
    }

    fn swatch_foreground(self) -> Hsla {
        let _ = self;
        rgb(0xFFFFFF).into()
    }

    fn light_theme_name(self) -> String {
        format!("Octarium Material {} Light", self.label())
    }

    fn dark_theme_name(self) -> String {
        format!("Octarium Material {} Dark", self.label())
    }
}

pub(super) fn palette(preset: ThemePreset) -> &'static PresetPalette {
    &PRESET_PALETTES[preset as usize]
}
