use nsh_core::{
    element::{SubmitBehavior, input},
    prelude::*,
};
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space, typography};

use super::NamingForm;

pub fn inline_naming(
    f: NamingForm,
    placeholder: impl Fn() -> String + 'static,
    icon: &'static str,
) -> impl IntoElement {
    let NamingForm {
        value,
        composing,
        title,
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
        check_label,
        dismiss_label,
        ..
    } = f;
    let focused = signal(false);
    let yield_keyboard = use_context::<octarium_ui_theme::occlusion::KeyboardYield>();
    let dismiss_current = current.clone();
    let cancel = dismiss.clone();
    effect(move || {
        if focused.get() && cancellable.get() {
            let current = dismiss_current.clone();
            let dismiss = dismiss.clone();
            on_key_with(
                "escape",
                KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    ..Default::default()
                },
                move |_| {
                    if current() {
                        dismiss();
                    }
                },
            );
        }
    });
    let native_editable = computed(move || editable.get() || composing.get());
    let status_text = status.clone();
    let inspect_current = current.clone();
    let cancel_current = current.clone();
    let check_text = check_label.clone();
    view()
        .flex_col()
        .min_w(px(0.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(space::XS))
                .child(style::icon(icon))
                .child(
                    input()
                        .test_id("shared-name-input")
                        .label(move || title())
                        .placeholder(placeholder)
                        .value(move || value.get())
                        .auto_focus(true)
                        .on_focus(move || {
                            focused.set(true);
                            if let Some(yield_keyboard) = &yield_keyboard {
                                (yield_keyboard.0)();
                            }
                        })
                        .on_blur(move || focused.set(false))
                        .submit_behavior(SubmitBehavior::Submit)
                        .readonly(move || !native_editable.get())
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
                                if current() && (editable.get_untracked() || !event.composing) {
                                    composing.set(event.composing);
                                }
                            }
                        })
                        .on_submit(move |_: &str| {
                            if current() && confirmable.get_untracked() {
                                confirm();
                            }
                        })
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(dimension::FILE_TREE_ROW_HEIGHT))
                        .modern_type(typography::UI)
                        .text_color(style::color(ColorRole::Text))
                        .bg(style::surface_fill(style::SurfaceRole::DialogField))
                        .border(px(dimension::BORDER))
                        .border_color(style::surface_edge(style::SurfaceRole::DialogField))
                        .focus(|s| s.border_color(style::color(ColorRole::Accent))),
                )
                .child(
                    style::label_action("close")
                        .accessibility_label(move || Some(dismiss_label().into()))
                        .disabled(move || !cancellable.get())
                        .on_press(move || {
                            if cancel_current() && cancellable.get_untracked() {
                                cancel();
                            }
                        }),
                ),
        )
        .child(
            text(move || status_text().0)
                .modern_secondary()
                .style_when(
                    {
                        let status = status.clone();
                        move || status().0.is_empty()
                    },
                    |s| s.hidden(),
                )
                .text_color(move || style::color(status().1)),
        )
        .child(
            style::label_action("refresh-cw")
                .accessibility_label(move || Some(check_label().into()))
                .style_when(move || !check_visible.get(), |s| s.hidden())
                .disabled(move || !check_enabled.get())
                .on_press(move || {
                    if inspect_current() && check_enabled.get_untracked() {
                        check();
                    }
                })
                .child(text(move || check_text())),
        )
}
