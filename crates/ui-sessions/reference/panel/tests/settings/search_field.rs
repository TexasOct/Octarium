//! The production model popup uses the shared inset field, preserving its query.
use super::*;

#[gpui_kit::test]
fn model_search_has_inset_frame_and_retains_query_across_locale_and_zoom(cx: &mut TestAppContext) {
    use gpui_kit::{component::Theme, px, size};

    use crate::domain::settings::locale::SupportedLocale;
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.resource.settings.models = vec![
        model("deepseek", "flash", "Flash"),
        model("jev", "auto", "Auto"),
    ];
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("draft", cx));
    paint(&panel, cx);
    cx.simulate_resize(size(px(1000.), px(800.)));
    cx.update(|window, cx| window.click("session-model-context", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    let (input_id, list_id) = panel.read_with(cx, |panel, cx| {
        (
            panel.model_picker.read(cx).search_entity_id(),
            panel.model_picker.read(cx).list_entity_id(),
        )
    });
    cx.update(|window, cx| {
        assert!(window.find("popup-search-input").focused() == Some(true));
        window.input("deepseek", cx);
    });
    cx.run_until_parked();
    for (rem, locale) in [(14., SupportedLocale::EnUs), (20., SupportedLocale::ZhCn)] {
        cx.update(|_, cx| Theme::update(cx, |theme| theme.font_size = px(rem)));
        panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
        paint(&panel, cx);
        cx.update(|window, _| {
            let popup = window.find("session-model-popup").bounds();
            let header = window.find("popup-search-header").bounds();
            let frame = window.find("popup-search-frame").bounds();
            assert_eq!(popup.size.width, px(rem * 24.));
            assert!(frame.left() > header.left() && frame.right() < header.right());
            assert_eq!(
                window.find("popup-search-input").bounds().size.height,
                px(rem * 2.5)
            );
            assert!(
                window
                    .try_find("session-model-option-8-deepseek-flash")
                    .is_some()
            );
            assert!(window.try_find("session-model-option-3-jev-auto").is_none());
        });
        panel.read_with(cx, |panel, cx| {
            assert_eq!(panel.model_picker.read(cx).search_entity_id(), input_id);
            assert_eq!(panel.model_picker.read(cx).list_entity_id(), list_id);
            assert_eq!(panel.model_picker.read(cx).query(cx), "deepseek");
        });
    }
    cx.update(|window, cx| window.press("escape", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    assert!(!panel.read_with(cx, |panel, cx| panel.model_picker.read(cx).open()));
    assert_eq!(visible_draft(&panel, cx), "draft");

    // Discovery states omit the List entirely. Escape still closes from the
    // independently retained field rather than dispatching to a missing list.
    for loading in [true, false] {
        source.resource.settings.catalog_loading = loading;
        source.resource.settings.catalog_error = (!loading).then(|| "Discovery unavailable".into());
        source.publish(&resource, cx);
        paint(&panel, cx);
        cx.update(|window, cx| window.click("session-model-context", cx));
        cx.run_until_parked();
        paint(&panel, cx);
        assert!(panel.read_with(cx, |panel, cx| panel.model_picker.read(cx).open()));
        cx.update(|window, cx| {
            assert!(window.find("popup-search-input").focused() == Some(true));
            window.press("escape", cx);
        });
        cx.run_until_parked();
        paint(&panel, cx);
        assert!(!panel.read_with(cx, |panel, cx| panel.model_picker.read(cx).open()));
        assert_eq!(visible_draft(&panel, cx), "draft");
    }
}
