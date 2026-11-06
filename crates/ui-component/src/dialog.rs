//! Quiet dialog presentation shared by feature-owned modal state machines.
use gpui_kit::{App, Div, IntoElement, ParentElement, Styled, div, rems};
use octarium_ui_theme::{MaterialTokens, shape, spacing};

/// Apply the same chrome to Kit dialogs and retained confirmation surfaces.
#[inline]
pub fn surface<S: Styled>(element: S, cx: &App) -> S {
    let tokens = MaterialTokens::current(cx);
    element
        .p_6()
        .bg(tokens.surface)
        .text_color(tokens.on_surface)
        .border_1()
        .border_color(tokens.outline_variant)
        .rounded(shape::DIALOG)
        .shadow_none()
}

/// Trailing decision actions. Callers retain wrapping, width and cross-axis
/// alignment so confirmation and rename keep their existing layouts.
#[inline]
pub fn actions() -> Div {
    div().flex().justify_end().gap(spacing::SM)
}

/// Confirmation callbacks and settlement remain with the originating owner.
pub fn confirmation(
    message: impl IntoElement,
    cancel: impl IntoElement,
    confirm: impl IntoElement,
    cx: &App,
) -> Div {
    let tokens = MaterialTokens::current(cx);
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .p(spacing::LG)
        .bg(tokens.outer_canvas.alpha(0.7))
        .child(
            surface(div(), cx)
                .w(rems(27.5))
                .max_w_full()
                .flex()
                .flex_col()
                .gap(spacing::LG)
                .child(div().min_w_0().child(message))
                .child(actions().flex_wrap().child(cancel).child(confirm)),
        )
}
