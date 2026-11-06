use gpui_kit::{
    App, Window, WindowAppearance,
    component::{Theme, ThemeMode, ThemeRegistry},
};
pub use octarium_domain::settings::appearance::AppearancePreference;

use super::{
    palette::theme_set_value,
    preset::{ThemePreset, ThemePresetExt},
};

pub fn register_themes(cx: &mut App) {
    let content = serde_json::to_string(&theme_set_value()).expect("Octarium themes serialize");
    ThemeRegistry::global_mut(cx)
        .load_themes_from_str(&content)
        .expect("embedded Octarium Material themes must be valid");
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
        .expect("registered Octarium light theme");
    let dark = ThemeRegistry::global(cx)
        .themes()
        .get(preset.dark_theme_name().as_str())
        .cloned()
        .expect("registered Octarium dark theme");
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
mod tests;
