//! Retained picker for the live session's additional advertised settings.
use gpui_kit::{Context, Entity, IntoElement as _, Window, div};
use octarium_api::snapshots::SettingAction;

use super::super::SessionPanel;
use crate::{i18n::message::MessageId, panel::locale::SessionLocale, theme::MaterialTokens};

type Value = SettingAction;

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
                if let SettingAction::Settings(intent) = value {
                    panel.request_option_confirmation(intent, window, cx);
                }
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
        let Some(control) = settings.controls.options.as_ref() else {
            return div().into_any_element();
        };
        let enabled =
            self.pending_settings.is_none() && self.settings_eligible(cx) && control.enabled;
        let choices = super::choices(control, enabled);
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
