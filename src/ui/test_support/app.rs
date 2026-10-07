use gpui_kit::TestAppContext;

/// Initializes the test app in the same order as `main`.
///
/// `AppView::new` applies a project theme while it constructs the view, so
/// the MiniPi Material themes must be registered first or the lookup of the
/// light and dark presets panics.
pub(in crate::ui) fn init_themed_app(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::register_themes(cx);
        crate::ui::settings::register_locale_selection_guard(cx);
    });
}
