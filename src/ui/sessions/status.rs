use crate::theme;
use gpui_kit::component::StyledExt as _;
use gpui_kit::{Hsla, ParentElement as _, Styled as _, div};

pub(super) fn chip(foreground: Hsla, background: Hsla, label: &str) -> gpui_kit::Div {
    div()
        .flex_shrink_0()
        .px(theme::spacing::SM)
        .py(theme::spacing::XS)
        .rounded(theme::shape::BADGE)
        .bg(background)
        .text_color(foreground)
        .text_size(theme::typography::LABEL_SMALL.size)
        .line_height(theme::typography::LABEL_SMALL.line_height)
        .font_medium()
        .child(label.to_owned())
}
