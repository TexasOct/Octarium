//! Shared quiet state for an empty conversation or workspace browser.
use gpui_kit::{
    Div, ParentElement as _, SharedString, Styled as _, component::StyledExt as _, div, px,
};

use crate::theme;

pub(crate) fn render(message: impl Into<SharedString>, tokens: &theme::MaterialTokens) -> Div {
    div()
        .v_flex()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .w_full()
        .items_center()
        .justify_center()
        .p(theme::spacing::XL)
        .child(
            div()
                .v_flex()
                .items_center()
                .gap(theme::spacing::MD)
                .max_w(px(280.))
                .min_w_0()
                .child(
                    div()
                        .text_center()
                        .text_size(theme::typography::BODY_SMALL.size)
                        .line_height(theme::typography::BODY_SMALL.line_height)
                        .text_color(tokens.on_surface_variant)
                        .child(message.into()),
                ),
        )
}
