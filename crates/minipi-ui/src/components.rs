//! Shared widgets. Feature owners retain state, policy and callbacks.
pub mod controls;
pub mod dialog;
pub mod pane_tabs;
pub mod selection;
pub mod selector;
pub mod settings;

#[cfg(test)]
fn init_themed_app(cx: &mut gpui_kit::TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::register_themes(cx);
    });
}
