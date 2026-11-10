//! Agent selection opens a distinct session; it never rebinds the source.
use std::rc::Rc;

use gpui_kit::{Context, Entity, IntoElement as _, Window, div};
use octarium_api::snapshots::SettingAction;
use octarium_component::picker::{Picker, PickerOptions};

use super::super::SessionPanel;
use crate::{i18n::message::MessageId, theme::MaterialTokens};

pub(in crate::panel) fn create_agent_picker(
    window: &mut Window,
    cx: &mut Context<SessionPanel>,
) -> Entity<Picker<SettingAction>> {
    let weak = cx.weak_entity();
    Picker::new(
        PickerOptions {
            popup_id: "session-agent-popover".into(),
            content_id: "session-agent-popup".into(),
            focus_id: "session-agent-trigger-focus".into(),
            trigger_id: "session-agent".into(),
            search_placeholder: String::new().into(),
            empty: String::new().into(),
            searchable: false,
            max_width: Some(gpui_kit::rems(18.)),
            content_width: None,
            fit_content: true,
        },
        Rc::new(move |agent, window, cx| {
            let _ = weak.update(cx, |panel, cx| panel.choose_agent(agent, window, cx));
        }),
        None,
        window,
        cx,
    )
}

impl SessionPanel {
    pub fn set_new_agent_session_sink(&mut self, sink: super::super::NewAgentSessionSink) {
        self.new_agent_session_sink = Some(sink);
    }

    pub(in crate::panel) fn render_agent_control(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(settings) = self.resource.read(cx).settings() else {
            return div().into_any_element();
        };
        let Some(control) = settings.controls.agent.as_ref() else {
            return div().into_any_element();
        };
        let selected = control
            .choices
            .iter()
            .find(|choice| choice.selected)
            .map(|choice| choice.action.clone());
        let value = control.value.clone();
        let enabled = control.enabled
            && self.new_agent_session_sink.is_some()
            && !self.agent_change_pending
            && !self.resource.read(cx).transition_prepared()
            && matches!(
                self.resource.read(cx).close_phase(),
                crate::resource::ClosePhase::Open
            );
        let choices = super::choices(control, enabled);
        self.agent_picker.update(cx, |picker, cx| {
            picker.sync(choices, selected, enabled, String::new().into(), window, cx);
            picker.element(
                &MaterialTokens::current(cx),
                self.text(MessageId::SessionAgentSelect).into(),
                self.text(MessageId::SessionAgentNewSession).into(),
                octarium_ui_composer::composer::setting_value("session-agent-value", value),
                !enabled,
                None,
                window,
                cx,
            )
        })
    }

    fn choose_agent(&mut self, action: SettingAction, window: &mut Window, cx: &mut Context<Self>) {
        if self.agent_change_pending {
            return;
        }
        let Some(settings) = self.resource.read(cx).settings() else {
            return;
        };
        if !settings.controls.agent.as_ref().is_some_and(|control| {
            control.enabled
                && control
                    .choices
                    .iter()
                    .any(|choice| choice.action == action && choice.enabled)
        }) || self.resource.read(cx).transition_prepared()
            || !matches!(
                self.resource.read(cx).close_phase(),
                crate::resource::ClosePhase::Open
            )
        {
            return;
        }
        let SettingAction::NewAgentSession { agent, .. } = action else {
            return;
        };
        let Some(sink) = self.new_agent_session_sink.clone() else {
            return;
        };
        let Some((backend, session)) = self.completion_backend.clone() else {
            return;
        };
        let service = backend.identity();
        let resource = self.resource.entity_id();
        self.agent_change_pending = true;
        cx.notify();
        let weak = cx.weak_entity();
        // The host submits one atomic creation intent. The source session is
        // never rebound, and no preference write precedes this admission.
        sink(
            agent,
            Box::new(move |result, _, cx| {
                let _ = weak.update(cx, |panel, cx| {
                    let current = panel.resource.entity_id() == resource
                        && panel
                            .completion_backend
                            .as_ref()
                            .is_some_and(|(backend, key)| {
                                backend.identity() == service && key == &session
                            });
                    if !current {
                        return;
                    }
                    panel.agent_change_pending = false;
                    if let Err(error) = result {
                        panel.show_command_failure(error, cx);
                    }
                    cx.notify();
                });
            }),
            window,
            cx,
        );
    }
}
