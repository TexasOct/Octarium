use super::{AppearancePreference, PendingThemeOverrides, ThemePreset, UiStateV3};

#[gpui_kit::test]
fn palette_control_opens_the_same_secondary_window_as_the_locale_selector(
    cx: &mut gpui_kit::TestAppContext,
) {
    use crate::ui::app::AppView;
    use crate::ui::test_support::app::init_themed_app;
    use gpui_kit::test::TestWindowExt as _;
    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(AppView::new);
    view.update_in(cx, |view, _, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        cx.notify();
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("appearance-popup").is_none());
        window.click("appearance", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| assert!(view.appearance.popover_open));
    cx.update(|window, cx| {
        window.render_frame(cx);
        let popup = window.find("appearance-popup");
        // The same `Popover` host the locale selector uses, rather than an inline
        // rail panel. Asserted through the ancestor path so a host change fails.
        let hosted_by_popover = popup.path().iter().any(|id| match id {
            gpui_kit::ElementId::Name(name) => name.to_lowercase().contains("popover"),
            _ => false,
        });
        assert!(
            hosted_by_popover,
            "the appearance panel must live in the shared popover host: {:?}",
            popup.path()
        );
        assert!(window.try_find("appearance-mode-light").is_some());
        assert!(window.try_find("theme-preset-Teal").is_some());
        window.click("appearance-mode-dark", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.appearance, AppearancePreference::Dark);
        // A selection keeps the window open, so modes and presets can be compared.
        assert!(view.appearance.popover_open);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("theme-preset-Violet", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.theme_preset, ThemePreset::Violet);
        assert!(view.appearance.popover_open);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("appearance", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| assert!(!view.appearance.popover_open));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("appearance-popup").is_none());
    });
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
