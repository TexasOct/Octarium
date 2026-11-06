//! GPUI test initialization with explicit fixture registration scopes.
pub fn init_sessions_app(cx: &mut gpui_kit::TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_component::settings::init(cx);
        octarium_ui_theme::register_themes(cx);
        octarium_component::selection::register(cx);
    });
}

/// Initializes Kit and Shared themes for Subagents fixtures.
pub fn init_themed_app(cx: &mut gpui_kit::TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
}
