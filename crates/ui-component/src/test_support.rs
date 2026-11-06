//! Initialization shared by this crate's unit-test trees.

pub(crate) fn init_themed_app(cx: &mut gpui_kit::TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
}
