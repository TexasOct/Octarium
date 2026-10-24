//! Appearance page painting, anchor navigation and scoped leaf reset.
use super::support::{fixture, page};
use crate::{SettingsIntent, SettingsPage};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, px, size};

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
