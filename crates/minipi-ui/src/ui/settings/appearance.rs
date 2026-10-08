//! Appearance settings panel rendering.

use crate::i18n::{
    I18n,
    message::{MessageId, UiValue},
};
use crate::persistence::UiStateV3;
use crate::theme::{self, AppearancePreference, MaterialTokens, ThemePreset, ThemePresetExt};
use crate::ui::app::AppView;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::{IconName, Selectable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Context, Div, ParentElement as _, Styled as _, Window, div};

impl AppView {
    pub(in crate::ui) fn render_appearance_panel(&mut self, cx: &mut Context<Self>) -> Div {
        let tokens = MaterialTokens::current(cx);
        let locale = self.locale.resolved_locale();
        let mut i18n = I18n::new(locale);
        let mut modes = div().h_flex().gap(theme::spacing::XS);
        for appearance in [
            AppearancePreference::Light,
            AppearancePreference::Dark,
            AppearancePreference::System,
        ] {
            let selected = self.saved.metadata.appearance == appearance;
            let label_id = match appearance {
                AppearancePreference::Light => MessageId::AppearanceLight,
                AppearancePreference::Dark => MessageId::AppearanceDark,
                AppearancePreference::System => MessageId::AppearanceSystem,
            };
            let label = i18n.tr(label_id, &[]);
            let stable_name = appearance.label().to_owned();
            let accessibility = i18n.tr(
                MessageId::AppearanceModeAccessibility,
                &[("name", UiValue::Text(stable_name))],
            );
            let preview = match appearance {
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
            let tile = Button::new(format!(
                "appearance-mode-{}",
                match appearance {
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
            .accessibility_label(accessibility)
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
                            .child(label),
                    ),
            )
            .on_click(cx.listener(move |view, _, window, cx| {
                view.select_appearance(appearance, window, cx);
            }));
            modes = modes.child(tile);
        }

        let mut swatches = div().flex().flex_wrap().gap(theme::spacing::XS);
        for preset in ThemePreset::ALL {
            let selected = self.saved.metadata.theme_preset == preset;
            let preset_label_id = match preset {
                ThemePreset::Teal => MessageId::ThemePresetTeal,
                ThemePreset::Cyan => MessageId::ThemePresetCyan,
                ThemePreset::Blue => MessageId::ThemePresetBlue,
                ThemePreset::Indigo => MessageId::ThemePresetIndigo,
                ThemePreset::Violet => MessageId::ThemePresetViolet,
                ThemePreset::Rose => MessageId::ThemePresetRose,
                ThemePreset::Amber => MessageId::ThemePresetAmber,
                ThemePreset::Green => MessageId::ThemePresetGreen,
            };
            let preset_label = i18n.tr(preset_label_id, &[]);
            let accessibility = i18n.tr(
                MessageId::AppearanceThemePresetAccessibility,
                &[("name", UiValue::Text(preset.label().to_owned()))],
            );
            let seed = preset.seed_color();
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
                    .accessibility_label(accessibility)
                    .tooltip(preset_label)
                    .selected(selected)
                    .toggled(selected)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(theme::sizing::SWATCH_SAMPLE)
                            .rounded(theme::shape::FULL)
                            .bg(seed)
                            .text_color(preset.swatch_foreground())
                            .when(selected, |sample| sample.child(IconName::Check)),
                    )
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.select_theme_preset(preset, window, cx);
                    })),
            );
        }

        div()
            .v_flex()
            .gap(theme::spacing::MD)
            .p(theme::spacing::SM)
            .rounded(theme::shape::APPEARANCE_PANEL)
            .border_1()
            .border_color(tokens.outline_variant)
            .bg(tokens.surface_container_high)
            .text_color(tokens.on_surface)
            .child(
                div()
                    .v_flex()
                    .gap(theme::spacing::SM)
                    .child(
                        div()
                            .text_size(theme::typography::LABEL_SMALL.size)
                            .line_height(theme::typography::LABEL_SMALL.line_height)
                            .font_semibold()
                            .text_color(tokens.primary)
                            .child(i18n.tr(MessageId::AppearanceHeading, &[])),
                    )
                    .child(modes),
            )
            .child(
                div()
                    .v_flex()
                    .gap(theme::spacing::SM)
                    .child(
                        div()
                            .text_size(theme::typography::LABEL_SMALL.size)
                            .line_height(theme::typography::LABEL_SMALL.line_height)
                            .font_semibold()
                            .text_color(tokens.primary)
                            .child(i18n.tr(MessageId::AppearanceColorHeading, &[])),
                    )
                    .child(swatches),
            )
    }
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
        if !self.saved.metadata_ready {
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
        if !self.saved.metadata_ready {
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
        if self.saved.metadata_ready {
            self.locale.save_error = self.schedule_snapshot().err();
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
    pub(in crate::ui) appearance_panel_open: bool,
}
