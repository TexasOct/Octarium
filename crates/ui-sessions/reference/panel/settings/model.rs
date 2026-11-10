//! Model slot: presentation and exact actions come from the backend inventory.
use gpui_kit::{IntoElement as _, ParentElement as _, Styled as _, div};

use super::super::{Context, SessionPanel, Window};
use crate::{
    i18n::message::{MessageId, UiValue},
    theme::{self, MaterialTokens},
};

impl SessionPanel {
    pub(in crate::panel) fn render_model_control(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(control) = self
            .resource
            .read(cx)
            .settings()
            .and_then(|settings| settings.controls.model.as_ref())
        else {
            return div().into_any_element();
        };
        let enabled = control.enabled && self.settings_eligible(cx);
        let value = if control.value.is_empty() {
            self.text(MessageId::SessionModelUnavailable)
        } else {
            control.value.clone()
        };
        let detail = control.description.clone().unwrap_or_else(|| value.clone());
        let label = self.locale.tr(
            MessageId::SessionModelSelect,
            &[("model", UiValue::Text(detail.clone()))],
        );
        let empty = self.text(if control.choices.is_empty() {
            MessageId::SessionModelsEmpty
        } else {
            MessageId::SessionModelsNoMatch
        });
        let choices = super::choices(control, enabled);
        let selected = control
            .choices
            .iter()
            .find(|choice| choice.selected)
            .map(|choice| choice.action.clone());
        let loading = control.loading;
        let error = control.error.clone();
        self.model_picker.update(cx, |picker, cx| {
            picker.sync(choices, selected, enabled, empty.into(), window, cx)
        });
        let status: Option<octarium_component::picker::PickerStatus> = if loading {
            let text = self.text(MessageId::SessionSettingsLoading);
            Some(std::rc::Rc::new(move |_, _| {
                div()
                    .px(theme::spacing::MD)
                    .py(theme::spacing::SM)
                    .child(text.clone())
                    .into_any_element()
            }))
        } else if let Some(error) = error {
            let weak = cx.weak_entity();
            let retry = self.text(MessageId::SessionSettingsRetry);
            Some(std::rc::Rc::new(move |_, cx| {
                let weak = weak.clone();
                div()
                    .px(theme::spacing::MD)
                    .py(theme::spacing::SM)
                    .text_color(MaterialTokens::current(cx).error)
                    .child(error.clone())
                    .child(
                        octarium_component::controls::button("session-model-retry")
                            .label(retry.clone())
                            .on_click(move |_, _, cx| {
                                let _ =
                                    weak.update(cx, |panel, cx| panel.retry_model_discovery(cx));
                            }),
                    )
                    .into_any_element()
            }))
        } else {
            None
        };
        self.model_picker.update(cx, |picker, cx| {
            picker.element(
                &MaterialTokens::current(cx),
                label.into(),
                detail.into(),
                octarium_ui_composer::composer::setting_value("session-model-value", value),
                false,
                status,
                window,
                cx,
            )
        })
    }
}
