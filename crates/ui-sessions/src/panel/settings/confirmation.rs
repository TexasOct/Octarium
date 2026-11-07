//! Session-only settings require an explicit decision before changing agent
//! policy. Treat every additional option alike; untrusted labels cannot tell us
//! whether a choice broadens permissions. Keep the original authority until Apply.
use gpui_kit::{
    Context, Focusable as _, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    component::StyledExt as _, div, prelude::FluentBuilder as _,
};
use octarium_api::commands::{SettingsChange, SettingsIntent};

use super::super::SessionPanel;
use crate::{
    i18n::message::{MessageId, UiValue},
    theme::{self, MaterialTokens},
};

pub(in crate::panel) struct PendingSettings {
    intent: SettingsIntent,
    label: String,
    value: String,
    description: Option<String>,
}

impl SessionPanel {
    pub(in crate::panel) fn request_option_confirmation(
        &mut self,
        intent: SettingsIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending_settings.is_some() || !self.settings_eligible(cx) {
            return;
        }
        if !matches!(
            &intent,
            SettingsIntent::Fenced {
                change: SettingsChange::Option(_),
                ..
            }
        ) || !self.offered_setting(&intent, cx)
        {
            return;
        }
        let Some(choice) = self
            .resource
            .read(cx)
            .settings()
            .and_then(|settings| settings.controls.options.as_ref())
            .and_then(|control| {
                control.choices.iter().find(|choice| {
                    choice.action
                        == octarium_api::snapshots::SettingAction::Settings(intent.clone())
                })
            })
        else {
            return;
        };
        self.pending_settings = Some(PendingSettings {
            label: choice.group.clone().unwrap_or_default(),
            value: choice.label.clone(),
            description: choice.description.clone(),
            intent,
        });
        // Picker close restores its trigger first. Then focus the safe action;
        // Enter/Space on that stock Button cancels, never silently applies.
        let weak = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let _ = weak.update(cx, |panel, cx| {
                if panel.pending_settings.is_some() {
                    panel.settings_cancel_focus.focus(window, cx);
                }
            });
        });
        cx.notify();
    }

    pub(in crate::panel) fn cancel_pending_settings(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending_settings.take().is_none() {
            return;
        }
        self.composer_state
            .composer
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx);
        cx.notify();
    }

    pub(in crate::panel) fn prune_pending_settings(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self
            .pending_settings
            .as_ref()
            .is_none_or(|pending| self.offered_setting(&pending.intent, cx));
        if !current {
            self.cancel_pending_settings(window, cx);
        }
    }

    pub(in crate::panel) fn render_settings_confirmation(
        &self,
        tokens: &MaterialTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let pending = self.pending_settings.as_ref()?;
        let summary = self.locale.tr(
            MessageId::SessionSettingsConfirmChange,
            &[
                ("setting", UiValue::Text(pending.label.clone())),
                ("value", UiValue::Text(pending.value.clone())),
            ],
        );
        Some(
            div()
                .id("session-settings-confirmation")
                .test_support()
                .v_flex()
                .flex_shrink_0()
                .min_h_0()
                .max_h(super::super::layout::COMPOSER_MAX_HEIGHT)
                .overflow_y_scroll()
                .mx(theme::spacing::LG)
                .mb(theme::spacing::SM)
                .p(theme::spacing::MD)
                .gap(theme::spacing::SM)
                .border_1()
                .border_color(tokens.outline_variant)
                .rounded(theme::shape::CONTROL)
                .bg(tokens.surface_container_low)
                .on_key_down(
                    cx.listener(|panel, event: &gpui_kit::KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            panel.cancel_pending_settings(window, cx);
                            cx.stop_propagation();
                            window.prevent_default();
                        }
                    }),
                )
                .child(
                    div()
                        .text_size(theme::typography::BODY_SMALL.size)
                        .child(summary),
                )
                .when_some(pending.description.clone(), |card, text| {
                    card.child(
                        div()
                            .text_size(theme::typography::BODY_SMALL.size)
                            .text_color(tokens.on_surface_variant)
                            .child(text),
                    )
                })
                .child(
                    div()
                        .text_size(theme::typography::BODY_SMALL.size)
                        .text_color(tokens.on_surface_variant)
                        .child(self.text(MessageId::SessionSettingsSessionScope)),
                )
                .child(
                    div()
                        .h_flex()
                        .flex_wrap()
                        .gap(theme::spacing::XS)
                        .child(
                            octarium_component::controls::action("session-settings-cancel")
                                .outline()
                                .compact()
                                .label(self.text(MessageId::SessionCancel))
                                .track_focus(&self.settings_cancel_focus)
                                .on_click(cx.listener(Self::cancel_settings_click)),
                        )
                        .child(
                            octarium_component::controls::action("session-settings-apply")
                                .outline()
                                .compact()
                                .label(self.text(MessageId::SessionSettingsApply))
                                .on_click(cx.listener(|panel, _, window, cx| {
                                    if let Some(pending) = panel.pending_settings.take() {
                                        panel.confirm_setting(pending.intent, window, cx);
                                    }
                                })),
                        ),
                )
                .into_any_element(),
        )
    }

    fn cancel_settings_click(
        &mut self,
        _: &gpui_kit::ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_pending_settings(window, cx);
    }
}
