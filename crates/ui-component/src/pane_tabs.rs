//! Pane and Dock tab presentation. Feature/framework owners retain activation,
//! visible positions, scrolling, drag/drop and close behavior.

use gpui_kit::{
    App, Div, ElementId, EntityId, Hsla, InteractiveElement as _, ParentElement as _, Rems,
    SharedString, Stateful, Styled as _, Window,
    base::{Tab, Tabs},
    component::{Icon, StyledExt as _},
    div, linear_color_stop, linear_gradient,
    prelude::FluentBuilder as _,
    rems,
};
use octarium_ui_theme::{self as theme, MaterialTokens};

/// Shared Dock/drawer control line; inset and separator belong to `pane_band`.
pub const PANE_CONTROL_HEIGHT: Rems = rems(2.5);
/// Shared compact surface for Dock tabs, commands and drawer choices.
pub const PANE_ITEM_HEIGHT: Rems = rems(2.);
/// The close overlay can reuse this trailing tab inset rather than text width.
pub const PANE_TAB_INSET: Rems = rems(0.5);
pub const PANE_CLOSE_WIDTH: Rems = rems(1.25);
pub const PANE_CLOSE_ICON: Rems = rems(1.);
/// Soft leading edge of the close backing; never participates in tab layout.
pub const PANE_CLOSE_FADE: Rems = rems(0.75);

/// One hover group per retained panel, independent of its mutable title.
#[inline]
pub fn dock_hover_group(view: EntityId) -> SharedString {
    format!("dock-tab-{}", view.as_u64()).into()
}

/// Overlay close on the title's trailing edge without consuming text width.
/// Stock keyboard focus reveals it too; the caller retains close admission.
#[inline]
pub fn dock_close_button(
    id: impl Into<ElementId>,
    group: SharedString,
    label: impl Into<SharedString>,
    title_hovered: bool,
) -> gpui_kit::component::button::Button {
    let label = label.into();
    crate::controls::quiet_action(id)
        .w(PANE_CLOSE_WIDTH)
        .h(PANE_ITEM_HEIGHT)
        .p_0()
        .child(Icon::new(gpui_kit::assets::IconName::Close).size(PANE_CLOSE_ICON))
        .tooltip(label.clone())
        .accessibility_label(label)
        .absolute()
        .right(-PANE_TAB_INSET)
        .top_0()
        .bottom_0()
        .my_auto()
        .opacity(if title_hovered { 1. } else { 0. })
        .group_hover(group, |style| style.opacity(1.))
        .focus(|style| style.opacity(1.))
        .focus_visible(|style| style.opacity(1.))
}

/// Local title mask behind a stock close button. Keep the fade outside Button's
/// clipped content, and keep its painted extent out of the close hit target.
/// The raised backing is an action affordance, not a new translucent surface.
#[inline]
pub fn dock_close_overlay(
    view: EntityId,
    title_hovered: bool,
    button: gpui_kit::component::button::Button,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let focus = window
        .use_keyed_state(("dock-close-focus", view), cx, |_, cx| cx.focus_handle())
        .read(cx)
        .clone();
    let visible = title_hovered || focus.contains_focused(window, cx);
    let surface = MaterialTokens::raised(cx);
    let width = PANE_CLOSE_FADE + PANE_CLOSE_WIDTH;
    div()
        .id(("dock-close-overlay", view))
        .track_focus(&focus)
        .absolute()
        .right(-PANE_TAB_INSET)
        .top_0()
        .bottom_0()
        .my_auto()
        .w(PANE_CLOSE_WIDTH)
        .h(PANE_ITEM_HEIGHT)
        .opacity(if visible { 1. } else { 0. })
        .group_hover(dock_hover_group(view), |style| style.opacity(1.))
        .child(
            div()
                .absolute()
                .right_0()
                .size_full()
                .w(width)
                .rounded_r(theme::shape::CONTROL)
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(surface.alpha(0.), 0.),
                    linear_color_stop(surface, PANE_CLOSE_FADE.0 / width.0),
                )),
        )
        // The wrapper owns reveal, including descendant keyboard focus. The
        // stock button keeps its exact bounds, focus ring and pointer states.
        .child(button.right_0())
}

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
        .h(PANE_ITEM_HEIGHT)
        .px(PANE_TAB_INSET)
        .rounded(theme::shape::CONTROL)
        .text_size(theme::typography::DOCK_TITLE.size)
        .line_height(theme::typography::DOCK_TITLE.line_height)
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
