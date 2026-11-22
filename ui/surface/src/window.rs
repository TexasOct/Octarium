//! Visibility and sizing for retained window pages.
use nsh_core::prelude::*;

/// Hide the frame while keeping its children mounted.
pub fn retained_page(hidden: impl Fn() -> bool + 'static) -> View {
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .style_when(hidden, |style| style.hidden())
}
