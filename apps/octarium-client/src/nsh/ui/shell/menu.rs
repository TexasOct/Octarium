//! App-rendered, anchored panel menus. NSH owns dismissal and keyboard
//! navigation; fixed command inventories expand fully without a scroll range.
use std::rc::Rc;

use nsh_core::{overlay::Align, prelude::*};
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space};

pub(crate) fn panel_menu(
    icon: &'static str,
    label: impl Fn() -> String + 'static,
    blocked: impl Fn() -> bool + 'static,
    selected: impl Fn() -> bool + 'static,
    items: impl Fn() -> Vec<AnyElement> + 'static,
) -> impl IntoElement {
    let open = signal(false);
    let content_height = signal(None::<f32>);
    let blocked = Rc::new(blocked);
    let opening_blocked = blocked.clone();
    let trigger_blocked = blocked.clone();
    // A composition starting while a menu is open must also revoke the menu.
    effect(move || {
        if blocked() && open.get() {
            open.set(false);
        }
    });
    octarium_ui_theme::occlusion::menu()
        .open(move || Some(open.get()))
        .on_open_change(move |event: &nsh_base::MenuEvent| {
            if let nsh_base::MenuEvent::OpenChange(next, _) = event {
                open.set(*next && !opening_blocked());
            }
        })
        .align(Align::End)
        .offset(Points(space::XS))
        .margin(Points(dimension::COMPOSER_POPUP_VIEWPORT_INSET / 2.0))
        .popup_style(move |s| {
            s.modern_overlay_card()
                .w(move || {
                    px(dimension::COMPOSER_POPUP_MAX.min(
                        (window().width.0 - dimension::COMPOSER_POPUP_VIEWPORT_INSET).max(0.0),
                    ))
                })
                // Menu retains its semantic scroll host, but fixed panel
                // commands must all fit at once. The natural minimum also
                // overrides Menu's available-space cap in a short window.
                .min_h(move || {
                    px(content_height.get().unwrap_or_default()
                        + 2.0 * (dimension::COMPOSER_POPUP_INSET + dimension::BORDER))
                })
                .p(px(dimension::COMPOSER_POPUP_INSET))
                .rounded(px(style::shape::CONTROL))
                .bg(style::color(ColorRole::Overlay))
        })
        .trigger(
            style::disclosure_action(icon)
                .label(label)
                .disabled(move || trigger_blocked())
                .style_when(
                    move || open.get() || selected(),
                    |s| {
                        s.bg(style::color(ColorRole::Raised))
                            .text_color(style::color(ColorRole::Text))
                    },
                ),
        )
        .child(when(
            move || open.get(),
            // Capture commands on each opening, never at header construction.
            move || {
                view()
                    .flex_col()
                    .flex_none()
                    // Keep decorative/fractional overflow inside the natural
                    // inventory bounds instead of creating a scroll range.
                    .overflow_hidden()
                    // Measure the non-shrinking inventory, not the constrained
                    // popup, so a clipped height cannot feed back into layout.
                    .on_layout(move |bounds: &nsh_core::Bounds<Points>| {
                        content_height.set(Some(bounds.size.height.0));
                    })
                    .children(untracked(&items))
            },
        ))
}

/// Leading action icon, bounded caption and the shared trailing check slot.
/// The MenuItem remains the only press/focus/accessibility host.
pub(crate) fn action(icon: &str, label: impl Into<SharedString>) -> nsh_base::MenuItemElement {
    action_with_icon(style::icon(icon), label)
}

/// Brand artwork can occupy the same decoration slot without changing semantics.
pub(crate) fn action_with_icon(
    icon: impl IntoElement,
    label: impl Into<SharedString>,
) -> nsh_base::MenuItemElement {
    let label = label.into();
    style::picker_option()
        .accessibility_label(label.clone())
        .indicator(
            style::icon("check")
                .w(px(dimension::PICKER_OPTION_MARK))
                .h(px(dimension::PICKER_OPTION_MARK))
                .opacity(0.0),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(dimension::PICKER_OPTION_GAP))
                .child(icon)
                .child(text(label).flex_1().min_w(px(0.0)).truncate()),
        )
}

pub(crate) fn choice(
    icon: &str,
    label: impl Into<SharedString>,
    selected: bool,
) -> nsh_base::MenuItemElement {
    action(icon, label)
        .role(Some(AccessibilityRole::MenuItemRadio))
        .checked(Some(selected))
        .indicator(
            style::icon("check")
                .w(px(dimension::PICKER_OPTION_MARK))
                .h(px(dimension::PICKER_OPTION_MARK))
                .opacity(if selected { 1.0 } else { 0.0 }),
        )
}

pub(crate) fn separator() -> impl IntoElement {
    nsh_base::menu_separator()
        .h(px(dimension::BORDER))
        .my(px(space::XS))
        .bg(style::color(ColorRole::Border))
}

#[cfg(test)]
pub(crate) mod tests;
