use super::*;

#[test]
fn early_font_size_does_not_override_loaded_line_height() {
    let mut state = SettingsState::default();
    state
        .select(SettingsIntent::FontSize(FontTarget::Terminal, Some(99)))
        .unwrap();
    state.adopt(SettingsPreferences {
        fonts: FontPreferences {
            terminal_font_size: Some(18),
            terminal_line_height_scale: octarium_domain::settings::fonts::TerminalLineHeight::new(
                1.25,
            ),
            ..Default::default()
        },
        ..Default::default()
    });
    assert_eq!(state.preferences().fonts.terminal_font_size, Some(32));
    assert_eq!(
        state.preferences().fonts.terminal_line_height_scale.scale(),
        1.25
    );
}

#[test]
fn early_material_choices_merge_per_field_and_reset_wins_over_late_hydration() {
    let saved = SettingsPreferences {
        materials: MaterialPreferences {
            enabled: true,
            intensity: MaterialIntensity::new(88).unwrap(),
        },
        ..Default::default()
    };
    let mut state = SettingsState::default();
    state
        .select(SettingsIntent::MaterialEnabled(false))
        .unwrap();
    state.adopt(saved.clone());
    assert_eq!(
        state.preferences().materials,
        MaterialPreferences {
            enabled: false,
            intensity: MaterialIntensity::new(88).unwrap()
        }
    );
    let mut state = SettingsState::default();
    state
        .select(SettingsIntent::MaterialIntensity(
            MaterialIntensity::new(52).unwrap(),
        ))
        .unwrap();
    let mut disabled = saved.clone();
    disabled.materials.enabled = false;
    state.adopt(disabled);
    assert!(!state.preferences().materials.enabled);
    assert_eq!(
        state.preferences().materials.intensity,
        MaterialIntensity::new(52).unwrap()
    );
    state.select(SettingsIntent::ResetMaterials).unwrap();
    state.adopt(saved);
    assert_eq!(
        state.preferences().materials,
        MaterialPreferences::default()
    );
    state.set_closing(true);
    assert!(
        state
            .select(SettingsIntent::MaterialEnabled(false))
            .is_none()
    );
}

#[test]
fn startup_adopts_saved_fonts_but_preserves_explicit_inherit_and_early_selection() {
    let mut state = SettingsState::default();
    state.select(SettingsIntent::Font(FontTarget::Ui, None));
    state.select(SettingsIntent::Font(
        FontTarget::Terminal,
        Some("Local terminal".into()),
    ));
    state.adopt(SettingsPreferences {
        fonts: FontPreferences {
            unified: Some("Shared".into()),
            ui: Some("Saved UI".into()),
            terminal: None,
            file: Some("Saved file".into()),
            ..Default::default()
        },
        ..Default::default()
    });
    assert_eq!(
        state.preferences.fonts.resolve(FontTarget::Ui),
        Some("Shared")
    );
    assert_eq!(
        state.preferences.fonts.resolve(FontTarget::Terminal),
        Some("Local terminal")
    );
    assert_eq!(
        state.preferences.fonts.resolve(FontTarget::File),
        Some("Saved file")
    );
    assert!(state.pending.fonts.iter().any(Option::is_some));
}

#[test]
fn early_system_and_font_reset_override_late_load() {
    let mut state = SettingsState::default();
    state
        .select(SettingsIntent::Locale(LocalePreference::System))
        .unwrap();
    state.select(SettingsIntent::ResetFonts).unwrap();
    let loaded = SettingsPreferences {
        locale_override: Some("zh-CN".into()),
        fonts: FontPreferences {
            file: Some("Code".into()),
            ..Default::default()
        },
        ..Default::default()
    };
    state.adopt(loaded);
    assert_eq!(state.preferences().locale_override, None);
    assert_eq!(state.preferences().fonts, FontPreferences::default());
}

#[test]
fn invalid_fonts_and_closing_preserve_preferences_and_feedback() {
    let mut state = SettingsState::default();
    state.save_failed("disk full".into());
    assert!(
        state
            .select(SettingsIntent::Font(
                FontTarget::File,
                Some("bad\nfont".into())
            ))
            .is_none()
    );
    state.set_closing(true);
    assert!(
        state
            .select(SettingsIntent::Appearance(AppearancePreference::Dark))
            .is_none()
    );
    assert_eq!(state.preferences(), &SettingsPreferences::default());
    assert_eq!(state.error.as_deref(), Some("disk full"));
}

#[test]
fn unsupported_locale_survives_unrelated_early_choice() {
    let mut state = SettingsState::default();
    state
        .select(SettingsIntent::Appearance(AppearancePreference::Dark))
        .unwrap();
    state.adopt(SettingsPreferences {
        locale_override: Some("future-Latn".into()),
        ..Default::default()
    });
    assert_eq!(
        state.preferences().locale_override.as_deref(),
        Some("future-Latn")
    );
    assert_eq!(state.preferences().appearance, AppearancePreference::Dark);
}

/// Successor of
/// `preferences/original_locale.rs::startup_merges_early_system_selection_over_stored_explicit`.
#[test]
fn startup_merges_early_system_selection_over_stored_explicit() {
    use octarium_domain::settings::locale::LocalePreference;
    let mut state = SettingsState::default();
    // Choosing System before the load clears the stored explicit language.
    state
        .select(SettingsIntent::Locale(LocalePreference::System))
        .unwrap();
    state.adopt(SettingsPreferences {
        locale_override: Some("zh-CN".into()),
        ..Default::default()
    });
    assert_eq!(state.preferences().locale_override, None);
    assert_eq!(
        LocalePreference::from_persisted(state.preferences().locale_override.as_deref()),
        LocalePreference::System
    );
    // The recorded override keeps winning, so no later load resurrects the
    // stored language the user replaced.
    state.adopt(SettingsPreferences {
        locale_override: Some("zh-CN".into()),
        ..Default::default()
    });
    assert_eq!(state.preferences().locale_override, None);
}

/// Successor of
/// `preferences/original_locale.rs::unsupported_stored_value_does_not_rewrite_metadata`.
#[test]
fn unsupported_stored_value_does_not_rewrite_metadata() {
    use octarium_domain::settings::locale::LocalePreference;
    let mut state = SettingsState::default();
    state.adopt(SettingsPreferences {
        locale_override: Some("future-Latn".into()),
        ..Default::default()
    });
    assert_eq!(
        state.preferences().locale_override.as_deref(),
        Some("future-Latn")
    );
    // The unsupported tag resolves to System for painting without rewriting
    // the persisted value the user still has.
    assert_eq!(
        LocalePreference::from_persisted(state.preferences().locale_override.as_deref()),
        LocalePreference::System
    );
}

/// Successor of the in-view half of
/// `preferences/syntax/original_tests.
/// rs::preload_theme_controls_survive_invalid_hydration_and_restore_on_cold_start`.
#[test]
fn preload_theme_choices_survive_invalid_hydration() {
    let mut state = SettingsState::default();
    state
        .select(SettingsIntent::SyntaxTheme {
            dark: false,
            id: Some("builtin:InspiredGitHub".into()),
        })
        .unwrap();
    state
        .select(SettingsIntent::SyntaxTheme {
            dark: true,
            id: Some("builtin:base16-ocean.dark".into()),
        })
        .unwrap();
    // A rejected hydration re-adopts the empty snapshot; both pre-load
    // choices must survive it and stay pending for the retry.
    state.adopt(SettingsPreferences::default());
    assert_eq!(
        state.preferences().syntax.light.as_deref(),
        Some("builtin:InspiredGitHub")
    );
    assert_eq!(
        state.preferences().syntax.dark.as_deref(),
        Some("builtin:base16-ocean.dark")
    );
}

#[test]
fn early_explicit_choice_overrides_stored_language_without_losing_other_settings() {
    let mut state = SettingsState::default();
    state
        .select(SettingsIntent::Locale(LocalePreference::Explicit(
            octarium_domain::settings::locale::SupportedLocale::ZhCn,
        )))
        .unwrap();
    let loaded = SettingsPreferences {
        locale_override: Some("en-US".into()),
        appearance: AppearancePreference::Dark,
        ..Default::default()
    };
    state.adopt(loaded.clone());
    let mut expected = loaded;
    expected.locale_override = Some("zh-CN".into());
    assert_eq!(state.preferences(), &expected);
}
