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
        let SettingsIntent::Fenced {
            fence,
            change: SettingsChange::Option(change),
        } = &intent
        else {
            return;
        };
        let resource = self.resource.read(cx);
        let Some(settings) = resource.settings() else {
            return;
        };
        if settings.confirmed_lease.as_ref() != Some(&fence.lease) {
            return;
        }
        let Some(facts) = settings
            .session_settings
            .as_ref()
            .filter(|facts| facts.revision == fence.revision)
        else {
            return;
        };
        let Some(option) = facts.options.iter().find(|option| option.id == change.id) else {
            return;
        };
        let Some(choice) = option
            .choices
            .iter()
            .find(|choice| choice.value == change.value)
        else {
            return;
        };
        let value = if option.kind == octarium_domain::session::settings::SessionOptionKind::Boolean {
            self.text(if choice.value == "true" {
                MessageId::SessionSettingsOn
            } else {
                MessageId::SessionSettingsOff
            })
        } else {
            choice.label.clone()
        };
        self.pending_settings = Some(PendingSettings {
            label: option.label.clone(),
            value,
            description: choice
                .description
                .clone()
                .or_else(|| option.description.clone()),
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
        let current = self.pending_settings.as_ref().is_none_or(|pending| {
            let SettingsIntent::Fenced { fence, .. } = &pending.intent else {
                return false;
            };
            self.settings_eligible(cx)
                && self.resource.read(cx).settings().is_some_and(|settings| {
                    settings.confirmed_lease.as_ref() == Some(&fence.lease)
                        && settings
                            .session_settings
                            .as_ref()
                            .is_some_and(|facts| facts.revision == fence.revision)
                })
        });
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
