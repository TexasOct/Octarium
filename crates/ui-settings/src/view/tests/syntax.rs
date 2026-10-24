//! Syntax page painting: theme labels, inventory status, section order and
//! long external labels inside the fixed chrome.
use super::support::{Changes, Shell, reveal};
use crate::{SettingsIntent, SettingsView};
use gpui_kit::component::Root;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext as _, TestAppContext, px};
use std::{cell::RefCell, rc::Rc};

#[gpui_kit::test]
async fn syntax_page_paints_theme_labels_inventory_status_and_missing_theme(
    cx: &mut TestAppContext,
) {
    use crate::SettingsPreferences;
    use gpui_kit::test::TestAppContextExt as _;
    use gpui_kit::{VisualContext as _, size};
    use minipi_ui_syntax::SyntaxResources;
    use minipi_ui_syntax::registry::ResourceRegistry;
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
async fn rework_long_external_and_missing_labels_keep_real_chevron_reserve(
    cx: &mut TestAppContext,
) {
    use gpui_kit::test::TestAppContextExt as _;
    use gpui_kit::{VisualContext as _, px, size};
    use minipi_ui_syntax::SyntaxResources;
    use minipi_ui_syntax::registry::ResourceRegistry;
    use std::time::Duration;
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let directory = tempfile::tempdir().unwrap();
    let missing = format!("missing:opaque-{}", "unbreakable-ID-".repeat(40));
    let registry = ResourceRegistry::bundled().unwrap();
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let resources = cx.new(|cx| {
            SyntaxResources::new(registry, directory.path().join("installed"), window, cx)
        });
        let view = cx.new(|_| SettingsView::new(|_, _, _| {}));
        view.update(cx, |view, cx| {
            let mut preferences = crate::SettingsPreferences::default();
            preferences.syntax.light = Some(missing.clone());
            view.adopt_preferences(preferences, cx);
            view.set_resources(resources.clone(), cx);
        });
        *slot.borrow_mut() = Some((view, resources));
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
    for width in [1200., 760., 390., 320.] {
        cx.simulate_resize(size(px(width), px(1000.)));
        geometry(cx, "syntax-false", &missing);
    }
    cx.simulate_resize(size(px(1200.), px(1000.)));
    let long_name = format!("External {}", "very-long-theme-name-".repeat(40));
    let theme = directory.path().join("Long.tmTheme");
    std::fs::write(
        &theme,
        include_str!("../../../../ui-syntax/resources/syntax/themes/InspiredGitHub.tmTheme")
            .replace(
                "<string>GitHub</string>",
                &format!("<string>{long_name}</string>"),
            ),
    )
    .unwrap();
    cx.update(|window, cx| window.render_frame(cx));
    // The rail layout leaves the syntax panel below the first screen at a
    // desktop width, so the real button is wheel-scrolled into reach first.
    reveal(cx, "syntax-import");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-import", cx);
    });
    assert!(cx.cx.did_prompt_for_paths());
    cx.cx.simulate_path_prompt_response(|_| Some(vec![theme]));
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resources
            .read(cx)
            .registry()
            .themes()
            .iter()
            .any(|theme| theme.id == "user:Long.tmTheme")
    })
    .await;
    reveal(cx, "syntax-false");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-false", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("user:Long.tmTheme", cx);
    });
    for width in [1200., 760., 390., 320.] {
        cx.simulate_resize(size(px(width), px(1000.)));
        geometry(cx, "syntax-false", &long_name);
        cx.update(|window, cx| window.click("settings-page-1", cx));
        geometry(cx, "locale-selector", "English (United States)");
        cx.update(|window, cx| {
            window.click("settings-page-0", cx);
            window.render_frame(cx);
            window.click("settings-section-1", cx);
        });
    }
}

fn geometry(cx: &mut gpui_kit::VisualTestContext, id: &str, expected: &str) {
    reveal(cx, id);
    cx.update(|window, cx| {
        window.render_frame(cx);
        let outer = window.find(id.to_owned());
        assert!(outer.visible());
        assert!(outer.bounds().size.width > gpui_kit::px(0.));
        assert!(outer.bounds().right() <= window.find("settings-content").bounds().right());
        if id.starts_with("syntax-") {
            assert_eq!(outer.label(), Some(expected));
        }
    });
}

/// The design's syntax page stacks its sections in one order and reports an
/// unavailable stored theme at the field that holds it. The caption is real
/// registry data: the resolved display mode and the palette it resolves to.
#[gpui_kit::test]
async fn painted_syntax_page_names_the_effective_palette_and_places_each_section(
    cx: &mut TestAppContext,
) {
    use gpui_kit::test::TestAppContextExt as _;
    use gpui_kit::{VisualContext as _, px, size};
    use minipi_ui_syntax::SyntaxResources;
    use minipi_ui_syntax::registry::ResourceRegistry;
    use std::time::Duration;
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let directory = tempfile::tempdir().unwrap();
    let registry = ResourceRegistry::bundled().unwrap();
    let missing = "missing:unavailable-theme";
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let resources = cx.new(|cx| {
            SyntaxResources::new(registry, directory.path().join("installed"), window, cx)
        });
        let view = cx.new(|_| SettingsView::new(|_, _, _| {}));
        view.update(cx, |view, cx| {
            let mut preferences = crate::SettingsPreferences::default();
            preferences.syntax.light = Some(missing.to_string());
            view.adopt_preferences(preferences, cx);
            view.set_resources(resources.clone(), cx);
        });
        *slot.borrow_mut() = Some((view, resources));
        let shell = cx.new(|_| Shell);
        Root::new(shell, window, cx)
    });
    let (view, resources) = slot.borrow().as_ref().unwrap().clone();
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resources.read(cx).loading()
    })
    .await;
    let revisions = resources.read_with(cx, |resources, _| {
        let status = resources.status();
        (status.syntax_revision, status.theme_revision)
    });
    cx.simulate_resize(size(px(1200.), px(1000.)));
    view.update_in(cx, |view, window, cx| view.open(window, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-1", cx);
        window.render_frame(cx);
        let title = window.find("settings-syntax-title");
        assert_eq!(title.role(), Some(gpui_kit::Role::Heading));
        assert_eq!(title.label(), Some("Code highlighting"));
        let title = title.bounds();
        let fields = window.find("syntax-theme-fields").bounds();
        let preview = window.find("settings-syntax-preview").bounds();
        let caption = window.find("settings-syntax-preview-caption").bounds();
        let code = window.find("settings-syntax-preview-code").bounds();
        let panel = window.find("syntax-settings-panel").bounds();
        assert!(
            title.bottom() <= fields.top(),
            "the page heading sits above the two theme fields"
        );
        assert!(
            fields.bottom() <= preview.top(),
            "the sample follows the two theme fields"
        );
        assert!(
            caption.bottom() <= code.top() && code.bottom() <= preview.bottom(),
            "the sample caption is its header, above the highlighted code"
        );
        assert!(
            preview.bottom() < panel.top(),
            "the resource inventory follows the sample"
        );
        assert_eq!(
            window.find("settings-syntax-preview-theme").label(),
            Some("Light · GitHub"),
            "the caption names the palette the light appearance resolves to"
        );
        let field = window.find("syntax-field-0").bounds();
        let note = window.find("syntax-missing-theme-0").bounds();
        assert!(
            note.top() >= field.top() + px(60.) && note.bottom() <= field.bottom() + px(0.5),
            "an unavailable theme is reported inside the field that selected it"
        );
        assert!(
            note.bottom() <= preview.top(),
            "the unavailable-theme note stays with its field instead of the resource block"
        );
        let import = window.find("syntax-import").bounds();
        let formats = window.find("syntax-resource-formats").bounds();
        let installed = window.find("syntax-resource-directory").bounds();
        let status = window.find("syntax-resource-status").bounds();
        assert!(
            import.bottom() <= formats.top()
                && formats.bottom() <= installed.top()
                && installed.bottom() <= status.top(),
            "resources read actions, formats, directory, then the accepted inventory"
        );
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
        assert!(
            window.find("syntax-resource-directory").label().is_some(),
            "the installed directory keeps its full path as announced copy"
        );
    });
    cx.update(|window, cx| {
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("appearance-mode-dark", cx);
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-1", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-syntax-preview-theme").label(),
            Some("Dark · Base16 Ocean Dark"),
            "the caption follows the resolved display mode"
        );
    });
}
