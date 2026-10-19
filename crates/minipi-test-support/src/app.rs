//! GPUI test initialization with explicit fixture registration scopes.
pub fn init_sessions_app(cx: &mut gpui_kit::TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        minipi_ui::components::settings::init(cx);
        minipi_ui::theme::register_themes(cx);
        minipi_ui::components::selection::register(cx);
    });
}

/// Initializes Kit and Shared themes for Subagents fixtures.
pub fn init_themed_app(cx: &mut gpui_kit::TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        minipi_ui::theme::register_themes(cx);
    });
}
