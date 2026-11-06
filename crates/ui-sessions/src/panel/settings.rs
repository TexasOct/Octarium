use gpui_kit::{App, Context, Focusable as _, Window};
use octarium_api::{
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
    octarium_ui_composer::composer::thinking_label(&level.0)
}

/// Opaque levels are actionable only when this live session advertises them.
fn thinking_choice_available(settings: &SettingsSnapshot, level: &ThinkingChoice) -> bool {
    settings.levels.contains(level)
        && settings.session_settings.as_ref().map_or_else(
            || known_thinking_label(level).is_some(),
            |facts| facts.thinking_available && settings.confirmed_lease.is_some(),
        )
}

mod agent;
mod connection;
pub(in crate::panel) mod toolbar;

/// Visibility is capability evidence, not temporary mutation eligibility.
/// Live session facts supersede static profile support; old recorded values
/// never manufacture a control for an unsupported agent.
#[derive(Default)]
pub(in crate::panel) struct SettingsControls {
    pub(in crate::panel) connect: bool,
    pub(in crate::panel) model: bool,
    pub(in crate::panel) thinking: bool,
    pub(in crate::panel) options: bool,
    pub(in crate::panel) retry: bool,
}
pub(in crate::panel) fn settings_controls(
    settings: &SettingsSnapshot,
    capabilities: Option<octarium_api::snapshots::InputCapabilities>,
) -> SettingsControls {
    if settings.session_settings_required && settings.confirmed_lease.is_none() {
        return SettingsControls {
            connect: true,
            ..Default::default()
        };
    }
    if let Some(facts) = &settings.session_settings {
        return SettingsControls {
            model: facts.model_available,
            thinking: facts.thinking_available,
            options: !facts.options.is_empty(),
            retry: settings.session_settings_required && settings.failure.is_some(),
            ..Default::default()
        };
    }
    let capabilities = capabilities.unwrap_or_default();
    let off_only = settings.levels == [ThinkingChoice("off".into())]
        && settings
            .displayed()
            .and_then(|selection| selection.selected_model.as_ref())
            .is_some_and(|model| !model.reasoning);
    SettingsControls {
        model: capabilities.model_switch,
        thinking: capabilities.thinking_levels && !off_only,
        ..Default::default()
    }
}

/// Value and authority are captured together when a picker inventory is synced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PickerValue<T> {
    value: T,
    fence: Option<octarium_api::commands::SessionSettingsFence>,
}
impl<T> PickerValue<T> {
    fn new(value: T, settings: &SettingsSnapshot) -> Self {
        Self {
            value,
            fence: settings.session_settings.as_ref().and_then(|facts| {
                settings.confirmed_lease.clone().map(|lease| {
                    octarium_api::commands::SessionSettingsFence::new(lease, facts.revision)
                })
            }),
        }
    }
    fn intent(
        self,
        change: impl FnOnce(T) -> octarium_api::commands::SettingsChange,
    ) -> SettingsIntent {
        let change = change(self.value);
        match self.fence {
            Some(fence) => SettingsIntent::Fenced { fence, change },
            None => match change {
                octarium_api::commands::SettingsChange::Model(value) => SettingsIntent::Model(value),
                octarium_api::commands::SettingsChange::Thinking(value) => {
                    SettingsIntent::Thinking(value)
                }
                octarium_api::commands::SettingsChange::Option(value) => {
                    SettingsIntent::Option(value)
                }
            },
        }
    }
}
mod confirmation;
/// Compact token counts for the context tooltip: `999`, `81.6K`, `801K`,
/// `1.2M`. Larger counts keep three significant digits so a window and its
/// usage stay comparable at a glance.
mod context_usage;
mod model;
mod options;
mod picker;
mod thinking;

pub(super) use agent::create_agent_picker;
pub(super) use confirmation::PendingSettings;
pub(super) use options::create_options_picker;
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
        self.options_picker
            .update(cx, |picker, cx| picker.close(window, cx));
        if open
            && self
                .resource
                .read(cx)
                .settings()
                .is_none_or(|settings| !settings.session_settings_required)
        {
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
    fn model_available(&self, cx: &App) -> bool {
        self.settings_eligible(cx)
            && self.resource.read(cx).settings().is_some_and(|settings| {
                settings
                    .session_settings
                    .as_ref()
                    .map_or(!settings.session_settings_required, |facts| {
                        facts.model_available && settings.confirmed_lease.is_some()
                    })
            })
    }
    fn thinking_available(&self, cx: &App) -> bool {
        let Some(settings) = self.resource.read(cx).settings() else {
            return false;
        };
        if let Some(facts) = &settings.session_settings {
            return self.settings_eligible(cx)
                && settings.confirmed_lease.is_some()
                && facts.thinking_available
                && !settings.levels.is_empty();
        }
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
        let eligible = match &intent {
            SettingsIntent::Fenced { fence, change } => {
                self.resource.read(cx).settings().is_some_and(|settings| {
                    settings.confirmed_lease.as_ref() == Some(&fence.lease)
                        && settings
                            .session_settings
                            .as_ref()
                            .is_some_and(|facts| facts.revision == fence.revision)
                        && match change {
                            octarium_api::commands::SettingsChange::Model(pair) => {
                                self.model_available(cx)
                                    && settings.models.iter().any(|model| model.identity == *pair)
                            }
                            octarium_api::commands::SettingsChange::Thinking(level) => {
                                self.thinking_available(cx)
                                    && thinking_choice_available(settings, level)
                            }
                            octarium_api::commands::SettingsChange::Option(change) => {
                                self.settings_eligible(cx)
                                    && settings.session_settings.as_ref().is_some_and(|facts| {
                                        facts.options.iter().any(|option| {
                                            option.id == change.id && option.accepts(&change.value)
                                        })
                                    })
                            }
                        }
                })
            }
            SettingsIntent::Option(_) => false,
            SettingsIntent::Thinking(level) => {
                self.thinking_available(cx)
                    && self
                        .resource
                        .read(cx)
                        .settings()
                        .is_some_and(|settings| thinking_choice_available(settings, level))
            }
            SettingsIntent::Model(pair) => {
                self.model_available(cx)
                    && self
                        .resource
                        .read(cx)
                        .settings()
                        .is_some_and(|settings| settings.models.iter().any(|m| m.identity == *pair))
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
