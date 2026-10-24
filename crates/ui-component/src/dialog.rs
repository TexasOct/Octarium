//! Material dialog presentation shared by feature-owned modal state machines.
use gpui_kit::{App, Div, IntoElement, ParentElement, Styled, div, px};
use minipi_ui_theme::{MaterialTokens, shape, spacing};

/// Apply the same chrome to Kit dialogs and retained confirmation surfaces.
pub fn surface<S: Styled>(element: S, cx: &App) -> S {
    let tokens = MaterialTokens::current(cx);
    element
        .p(px(24.))
        .bg(tokens.surface)
        .text_color(tokens.on_surface)
        .border_1()
        .border_color(tokens.outline_variant)
        .rounded(shape::APPEARANCE_PANEL)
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
                .w(px(440.))
                .max_w_full()
                .flex()
                .flex_col()
                .gap(spacing::LG)
                .child(div().min_w_0().child(message))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .gap(spacing::SM)
                        .child(cancel)
                        .child(confirm),
                ),
        )
}
