//! Retained picker for the live session's additional advertised settings.
use gpui_kit::{Context, Entity, IntoElement as _, Window, div};
use octarium_domain::session::settings::{SessionOptionChange, SessionOptionKind};

use super::{super::SessionPanel, PickerValue};
use crate::{i18n::message::MessageId, panel::locale::SessionLocale, theme::MaterialTokens};

type Value = PickerValue<SessionOptionChange>;

pub(in crate::panel) fn create_options_picker(
    locale: &SessionLocale,
    window: &mut Window,
    cx: &mut Context<SessionPanel>,
) -> Entity<octarium_component::picker::Picker<Value>> {
    let weak = cx.weak_entity();
    let open_weak = weak.clone();
    octarium_component::picker::Picker::new(
        octarium_component::picker::PickerOptions {
            popup_id: "session-options-popover".into(),
            content_id: "session-options-menu".into(),
            focus_id: "session-options-trigger-focus".into(),
            trigger_id: "session-options-trigger".into(),
            search_placeholder: locale.text(MessageId::SessionSettingsOptionsSearch).into(),
            empty: String::new().into(),
            searchable: true,
            max_width: Some(gpui_kit::rems(12.)),
            content_width: None,
            fit_content: false,
        },
        std::rc::Rc::new(move |value: Value, window, cx| {
            let _ = weak.update(cx, |panel, cx| {
                panel.request_option_confirmation(
                    value.intent(octarium_api::commands::SettingsChange::Option),
                    window,
                    cx,
                )
            });
        }),
        Some(std::rc::Rc::new(move |open, window, cx| {
            if !open {
                return;
            }
            let weak = open_weak.clone();
            window.defer(cx, move |window, cx| {
                let _ = weak.update(cx, |panel, cx| {
                    panel
                        .model_picker
                        .update(cx, |picker, cx| picker.close(window, cx));
                    panel.close_thinking_popup(window, cx);
                });
            });
        })),
        window,
        cx,
    )
}

impl SessionPanel {
    pub(in crate::panel) fn render_options_control(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(settings) = self.resource.read(cx).settings() else {
            return div().into_any_element();
        };
        let Some(facts) = settings
            .session_settings
            .as_ref()
            .filter(|facts| !facts.options.is_empty())
        else {
            return div().into_any_element();
        };
        let enabled = self.pending_settings.is_none()
            && self.settings_eligible(cx)
            && settings.confirmed_lease.is_some();
        let choices = facts
            .options
            .iter()
            .flat_map(|option| {
                let duplicate_label = facts
                    .options
                    .iter()
                    .filter(|other| other.label == option.label)
                    .count()
                    > 1;
                let group = if duplicate_label {
                    format!("{} ({})", option.label, option.id)
                } else {
                    option.label.clone()
                };
                option.choices.iter().map(move |candidate| {
                    let label = if option.kind == SessionOptionKind::Boolean {
                        self.text(if candidate.value == "true" {
                            MessageId::SessionSettingsOn
                        } else {
                            MessageId::SessionSettingsOff
                        })
                    } else {
                        candidate.label.clone()
                    };
                    let mut row = octarium_component::picker::PickerChoice::new(
                        format!(
                            "session-option-{}-{}-{}",
                            option.id.len(),
                            option.id,
                            candidate.value
                        ),
                        PickerValue::new(
                            SessionOptionChange::new(&option.id, &candidate.value),
                            settings,
                        ),
                        label.clone(),
                    );
                    row.aria_label = Some(format!("{}: {label}", option.label).into());
                    row.group = Some(
                        match &candidate.group {
                            Some(subgroup) => format!("{group} / {subgroup}"),
                            None => group.clone(),
                        }
                        .into(),
                    );
                    row.detail = candidate
                        .description
                        .clone()
                        .or_else(|| option.description.clone())
                        .map(Into::into);
                    row.checked = candidate.value == option.current;
                    row.disabled = !enabled;
                    row
                })
            })
            .collect();
        let label = self.text(MessageId::SessionSettingsOptions);
        self.options_picker.update(cx, |picker, cx| {
            picker.sync(choices, None, enabled, String::new().into(), window, cx);
            picker.element(
                &MaterialTokens::current(cx),
                label.clone().into(),
                label.clone().into(),
                octarium_ui_composer::composer::setting_value("session-options-value", label),
                false,
                None,
                window,
                cx,
            )
        })
    }
}
