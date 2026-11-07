//! Thinking slot: labels, eligibility and captured actions are backend facts.
use gpui_kit::{IntoElement as _, div};

use super::super::{Context, SessionPanel, Window};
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
        let Some(control) = self
            .resource
            .read(cx)
            .settings()
            .and_then(|settings| settings.controls.thinking.as_ref())
        else {
            return div().into_any_element();
        };
        let enabled = control.enabled && self.settings_eligible(cx);
        let value = if control.value.is_empty() {
            self.text(MessageId::SessionThinkingUnavailable)
        } else {
            control.value.clone()
        };
        let label = self.locale.tr(
            MessageId::SessionThinkingSelect,
            &[("level", UiValue::Text(value.clone()))],
        );
        let detail = control.description.clone().unwrap_or_else(|| label.clone());
        let choices = super::choices(control, enabled);
        let selected = control
            .choices
            .iter()
            .find(|choice| choice.selected)
            .map(|choice| choice.action.clone());
        let empty = self.text(MessageId::SessionThinkingUnavailable);
        self.thinking_picker.update(cx, |picker, cx| {
            picker.sync(choices, selected, enabled, empty.into(), window, cx)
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
                !enabled,
                None,
                window,
                cx,
            )
        })
    }
}
