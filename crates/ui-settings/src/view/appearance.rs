//! Appearance page leaves: localized copy, preview tiles, preset swatches and the page sample.
use super::SettingsView;
use crate::SettingsIntent;
use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::{Selectable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _, TestSupportExt as _, WeakEntity, Window, div, px,
};
use minipi_domain::settings::appearance::{AppearancePreference, ThemePreset};
use minipi_i18n::{
    I18n,
    message::{MessageId, UiValue},
};
use minipi_ui_theme::{self as theme, MaterialTokens, ThemePresetExt as _};

/// Localized copy resolved before building the appearance controls.
pub(super) struct AppearanceCopy {
    heading: SharedString,
    color_heading: SharedString,
    modes: [(AppearancePreference, SharedString, SharedString); 3],
    presets: Vec<(ThemePreset, SharedString, SharedString)>,
}

impl AppearanceCopy {
    pub(super) fn resolve(i18n: &mut I18n) -> Self {
        let mut modes = [
            (
                AppearancePreference::Light,
                SharedString::default(),
                SharedString::default(),
            ),
            (
                AppearancePreference::Dark,
                SharedString::default(),
                SharedString::default(),
            ),
            (
                AppearancePreference::System,
                SharedString::default(),
                SharedString::default(),
            ),
        ];
        for (mode, label, accessibility) in modes.iter_mut() {
            let id = match mode {
                AppearancePreference::Light => MessageId::AppearanceLight,
                AppearancePreference::Dark => MessageId::AppearanceDark,
                AppearancePreference::System => MessageId::AppearanceSystem,
            };
            *label = i18n.tr(id, &[]).into();
            *accessibility = i18n
                .tr(
                    MessageId::AppearanceModeAccessibility,
                    &[("name", UiValue::Text(mode.label().to_owned()))],
                )
                .into();
        }
        let mut presets: Vec<(ThemePreset, SharedString, SharedString)> = Vec::new();
        for preset in ThemePreset::ALL {
            let id = match preset {
                ThemePreset::Teal => MessageId::ThemePresetTeal,
                ThemePreset::Cyan => MessageId::ThemePresetCyan,
                ThemePreset::Blue => MessageId::ThemePresetBlue,
                ThemePreset::Indigo => MessageId::ThemePresetIndigo,
                ThemePreset::Violet => MessageId::ThemePresetViolet,
                ThemePreset::Rose => MessageId::ThemePresetRose,
                ThemePreset::Amber => MessageId::ThemePresetAmber,
                ThemePreset::Green => MessageId::ThemePresetGreen,
            };
            let label = i18n.tr(id, &[]);
            let accessibility = i18n.tr(
                MessageId::AppearanceThemePresetAccessibility,
                &[("name", UiValue::Text(preset.label().to_owned()))],
            );
            presets.push((preset, label.into(), accessibility.into()));
        }
        Self {
            heading: i18n.tr(MessageId::AppearanceHeading, &[]).into(),
            color_heading: i18n.tr(MessageId::AppearanceColorHeading, &[]).into(),
            modes,
            presets,
        }
    }
}

/// Localized copy of the small settings preview built from this page's tokens.
struct SampleCopy {
    projects: String,
    session: String,
    message: String,
    input: String,
}

pub(super) fn page(
    view: &mut SettingsView,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> impl IntoElement + use<> {
    let copy = AppearanceCopy::resolve(&mut view.i18n);
    let hint = view.i18n.tr(MessageId::SettingsAppearanceHint, &[]);
    let sample = SampleCopy {
        projects: view.i18n.tr(MessageId::NavigatorProjects, &[]),
        session: view.i18n.tr(MessageId::SettingsSampleSession, &[]),
        message: view.i18n.tr(MessageId::SettingsSampleMessage, &[]),
        input: view.i18n.tr(MessageId::SettingsSampleInput, &[]),
    };
    let tokens = MaterialTokens::current(cx);
    let appearance = view.preferences().appearance;
    let theme_preset = view.preferences().theme_preset;
    let weak = cx.weak_entity();
    div()
        .id("appearance-page")
        .test_support()
        .w_full()
        .v_flex()
        .gap(px(20.))
        .text_color(tokens.on_surface)
        .child(
            div()
                .text_size(theme::typography::LABEL_MEDIUM.size)
                .text_color(tokens.on_surface_variant)
                .child(hint),
        )
        .child(
            div()
                .v_flex()
                .w_full()
                .gap(theme::spacing::MD)
                .child(section(
                    "modes",
                    copy.heading.clone(),
                    modes(cx, tokens, &copy, appearance, weak.clone()),
                    tokens,
                ))
                .child(section(
                    "colors",
                    copy.color_heading.clone(),
                    swatches(
                        cx,
                        tokens,
                        &copy,
                        theme_preset,
                        weak,
                        window.viewport_size().width < px(900.),
                    ),
                    tokens,
                ))
                .child(sample_page(
                    tokens,
                    &sample,
                    window.viewport_size().width < px(600.),
                )),
        )
}

/// Mode tiles and colour swatches inside the settings dialog.
fn modes(
    cx: &App,
    tokens: MaterialTokens,
    copy: &AppearanceCopy,
    appearance: AppearancePreference,
    weak: WeakEntity<SettingsView>,
) -> impl IntoElement + use<> {
    let mut modes = div()
        .h_flex()
        .w_full()
        .max_w(px(500.))
        .gap(theme::spacing::SM);
    for (mode, label, accessibility) in &copy.modes {
        let selected = appearance == *mode;
        let preview = match mode {
            AppearancePreference::Light => div()
                .w_full()
                .h(theme::sizing::APPEARANCE_PREVIEW_SCENE_HEIGHT)
                .p(theme::spacing::XS)
                .rounded(theme::shape::BADGE)
                .bg(tokens.preview_light_canvas)
                .child(
                    div()
                        .size_full()
                        .rounded(theme::shape::BADGE)
                        .border_l_2()
                        .border_color(tokens.primary)
                        .bg(tokens.preview_light_surface),
                )
                .into_any_element(),
            AppearancePreference::Dark => div()
                .w_full()
                .h(theme::sizing::APPEARANCE_PREVIEW_SCENE_HEIGHT)
                .p(theme::spacing::XS)
                .rounded(theme::shape::BADGE)
                .bg(tokens.preview_dark_canvas)
                .child(
                    div()
                        .size_full()
                        .rounded(theme::shape::BADGE)
                        .border_l_2()
                        .border_color(tokens.primary)
                        .bg(tokens.preview_dark_surface),
                )
                .into_any_element(),
            AppearancePreference::System => div()
                .w_full()
                .h(theme::sizing::APPEARANCE_PREVIEW_SCENE_HEIGHT)
                .h_flex()
                .overflow_hidden()
                .rounded(theme::shape::BADGE)
                .child(
                    div()
                        .h_full()
                        .flex_1()
                        .p(theme::spacing::XS)
                        .bg(tokens.preview_light_canvas)
                        .child(
                            div()
                                .size_full()
                                .rounded(theme::shape::BADGE)
                                .bg(tokens.preview_light_surface),
                        ),
                )
                .child(
                    div()
                        .h_full()
                        .flex_1()
                        .p(theme::spacing::XS)
                        .bg(tokens.preview_dark_canvas)
                        .child(
                            div()
                                .size_full()
                                .rounded(theme::shape::BADGE)
                                .bg(tokens.preview_dark_surface),
                        ),
                )
                .into_any_element(),
        };
        let mode = *mode;
        modes = modes.child(
            Button::new(format!(
                "appearance-mode-{}",
                match mode {
                    AppearancePreference::Light => "light",
                    AppearancePreference::Dark => "dark",
                    AppearancePreference::System => "system",
                }
            ))
            .custom(
                ButtonCustomVariant::new(cx)
                    .color(tokens.surface_container)
                    .foreground(tokens.on_surface)
                    .hover(tokens.hover)
                    .active(tokens.surface_container),
            )
            .flex_1()
            .min_w_0()
            .h(theme::sizing::APPEARANCE_PREVIEW_HEIGHT)
            .p(theme::spacing::XS)
            .rounded(theme::shape::CONTROL)
            .border_1()
            .border_color(if selected {
                tokens.primary
            } else {
                tokens.outline_variant
            })
            .accessibility_label(accessibility.clone())
            .tooltip(label.clone())
            .selected(selected)
            .toggled(selected)
            .child(
                div()
                    .w_full()
                    .v_flex()
                    .gap(theme::spacing::XS)
                    .child(preview)
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_ellipsis()
                            .text_size(theme::typography::LABEL_SMALL.size)
                            .line_height(theme::typography::LABEL_SMALL.line_height)
                            .text_color(if selected {
                                tokens.primary
                            } else {
                                tokens.on_surface_variant
                            })
                            .child(label.clone()),
                    ),
            )
            .on_click({
                let weak = weak.clone();
                move |_, window, cx| {
                    let _ = weak.update(cx, |view, cx| {
                        view.select(SettingsIntent::Appearance(mode), window, cx)
                    });
                }
            }),
        );
    }
    modes
}

fn swatches(
    cx: &App,
    tokens: MaterialTokens,
    copy: &AppearanceCopy,
    theme_preset: ThemePreset,
    weak: WeakEntity<SettingsView>,
    narrow: bool,
) -> impl IntoElement + use<> {
    let mut swatches = div().flex().flex_wrap().gap(theme::spacing::XS);
    for (preset, label, accessibility) in &copy.presets {
        let preset = *preset;
        let selected = theme_preset == preset;
        swatches = swatches.child(
            Button::new(format!("theme-preset-{}", preset.label()))
                .custom(
                    ButtonCustomVariant::new(cx)
                        .color(tokens.surface_container)
                        .foreground(tokens.on_surface)
                        .hover(tokens.hover)
                        .active(tokens.surface_container),
                )
                .w(gpui_kit::relative(if narrow { 0.47 } else { 0.23 }))
                .h(px(40.))
                .p(theme::spacing::XS)
                .rounded(theme::shape::CONTROL)
                .border_1()
                .border_color(if selected {
                    tokens.primary
                } else {
                    tokens.outline_variant
                })
                .accessibility_label(accessibility.clone())
                .tooltip(label.clone())
                .selected(selected)
                .toggled(selected)
                .child(
                    div()
                        .h_flex()
                        .justify_center()
                        .size(theme::sizing::SWATCH_SAMPLE)
                        .flex_none()
                        .rounded(theme::shape::FULL)
                        .bg(preset.seed_color())
                        .text_color(preset.swatch_foreground())
                        .when(selected, |sample| sample.child(IconName::Check)),
                )
                .label(label.clone())
                .on_click({
                    let weak = weak.clone();
                    move |_, window, cx| {
                        let _ = weak.update(cx, |view, cx| {
                            view.select(SettingsIntent::ThemePreset(preset), window, cx)
                        });
                    }
                }),
        );
    }
    swatches
}

fn sample_page(
    tokens: MaterialTokens,
    copy: &SampleCopy,
    narrow: bool,
) -> impl IntoElement + use<> {
    div()
        .id("settings-appearance-sample")
        .test_support()
        .h(theme::sizing::SETTINGS_APPEARANCE_SAMPLE_HEIGHT)
        .w_full()
        .h_flex()
        .items_stretch()
        .gap(px(12.))
        .p(px(12.))
        .rounded(theme::shape::CONTROL)
        .border_1()
        .border_color(tokens.outline_variant)
        .bg(tokens.outer_canvas)
        .text_size(px(12.))
        .child(
            div()
                .w(px(if narrow { 72. } else { 112. }))
                .flex_none()
                .v_flex()
                .gap(px(12.))
                .p(px(4.))
                .child("MiniPi")
                .child(
                    div()
                        .id("settings-sample-projects")
                        .test_support()
                        .p(px(8.))
                        .rounded(theme::shape::BADGE)
                        .bg(tokens.primary_container)
                        .text_color(tokens.on_primary_container)
                        .aria_label(copy.projects.clone())
                        .child(copy.projects.clone()),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .v_flex()
                .rounded(theme::shape::CONTROL)
                .bg(tokens.surface)
                .child(
                    div()
                        .id("settings-sample-session")
                        .test_support()
                        .p(px(8.))
                        .rounded_t(theme::shape::CONTROL)
                        .bg(tokens.surface_container_low)
                        .aria_label(copy.session.clone())
                        .child(copy.session.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .v_flex()
                        .p(px(12.))
                        .gap(px(12.))
                        .child(
                            div()
                                .id("settings-sample-message")
                                .test_support()
                                .aria_label(copy.message.clone())
                                .child(copy.message.clone()),
                        )
                        .child(div().flex_1())
                        .child(
                            div()
                                .id("settings-sample-input")
                                .test_support()
                                .p(px(8.))
                                .border_1()
                                .border_color(tokens.outline_variant)
                                .rounded(theme::shape::BADGE)
                                .text_color(tokens.on_surface_variant)
                                .aria_label(copy.input.clone())
                                .child(copy.input.clone()),
                        ),
                ),
        )
}

fn section(
    id: &'static str,
    heading: SharedString,
    body: impl IntoElement,
    tokens: MaterialTokens,
) -> Div {
    div()
        .v_flex()
        .gap(theme::spacing::SM)
        .pb(theme::spacing::MD)
        .border_b_1()
        .border_color(tokens.outline_variant)
        .child(
            div()
                .id(format!("appearance-section-{id}"))
                .test_support()
                .role(gpui_kit::Role::Heading)
                .aria_label(heading.clone())
                .text_size(theme::typography::LABEL_SMALL.size)
                .line_height(theme::typography::LABEL_SMALL.line_height)
                .font_semibold()
                .text_color(tokens.primary)
                .child(heading),
        )
        .child(body)
}
