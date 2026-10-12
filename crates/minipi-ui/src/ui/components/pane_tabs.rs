//! Pane chrome shared by sidebar capabilities. Feature owners supply tab state
//! and activation; production adoption awaits the user's migration confirmation.

use gpui_kit::base::{Tab, Tabs};
use gpui_kit::component::{Icon, StyledExt as _};
use gpui_kit::{
    App, Div, ElementId, InteractiveElement as _, SharedString, Stateful, Styled as _, div, px,
};

use crate::theme::{self, MaterialTokens};

/// A fixed pane title row. Callers compose its tabs, actions, and surface treatment.
#[allow(dead_code)] // Staged foundation; consumers migrate after confirmation.
pub(in crate::ui) fn pane_header(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .h_flex()
        .items_center()
        .flex_shrink_0()
        .h(theme::sizing::PANE_HEADER_HEIGHT)
        .px(theme::spacing::SM)
        .py(theme::spacing::XS)
}

/// Collection semantics with caller-owned children and scrolling policy.
#[allow(dead_code)] // Staged foundation; consumers migrate after confirmation.
pub(in crate::ui) fn pane_tabs(id: impl Into<ElementId>) -> Tabs {
    Tabs::new(id)
        .h_flex()
        .min_w_0()
        .items_center()
        .gap(theme::spacing::XS)
}

/// A named tab recipe. Set selection, visible position/count, activation, and
/// children on the returned stock Tab. The name excludes decorative icons.
#[allow(dead_code)] // Staged foundation; consumers migrate after confirmation.
pub(in crate::ui) fn pane_tab(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    cx: &App,
) -> Tab {
    let tokens = MaterialTokens::current(cx);
    Tab::new(id)
        .accessibility_label(name)
        .h_flex()
        .flex_shrink_0()
        .items_center()
        .gap(theme::spacing::XS)
        .h(px(32.))
        .px(theme::spacing::SM)
        .rounded(theme::shape::CONTROL)
        .text_size(theme::typography::LABEL_MEDIUM.size)
        .line_height(theme::typography::LABEL_MEDIUM.line_height)
        .text_color(tokens.on_surface_variant)
        .styles(|styles| {
            styles.selected(|style| {
                style
                    .bg(tokens.primary_container)
                    .text_color(tokens.on_primary_container)
            })
        })
        .hover(move |style| style.bg(tokens.primary_container))
}

/// Decorative tab glyph with an inherited semantic foreground.
#[allow(dead_code)] // Staged foundation; consumers migrate after confirmation.
pub(in crate::ui) fn pane_tab_icon(icon: impl Into<Icon>) -> Icon {
    icon.into().size(px(14.))
}

#[cfg(test)]
mod tests;
