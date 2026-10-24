//! Font page painting plus host-theme application of inherited and reset fonts.
use super::support::{Shell, fixture};
use crate::{SettingsIntent, SettingsView};
use gpui_kit::component::Root;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext as _, TestAppContext};
use std::{cell::RefCell, rc::Rc};

#[gpui_kit::test]
async fn fonts_controls_apply_inheritance_and_reset_through_host_theme(cx: &mut TestAppContext) {
    use minipi_domain::settings::fonts::FontTarget;
    use minipi_ui_theme::fonts::{apply, family};
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| {
            SettingsView::new(|change, window, cx| {
                apply(change.preferences.fonts, cx);
                window.refresh();
            })
        });
        *slot.borrow_mut() = Some(view);
        let shell = cx.new(|_| Shell);
        Root::new(shell, window, cx)
    });
    let view = slot.borrow().as_ref().unwrap().clone();
    let defaults = cx.update(|_, cx| [family(FontTarget::Ui, cx), family(FontTarget::File, cx)]);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1000.)));
    view.update_in(cx, |view, window, cx| {
        view.names = Some(vec!["Font A".into(), "Font B".into()]);
        view.open(window, cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-2", cx);
    });
    for (target, choice) in [
        (0, "font-option-0"),
        (3, "font-option-1"),
        (1, "font-option-1"),
        (1, "inherit"),
    ] {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(format!("font-{target}"), cx);
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(choice, cx);
        });
    }
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(family(FontTarget::Ui, cx).as_ref(), "Font A");
        assert_eq!(family(FontTarget::Terminal, cx).as_ref(), "Font A");
        assert_eq!(family(FontTarget::File, cx).as_ref(), "Font B");
        for target in 0..4 {
            let sample = window.find(format!("font-sample-{target}"));
            assert!(sample.visible());
            assert!(sample.bounds().size.width > gpui_kit::px(0.));
        }
        window.click("settings-reset", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            [family(FontTarget::Ui, cx), family(FontTarget::File, cx)],
            defaults
        );
        assert_eq!(view.read(cx).preferences().fonts, Default::default());
    });
}

#[gpui_kit::test]
async fn fonts_page_paints_hint_inheritance_and_saved_family_copy(cx: &mut TestAppContext) {
    use crate::SettingsPreferences;
    use minipi_domain::settings::fonts::{FontPreferences, FontTarget};
    use minipi_ui_theme::fonts::family;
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
