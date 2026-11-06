//! Retained model and thinking picker construction for the composer toolbar.
use gpui_kit::{Context, Entity, Window};
use octarium_api::commands::{ModelChoice, ThinkingChoice};

use super::{super::SessionPanel, PickerValue};
use crate::{i18n::message::MessageId, panel::locale::SessionLocale};

pub(in crate::panel) fn create_thinking_picker(
    window: &mut Window,
    cx: &mut Context<SessionPanel>,
) -> Entity<octarium_component::picker::Picker<PickerValue<ThinkingChoice>>> {
    {
        let weak = cx.weak_entity();
        let open_weak = weak.clone();
        octarium_component::picker::Picker::new(
            octarium_component::picker::PickerOptions {
                popup_id: "session-thinking-popover".into(),
                content_id: "session-thinking-menu".into(),
                focus_id: "session-thinking-trigger-focus".into(),
                trigger_id: "session-thinking-level".into(),
                search_placeholder: String::new().into(),
                empty: String::new().into(),
                searchable: false,
                max_width: Some(gpui_kit::rems(12.)),
                content_width: Some(gpui_kit::rems(11.)),
                fit_content: true,
            },
            std::rc::Rc::new(move |value: PickerValue<ThinkingChoice>, window, cx| {
                let _ = weak.update(cx, |panel, cx| {
                    panel.confirm_setting(
                        value.intent(octarium_api::commands::SettingsChange::Thinking),
                        window,
                        cx,
                    )
                });
            }),
            Some(std::rc::Rc::new(move |open, window, cx| {
                if !open {
                    return;
                }
                let open_weak = open_weak.clone();
                window.defer(cx, move |window, cx| {
                    let _ = open_weak.update(cx, |panel, cx| {
                        panel
                            .model_picker
                            .update(cx, |picker, cx| picker.close(window, cx));
                        panel
                            .options_picker
                            .update(cx, |picker, cx| picker.close(window, cx));
                    });
                });
            })),
            window,
            cx,
        )
    }
}

pub(in crate::panel) fn create_model_picker(
    locale: &SessionLocale,
    window: &mut Window,
    cx: &mut Context<SessionPanel>,
) -> Entity<octarium_component::picker::Picker<PickerValue<ModelChoice>>> {
    {
        let weak = cx.weak_entity();
        let open_weak = weak.clone();
        octarium_component::picker::Picker::new(
            octarium_component::picker::PickerOptions {
                popup_id: "session-model-popover".into(),
                content_id: "session-model-popup".into(),
                focus_id: "session-model-trigger-focus".into(),
                trigger_id: "session-model-context".into(),
                search_placeholder: locale.text(MessageId::SessionModelSearch).into(),
                empty: String::new().into(),
                searchable: true,
                max_width: Some(gpui_kit::rems(11.25)),
                content_width: None,
                fit_content: false,
            },
            std::rc::Rc::new(move |value: PickerValue<ModelChoice>, window, cx| {
                let _ = weak.update(cx, |panel, cx| {
                    panel.confirm_setting(
                        value.intent(octarium_api::commands::SettingsChange::Model),
                        window,
                        cx,
                    )
                });
            }),
            Some(std::rc::Rc::new(move |open, window, cx| {
                let open_weak = open_weak.clone();
                window.defer(cx, move |window, cx| {
                    let _ = open_weak
                        .update(cx, |panel, cx| panel.model_open_changed(open, window, cx));
                });
            })),
            window,
            cx,
        )
    }
}
