//! Presentation only. Operation owners supply validation, custody and guarded actions.
use std::{cell::Cell, rc::Rc};

use nsh_core::{
    element::{SubmitBehavior, input},
    prelude::*,
};
use octarium_ui_theme::style::{
    self, ColorRole, ModernStyled, dimension, shape, space, typography,
};

mod inline;
pub use inline::inline_naming;

#[cfg(test)]
mod tests;

type Text = Rc<dyn Fn() -> String>;
#[derive(Clone)]
/// Labels, current-mount guard and actions supplied by one naming operation.
pub struct NamingForm {
    pub value: Signal<String>,
    pub composing: Signal<bool>,
    pub title: Text,
    pub confirm_label: Text,
    pub dismiss_label: Text,
    pub check_label: Text,
    pub status: Rc<dyn Fn() -> (String, ColorRole)>,
    pub editable: Memo<bool>,
    pub confirmable: Memo<bool>,
    pub cancellable: Memo<bool>,
    pub check_visible: Memo<bool>,
    pub check_enabled: Memo<bool>,
    /// False once this presentation is replaced, even by another naming dialog.
    pub current: Rc<dyn Fn() -> bool>,
    pub changed: Rc<dyn Fn(String)>,
    pub confirm: Rc<dyn Fn()>,
    pub dismiss: Rc<dyn Fn()>,
    pub check: Rc<dyn Fn()>,
}

pub fn naming_dialog(f: NamingForm) -> impl IntoElement {
    octarium_ui_theme::occlusion::modal();
    let NamingForm {
        value,
        composing,
        title,
        confirm_label,
        dismiss_label,
        check_label,
        status,
        editable,
        confirmable,
        cancellable,
        check_visible,
        check_enabled,
        current,
        changed,
        confirm,
        dismiss,
        check,
    } = f;
    let initial_length =
        u32::try_from(value.get_untracked().encode_utf16().count()).unwrap_or(u32::MAX);
    let input_ref = element_ref();
    // Revoking edit authority must not disable an existing native IME owner.
    // Its marked text may finish locally, but confirmation stays owner-guarded.
    let native_editable = computed(move || editable.get() || composing.get());
    let first_focus = Rc::new(Cell::new(true));
    nsh_base::dialog()
        .test_id("shared-naming-dialog")
        .label({
            let title = title.clone();
            move || SharedString::from(title())
        })
        .close_on_escape(move || cancellable.get())
        .close_on_backdrop_press(move || cancellable.get())
        .close_on_swipe(false)
        .on_cancel({
            let current = current.clone();
            let dismiss = dismiss.clone();
            move || {
                if current() {
                    dismiss();
                }
            }
        })
        .child(
            view()
                .flex_1()
                .items_center()
                .justify_center()
                .p(px(space::LG))
                .child(
                    view()
                        .element_ref(&octarium_ui_theme::occlusion::region(|| true))
                        .modern_overlay_card()
                        .flex_col()
                        .w(px(440.0))
                        .max_w(percentage(1.0))
                        .gap(px(space::MD))
                        .p(px(space::LG))
                        .child(
                            text({
                                let title = title.clone();
                                move || title()
                            })
                            .modern_type(typography::HEADING),
                        )
                        .child(
                            input()
                                .test_id("shared-name-input")
                                .label(move || title())
                                .element_ref(&input_ref)
                                .value(move || value.get())
                                .auto_focus(true)
                                .on_focus({
                                    let current = current.clone();
                                    move || {
                                        if current() && first_focus.replace(false) {
                                            input_ref.set_selection(0, initial_length);
                                        }
                                    }
                                })
                                .submit_behavior(SubmitBehavior::Submit)
                                .readonly(move || !native_editable.get())
                                .disabled(move || !native_editable.get())
                                .on_change({
                                    let current = current.clone();
                                    move |text: &str| {
                                        if current() && native_editable.get_untracked() {
                                            changed(text.to_owned());
                                        }
                                    }
                                })
                                .on_composition_change({
                                    let current = current.clone();
                                    move |event: &Composition| {
                                        // Ending marked text is not a new edit or command. Even
                                        // a revoked grant must let the current input relinquish it.
                                        if current()
                                            && (editable.get_untracked() || !event.composing)
                                        {
                                            composing.set(event.composing);
                                        }
                                    }
                                })
                                .on_submit({
                                    let current = current.clone();
                                    let confirm = confirm.clone();
                                    move |_: &str| {
                                        if current() {
                                            confirm();
                                        }
                                    }
                                })
                                .modern_type(typography::UI)
                                .text_color(style::color(ColorRole::Text))
                                .w_full()
                                .min_w(px(0.0))
                                .min_h(px(dimension::CONTROL_HEIGHT))
                                .p(px(space::SM))
                                .bg(style::color(ColorRole::Inset))
                                .border(px(dimension::BORDER))
                                .border_color(style::color(ColorRole::InputBorder))
                                .rounded(px(shape::INPUT))
                                .focus(|s| s.border_color(style::color(ColorRole::Accent))),
                        )
                        .child(
                            text({
                                let status = status.clone();
                                move || status().0
                            })
                            .modern_secondary()
                            .text_color(move || style::color(status().1)),
                        )
                        .child(
                            view()
                                .flex_row()
                                .justify_end()
                                .flex_wrap()
                                .gap(px(space::SM))
                                .child(
                                    style::label_action("close")
                                        .accessibility_label({
                                            let label = dismiss_label.clone();
                                            move || Some(label().into())
                                        })
                                        .disabled(move || !cancellable.get())
                                        .on_press({
                                            let current = current.clone();
                                            move || {
                                                if current() {
                                                    dismiss();
                                                }
                                            }
                                        })
                                        .child(text(move || dismiss_label())),
                                )
                                .child(
                                    style::label_action("refresh-cw")
                                        .accessibility_label({
                                            let label = check_label.clone();
                                            move || Some(label().into())
                                        })
                                        .style_when(move || !check_visible.get(), |s| s.hidden())
                                        .disabled(move || !check_enabled.get())
                                        .on_press({
                                            let current = current.clone();
                                            move || {
                                                if current() && check_enabled.get_untracked() {
                                                    check();
                                                }
                                            }
                                        })
                                        .child(text(move || check_label())),
                                )
                                .child(
                                    style::label_action("check")
                                        .accessibility_label({
                                            let label = confirm_label.clone();
                                            move || Some(label().into())
                                        })
                                        .disabled(move || !confirmable.get())
                                        .on_press(move || {
                                            if current() {
                                                confirm();
                                            }
                                        })
                                        .child(text(move || confirm_label())),
                                ),
                        ),
                ),
        )
}
