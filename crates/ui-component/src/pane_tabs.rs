//! Pane and Dock tab presentation. Feature/framework owners retain activation,
//! visible positions, scrolling, drag/drop and close behavior.

use gpui_kit::{
    App, Div, ElementId, Hsla, InteractiveElement as _, Rems, SharedString, Stateful, Styled as _,
    base::{Tab, Tabs},
    component::{Icon, StyledExt as _},
    div,
    prelude::FluentBuilder as _,
    rems,
};
use minipi_ui_theme::{self as theme, MaterialTokens};

/// Shared Dock/drawer control line; inset and separator belong to `pane_band`.
pub const PANE_CONTROL_HEIGHT: Rems = rems(2.);

/// One band owner: a rem-scaled control tier, symmetric inset and one hairline.
/// Children must use `pane_control_tier` so intrinsic toolbar content cannot
/// enlarge one pane independently of its siblings.
#[inline]
pub fn pane_band(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    let tokens = MaterialTokens::current(cx);
    div()
        .id(id)
        .h_flex()
        .items_center()
        .flex_shrink_0()
        .min_w_0()
        .px_2()
        .py_1()
        .border_b_1()
        .border_color(tokens.outline_variant)
        .bg(tokens.surface_container_high)
}

/// Bounded control line shared by tabs, toolbar and drawer heading contents.
#[inline]
pub fn pane_control_tier(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .h_flex()
        .items_center()
        .flex_shrink_0()
        .min_w_0()
        .h(PANE_CONTROL_HEIGHT)
        .min_h(PANE_CONTROL_HEIGHT)
        .max_h(PANE_CONTROL_HEIGHT)
}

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
        .gap_1()
        .rounded(theme::shape::SEGMENTED_CONTAINER)
}

/// A named tab recipe. Set selection, visible position/count, activation, and
/// children on the returned stock Tab. The name excludes decorative icons.
#[inline]
pub fn pane_tab(id: impl Into<ElementId>, name: impl Into<SharedString>, cx: &App) -> Tab {
    let tokens = MaterialTokens::current(cx);
    let selected_background = MaterialTokens::raised(cx);
    Tab::new(id)
        .accessibility_label(name)
        .h_flex()
        .flex_shrink_0()
        .items_center()
        .gap(theme::spacing::XS)
        .h_6()
        .px_2()
        .rounded(theme::shape::SEGMENTED_ITEM)
        .text_size(theme::typography::INTERFACE_PRIMARY.size)
        .line_height(theme::typography::INTERFACE_PRIMARY.line_height)
        .text_color(tokens.on_surface_variant)
        .styles(|styles| {
            styles
                .selected(|style| style.bg(selected_background).text_color(tokens.on_surface))
                .disabled(|style| style.opacity(0.5))
        })
        .hover(move |style| style.bg(tokens.hover))
}

/// Decorative tab glyph with an inherited semantic foreground.
#[inline]
pub fn pane_tab_icon(icon: impl Into<Icon>) -> Icon {
    icon.into().size_3p5()
}

/// Dock strip geometry; panel/chrome surfaces and scroll ownership stay outside.
#[inline]
pub fn dock_tabs(id: impl Into<ElementId>) -> Tabs {
    Tabs::new(id)
        .h(PANE_CONTROL_HEIGHT)
        .min_h(PANE_CONTROL_HEIGHT)
        .max_h(PANE_CONTROL_HEIGHT)
        .h_flex()
        .items_center()
        .gap(theme::spacing::XS)
}

/// Dock tab appearance, shared by both retained Dock renderers. The caller
/// resolves one theme snapshot per render instead of looking it up for each tab.
/// This compatibility signature retains the snapshot's neutral inset. Production
/// renderers use `themed_dock_tab` for the exact raised role and disabled hover.
#[inline]
pub fn dock_tab(id: impl Into<ElementId>, selected: bool, tokens: &MaterialTokens) -> Tab {
    dock_tab_recipe(id, selected, false, tokens, tokens.surface_container)
}

/// Themed Dock tab with exact raised selection. Pass disabled state here so the
/// shared recipe can omit misleading hover feedback as well as stock activation.
#[inline]
pub fn themed_dock_tab(
    id: impl Into<ElementId>,
    selected: bool,
    disabled: bool,
    tokens: &MaterialTokens,
    cx: &App,
) -> Tab {
    dock_tab_recipe(id, selected, disabled, tokens, MaterialTokens::raised(cx))
}

#[inline]
fn dock_tab_recipe(
    id: impl Into<ElementId>,
    selected: bool,
    disabled: bool,
    tokens: &MaterialTokens,
    selected_background: Hsla,
) -> Tab {
    let hovered_background = tokens.hover;
    Tab::new(id)
        .selected(selected)
        .disabled(disabled)
        .h_flex()
        .flex_shrink_0()
        .min_w_0()
        .max_w(rems(15.))
        .items_center()
        .h(theme::typography::INTERFACE_CONTROL_HEIGHT)
        .px_2()
        .rounded(theme::shape::CONTROL)
        .text_size(theme::typography::INTERFACE_PRIMARY.size)
        .line_height(theme::typography::INTERFACE_PRIMARY.line_height)
        .text_color(tokens.on_surface_variant)
        .styles(|styles| {
            styles
                .selected(|style| style.bg(selected_background).text_color(tokens.on_surface))
                .disabled(|style| style.opacity(0.5))
        })
        .when(!disabled, |tab| {
            tab.hover(move |style| {
                style.bg(if selected {
                    selected_background
                } else {
                    hovered_background
                })
            })
        })
}

#[cfg(test)]
mod tests;
