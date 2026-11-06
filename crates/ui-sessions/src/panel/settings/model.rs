//! Model trigger, catalog search and picker synchronization.
use gpui_kit::{IntoElement as _, ParentElement as _, Styled as _, div};

use super::{
    super::{Context, SessionPanel, Window},
    PickerValue,
};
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
        let Some(settings) = self.resource.read(cx).settings() else {
            return div().into_any_element();
        };
        if settings.session_settings_required && settings.confirmed_lease.is_none() {
            return self.render_settings_connection(cx);
        }
        // The toolbar names the model; provider/ID remain in the full name and
        // tooltip, and the retained picker still selects exact provider/ID pairs.
        let (value, detail) =
            if let Some(model) = settings.displayed().and_then(|s| s.selected_model.as_ref()) {
                (
                    model.name.clone(),
                    format!(
                        "{} / {} ({})",
                        model.identity.provider, model.name, model.identity.id
                    ),
                )
            } else if let Some(pair) = settings
                .displayed()
                .and_then(|s| s.model.as_ref())
                .or(settings.recorded_model.as_ref())
            {
                let name = settings
                    .models
                    .iter()
                    .find(|model| model.identity == *pair)
                    .map_or_else(|| pair.id.clone(), |model| model.name.clone());
                (
                    name.clone(),
                    format!("{} / {} ({})", pair.provider, name, pair.id),
                )
            } else {
                match self
                    .resource
                    .read(cx)
                    .conversation()
                    .map(|c| (&c.current_provider, &c.current_model))
                {
                    Some((Some(provider), Some(id))) => {
                        let name = settings
                            .models
                            .iter()
                            .find(|model| {
                                model.identity.provider == *provider && model.identity.id == *id
                            })
                            .map_or_else(|| id.clone(), |model| model.name.clone());
                        (name.clone(), format!("{provider} / {name} ({id})"))
                    }
                    _ => {
                        let unavailable = self.text(MessageId::SessionModelUnavailable);
                        (unavailable.clone(), unavailable)
                    }
                }
            };
        let label = self.locale.tr(
            MessageId::SessionModelSelect,
            &[("model", UiValue::Text(detail.clone()))],
        );
        let loading = settings.catalog_loading;
        let error = settings.catalog_error.clone();
        let enabled = self.model_available(cx);
        let selected = settings.displayed().and_then(|s| s.model.clone());
        let models = settings.models.clone();
        let empty: gpui_kit::SharedString = self
            .text(if models.is_empty() {
                MessageId::SessionModelsEmpty
            } else {
                MessageId::SessionModelsNoMatch
            })
            .into();
        let choices: Vec<
            octarium_component::picker::PickerChoice<PickerValue<octarium_api::commands::ModelChoice>>,
        > = models
            .iter()
            .map(|model| {
                let mut choice = octarium_component::picker::PickerChoice::new(
                    format!(
                        "session-model-option-{}-{}-{}",
                        model.identity.provider.len(),
                        model.identity.provider,
                        model.identity.id
                    ),
                    PickerValue::new(model.identity.clone(), settings),
                    model.name.clone(),
                );
                let advertised = settings.session_settings.as_ref().and_then(|facts| {
                    facts
                        .model_choices
                        .iter()
                        .find(|choice| choice.value == model.identity.id)
                });
                choice.detail = Some(
                    advertised
                        .and_then(|choice| choice.description.clone())
                        .unwrap_or_else(|| model.identity.id.clone())
                        .into(),
                );
                choice.aria_label = Some(
                    format!(
                        "{} / {} ({})",
                        model.identity.provider, model.name, model.identity.id
                    )
                    .into(),
                );
                choice.group = if settings.session_settings.is_some() {
                    advertised
                        .and_then(|choice| choice.group.clone())
                        .map(Into::into)
                } else {
                    Some(model.identity.provider.clone().into())
                };
                choice.checked = selected.as_ref() == Some(&model.identity);
                choice.disabled = !enabled;
                choice
            })
            .collect();
        let selected = selected.map(|value| PickerValue::new(value, settings));
        self.model_picker.update(cx, |picker, cx| {
            picker.sync(choices, selected, enabled, empty, window, cx)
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
