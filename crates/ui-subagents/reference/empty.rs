//! Shared quiet placeholder for empty and loading conversation/browser states.
use gpui_kit::{
    Div, InteractiveElement as _, ParentElement as _, SharedString, Styled as _,
    TestSupportExt as _, component::StyledExt as _, div, px,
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
                        .id("sa-placeholder-message")
                        .test_support()
                        .text_center()
                        .text_size(theme::typography::BODY_SMALL.size)
                        .line_height(theme::typography::BODY_SMALL.line_height)
                        .text_color(tokens.on_surface_variant)
                        .child(message.into()),
                ),
        )
}
