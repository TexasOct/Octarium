//! Successors of the retired `original_*.rs` assertions that `SettingsView` owns.
use crate::{PreferenceChange, SettingsIntent, SettingsPage, SettingsView};
use gpui_kit::component::{Root, WindowExt as _};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, TestAppContext, px, size};
use std::{cell::RefCell, rc::Rc};

struct Shell;

impl gpui_kit::Render for Shell {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        gpui_kit::div()
    }
}

type Changes = Rc<RefCell<Vec<PreferenceChange>>>;

/// One retained settings dialog in a stock Root, with every committed change
/// recorded through the host sink.
fn fixture(
    cx: &mut TestAppContext,
) -> (
    Entity<SettingsView>,
    Changes,
    &mut gpui_kit::VisualTestContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let changes: Changes = Rc::default();
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let sink = changes.clone();
        let view =
            cx.new(|_| SettingsView::new(move |change, _, _| sink.borrow_mut().push(change)));
        *slot.borrow_mut() = Some(view.clone());
        let shell = cx.new(|_| Shell);
        Root::new(shell, window, cx)
    });
    let view = slot.borrow().as_ref().unwrap().clone();
    cx.simulate_resize(size(px(1200.), px(1000.)));
    view.update_in(cx, |view, window, cx| view.open(window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    (view, changes, cx)
}

fn page(view: &SettingsView) -> SettingsPage {
    view.page
}

#[gpui_kit::test]
async fn appearance_labels_jump_in_one_retained_list(cx: &mut TestAppContext) {
    let (view, changes, cx) = fixture(cx);
    for (width, height) in [1200., 760., 600., 390., 320.]
        .into_iter()
        .flat_map(|width| [600., 1000.].map(|height| (width, height)))
    {
        cx.simulate_resize(size(px(width), px(height)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            let chrome = (
                window.find("settings-categories").bounds(),
                window.find("settings-footer").bounds(),
            );
            for index in [2, 1, 0] {
                assert!(
                    window.find(format!("settings-section-{index}")).visible(),
                    "navigation label hidden: width={width}, section={index}"
                );
                window.click(format!("settings-section-{index}"), cx);
                window.render_frame(cx);
                for id in [
                    "appearance-page",
                    "settings-syntax-page",
                    "settings-fonts-page",
                ] {
                    assert!(window.try_find(id).is_some(), "{id} must remain mounted");
                }
                let content = window.find("settings-content").bounds();
                let anchor = window.find(format!("settings-anchor-{index}")).bounds();
                assert!(
                    anchor.top() >= content.top() - px(1.),
                    "width={width} section={index}: {anchor:?}, viewport={content:?}"
                );
                assert!(
                    anchor.top() <= content.top() + px(if width < 600. { 13. } else { 25. }),
                    "width={width} section={index}: {anchor:?}, viewport={content:?}"
                );
                if index > 0 {
                    let previous = window.find(format!("settings-anchor-{}", index - 1)).bounds();
                    assert!(previous.bottom() <= content.top() + px(1.),
                        "previous section remains visible: width={width}, section={index}, {previous:?}");
                }
                assert_eq!(
                    chrome,
                    (
                        window.find("settings-categories").bounds(),
                        window.find("settings-footer").bounds(),
                    )
                );
            }
        });
        assert_eq!(
            view.read_with(cx, |view, _| view.content_scroll.offset().y),
            px(0.)
        );
    }
    assert!(
        changes.borrow().is_empty(),
        "anchor navigation must not change preferences"
    );
}

#[gpui_kit::test]
async fn appearance_page_paints_localized_sections_modes_presets_and_sample(
    cx: &mut TestAppContext,
) {
    use minipi_domain::settings::appearance::ThemePreset;
    use minipi_domain::settings::locale::SupportedLocale;
    let (view, changes, cx) = fixture(cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("appearance-page").visible());
        // Section copy is resolved before the controls are built.
        assert_eq!(
            window.find("appearance-section-modes").label(),
            Some("APPEARANCE")
        );
        assert_eq!(
            window.find("appearance-section-colors").label(),
            Some("COLOR")
        );
        assert_eq!(
            window.find("appearance-section-modes").role(),
            Some(gpui_kit::Role::Heading)
        );
        // Mode tiles carry localized accessible names and a toggled selection
        // that follows the persisted appearance rather than the tile order.
        for (id, accessibility, selected) in [
            ("appearance-mode-system", "System appearance", true),
            ("appearance-mode-light", "Light appearance", false),
            ("appearance-mode-dark", "Dark appearance", false),
        ] {
            assert_eq!(window.find(id).label(), Some(accessibility), "{id}");
            assert_eq!(window.find(id).checked(), Some(selected), "{id}");
        }
        // Preset swatches keep their accessible name and checked state.
        assert_eq!(
            window.find("theme-preset-Teal").label(),
            Some("Teal theme preset")
        );
        assert_eq!(window.find("theme-preset-Teal").checked(), Some(true));
        assert_eq!(window.find("theme-preset-Violet").checked(), Some(false));
        // The sample paints the localized shell copy this page previews.
        assert!(window.find("settings-appearance-sample").visible());
        assert_eq!(
            window.find("settings-sample-projects").label(),
            Some("Projects")
        );
        assert_eq!(
            window.find("settings-sample-session").label(),
            Some("Session")
        );
        assert_eq!(
            window.find("settings-sample-message").label(),
            Some("Start a new idea here.")
        );
        assert_eq!(
            window.find("settings-sample-input").label(),
            Some("Message Pi…")
        );
        window.click("theme-preset-Violet", cx);
    });
    assert_eq!(changes.borrow().len(), 1);
    assert!(matches!(
        changes.borrow()[0].intent,
        SettingsIntent::ThemePreset(ThemePreset::Violet)
    ));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("theme-preset-Violet").checked(), Some(true));
        assert_eq!(window.find("theme-preset-Teal").checked(), Some(false));
        view.update(cx, |view, cx| view.set_locale(SupportedLocale::ZhCn, cx));
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("appearance-section-modes").label(),
            Some("外观")
        );
        assert_eq!(
            window.find("appearance-section-colors").label(),
            Some("颜色")
        );
        assert_eq!(
            window.find("appearance-mode-system").label(),
            Some("System外观")
        );
        assert_eq!(
            window.find("theme-preset-Teal").label(),
            Some("Teal主题预设")
        );
        assert_eq!(
            window.find("settings-sample-projects").label(),
            Some("项目")
        );
    });
    assert_eq!(
        view.read_with(cx, |view, _| page(view)),
        SettingsPage::Appearance
    );
}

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

#[gpui_kit::test]
async fn fonts_page_paints_hint_inheritance_and_saved_family_copy(cx: &mut TestAppContext) {
    use crate::SettingsPreferences;
    use minipi_domain::settings::fonts::{FontPreferences, FontTarget};
    use minipi_ui::theme::fonts::family;
    let (view, changes, cx) = fixture(cx);
    // TestPlatform has no installed OS font catalogue; the ported
    // `set_test_font_names` hook supplies the deterministic names it uses.
    view.update(cx, |view, cx| {
        view.set_test_font_names(vec!["Font A".into(), "Font B".into()]);
        view.adopt_preferences(
            SettingsPreferences {
                fonts: FontPreferences {
                    unified: Some("Font A".into()),
                    file: Some("Missing Mono".into()),
                    ..Default::default()
                },
                ..Default::default()
            },
            cx,
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-2", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("settings-fonts-page").visible());
        assert_eq!(
            window.find("settings-fonts-hint").label(),
            Some("Unset choices inherit the unified font, then system defaults. Terminal and File fall back to monospace.")
        );
        // Inheritance is resolved per target: sections inherit unified first,
        // and a section's own family wins over the unified one.
        assert_eq!(
            window.find("font-effective-0").label(),
            Some("Effective font: Font A")
        );
        assert_eq!(
            window.find("font-effective-1").label(),
            Some("Effective font: Font A")
        );
        assert_eq!(
            window.find("font-effective-2").label(),
            Some("Effective font: Font A")
        );
        assert_eq!(
            window.find("font-effective-3").label(),
            Some("Effective font: Missing Mono")
        );
        // Each selector is labelled with its own target copy.
        assert_eq!(window.find("font-0").label(), Some("Unified font"));
        assert_eq!(window.find("font-1").label(), Some("UI panels"));
        assert_eq!(window.find("font-2").label(), Some("Terminal"));
        assert_eq!(window.find("font-3").label(), Some("File editor"));
        // Unified offers the system default; the sections inherit from it.
        window.click("font-0", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("inherit").label(), Some("System default"));
        window.click("font-option-1", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("font-1", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("inherit").label(), Some("Inherit unified font"));
    });
    cx.simulate_keystrokes("escape");
    // A saved family that this machine no longer installs stays readable and
    // selectable instead of dropping the persisted choice.
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("font-3", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("saved").label(), Some("Missing Mono"));
        window.click("saved", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.preferences().fonts,
            FontPreferences {
                unified: Some("Font B".into()),
                file: Some("Missing Mono".into()),
                ..Default::default()
            }
        );
    });
    assert!(changes.borrow().iter().any(|change| matches!(
        change.intent,
        SettingsIntent::Font(FontTarget::File, Some(ref family)) if family == "Missing Mono"
    )));
    assert!(changes.borrow().iter().any(|change| matches!(
        change.intent,
        SettingsIntent::Font(FontTarget::Unified, Some(ref family)) if family == "Font B"
    )));
    // Reset clears every stored choice, so each section falls back to the
    // host theme family again.
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-reset", cx);
        window.render_frame(cx);
    });
    cx.update(|window, cx| {
        let unified = view.read_with(cx, |_, cx| family(FontTarget::Unified, cx).to_string());
        assert_eq!(
            window.find("font-effective-0").label(),
            Some(format!("Effective font: {unified}").as_str())
        );
    });
}

#[gpui_kit::test]
async fn syntax_page_paints_theme_labels_inventory_status_and_missing_theme(
    cx: &mut TestAppContext,
) {
    use crate::SettingsPreferences;
    use gpui_kit::test::TestAppContextExt as _;
    use gpui_kit::{VisualContext as _, size};
    use minipi_syntax::registry::ResourceRegistry;
    use minipi_ui::syntax::SyntaxResources;
    use std::time::Duration;
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let directory = tempfile::tempdir().unwrap();
    let missing = format!("missing:opaque-{}", "unbreakable-ID-".repeat(4));
    let changes: Changes = Rc::default();
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let registry = ResourceRegistry::bundled().unwrap();
        let resources = cx.new(|cx| {
            SyntaxResources::new(registry, directory.path().join("installed"), window, cx)
        });
        let sink = changes.clone();
        let view =
            cx.new(|_| SettingsView::new(move |change, _, _| sink.borrow_mut().push(change)));
        view.update(cx, |view, cx| {
            view.adopt_preferences(
                SettingsPreferences {
                    syntax: minipi_domain::settings::syntax::SyntaxThemePreferences {
                        light: Some(missing.clone()),
                        dark: None,
                    },
                    ..Default::default()
                },
                cx,
            );
            view.set_resources(resources.clone(), cx);
        });
        *slot.borrow_mut() = Some((view.clone(), resources));
        let shell = cx.new(|_| Shell);
        Root::new(shell, window, cx)
    });
    let (view, resources) = slot.borrow().as_ref().unwrap().clone();
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resources.read(cx).loading()
    })
    .await;
    cx.simulate_resize(size(px(1200.), px(1000.)));
    view.update_in(cx, |view, window, cx| view.open(window, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-1", cx);
    });
    let (languages, revisions) = resources.read_with(cx, |resources, _| {
        let status = resources.status();
        (
            resources.registry().languages().len(),
            (status.syntax_revision, status.theme_revision),
        )
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        // The panel keeps its own identity and a usable width inside the page.
        let panel = window.find("syntax-settings-panel");
        assert!(panel.visible());
        assert!(panel.bounds().size.width > px(100.));
        // Separate light/dark labels describe each selector.
        assert_eq!(
            window.find("syntax-label-0").label(),
            Some("Light highlight theme")
        );
        assert_eq!(
            window.find("syntax-label-1").label(),
            Some("Dark highlight theme")
        );
        // Accepted revisions and installed-language count are painted copy.
        assert_eq!(
            window.find("syntax-resource-status").label(),
            Some(
                format!(
                    "Last accepted rules / themes: {} / {}",
                    revisions.0, revisions.1
                )
                .as_str()
            )
        );
        assert_eq!(
            window.find("syntax-resource-languages").label(),
            Some(format!("Installed languages: {languages}").as_str())
        );
        // The unset dark theme names the appearance default; the stored but
        // unavailable light theme is shown verbatim and flagged.
        assert_eq!(
            window.find("syntax-true").label(),
            Some("Follow appearance default")
        );
        assert_eq!(window.find("syntax-false").label(), Some(missing.as_str()));
        assert!(window.find("syntax-missing-theme-0").visible());
        assert!(window.try_find("syntax-missing-theme-1").is_none());
        window.click("syntax-false", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("default").label(),
            Some("Follow appearance default")
        );
        assert_eq!(window.find("missing-false").label(), Some(missing.as_str()));
        assert!(window.find("missing-false-checked").visible());
        window.click("default", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.preferences().syntax.light, None);
    });
    assert!(matches!(
        changes.borrow().last().map(|change| &change.intent),
        Some(SettingsIntent::SyntaxTheme {
            dark: false,
            id: None
        })
    ));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("syntax-false").label(),
            Some("Follow appearance default")
        );
        assert!(window.try_find("syntax-missing-theme-0").is_none());
    });
}

#[gpui_kit::test]
async fn appearance_sections_localize_and_reset_only_the_selected_leaf(cx: &mut TestAppContext) {
    use minipi_domain::settings::{appearance::AppearancePreference, locale::SupportedLocale};
    let (view, _, cx) = fixture(cx);
    view.update(cx, |view, cx| {
        let mut preferences = crate::SettingsPreferences {
            appearance: AppearancePreference::Dark,
            ..Default::default()
        };
        preferences.syntax.light = Some("missing:light".into());
        preferences.syntax.dark = Some("missing:dark".into());
        preferences.fonts.unified = Some("Font A".into());
        preferences.locale_override = Some("zh-CN".into());
        view.adopt_preferences(preferences, cx);
        view.set_locale(SupportedLocale::ZhCn, cx);
    });
    for width in [1200., 390., 320.] {
        cx.simulate_resize(size(px(width), px(1000.)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("settings-page-0").label(), Some("外观"));
            assert_eq!(
                window.find("settings-section-0").label(),
                Some("主题与颜色")
            );
            let tabs = window.find("settings-appearance-children").bounds();
            for index in 0..3 {
                let tab = window.find(format!("settings-section-{index}")).bounds();
                assert!(tab.size.width > px(0.));
                assert!(tab.left() >= tabs.left() && tab.right() <= tabs.right());
            }
        });
    }
    cx.update(|window, cx| {
        window.click("settings-section-1", cx);
        window.render_frame(cx);
        window.click("settings-reset", cx);
    });
    view.read_with(cx, |view, _| {
        let preferences = view.preferences();
        assert_eq!(preferences.syntax, Default::default());
        assert_eq!(preferences.appearance, AppearancePreference::Dark);
        assert_eq!(preferences.fonts.unified.as_deref(), Some("Font A"));
        assert_eq!(preferences.locale_override.as_deref(), Some("zh-CN"));
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-1", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-appearance-tabs").is_none());
    });
}

#[gpui_kit::test]
async fn navigation_search_expansion_and_responsive_content(cx: &mut TestAppContext) {
    let (view, changes, cx) = fixture(cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-section-2", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-section-2").selected(), Some(true));
        window.click("settings-toggle-0", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-section-2").is_none());
        assert!(window.find("settings-fonts-page").visible());
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        assert!(window.find("settings-section-0").visible());
        assert!(window.find("appearance-page").visible());
        window.click("settings-search", cx);
        window.input("Terminal", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("settings-section-2").visible());
        assert!(window.try_find("settings-section-0").is_none());
        assert!(window.try_find("settings-page-1").is_none());
        // Search filters navigation, without mutating preferences or the active leaf.
        assert!(window.find("appearance-page").visible());
    });
    cx.simulate_keystrokes("cmd-a");
    cx.update(|window, cx| window.input("no-setting-matches-this", cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-search-empty").label(),
            Some("No matching settings")
        );
    });
    view.update(cx, |view, cx| {
        view.set_locale(minipi_domain::settings::locale::SupportedLocale::ZhCn, cx)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-search-empty").label(),
            Some("没有匹配的设置")
        );
    });
    cx.simulate_keystrokes("cmd-a");
    cx.update(|window, cx| window.input("代码高亮", cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("settings-section-1").visible());
        assert!(window.try_find("settings-section-2").is_none());
    });
    cx.simulate_keystrokes("cmd-a backspace");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("settings-section-0").visible());
        assert!(window.find("settings-section-2").visible());
        assert!(window.find("settings-language-leaf").visible());
        window.click("settings-language-leaf", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).page, SettingsPage::Language);
        assert_eq!(window.find("settings-language-leaf").selected(), Some(true));
        assert_eq!(window.find("settings-category-title").label(), Some("语言"));
        window.click("settings-toggle-1", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-language-leaf").is_none());
        assert_eq!(view.read(cx).page, SettingsPage::Language);
        window.click("settings-page-1", cx);
        window.render_frame(cx);
        assert!(window.find("settings-language-leaf").visible());
    });
    for width in [1200., 600., 599., 390., 320.] {
        cx.simulate_resize(size(px(width), px(1000.)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            let nav = window.find("settings-categories").bounds();
            let content = window.find("settings-content").bounds();
            if width >= 600. {
                assert_eq!(nav.size.width, px(210.));
                assert!(nav.right() <= content.left());
            } else {
                assert!(nav.bottom() <= content.top());
                assert!(content.size.height > px(100.));
            }
        });
    }
    assert!(changes.borrow().is_empty());
}
