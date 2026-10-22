//! Shared quiet state for an empty conversation or workspace browser.
use crate::theme;
use gpui_kit::component::{Icon, IconName, StyledExt as _};
use gpui_kit::{Div, ParentElement as _, SharedString, Styled as _, div, px};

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
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(48.))
                        .flex_shrink_0()
                        .rounded(theme::shape::PREVIEW_TILE)
                        .bg(tokens.primary_container)
                        .text_color(tokens.on_primary_container)
                        .child(Icon::new(IconName::Bot).size(px(24.))),
                )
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
