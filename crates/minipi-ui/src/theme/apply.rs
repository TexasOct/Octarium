use super::{
    palette::theme_set_value,
    preset::{ThemePreset, ThemePresetExt},
};
use gpui_kit::component::{Theme, ThemeMode, ThemeRegistry};
use gpui_kit::{App, Window, WindowAppearance};
pub use minipi_domain::settings::appearance::AppearancePreference;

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
    super::fonts::init(cx);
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
    // gpui-base fills the line-number gutter with a solid quad. Match it to the
    // editor surface so the panel's own separator is the only gutter marker,
    // and re-apply on every appearance change because the surface moves.
    let theme = Theme::global_mut(cx);
    let gutter = theme.colors.list;
    std::sync::Arc::make_mut(&mut theme.highlight_theme)
        .style
        .editor_gutter_background = Some(gutter);
    super::fonts::reapply(cx);
    window.refresh();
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
