//! Shared chrome for dialogs mounted inside the NSH window content. The
//! caller owns the focus, dismissal, and native-occlusion lifetime.

use nsh_core::{element::input, prelude::*};
use octarium_ui_theme::{
    design::breakpoint,
    style::{self, ColorRole, ModernStyled, dimension, shape, space, typography, weight},
};

/// Keep these overlays in the window tree: on GPUI the native Modal host
/// attaches to the invisible app root, not `desktop::window()`.
pub fn overlay(layer: i32) -> View {
    view()
        .role(AccessibilityRole::Dialog)
        .absolute()
        .inset_0()
        .z_index(layer)
        .items_center()
        .justify_center()
        .p(move || px(gutter()))
}

pub fn gutter() -> f32 {
    let viewport = window();
    if viewport.width.0 <= breakpoint::COMPACT || viewport.height.0 <= breakpoint::COMPACT {
        space::MD
    } else {
        space::LG
    }
}

pub fn backdrop() -> View {
    view()
        .focusable(false)
        .absolute()
        .inset_0()
        .bg(style::modal_scrim())
}

pub fn card(width: f32) -> View {
    view()
        .relative()
        .flex_col()
        .w(px(width))
        .max_w(percentage(1.0))
        .max_h(percentage(1.0))
        .min_w(px(0.0))
        .min_h(px(0.0))
        .bg(style::color(ColorRole::Overlay))
        .border(px(dimension::BORDER))
        .border_color(style::surface_border())
        .rounded(px(shape::DIALOG))
        .shadow_md()
        .overflow_hidden()
}

pub fn heading(icon: &str, title: impl Fn() -> String + 'static) -> View {
    view()
        .flex_row()
        .min_w(px(0.0))
        .items_center()
        .gap(px(space::MD))
        .child(marker(icon))
        .child(
            text(title)
                .min_w(px(0.0))
                .modern_type(typography::HEADING)
                .font_weight(weight::STRONG)
                .text_color(style::color(ColorRole::Text)),
        )
}

pub fn marker(icon: &str) -> View {
    view()
        .flex_none()
        .size(px(dimension::TOUCH_TARGET))
        .items_center()
        .justify_center()
        .rounded(px(shape::CONTROL))
        .bg(style::surface_tint())
        .border(px(dimension::BORDER))
        .border_color(style::surface_border())
        .child(style::icon(icon).accessibility_elements_hidden(true))
}

pub fn close_button() -> nsh_base::ButtonElement {
    style::icon_action("close")
        .size(px(dimension::TOUCH_TARGET))
        .bg(style::surface_tint())
        .border(px(dimension::BORDER))
        .border_color(style::surface_border())
        .focus_visible(|s| s.border_color(style::color(ColorRole::Focus)))
}

pub fn actions() -> View {
    view()
        .flex_row()
        .justify_end()
        .flex_wrap()
        .gap(px(space::SM))
}

#[derive(Clone, Copy)]
pub enum Action {
    Neutral,
    Primary,
    Danger,
}

pub fn action(icon: &str, tone: Action) -> nsh_base::ButtonElement {
    let button = style::label_action(icon)
        .min_h(px(dimension::TOUCH_TARGET))
        .border(px(dimension::BORDER))
        .focus_visible(|s| {
            s.outline(px(dimension::BORDER))
                .outline_color(style::color(ColorRole::Focus))
        });
    match tone {
        Action::Neutral => button
            .bg(style::surface_tint())
            .border_color(style::surface_border())
            .text_color(style::color(ColorRole::Body)),
        Action::Primary => button
            .bg(style::color(ColorRole::Accent))
            .border_color(style::selection_border())
            .text_color(style::color(ColorRole::OnAccent))
            .hover(|s| {
                s.bg(style::color(ColorRole::AccentHover))
                    .text_color(style::color(ColorRole::OnAccent))
            })
            .active(|s| s.bg(style::color(ColorRole::Accent)).opacity(0.85))
            .disabled_style(|s| {
                s.bg(style::color(ColorRole::Raised))
                    .text_color(style::color(ColorRole::Quiet))
            }),
        Action::Danger => button
            .bg(style::color(ColorRole::DangerSurface))
            .border_color(style::surface_border())
            .text_color(style::color(ColorRole::Danger))
            .hover(|s| {
                s.bg(style::color(ColorRole::DangerSurface))
                    .text_color(style::color(ColorRole::Danger))
            })
            .active(|s| s.opacity(0.85)),
    }
}

pub fn field() -> nsh_core::element::Input {
    input()
        .modern_type(typography::UI)
        .text_color(style::color(ColorRole::Text))
        .w_full()
        .min_w(px(0.0))
        .min_h(px(dimension::TOUCH_TARGET))
        .px(px(space::MD))
        .py(px(space::SM))
        .bg(style::color(ColorRole::Inset))
        .border(px(dimension::BORDER))
        .border_color(style::color(ColorRole::InputBorder))
        .rounded(px(shape::CONTROL))
        .focus(|s| s.border_color(style::color(ColorRole::Focus)))
}

/// Icon + copy without a fixed-height placeholder; the caller owns state.
pub fn notice(icon: &str, copy: impl Fn() -> String + 'static, tone: ColorRole) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(space::MD))
        .p(px(space::MD))
        .bg(style::surface_tint())
        .border(px(dimension::BORDER))
        .border_color(style::surface_border())
        .rounded(px(shape::CARD))
        .child(marker(icon))
        .child(
            text(copy)
                .flex_1()
                .min_w(px(0.0))
                .modern_type(typography::UI)
                .text_color(style::color(tone)),
        )
}
