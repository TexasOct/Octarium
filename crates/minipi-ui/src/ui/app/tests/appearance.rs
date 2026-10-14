use super::{AppearancePreference, PendingThemeOverrides, ThemePreset, UiStateV3};

#[gpui_kit::test]
fn settings_dialog_applies_appearance_in_place_and_reopens(cx: &mut gpui_kit::TestAppContext) {
    use crate::ui::test_support::app::init_themed_app;
    use gpui_kit::test::TestWindowExt as _;
    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    cx.update(|window, cx| {
        let view = view.clone();
        window.replace_root(cx, move |window, cx| {
            gpui_kit::component::Root::new(view, window, cx)
        });
    });
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1000.)));
    view.update_in(cx, |view, _, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        cx.notify();
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("appearance-page").is_none());
        window.click("settings", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| assert!(view.settings_dialog.open));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("settings-dialog-body").visible());
        assert_eq!(
            window
                .find("settings-appearance-sample")
                .bounds()
                .size
                .height,
            gpui_kit::px(200.)
        );
        assert!(window.try_find("appearance-mode-light").is_some());
        assert!(window.try_find("theme-preset-Teal").is_some());
        window.click("appearance-mode-dark", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.appearance, AppearancePreference::Dark);
        // A selection keeps the window open, so modes and presets can be compared.
        assert!(view.settings_dialog.open);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("theme-preset-Violet", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.theme_preset, ThemePreset::Violet);
        assert!(view.settings_dialog.open);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("settings-footer").click("settings-done", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| assert!(!view.settings_dialog.open));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("appearance-page").is_none());
        window.click("settings", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("appearance-page").visible());
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.read_with(cx, |view, _| assert!(!view.settings_dialog.open));
}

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
