//! Exterior-only material controls, using the same selection/writer as appearance.
use nsh_base::SliderValue;
use nsh_core::prelude::*;
use octarium_domain::settings::material::MaterialIntensity;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, shape, space};

use super::{copy::MessageId as T, panel::SettingsPanel};

pub(super) fn controls(panel: SettingsPanel) -> impl IntoElement {
    let copy = panel.copy;
    let feedback = panel.feedback;
    let blocked = panel.interaction_blocked();
    let vibrancy = style::vibrancy_active();
    let unavailable =
        computed(move || !feedback.get().preferences.materials.enabled || !vibrancy());
    let choose = panel.clone();
    let change_intensity = panel.clone();
    view()
        .flex_col()
        .py(px(dimension::SETTINGS_ROW_INSET_Y))
        .modern_type(style::typography::SETTINGS_ROW)
        .gap(px(space::SM))
        .child(
            nsh_base::switch()
                .checked(move || feedback.get().preferences.materials.enabled)
                .disabled(move || blocked.get())
                .accessibility_label(move || Some(copy.text(T::SettingsMaterial).into()))
                .flex_row_reverse()
                .w_full()
                .justify_between()
                .items_center()
                .gap(px(space::MD))
                .py(px(space::XS))
                .rounded(px(shape::CONTROL))
                .border(px(dimension::BORDER))
                .border_color(AdaptiveColor::TRANSPARENT)
                .disabled_style(|s| s.opacity(octarium_ui_theme::design::state::DISABLED_OPACITY))
                .track_class("w-9 h-5 rounded-full p-0.5")
                .track_style(move |s| {
                    s.bg(style::color(
                        if feedback.get().preferences.materials.enabled {
                            ColorRole::Accent
                        } else {
                            ColorRole::Border
                        },
                    ))
                })
                .thumb_class("w-4 h-4 rounded-full checked:translate-x-4")
                .thumb_style(|s| s.bg(style::color(ColorRole::Pane)))
                .on_change(move |enabled: &bool| {
                    if !blocked.get() {
                        choose.choose_material_enabled(*enabled);
                    }
                })
                .child(
                    text(move || copy.text(T::SettingsMaterial))
                        .modern_type(style::typography::SETTINGS_TITLE)
                        .font_weight(style::weight::EMPHASIS),
                ),
        )
        .child(
            text(move || copy.text(T::SettingsMaterialHint))
                .modern_type(style::typography::SETTINGS_NOTE)
                .text_color(style::color(ColorRole::Muted)),
        )
        .child(
            view()
                .flex_row()
                .justify_between()
                .items_center()
                .w_full()
                .mt(px(space::SM))
                .gap(px(space::MD))
                .opacity(move || if unavailable.get() { 0.4_f32 } else { 1.0 })
                .child(
                    text(move || copy.text(T::SettingsMaterialIntensity))
                        .modern_type(style::typography::SETTINGS_ROW)
                        .max_w(percentage(0.35)),
                )
                .child(
                    nsh_base::slider()
                        .min(0.0)
                        .max(100.0)
                        .step(1.0)
                        .value(move || {
                            SliderValue::Single(f64::from(
                                feedback.get().preferences.materials.intensity.percent(),
                            ))
                        })
                        .disabled(move || blocked.get() || unavailable.get())
                        .accessibility_label(move || {
                            Some(copy.text(T::SettingsMaterialIntensity).into())
                        })
                        .flex_1()
                        .max_w(px(dimension::SETTINGS_CHOICES))
                        .ml(auto())
                        .min_w(px(0.0))
                        .disabled_style(|s| s.opacity(1.0_f32))
                        .track_class("h-8 justify-center mx-2")
                        .indicator_class("h-1 rounded-full")
                        .indicator_style(|s| s.bg(style::color(ColorRole::Border)))
                        .range_class("rounded-full")
                        .range_style(|s| s.bg(style::color(ColorRole::Accent)))
                        .thumb_class("size-4 rounded-full border focus-visible:border-2")
                        .thumb_style(|s| {
                            s.bg(style::color(ColorRole::Pane))
                                .border_color(style::color(ColorRole::Accent))
                        })
                        // Change fires for every drag update, not just pointer release.
                        // Publishing is synchronous; the shared writer coalesces disk I/O.
                        .on_change(move |value: &SliderValue| {
                            if blocked.get() || unavailable.get() {
                                return;
                            }
                            if let SliderValue::Single(percent) = *value
                                && percent.is_finite()
                                && (0.0..=100.0).contains(&percent)
                                && let Some(intensity) =
                                    MaterialIntensity::new(percent.round() as u8)
                            {
                                change_intensity.choose_material_intensity(intensity);
                            }
                        }),
                )
                .child(
                    view()
                        .flex_none()
                        .w(px(48.0))
                        .py(px(3.0))
                        .px(px(6.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(6.0))
                        .bg(style::color(ColorRole::Pane))
                        .border(px(dimension::BORDER))
                        .border_color(style::color(ColorRole::SoftBorder))
                        .child(
                            text(move || {
                                format!(
                                    "{}%",
                                    feedback.get().preferences.materials.intensity.percent()
                                )
                            })
                            .modern_type(style::typography::SETTINGS_NOTE)
                            .tabular_nums()
                            .font_family(style::typography::KEYBOARD_FAMILY)
                            .text_color(style::color(ColorRole::Body)),
                        ),
                ),
        )
}
