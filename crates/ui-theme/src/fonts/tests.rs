use super::*;

#[test]
fn resolve_family_prefers_area_override_then_system_default() {
    let system_ui = gpui_kit::SharedString::from("System UI");
    let system_mono = gpui_kit::SharedString::from("System Mono");
    let preferences = FontPreferences {
        unified: Some("Shared".into()),
        ui: Some("UI".into()),
        file: Some("File".into()),
        terminal: None,
    };
    for (target, expected) in [
        (FontTarget::Ui, "UI"),
        (FontTarget::File, "File"),
        (FontTarget::Terminal, "Shared"),
        (FontTarget::Unified, "Shared"),
    ] {
        assert_eq!(
            resolve_family(&preferences, &system_ui, &system_mono, target).as_ref(),
            expected
        );
    }

    let defaults = FontPreferences::default();
    for (target, expected) in [
        (FontTarget::Ui, "System UI"),
        (FontTarget::Unified, "System UI"),
        (FontTarget::File, "System Mono"),
        (FontTarget::Terminal, "System Mono"),
    ] {
        assert_eq!(
            resolve_family(&defaults, &system_ui, &system_mono, target).as_ref(),
            expected
        );
    }
}

#[gpui_kit::test]
fn live_fonts_keep_area_overrides_and_restore_captured_defaults(cx: &mut gpui_kit::TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        let system_ui = family(FontTarget::Ui, cx);
        let system_mono = family(FontTarget::File, cx);
        apply(
            FontPreferences {
                unified: Some("Shared".into()),
                ui: Some("UI".into()),
                file: Some("File".into()),
                terminal: None,
            },
            cx,
        );
        assert_eq!(Theme::global(cx).font_family.as_ref(), "UI");
        assert_eq!(reading_family(cx).as_ref(), "UI");
        assert_eq!(family(FontTarget::File, cx).as_ref(), "File");
        assert_eq!(family(FontTarget::Terminal, cx).as_ref(), "Shared");
        Theme::change(gpui_kit::component::ThemeMode::Dark, None, cx);
        reapply(cx);
        assert_eq!(Theme::global(cx).font_family.as_ref(), "UI");
        apply(FontPreferences::default(), cx);
        assert_eq!(Theme::global(cx).font_family, system_ui);
        assert_eq!(family(FontTarget::Terminal, cx), system_mono);
        assert_eq!(family(FontTarget::File, cx), system_mono);
    });
}
