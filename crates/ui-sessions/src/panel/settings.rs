use gpui_kit::{App, Context, Focusable as _, Window};
use minipi_api::{
    ErrorCode,
    commands::{SettingsIntent, ThinkingChoice},
    snapshots::SettingsSnapshot,
};

use super::{MessageId, SessionPanel, notices::SessionNotice};
fn uncertain(settings: &SettingsSnapshot) -> bool {
    settings.failure.as_ref().is_some_and(|failure| {
        matches!(
            failure.code,
            ErrorCode::SynchronizationFailed | ErrorCode::UnknownOutcome
        )
    })
}

/// Protocol level names are product vocabulary, shared by every UI locale.
fn known_thinking_label(level: &ThinkingChoice) -> Option<&'static str> {
    minipi_ui_composer::composer::thinking_label(&level.0)
}

mod agent;
/// Compact token counts for the context tooltip: `999`, `81.6K`, `801K`,
/// `1.2M`. Larger counts keep three significant digits so a window and its
/// usage stay comparable at a glance.
mod context_usage;
mod model;
mod picker;
mod thinking;

pub(super) use agent::create_agent_picker;
pub(super) use picker::{create_model_picker, create_thinking_picker};

impl SessionPanel {
    pub(super) fn close_thinking_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.thinking_picker
            .update(cx, |picker, cx| picker.close(window, cx));
    }
    /// Picker opened or closed from the trigger/popover. Opening also closes
    /// the thinking menu and refreshes the catalog; the picker owns query and
    /// trigger focus on close.
    pub(super) fn model_open_changed(
        &mut self,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_thinking_popup(window, cx);
        if open {
            self.send_setting_intent(SettingsIntent::Refresh, cx);
        }
    }
    fn settings_eligible(&self, cx: &App) -> bool {
        let r = self.resource.read(cx);
        matches!(r.close_phase(), super::super::resource::ClosePhase::Open)
            && !r.transition_prepared()
            && r.settings().is_some_and(|settings| {
                settings.operation.is_none() && !settings.catalog_loading && !uncertain(settings)
            })
    }
    fn thinking_available(&self, cx: &App) -> bool {
        let Some(settings) = self.resource.read(cx).settings() else {
            return false;
        };
        self.settings_eligible(cx)
            && settings
                .levels
                .iter()
                .any(|level| known_thinking_label(level).is_some())
            && settings.levels_model.as_ref().is_some_and(|pair| {
                settings
                    .displayed()
                    .and_then(|s| s.model.as_ref())
                    .is_some_and(|m| {
                        pair.provider == m.provider
                            && pair.id == m.id
                            && (settings
                                .displayed()
                                .and_then(|selection| selection.selected_model.as_ref())
                                .is_some_and(|model| model.reasoning)
                                || settings.levels != [ThinkingChoice("off".into())])
                    })
            })
    }
    pub(super) fn thinking_label(&self, level: &ThinkingChoice) -> String {
        known_thinking_label(level).map_or_else(
            || {
                format!(
                    "{}: {}",
                    self.text(MessageId::SessionThinkingUnknown),
                    level.0
                )
            },
            str::to_owned,
        )
    }
    fn send_setting_intent(&self, intent: SettingsIntent, cx: &mut App) {
        if let Some(sink) = self.settings_sink.clone() {
            sink(&self.session_id, intent, cx);
        }
    }
    pub(super) fn retry_model_discovery(&mut self, cx: &mut App) {
        self.send_setting_intent(SettingsIntent::Refresh, cx);
    }
    pub(super) fn confirm_setting(
        &mut self,
        intent: SettingsIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let eligible =
            match &intent {
                SettingsIntent::Thinking(level) => {
                    self.thinking_available(cx)
                        && known_thinking_label(level).is_some()
                        && self
                            .resource
                            .read(cx)
                            .settings()
                            .is_some_and(|settings| settings.levels.contains(level))
                }
                SettingsIntent::Model(pair) => {
                    self.settings_eligible(cx)
                        && self.resource.read(cx).settings().is_some_and(|settings| {
                            settings.models.iter().any(|m| m.identity == *pair)
                        })
                }
                _ => self.settings_eligible(cx),
            };
        if eligible {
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
