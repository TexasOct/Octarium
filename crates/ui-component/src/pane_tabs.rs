//! Pane and Dock tab presentation. Feature/framework owners retain activation,
//! visible positions, scrolling, drag/drop and close behavior.

use gpui_kit::base::{Tab, Tabs};
use gpui_kit::component::{Icon, StyledExt as _};
use gpui_kit::{
    App, Div, ElementId, InteractiveElement as _, SharedString, Stateful, Styled as _, div, px,
};

use minipi_ui_theme::{self as theme, MaterialTokens};

/// A fixed pane title row. Callers compose its tabs, actions, and surface treatment.
#[inline]
pub fn pane_header(id: impl Into<ElementId>) -> Stateful<Div> {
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
#[inline]
pub fn pane_tabs(id: impl Into<ElementId>) -> Tabs {
    Tabs::new(id)
        .h_flex()
        .min_w_0()
        .items_center()
        .gap(theme::spacing::XS)
}

/// A named tab recipe. Set selection, visible position/count, activation, and
/// children on the returned stock Tab. The name excludes decorative icons.
#[inline]
pub fn pane_tab(id: impl Into<ElementId>, name: impl Into<SharedString>, cx: &App) -> Tab {
    let tokens = MaterialTokens::current(cx);
    Tab::new(id)
        .accessibility_label(name)
        .h_flex()
        .flex_shrink_0()
        .items_center()
        .gap(theme::spacing::XS)
        .h(px(24.))
        .px(theme::spacing::SM)
        .rounded(theme::shape::BADGE)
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
#[inline]
pub fn pane_tab_icon(icon: impl Into<Icon>) -> Icon {
    icon.into().size(px(14.))
}

/// Dock strip geometry; panel/chrome surfaces and scroll ownership stay outside.
#[inline]
pub fn dock_tabs(id: impl Into<ElementId>) -> Tabs {
    Tabs::new(id)
        .h_flex()
        .items_center()
        .gap(theme::spacing::XS)
}

/// Dock tab appearance, shared by both retained Dock renderers. The caller
/// resolves one theme snapshot per render instead of looking it up for each tab.
#[inline]
pub fn dock_tab(id: impl Into<ElementId>, selected: bool, tokens: &MaterialTokens) -> Tab {
    let selected_background = tokens.primary_container;
    let hovered_background = tokens.hover;
    Tab::new(id)
        .selected(selected)
        .h_flex()
        .flex_shrink_0()
        .min_w_0()
        .max_w(theme::sizing::DOCK_TAB_MAX_WIDTH)
        .items_center()
        .h(theme::sizing::DOCK_TAB_HEIGHT)
        .px(theme::spacing::SM)
        .rounded(theme::shape::CONTROL)
        .text_size(theme::typography::LABEL_MEDIUM.size)
        .line_height(theme::typography::LABEL_MEDIUM.line_height)
        .text_color(tokens.on_surface_variant)
        .styles(|styles| {
            styles.selected(|style| {
                style
                    .bg(selected_background)
                    .text_color(tokens.on_primary_container)
            })
        })
        .hover(move |style| {
            style.bg(if selected {
                selected_background
            } else {
                hovered_background
            })
        })
}

#[cfg(test)]
mod tests;
