//! Appearance settings: the palette control, its secondary window, and the
//! persisted selection commands behind them.

use crate::domain::settings::locale::SupportedLocale;
use crate::i18n::{
    I18n,
    message::{MessageId, UiValue},
};
use crate::persistence::UiStateV3;
use crate::theme::{self, AppearancePreference, MaterialTokens, ThemePreset, ThemePresetExt};
use crate::ui::app::AppView;
use gpui_kit::base::Popover;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::{IconName, Selectable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _, TestSupportExt as _, WeakEntity, Window, div,
};

/// Localized copy the appearance popup needs.
///
/// The popover content runs against its own state, without `AppView` access, so
/// every string it shows is resolved here first.
struct AppearanceCopy {
    tooltip: SharedString,
    heading: SharedString,
    color_heading: SharedString,
    modes: [(AppearancePreference, SharedString, SharedString); 3],
    presets: Vec<(ThemePreset, SharedString, SharedString)>,
}

impl AppearanceCopy {
    fn resolve(locale: SupportedLocale) -> Self {
        let mut i18n = I18n::new(locale);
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
            tooltip: i18n.tr(MessageId::SessionAppearance, &[]).into(),
            heading: i18n.tr(MessageId::AppearanceHeading, &[]).into(),
            color_heading: i18n.tr(MessageId::AppearanceColorHeading, &[]).into(),
            modes,
            presets,
        }
    }
}

impl AppView {
    /// The palette trigger and its secondary window.
    ///
    /// Uses the same `Popover` host as the locale selector, so both settings
    /// controls open the same kind of surface instead of one popup and one
    /// inline rail panel.
    pub(in crate::ui) fn render_appearance_control(
        &mut self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let copy = AppearanceCopy::resolve(self.locale.resolved_locale());
        let appearance = self.saved.metadata.appearance;
        let theme_preset = self.saved.metadata.theme_preset;
        let open = self.appearance.popover_open;
        let weak = cx.weak_entity();

        let trigger = Button::new("appearance")
            .ghost()
            .compact()
            .icon(IconName::Palette)
            .accessibility_label(copy.tooltip.clone())
            .tooltip(copy.tooltip.clone())
            .selected(open)
            .toggled(open);

        // The default `TopLeft` anchor places the window below the trigger, which
        // is what keeps the palette button clickable while it is open. A
        // bottom-anchored placement would cover it from the rail's header.
        // Padding belongs on the popup content, never here: styling the `Popover`
        // itself pads its trigger container, which would grow the rail header.
        Popover::new("appearance-popover")
            .open(open)
            .trigger(trigger)
            .on_open_change({
                let weak = weak.clone();
                move |open, window, cx| {
                    let _ = weak.update(cx, |view, cx| {
                        view.appearance.popover_open = *open;
                        window.refresh();
                        cx.notify();
                    });
                }
            })
            .content(move |_, _, cx| {
                appearance_popup(
                    cx,
                    MaterialTokens::current(cx),
                    &copy,
                    appearance,
                    theme_preset,
                    weak.clone(),
                )
            })
    }
}

/// The popup body: the mode tiles and colour swatches, hosted by the popover.
///
/// A selection keeps the window open, so several modes or presets can be
/// compared in a row; the populated host closes it on an outside click.
fn appearance_popup(
    cx: &App,
    tokens: MaterialTokens,
    copy: &AppearanceCopy,
    appearance: AppearancePreference,
    theme_preset: ThemePreset,
    weak: WeakEntity<AppView>,
) -> impl IntoElement + use<> {
    let mut modes = div().h_flex().gap(theme::spacing::XS);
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
                ),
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
                ),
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
                ),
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
                    .active(tokens.primary_container),
            )
            .flex_1()
            .min_w_0()
            .h(theme::sizing::APPEARANCE_PREVIEW_HEIGHT)
            .p(theme::spacing::XS)
            .rounded(theme::shape::PREVIEW_TILE)
            .border_2()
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
                            .text_size(theme::typography::LABEL_SMALL.size)
                            .line_height(theme::typography::LABEL_SMALL.line_height)
                            .text_color(if selected {
                                tokens.on_primary_container
                            } else {
                                tokens.on_surface_variant
                            })
                            .child(label.clone()),
                    ),
            )
            .on_click({
                let weak = weak.clone();
                move |_, window, cx| {
                    let _ = weak.update(cx, |view, cx| view.select_appearance(mode, window, cx));
                }
            }),
        );
    }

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
                        .active(tokens.primary_container),
                )
                .size(theme::sizing::SWATCH_TILE)
                .p(theme::spacing::XS)
                .rounded(theme::shape::PREVIEW_TILE)
                .border_2()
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
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(theme::sizing::SWATCH_SAMPLE)
                        .rounded(theme::shape::FULL)
                        .bg(preset.seed_color())
                        .text_color(preset.swatch_foreground())
                        .when(selected, |sample| sample.child(IconName::Check)),
                )
                .on_click({
                    let weak = weak.clone();
                    move |_, window, cx| {
                        let _ = weak
                            .update(cx, |view, cx| view.select_theme_preset(preset, window, cx));
                    }
                }),
        );
    }

    div()
        .id("appearance-popup")
        .test_support()
        .w(theme::sizing::APPEARANCE_POPOVER_WIDTH)
        .p(theme::spacing::SM)
        // The popover host paints no surface of its own, so the popup body carries
        // the floating background, outline and corners.
        .rounded(theme::shape::APPEARANCE_PANEL)
        .border_1()
        .border_color(tokens.outline_variant)
        .bg(tokens.surface_container_high)
        .v_flex()
        .gap(theme::spacing::MD)
        .text_color(tokens.on_surface)
        .child(appearance_section(copy.heading.clone(), modes, tokens))
        .child(appearance_section(
            copy.color_heading.clone(),
            swatches,
            tokens,
        ))
}

fn appearance_section(
    heading: SharedString,
    body: impl IntoElement,
    tokens: MaterialTokens,
) -> Div {
    div()
        .v_flex()
        .gap(theme::spacing::SM)
        .child(
            div()
                .text_size(theme::typography::LABEL_SMALL.size)
                .line_height(theme::typography::LABEL_SMALL.line_height)
                .font_semibold()
                .text_color(tokens.primary)
                .child(heading),
        )
        .child(body)
}

impl AppView {
    pub(in crate::ui) fn select_appearance(
        &mut self,
        appearance: AppearancePreference,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.reject_persisted_mutation_while_closing(cx) {
            return;
        }
        if !self.saved.metadata_ready || self.saved.client_preferences.is_none() {
            self.appearance
                .pending_theme_overrides
                .record_appearance(appearance);
        }
        if self.saved.metadata.appearance == appearance {
            return;
        }

        self.saved.metadata.appearance = appearance;
        self.persist_and_apply_theme_preferences(window, cx);
    }

    pub(in crate::ui) fn select_theme_preset(
        &mut self,
        theme_preset: ThemePreset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.reject_persisted_mutation_while_closing(cx) {
            return;
        }
        if !self.saved.metadata_ready || self.saved.client_preferences.is_none() {
            self.appearance
                .pending_theme_overrides
                .record_theme_preset(theme_preset);
        }
        if self.saved.metadata.theme_preset == theme_preset {
            return;
        }

        self.saved.metadata.theme_preset = theme_preset;
        self.persist_and_apply_theme_preferences(window, cx);
    }

    pub(in crate::ui) fn persist_and_apply_theme_preferences(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.saved.metadata_ready
            && let Err(error) = self.schedule_client_preferences()
        {
            self.show_settings_save_error(error);
        }
        theme::apply_theme(
            self.saved.metadata.theme_preset,
            self.saved.metadata.appearance,
            window,
            cx,
        );
        window.refresh();
        cx.notify();
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::ui) struct PendingThemeOverrides {
    appearance: Option<AppearancePreference>,
    theme_preset: Option<ThemePreset>,
}

impl PendingThemeOverrides {
    pub(in crate::ui) fn record_appearance(&mut self, appearance: AppearancePreference) {
        self.appearance = Some(appearance);
    }

    pub(in crate::ui) fn record_theme_preset(&mut self, theme_preset: ThemePreset) {
        self.theme_preset = Some(theme_preset);
    }

    pub(in crate::ui) fn has_any(self) -> bool {
        self.appearance.is_some() || self.theme_preset.is_some()
    }

    pub(in crate::ui) fn merge_into(self, metadata: &mut UiStateV3) {
        if let Some(appearance) = self.appearance {
            metadata.appearance = appearance;
        }
        if let Some(theme_preset) = self.theme_preset {
            metadata.theme_preset = theme_preset;
        }
    }
}

/// Retained appearance state owned by this UI feature.
pub(in crate::ui) struct AppearanceState {
    pub(in crate::ui) pending_theme_overrides: PendingThemeOverrides,
    /// Whether the appearance popover is open.
    pub(in crate::ui) popover_open: bool,
}
