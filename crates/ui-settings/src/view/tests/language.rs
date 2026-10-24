//! Language page: the open selector popup rebuilt through real startup adoption.
use super::support::fixture;
use crate::SettingsIntent;
use gpui_kit::TestAppContext;
use gpui_kit::component::WindowExt as _;
use gpui_kit::test::TestWindowExt as _;

#[gpui_kit::test]
async fn rework_open_language_menu_rebuilds_through_real_startup_adoption(cx: &mut TestAppContext) {
    use crate::SettingsPreferences;
    use gpui_kit::Focusable as _;
    use minipi_domain::settings::locale::{LocalePreference, SupportedLocale};
    let (view, changes, cx) = fixture(cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-1", cx);
        window.render_frame(cx);
        window.click("locale-selector", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        // The open popup rebuilds through the retained selector, not a new one.
        assert!(window.find("locale-0").visible());
        assert!(window.find("locale-0-checked").visible());
        assert!(window.try_find("locale-1-checked").is_none());
        assert_eq!(
            window.find("locale-0-label").label(),
            Some("System default")
        );
    });
    let menu = view.read_with(cx, |view, _| {
        view.locale_menu_handle()
            .expect("open popup")
            .upgrade()
            .expect("retained popup")
    });
    let focus = menu.read_with(cx, |menu, cx| menu.focus_handle(cx));
    // Hydration keeps the popup entity, moves the check mark with the stored
    // override, and repaints translated labels from the adopted language.
    for (locale_override, locale, label, checked) in [
        (Some("zh-CN"), SupportedLocale::ZhCn, "系统默认", 2),
        (None, SupportedLocale::EnUs, "System default", 0),
    ] {
        view.update(cx, |view, cx| {
            view.adopt_preferences(
                SettingsPreferences {
                    locale_override: locale_override.map(str::to_owned),
                    ..Default::default()
                },
                cx,
            );
            view.set_locale(locale, cx);
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.find("locale-0").visible());
            assert_eq!(window.find("locale-0-label").label(), Some(label));
            assert!(
                window
                    .try_find(format!("locale-{checked}-checked"))
                    .is_some()
            );
            for other in [0, 1, 2] {
                if other != checked {
                    assert!(window.try_find(format!("locale-{other}-checked")).is_none());
                }
            }
            assert!(focus.contains_focused(window, cx));
        });
        view.read_with(cx, |view, cx| {
            assert_eq!(
                view.locale_menu_handle()
                    .expect("open popup")
                    .upgrade()
                    .expect("retained popup")
                    .entity_id(),
                menu.entity_id()
            );
            assert!(view.locale_menu_open(cx));
            assert_eq!(view.resolved_locale(), locale);
        });
    }
    // The rebuilt, still-open row executes the retained commit callback.
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("locale-2", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |view, cx| {
        assert_eq!(
            view.preferences().locale_override.as_deref(),
            Some("zh-CN"),
            "{:?}",
            LocalePreference::Explicit(SupportedLocale::ZhCn)
        );
        assert!(!view.locale_menu_open(cx), "commit must close the popup");
    });
    assert!(matches!(
        changes.borrow().last().map(|change| &change.intent),
        Some(SettingsIntent::Locale(LocalePreference::Explicit(
            SupportedLocale::ZhCn
        )))
    ));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("locale-0").is_none());
        assert!(window.has_active_dialog(cx));
    });
    // The trigger keeps keyboard access after a commit: space opens the menu
    // again, and escape closes only the popup, never the dialog.
    cx.simulate_keystrokes("space");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("locale-0").visible());
    });
    view.read_with(cx, |view, cx| assert!(view.locale_menu_open(cx)));
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("locale-0").is_none());
        assert!(window.has_active_dialog(cx));
    });
    view.read_with(cx, |view, cx| assert!(!view.locale_menu_open(cx)));
    // Outside presses dismiss the popup through the Kit popover itself.
    cx.update(|window, cx| {
        window.click("locale-selector", cx);
        window.render_frame(cx);
    });
    view.read_with(cx, |view, cx| assert!(view.locale_menu_open(cx)));
    cx.update(|window, cx| {
        window.click("settings-page-0", cx);
        window.render_frame(cx);
    });
    view.read_with(cx, |view, cx| assert!(!view.locale_menu_open(cx)));
}
