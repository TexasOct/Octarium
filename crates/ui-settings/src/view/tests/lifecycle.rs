//! Dialog lifecycle: opening and closing the owned dialog without replacing it,
//! scoped resets while it stays mounted, and refusal during a pending close.
use super::support::{Shell, fixture, page};
use crate::{SettingsIntent, SettingsPage, SettingsView};
use gpui_kit::component::{Root, WindowExt};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext as _, TestAppContext};
use std::{cell::RefCell, rc::Rc};

#[gpui_kit::test]
async fn painted_dialog_retains_live_pages_selectors_and_scoped_reset(cx: &mut TestAppContext) {
    use minipi_domain::settings::appearance::{AppearancePreference, ThemePreset};
    use minipi_domain::settings::fonts::FontPreferences;
    use minipi_domain::settings::locale::LocalePreference;
    let (view, changes, cx) = fixture(cx);
    let identity = view.entity_id();
    // Category tabs are real tabs; the pointer selects a page before reset.
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.has_active_dialog(cx));
        for index in 0..2 {
            assert_eq!(
                window.find(format!("settings-page-{index}")).role(),
                Some(gpui_kit::Role::Tab)
            );
        }
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("appearance-mode-dark", cx);
    });
    assert_eq!(changes.borrow().len(), 1);
    view.read_with(cx, |view, _| {
        assert_eq!(view.preferences().appearance, AppearancePreference::Dark)
    });
    // Page reset is scoped: appearance resets mode and preset only.
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-reset", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.preferences().appearance, AppearancePreference::System);
        assert_eq!(view.preferences().theme_preset, ThemePreset::Teal);
    });
    assert_eq!(
        changes.borrow().len(),
        3,
        "reset commits one appearance and one preset change"
    );
    // Language page reset clears only the locale override.
    changes.borrow_mut().clear();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-1", cx);
        window.render_frame(cx);
        window.click("locale-selector", cx);
        window.render_frame(cx);
        window.click("locale-2", cx);
    });
    assert_eq!(changes.borrow().len(), 1);
    view.read_with(cx, |view, _| {
        assert_eq!(view.preferences().locale_override.as_deref(), Some("zh-CN"));
        assert_eq!(view.preferences().appearance, AppearancePreference::System);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-reset", cx);
    });
    assert!(matches!(
        changes.borrow()[1].intent,
        SettingsIntent::Locale(LocalePreference::System)
    ));
    view.read_with(cx, |view, _| {
        assert_eq!(view.preferences().locale_override, None);
    });
    // Fonts page reset clears the whole font block.
    changes.borrow_mut().clear();
    view.update(cx, |view, _| {
        view.set_test_font_names(vec!["Font A".into(), "Font B".into()])
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-2", cx);
        window.render_frame(cx);
        window.click("font-0", cx);
        window.render_frame(cx);
        window.click("font-option-1", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.preferences().fonts.unified.as_deref(), Some("Font B"))
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-reset", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.preferences().fonts, FontPreferences::default())
    });
    // Syntax page reset clears both appearance themes without touching the rest.
    changes.borrow_mut().clear();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-1", cx);
        window.render_frame(cx);
        window.click("settings-reset", cx);
    });
    assert_eq!(changes.borrow().len(), 2);
    assert!(matches!(
        changes.borrow()[0].intent,
        SettingsIntent::SyntaxTheme {
            dark: false,
            id: None
        }
    ));
    assert!(matches!(
        changes.borrow()[1].intent,
        SettingsIntent::SyntaxTheme {
            dark: true,
            id: None
        }
    ));
    view.read_with(cx, |view, _| {
        assert_eq!(view.preferences().syntax.light, None);
        assert_eq!(view.preferences().syntax.dark, None);
    });
    // Done closes the owned dialog without replacing the retained entity.
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-done", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(!window.has_active_dialog(cx));
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(!view.open);
        assert!(view.locale_selector.state.is_none());
        assert!(view.fonts[0].state.is_none());
    });
    assert_eq!(view.entity_id(), identity);
    // The host reopens the same retained entity: Done restored the session, so
    // the dialog paints again from the Appearance page.
    view.update_in(cx, |view, window, cx| view.open(window, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.has_active_dialog(cx));
        assert!(window.find("appearance-page").visible());
    });
    assert_eq!(
        view.read_with(cx, |view, _| page(view)),
        SettingsPage::Appearance
    );
    // Category navigation is keyboard reachable: tab moves into the tab list,
    // then arrows/home/end change the retained page without a pointer.
    let mut reached = false;
    for _ in 0..16 {
        if cx.update(|window, _| window.find("settings-page-0").focused() == Some(true)) {
            reached = true;
            break;
        }
        cx.simulate_keystrokes("tab");
        cx.update(|window, cx| window.render_frame(cx));
    }
    assert!(reached, "tab must reach the category tabs");
    cx.simulate_keystrokes("right");
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(
        view.read_with(cx, |view, _| page(view)),
        SettingsPage::Language
    );
    cx.simulate_keystrokes("end");
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(
        view.read_with(cx, |view, _| page(view)),
        SettingsPage::Language
    );
    cx.simulate_keystrokes("home");
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(
        view.read_with(cx, |view, _| page(view)),
        SettingsPage::Appearance
    );
    for _ in 0..8 {
        cx.simulate_keystrokes("tab");
        cx.update(|window, cx| window.render_frame(cx));
        if cx.update(|window, _| window.find("settings-section-0").focused() == Some(true)) {
            break;
        }
    }
    cx.update(|window, _| assert_eq!(window.find("settings-section-0").focused(), Some(true)));
    for (key, expected, tab) in [
        ("right", SettingsPage::Syntax, 1),
        ("end", SettingsPage::Fonts, 2),
        ("right", SettingsPage::Appearance, 0),
        ("left", SettingsPage::Fonts, 2),
        ("home", SettingsPage::Appearance, 0),
    ] {
        cx.simulate_keystrokes(key);
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(view.read(cx).page, expected);
            assert_eq!(
                window.find(format!("settings-section-{tab}")).focused(),
                Some(true)
            );
        });
    }
}

#[gpui_kit::test]
async fn closing_refuses_real_choice_and_cancel_restores_admission(cx: &mut TestAppContext) {
    use minipi_domain::settings::appearance::AppearancePreference;
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let changes = Rc::new(RefCell::new(Vec::new()));
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let changes = changes.clone();
        let view =
            cx.new(|_| SettingsView::new(move |change, _, _| changes.borrow_mut().push(change)));
        *slot.borrow_mut() = Some(view);
        let shell = cx.new(|_| Shell);
        Root::new(shell, window, cx)
    });
    let view = slot.borrow().as_ref().unwrap().clone();
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1000.)));
    let identity = view.entity_id();
    view.update_in(cx, |view, window, cx| view.open(window, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("appearance-mode-dark", cx);
    });
    assert_eq!(changes.borrow().len(), 1);
    view.update(cx, |view, cx| view.set_closing(true, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("appearance-mode-light", cx);
    });
    assert_eq!(
        changes.borrow().len(),
        1,
        "closing must issue no preference sink call"
    );
    view.update(cx, |view, cx| {
        view.adopt_preferences(Default::default(), cx)
    });
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.preferences().appearance,
            AppearancePreference::Dark,
            "rejected choice must not replace early pending Dark during hydration"
        )
    });
    view.update(cx, |view, cx| view.set_closing(false, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("appearance-mode-light", cx);
    });
    assert_eq!(changes.borrow().len(), 2);
    assert_eq!(
        changes.borrow()[1].preferences.appearance,
        AppearancePreference::Light
    );
    assert_eq!(view.entity_id(), identity);
}

#[gpui_kit::test]
async fn owned_dialog_opens_and_closes_without_replacing_entity(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| SettingsView::new(|_, _, _| {}));
        *slot.borrow_mut() = Some(view.clone());
        let shell = cx.new(|_| Shell);
        Root::new(shell, window, cx)
    });
    let view = slot.borrow().as_ref().unwrap().clone();
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1000.)));
    let identity = view.entity_id();
    view.update_in(cx, |view, window, cx| view.open(window, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.has_active_dialog(cx));
        window.click("appearance-mode-dark", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.preferences().appearance,
            minipi_domain::settings::appearance::AppearancePreference::Dark,
            "the real Dark control must apply before any later navigation/reset"
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-1", cx);
    });
    view.read_with(cx, |view, _| {
        assert!(
            view.page == SettingsPage::Language,
            "pointer must select Language"
        )
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("locale-selector", cx);
    });
    let menu = view.read_with(cx, |view, _| {
        view.locale_selector.state.as_ref().unwrap().clone()
    });
    view.update(cx, |view, cx| {
        let preferences = view.preferences().clone();
        view.adopt_preferences(preferences, cx);
        view.set_locale(minipi_domain::settings::locale::SupportedLocale::ZhCn, cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.locale_selector.state.as_ref().unwrap().entity_id(),
            menu.entity_id(),
            "open locale entity survives hydration and translated labels"
        )
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("locale-2", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.preferences().locale_override.as_deref(), Some("zh-CN"));
        assert_eq!(
            view.preferences().appearance,
            minipi_domain::settings::appearance::AppearancePreference::Dark
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-reset", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.preferences().locale_override, None);
        assert_eq!(
            view.preferences().appearance,
            minipi_domain::settings::appearance::AppearancePreference::Dark,
            "page reset must preserve unrelated appearance"
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-2", cx);
    });
    view.update(cx, |view, _| {
        view.names = Some(vec!["Font A".into(), "Font B".into()])
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("font-0", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("font-option-1", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.preferences().fonts.unified.as_deref(), Some("Font B"))
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-reset", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.preferences().fonts, Default::default())
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.close_dialog(cx);
        window.render_frame(cx);
    });
    assert_eq!(view.entity_id(), identity);
}
