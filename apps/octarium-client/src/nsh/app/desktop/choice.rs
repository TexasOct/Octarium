//! The window close choice: hide to the menu bar, quit the client, or cancel.
//!
//! Hiding keeps the panels and the connection; quitting closes only the client,
//! because the local service outlives its window. The overlay follows the app's
//! one window-level dialog structure (`nsh::ui::dock::confirmation`): a scrim
//! button, a card, and Escape as the cancel path.
use nsh_core::prelude::*;
use octarium_i18n::message::MessageId;
use octarium_ui_theme::style::{
    self, ColorRole, ModernStyled, dimension, space, typography, weight,
};

use super::Desktop;

pub(super) fn overlay(desktop: Desktop) -> impl IntoElement + 'static {
    let choice = desktop.choice;
    each(
        move || choice.get().then_some(()).into_iter().collect::<Vec<()>>(),
        |_| 0u8,
        move |_, _| dialog(desktop.clone()),
    )
}

fn dialog(desktop: Desktop) -> impl IntoElement + 'static {
    let copy = desktop.copy.get();
    let title = {
        let copy = copy.clone();
        move || copy.borrow_mut().tr(MessageId::WindowCloseChoiceTitle, &[])
    };
    let detail = {
        let copy = copy.clone();
        move || {
            copy.borrow_mut()
                .tr(MessageId::WindowCloseChoiceDetail, &[])
        }
    };
    let cancel_label = {
        let copy = copy.clone();
        move || copy.borrow_mut().tr(MessageId::WindowCloseCancel, &[])
    };
    let quit_label = {
        let copy = copy.clone();
        move || copy.borrow_mut().tr(MessageId::WindowQuitClient, &[])
    };
    let hide_label = move || copy.borrow_mut().tr(MessageId::WindowCloseHide, &[]);
    let hide = {
        let desktop = desktop.clone();
        move || desktop.hide_window()
    };
    let cancel = {
        let desktop = desktop.clone();
        move || desktop.dismiss_choice()
    };
    let quit = {
        let desktop = desktop.clone();
        move || desktop.request_close_client()
    };
    let escape = cancel.clone();
    nsh_core::element::on_key_with(
        "escape",
        nsh_core::element::KeyOptions {
            when: nsh_core::keymap::When::Always,
            repeat: false,
            pass_through: false,
            ..Default::default()
        },
        move |_| escape(),
    );
    let dismissed = cancel.clone();
    view()
        .test_id("close-choice")
        .absolute()
        .inset_0()
        .z_index(50)
        .items_center()
        .justify_center()
        .p(px(space::LG))
        .child(
            nsh_base::button()
                .test_id("close-choice-backdrop")
                .absolute()
                .inset_0()
                .bg(style::modal_scrim())
                .on_press(move || dismissed()),
        )
        .child(
            view()
                .relative()
                .modern_overlay_card()
                .bg(style::color(ColorRole::Overlay))
                .border(px(dimension::BORDER))
                .border_color(style::surface_border())
                .rounded(px(14.0))
                .shadow_md()
                .overflow_hidden()
                .flex_col()
                .w(px(400.0))
                .max_w(percentage(1.0))
                .child(
                    view()
                        .flex_col()
                        .gap(px(6.0))
                        .px(px(20.0))
                        .pt(px(18.0))
                        .pb(px(14.0))
                        .child(
                            text(move || title())
                                .modern_type(typography::HEADING)
                                .font_weight(weight::STRONG)
                                .text_color(style::color(ColorRole::Text)),
                        )
                        .child(
                            text(move || detail())
                                .modern_type(typography::UI)
                                .text_color(style::color(ColorRole::Body)),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .justify_end()
                        .gap(px(8.0))
                        .px(px(20.0))
                        .pb(px(18.0))
                        .child(
                            action()
                                .child(text(move || cancel_label()))
                                .bg(style::color(ColorRole::Overlay))
                                .border_color(style::surface_border())
                                .text_color(style::color(ColorRole::Body))
                                .hover(|s| s.bg(style::hover_surface()))
                                .on_press(move || cancel()),
                        )
                        .child(
                            action()
                                .child(text(move || quit_label()))
                                .bg(style::color(ColorRole::DangerSurface))
                                .border_color(style::tint(ColorRole::Danger, 0.28))
                                .text_color(style::color(ColorRole::Danger))
                                .on_press(move || quit()),
                        )
                        .child(
                            action()
                                .child(text(move || hide_label()))
                                .bg(style::color(ColorRole::Accent))
                                .border_color(style::tint(ColorRole::Accent, 0.28))
                                .text_color(style::color(ColorRole::OnAccent))
                                .on_press(move || hide()),
                        ),
                ),
        )
}

/// One action in the card's footer. Tone is set by the caller.
fn action() -> nsh_base::ButtonElement {
    nsh_base::button()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_none()
        .h(px(dimension::CONTROL_HEIGHT))
        .min_h(px(dimension::CONTROL_HEIGHT))
        .px(px(12.0))
        .gap(px(6.0))
        .rounded(px(8.0))
        .border(px(dimension::BORDER))
        .modern_type(typography::TAB)
        .font_weight(weight::MEDIUM)
        .active(|s| s.opacity(0.82))
}
