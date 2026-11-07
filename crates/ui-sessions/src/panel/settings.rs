//! Composer slots consume the backend presentation inventory. UI eligibility
//! adds only local lifecycle/focus/pending guards, never adapter policy.
use gpui_kit::{App, Context, Focusable as _, Window};
use octarium_api::{
    commands::SettingsIntent,
    snapshots::{SettingAction, SettingControl},
};

use super::{MessageId, SessionPanel, notices::SessionNotice};

mod agent;
mod confirmation;
mod connection;
mod context_usage;
mod model;
mod options;
mod picker;
mod thinking;
pub(in crate::panel) mod toolbar;

pub(super) use agent::create_agent_picker;
pub(super) use confirmation::PendingSettings;
pub(super) use options::create_options_picker;
pub(super) use picker::{create_model_picker, create_thinking_picker};

fn choices(
    control: &SettingControl,
    enabled: bool,
) -> Vec<octarium_component::picker::PickerChoice<SettingAction>> {
    control
        .choices
        .iter()
        .map(|choice| {
            let mut row = octarium_component::picker::PickerChoice::new(
                &choice.id,
                choice.action.clone(),
                &choice.label,
            );
            row.detail = choice.description.clone().map(Into::into);
            row.tooltip = choice.tooltip.clone().map(Into::into);
            row.aria_label = choice.aria_label.clone().map(Into::into);
            row.group = choice.group.clone().map(Into::into);
            row.checked = choice.selected;
            row.disabled = !enabled || !choice.enabled;
            row
        })
        .collect()
}

impl SessionPanel {
    pub(super) fn close_thinking_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.thinking_picker
            .update(cx, |picker, cx| picker.close(window, cx));
    }
    pub(super) fn model_open_changed(
        &mut self,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_thinking_popup(window, cx);
        self.options_picker
            .update(cx, |picker, cx| picker.close(window, cx));
        if open
            && let Some(intent) = self
                .resource
                .read(cx)
                .settings()
                .and_then(|settings| settings.controls.refresh.clone())
        {
            self.send_setting_intent(intent, cx);
        }
    }
    fn settings_eligible(&self, cx: &App) -> bool {
        let resource = self.resource.read(cx);
        matches!(
            resource.close_phase(),
            super::super::resource::ClosePhase::Open
        ) && !resource.transition_prepared()
    }
    fn offered_setting(&self, intent: &SettingsIntent, cx: &App) -> bool {
        self.settings_eligible(cx)
            && self.resource.read(cx).settings().is_some_and(|settings| {
                [
                    &settings.controls.model,
                    &settings.controls.thinking,
                    &settings.controls.options,
                ]
                .into_iter()
                .flatten()
                .any(|control| {
                    control.enabled
                        && control.choices.iter().any(|choice| {
                            choice.enabled
                                && choice.action == SettingAction::Settings(intent.clone())
                        })
                })
            })
    }
    fn send_setting_intent(&self, intent: SettingsIntent, cx: &mut App) {
        if let Some(sink) = self.settings_sink.clone() {
            sink(&self.session_id, intent, cx);
        }
    }
    pub(super) fn retry_model_discovery(&mut self, cx: &mut App) {
        if let Some(intent) = self.resource.read(cx).settings().and_then(|settings| {
            settings
                .controls
                .retry
                .as_ref()
                .and_then(|control| match &control.action {
                    SettingAction::Settings(intent) if control.enabled => Some(intent.clone()),
                    _ => None,
                })
                .or_else(|| settings.controls.refresh.clone())
        }) {
            self.send_setting_intent(intent, cx);
        }
    }
    pub(super) fn confirm_setting(
        &mut self,
        intent: SettingsIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.offered_setting(&intent, cx) {
            self.send_setting_intent(intent, cx);
        } else {
            self.set_notice(
                Some(SessionNotice::warning(
                    crate::i18n::message::UiText::message(MessageId::SessionSettingsBusy),
                )),
                cx,
            );
        }
        self.composer_state
            .composer
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
