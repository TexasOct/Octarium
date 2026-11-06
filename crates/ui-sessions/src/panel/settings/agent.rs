//! Agent selection opens a distinct session; it never rebinds the source.
use std::{future::Future as _, rc::Rc, time::Duration};

use gpui_kit::{Context, Entity, IntoElement as _, Window, div};
use octarium_api::{Command, CommandResult, RequestPoll};
use octarium_component::picker::{Picker, PickerChoice, PickerOptions};

use super::super::SessionPanel;
use crate::{i18n::message::MessageId, theme::MaterialTokens};

pub(in crate::panel) fn create_agent_picker(
    window: &mut Window,
    cx: &mut Context<SessionPanel>,
) -> Entity<Picker<String>> {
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
        if settings.agents.is_empty() {
            return div().into_any_element();
        }
        let selected = settings.agent.clone();
        let value = settings
            .agents
            .iter()
            .find(|option| Some(&option.key) == selected.as_ref())
            .map(|option| option.name.clone())
            .or(selected.clone())
            .unwrap_or_default();
        let enabled = self.new_agent_session_sink.is_some()
            && !self.agent_change_pending
            && !self.resource.read(cx).transition_prepared()
            && matches!(
                self.resource.read(cx).close_phase(),
                crate::resource::ClosePhase::Open
            );
        let choices = settings
            .agents
            .iter()
            .map(|agent| {
                let mut choice = PickerChoice::new(
                    format!("session-agent-option-{}", agent.key),
                    agent.key.clone(),
                    agent.name.clone(),
                );
                choice.checked = selected.as_ref() == Some(&agent.key);
                choice.disabled = !enabled || !agent.available;
                choice.detail = agent.unavailable_reason.clone().map(Into::into);
                choice
            })
            .collect();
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

    fn choose_agent(&mut self, agent: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.agent_change_pending {
            return;
        }
        let Some(settings) = self.resource.read(cx).settings() else {
            return;
        };
        if settings.agent.as_ref() == Some(&agent)
            || !settings
                .agents
                .iter()
                .any(|option| option.key == agent && option.available)
            || self.resource.read(cx).transition_prepared()
            || !matches!(
                self.resource.read(cx).close_phase(),
                crate::resource::ClosePhase::Open
            )
        {
            return;
        }
        let Some(project) = settings.project.clone() else {
            return;
        };
        let Some(sink) = self.new_agent_session_sink.clone() else {
            return;
        };
        let Some((backend, session)) = self.completion_backend.clone() else {
            return;
        };
        let service = backend.identity();
        let handle = match backend.command(Command::SetProjectAgent {
            project,
            agent: agent.clone(),
        }) {
            Ok(handle) => handle,
            Err(error) => {
                self.show_command_failure(error.to_string(), cx);
                return;
            }
        };
        let resource = self.resource.entity_id();
        self.agent_change_pending = true;
        cx.notify();
        // One event-driven observer and one safety deadline; neither blocks an
        // executor thread. Expiry cannot authorize a new session.
        let deadline = cx.background_executor().timer(Duration::from_secs(30));
        cx.spawn_in(window, async move |weak, cx| {
            let mut completed = std::pin::pin!(handle.completed());
            let mut deadline = std::pin::pin!(deadline);
            let result = std::future::poll_fn(|cx| {
                if let std::task::Poll::Ready(result) = completed.as_mut().poll(cx) {
                    return std::task::Poll::Ready(Ok(RequestPoll::Ready(result)));
                }
                if deadline.as_mut().poll(cx).is_ready() {
                    return std::task::Poll::Ready(Ok(RequestPoll::Pending));
                }
                std::task::Poll::Pending
            })
            .await;
            let _ = weak.update_in(cx, |panel, window, cx| {
                panel.agent_change_pending = false;
                let current = panel.resource.entity_id() == resource
                    && !panel.resource.read(cx).transition_prepared()
                    && matches!(
                        panel.resource.read(cx).close_phase(),
                        crate::resource::ClosePhase::Open
                    )
                    && panel
                        .completion_backend
                        .as_ref()
                        .is_some_and(|(backend, key)| {
                            backend.identity() == service && key == &session
                        });
                if !current {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(RequestPoll::Ready(Ok(CommandResult::Applied { .. }))) => {
                        panel.agent_change_pending = true;
                        let weak = cx.weak_entity();
                        sink(
                            agent,
                            Box::new(move |result, _, cx| {
                                let _ = weak.update(cx, |panel, cx| {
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
                    Ok(RequestPoll::Ready(Err(error))) | Err(error) => {
                        panel.show_command_failure(error.to_string(), cx)
                    }
                    _ => panel.show_command_failure(
                        panel.text(MessageId::SessionAgentChangeUncertain),
                        cx,
                    ),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
