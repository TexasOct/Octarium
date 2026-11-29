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
        .bg(style::surface_fill(style::SurfaceRole::Modal))
        .border(px(dimension::BORDER))
        .border_color(style::surface_edge(style::SurfaceRole::Modal))
        .rounded(px(shape::DIALOG))
        .shadow(style::popover_shadows())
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
        .size(px(dimension::DIALOG_CLOSE))
        .items_center()
        .justify_center()
        .rounded(px(shape::CONTROL))
        .child(style::icon(icon).accessibility_elements_hidden(true))
}

pub fn close_button() -> nsh_base::ButtonElement {
    style::ghost_icon("close").size(px(dimension::DIALOG_CLOSE))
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
    action_skin(style::label_action(icon), move || tone)
}

pub fn text_action(tone: impl Fn() -> Action + Copy + 'static) -> nsh_base::ButtonElement {
    action_skin(
        nsh_base::button()
            .flex_row()
            .items_center()
            .justify_center()
            .flex_none(),
        tone,
    )
}

fn action_skin(
    button: nsh_base::ButtonElement,
    tone: impl Fn() -> Action + Copy + 'static,
) -> nsh_base::ButtonElement {
    use nsh_core::element::AdaptiveColor;
    let bg = move |hover| -> AdaptiveColor {
        match tone() {
            Action::Neutral if hover => style::hover_surface(),
            Action::Neutral => style::surface_tint(),
            Action::Primary if hover => style::color(ColorRole::AccentHover).into(),
            Action::Primary => style::color(ColorRole::Accent).into(),
            Action::Danger => style::tint(
                ColorRole::DangerWash,
                if hover {
                    style::surface::DANGER_HOVER
                } else {
                    style::surface::DANGER_FILL
                },
            )
            .into(),
        }
    };
    let ink = move |hover| {
        style::color(match tone() {
            Action::Neutral if hover => ColorRole::Text,
            Action::Neutral => ColorRole::Muted,
            Action::Primary => ColorRole::OnAccent,
            Action::Danger => ColorRole::Danger,
        })
    };
    button
        .h(px(dimension::DIALOG_ACTION))
        .px(px(space::MD))
        .rounded(px(shape::CONTROL))
        .modern_type(typography::TAB)
        .font_weight(weight::MEDIUM)
        .border(px(dimension::BORDER))
        .bg(move || bg(false))
        .border_color(move || -> AdaptiveColor {
            match tone() {
                Action::Neutral => style::surface_border(),
                Action::Primary => AdaptiveColor::TRANSPARENT,
                Action::Danger => {
                    style::tint(ColorRole::DangerWash, style::surface::DANGER_EDGE).into()
                }
            }
        })
        .text_color(move || ink(false))
        .hover(move |s| s.bg(move || bg(true)).text_color(move || ink(true)))
        .active(|s| s.opacity(style::state::DIALOG_PRESSED_OPACITY))
        .disabled_style(|s| s.opacity(style::state::DISABLED_OPACITY))
        .focus_visible(|s| {
            s.outline(px(dimension::BORDER))
                .outline_color(style::color(ColorRole::Focus))
        })
}

pub fn field() -> nsh_core::element::Input {
    input()
        .modern_type(typography::UI)
        .text_color(style::color(ColorRole::Text))
        .w_full()
        .min_w(px(0.0))
        .h(px(dimension::DIALOG_FIELD))
        .px(px(space::MD))
        .placeholder_color(|| {
            let paint: nsh_core::element::AdaptiveColor = style::color(ColorRole::Quiet).into();
            if dark() { paint.dark } else { paint.light }
        })
        .bg(style::surface_fill(style::SurfaceRole::DialogField))
        .border(px(dimension::BORDER))
        .border_color(style::surface_edge(style::SurfaceRole::DialogField))
        .rounded(px(shape::CONTROL))
        .focus(|s| s.border_color(style::tint(ColorRole::Focus, style::surface::FIELD_FOCUS)))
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
