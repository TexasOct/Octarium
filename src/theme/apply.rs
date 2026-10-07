use super::{palette::theme_set_value, preset::ThemePreset};
use gpui_kit::component::{Theme, ThemeMode, ThemeRegistry};
use gpui_kit::{App, Window, WindowAppearance};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppearancePreference {
    #[default]
    System,
    Light,
    Dark,
}

impl AppearancePreference {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

pub fn register_themes(cx: &mut App) {
    let content = serde_json::to_string(&theme_set_value()).expect("MiniPi themes serialize");
    ThemeRegistry::global_mut(cx)
        .load_themes_from_str(&content)
        .expect("embedded MiniPi Material themes must be valid");
}

pub fn apply_theme(
    preset: ThemePreset,
    preference: AppearancePreference,
    window: &mut Window,
    cx: &mut App,
) {
    let light = ThemeRegistry::global(cx)
        .themes()
        .get(preset.light_theme_name().as_str())
        .cloned()
        .expect("registered MiniPi light theme");
    let dark = ThemeRegistry::global(cx)
        .themes()
        .get(preset.dark_theme_name().as_str())
        .cloned()
        .expect("registered MiniPi dark theme");
    let theme = Theme::global_mut(cx);
    theme.light_theme = light;
    theme.dark_theme = dark;
    Theme::change(
        effective_mode(preference, window.appearance()),
        Some(window),
        cx,
    );
}

pub fn effective_mode(preference: AppearancePreference, system: WindowAppearance) -> ThemeMode {
    match preference {
        AppearancePreference::System => system.into(),
        AppearancePreference::Light => ThemeMode::Light,
        AppearancePreference::Dark => ThemeMode::Dark,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preference_resolves_against_system_without_mutating_it() {
        assert_eq!(
            effective_mode(AppearancePreference::System, WindowAppearance::Light),
            ThemeMode::Light
        );
        assert_eq!(
            effective_mode(AppearancePreference::System, WindowAppearance::VibrantDark),
            ThemeMode::Dark
        );
        assert_eq!(
            effective_mode(AppearancePreference::Light, WindowAppearance::Dark),
            ThemeMode::Light
        );
        assert_eq!(
            effective_mode(AppearancePreference::Dark, WindowAppearance::Light),
            ThemeMode::Dark
        );
    }
}
