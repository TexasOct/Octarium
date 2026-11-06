//! Thinking-level trigger and level picker synchronization.
use gpui_kit::{IntoElement as _, div};
use octarium_api::commands::ThinkingChoice;

use super::{
    super::{Context, SessionPanel, Window},
    PickerValue, thinking_choice_available,
};
use crate::{
    i18n::message::{MessageId, UiValue},
    theme::MaterialTokens,
};

impl SessionPanel {
    pub(in crate::panel) fn render_thinking_control(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(settings) = self.resource.read(cx).settings() else {
            return div().into_any_element();
        };
        let level = settings
            .displayed()
            .and_then(|s| s.thinking.clone())
            .or_else(|| {
                self.resource
                    .read(cx)
                    .conversation()
                    .and_then(|conversation| conversation.current_thinking_level.clone())
                    .map(ThinkingChoice)
            });
        let advertised = |level: &ThinkingChoice| {
            settings.session_settings.as_ref().and_then(|facts| {
                facts
                    .thinking_choices
                    .iter()
                    .find(|choice| choice.value == level.0)
            })
        };
        let value = level
            .as_ref()
            .map(|level| {
                advertised(level)
                    .map_or_else(|| self.thinking_label(level), |choice| choice.label.clone())
            })
            .unwrap_or_else(|| self.text(MessageId::SessionThinkingUnavailable));
        let label = self.locale.tr(
            MessageId::SessionThinkingSelect,
            &[("level", UiValue::Text(value.clone()))],
        );
        let unsupported = settings
            .displayed()
            .and_then(|s| s.selected_model.as_ref())
            .is_some_and(|m| !m.reasoning)
            && settings.levels == [ThinkingChoice("off".into())];
        let disabled = !self.thinking_available(cx);
        let busy = settings.operation.is_some();
        let detail = if unsupported {
            format!(
                "{label}\n{}",
                self.text(MessageId::SessionThinkingUnsupported)
            )
        } else if busy {
            format!("{label}\n{}", self.text(MessageId::SessionSettingsBusy))
        } else if disabled {
            format!(
                "{label}\n{}",
                self.text(MessageId::SessionThinkingUnavailable)
            )
        } else {
            label.clone()
        };
        let choices: Vec<octarium_component::picker::PickerChoice<PickerValue<ThinkingChoice>>> =
            settings
                .levels
                .iter()
                .map(|candidate| {
                    let available = thinking_choice_available(settings, candidate);
                    let mut choice = octarium_component::picker::PickerChoice::new(
                        format!("session-thinking-option-{}", candidate.0),
                        PickerValue::new(candidate.clone(), settings),
                        advertised(candidate).map_or_else(
                            || self.thinking_label(candidate),
                            |choice| choice.label.clone(),
                        ),
                    );
                    if let Some(metadata) = advertised(candidate) {
                        choice.group = metadata.group.clone().map(Into::into);
                        choice.tooltip = metadata.description.clone().map(Into::into);
                    }
                    choice.checked = level.as_ref() == Some(candidate);
                    choice.disabled = !available;
                    choice
                })
                .collect();
        let empty: gpui_kit::SharedString = self.text(MessageId::SessionThinkingUnavailable).into();
        let selected = level.map(|value| PickerValue::new(value, settings));
        self.thinking_picker.update(cx, |picker, cx| {
            picker.sync(choices, selected, !disabled, empty, window, cx)
        });
        self.thinking_picker.update(cx, |picker, cx| {
            picker.element(
                &MaterialTokens::current(cx),
                label.into(),
                detail.into(),
                octarium_ui_composer::composer::setting_value_with_icon(
                    "session-thinking-value",
                    value,
                    "session-thinking-icon",
                    self.text(MessageId::SessionThinking),
                    gpui_kit::assets::IconName::BrainCircuit,
                    &MaterialTokens::current(cx),
                ),
                disabled,
                None,
                window,
                cx,
            )
        })
    }
}
