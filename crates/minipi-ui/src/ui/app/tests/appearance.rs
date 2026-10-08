use super::{AppearancePreference, PendingThemeOverrides, ThemePreset, UiStateV3};

#[test]
fn preset_only_startup_override_preserves_saved_appearance() {
    let mut loaded = UiStateV3 {
        appearance: AppearancePreference::Light,
        theme_preset: ThemePreset::Violet,
        ..UiStateV3::default()
    };
    let mut pending = PendingThemeOverrides::default();
    pending.record_theme_preset(ThemePreset::Amber);

    pending.merge_into(&mut loaded);

    assert_eq!(loaded.appearance, AppearancePreference::Light);
    assert_eq!(loaded.theme_preset, ThemePreset::Amber);
}

#[test]
fn appearance_only_startup_override_preserves_saved_preset() {
    let mut loaded = UiStateV3 {
        appearance: AppearancePreference::Light,
        theme_preset: ThemePreset::Green,
        ..UiStateV3::default()
    };
    let mut pending = PendingThemeOverrides::default();
    pending.record_appearance(AppearancePreference::Dark);

    pending.merge_into(&mut loaded);

    assert_eq!(loaded.appearance, AppearancePreference::Dark);
    assert_eq!(loaded.theme_preset, ThemePreset::Green);
}

#[test]
fn explicit_temporary_default_selection_overrides_saved_value() {
    let temporary = UiStateV3::default();
    let mut loaded = UiStateV3 {
        appearance: AppearancePreference::Dark,
        theme_preset: ThemePreset::Rose,
        ..UiStateV3::default()
    };
    let mut pending = PendingThemeOverrides::default();
    pending.record_appearance(temporary.appearance);

    pending.merge_into(&mut loaded);

    assert_eq!(loaded.appearance, temporary.appearance);
    assert_eq!(loaded.theme_preset, ThemePreset::Rose);
}
