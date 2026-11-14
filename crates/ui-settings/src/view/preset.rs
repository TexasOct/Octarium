//! Accent preset category. Swatches are the preset's own domain theme data
//! (`ThemePreset::palette`), never a second palette owned by this view.
use nsh_core::prelude::*;
use octarium_domain::settings::appearance::{PresetPalette, ThemePreset};
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, shape, space};

use super::{
    copy::{Copy, MessageId as T},
    panel::{self, SettingsPanel},
};

pub(super) fn category(panel: SettingsPanel) -> impl IntoElement {
    let feedback = panel.feedback;
    let copy = panel.copy;
    let mut options = view().flex_row().flex_wrap().gap(px(space::SM));
    for preset in ThemePreset::ALL {
        options = options.child(option(panel.clone(), preset));
    }
    view()
        .flex_col()
        .child(
            text(move || copy.text(T::SettingsPresetHint))
                .modern_secondary()
                .mb(px(space::LG)),
        )
        .child(options)
        .child(preview_pane(feedback, copy))
        .child(panel::footer(
            panel,
            |feedback| feedback.preset.clone(),
            T::SettingsThemeColors,
        ))
}

fn option(panel: SettingsPanel, value: ThemePreset) -> impl IntoElement {
    let feedback = panel.feedback;
    let copy = panel.copy;
    let composing = panel.interaction_blocked();
    let choose = panel;
    let label = caption(value);
    style::selectable_card()
        .disabled(move || composing.get())
        .selected(move || feedback.get().preferences.theme_preset == value)
        .selected_style(|s| {
            s.bg(style::color(ColorRole::Selection))
                .text_color(style::color(ColorRole::Accent))
                .border_color(style::color(ColorRole::SelectionBorder))
        })
        .accessibility_label(move || Some(copy.text(label).into()))
        .on_press(move || {
            if !composing.get() {
                choose.choose_preset(value);
            }
        })
        .child(
            view()
                .flex_col()
                .w_full()
                .child(
                    view()
                        .w_full()
                        .h(px(space::XL))
                        .rounded(px(shape::CODE))
                        .border(px(dimension::BORDER))
                        .border_color(style::color(ColorRole::SoftBorder))
                        .bg(pair(value.palette().light[0], value.palette().dark[0])),
                )
                .child(
                    text(move || {
                        format!(
                            "{}{}",
                            copy.text(label),
                            if feedback.get().preferences.theme_preset == value {
                                " ✓"
                            } else {
                                ""
                            }
                        )
                    })
                    .modern_secondary()
                    .mt(px(space::XS)),
                ),
        )
}

fn caption(value: ThemePreset) -> T {
    match value {
        ThemePreset::Teal => T::ThemePresetTeal,
        ThemePreset::Cyan => T::ThemePresetCyan,
        ThemePreset::Blue => T::ThemePresetBlue,
        ThemePreset::Indigo => T::ThemePresetIndigo,
        ThemePreset::Violet => T::ThemePresetViolet,
        ThemePreset::Rose => T::ThemePresetRose,
        ThemePreset::Amber => T::ThemePresetAmber,
        ThemePreset::Green => T::ThemePresetGreen,
    }
}

/// The selected preset's accent, container and on-container values, so the
/// stored choice is visible even before the token owner repaints the shell.
fn preview_pane(feedback: Signal<super::panel::Feedback>, copy: Copy) -> impl IntoElement {
    view()
        .flex_col()
        .mt(px(space::LG))
        .child(
            text(move || {
                copy.format(
                    T::SettingsSelectedAccent,
                    &[(
                        "name",
                        copy.text(caption(feedback.get().preferences.theme_preset)),
                    )],
                )
            })
            .modern_secondary()
            .text_color(style::color(ColorRole::Muted)),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(space::SM))
                .mt(px(space::XS))
                .child(
                    view()
                        .w(px(dimension::CONTROL_HEIGHT))
                        .h(px(space::LG))
                        .rounded(px(shape::CODE))
                        .bg(move || {
                            selected(feedback, |palette| pair(palette.light[0], palette.dark[0]))
                        }),
                )
                .child(
                    view()
                        .flex_1()
                        .h(px(space::LG))
                        .rounded(px(shape::CODE))
                        .border(px(dimension::BORDER))
                        .border_color(style::color(ColorRole::SoftBorder))
                        .bg(move || {
                            selected(feedback, |palette| pair(palette.light[3], palette.dark[4]))
                        })
                        .child(
                            text(move || copy.text(T::SettingsFontSample))
                                .ml(px(space::XS))
                                .modern_secondary()
                                .text_color(move || {
                                    selected(feedback, |palette| {
                                        pair(palette.light[4], palette.dark[5])
                                    })
                                }),
                        ),
                ),
        )
}

/// Read through the live signal inside the style binding, so hydration and every
/// later choice repaint the preview instead of freezing the construction value.
fn selected(
    feedback: Signal<super::panel::Feedback>,
    value: fn(&PresetPalette) -> AdaptiveColor,
) -> AdaptiveColor {
    value(feedback.get().preferences.theme_preset.palette())
}

/// One anatomical colour pair from the domain palette table. The hexadecimal
/// strings are the theme data itself, not a value chosen by this view.
fn pair(light: &'static str, dark: &'static str) -> AdaptiveColor {
    AdaptiveColor::rgb(rgb(light), rgb(dark))
}

fn rgb(hex: &str) -> u32 {
    u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or_default()
}
