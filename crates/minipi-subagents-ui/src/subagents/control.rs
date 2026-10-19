//! Independent child drafts and explicit exact-target controls. No parent submission.
use super::*;
#[cfg(test)]
mod tests;
use gpui_kit::AppContext as _;
use gpui_kit::component::input::{Textarea, TextareaState};
use minipi_domain::session::subagents::observation::{
    ControlDeliveryState, ObservationControlReceipt, ObservationNode, ObservationNodeKind,
    ObservationSteerRequest, ObservationTarget,
};
use std::time::Instant;

pub(super) struct AgentViewState {
    identity: ObservationIdentity,
    draft: Entity<TextareaState>,
    _draft_observation: Subscription,
    request: Option<ObservationSteerRequest>,
    receipt: Option<ObservationControlReceipt>,
    started: Option<Instant>,
    uncertain: bool,
    refused: bool,
    active: bool,
    poll: Option<Task<()>>,
    deadline: Option<Task<()>>,
    querying_receipt: bool,
}

impl SubagentsSurface {
    pub(crate) fn host_agent_identity(&self) -> Option<&ObservationIdentity> {
        self.agent.as_ref().map(|agent| &agent.identity)
    }
    #[cfg(test)]
    pub fn agent_draft(&self) -> Entity<TextareaState> {
        self.agent.as_ref().expect("agent").draft.clone()
    }

    pub fn set_agent_locale(
        &mut self,
        locale: SupportedLocale,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_locale(locale, cx);
        let placeholder = self.text(MessageId::SubagentsSteerPlaceholder);
        if let Some(agent) = &self.agent {
            agent.draft.update(cx, |draft, cx| {
                draft.set_placeholder(placeholder, window, cx)
            });
        }
    }
    pub fn new_agent(
        id: SessionId,
        resource: SessionObservation,
        controller: WeakSessionsHandle,
        identity: ObservationIdentity,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut surface = Self::new(id, resource, controller, cx);
        let draft = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 6)
                .placeholder(surface.i18n.tr(MessageId::SubagentsSteerPlaceholder, &[]))
        });
        let draft_observation = cx.observe(&draft, |_, _, cx| cx.notify());
        surface.agent = Some(AgentViewState {
            identity,
            draft,
            _draft_observation: draft_observation,
            request: None,
            receipt: None,
            started: None,
            uncertain: false,
            refused: false,
            active: false,
            poll: None,
            deadline: None,
            querying_receipt: false,
        });
        surface._observation = None;
        surface.refresh_agent(cx);
        surface
    }

    pub fn set_agent_active(&mut self, active: bool, cx: &mut Context<Self>) {
        let Some(agent) = &mut self.agent else {
            return;
        };
        if agent.active == active {
            return;
        }
        agent.active = active;
        agent.poll = None;
        if active {
            self._observation = Some(self.resource.observe(cx, |surface, cx| {
                surface.sync(cx);
                cx.notify();
            }));
            agent.poll = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(2)).await;
                    if this
                        .update(cx, |surface, cx| {
                            if surface.agent.as_ref().is_some_and(|agent| agent.active)
                                && surface.observation_connected
                                && !surface.loading
                            {
                                // Stay on the captured epoch until an explicit Refresh adopts a replacement.
                                let target = surface.current_agent_target();
                                if surface
                                    .selected
                                    .as_ref()
                                    .and_then(|row| row.observation.as_ref())
                                    == target.as_ref()
                                {
                                    surface.refresh_agent(cx);
                                }
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        } else {
            self._observation = None;
            self.suspend_inspection(cx);
        }
        self.sync(cx);
        if active {
            self.refresh_agent(cx);
        }
        cx.notify();
    }

    fn refresh_agent(&mut self, cx: &mut Context<Self>) {
        let Some(identity) = self.agent.as_ref().map(|agent| &agent.identity) else {
            return;
        };
        if let Some(row) = self.rows(&HashSet::new()).into_iter().find(|row| {
            row.observation
                .as_ref()
                .is_some_and(|target| &target.identity == identity)
        }) {
            if self.observation_connected && !self.agent.as_ref().is_some_and(|agent| agent.active)
            {
                self.selected = Some(row);
                return;
            }
            let preserve = self
                .selected
                .as_ref()
                .and_then(|selected| selected.observation.as_ref())
                == row.observation.as_ref();
            let reply = preserve.then(|| self.reply.clone()).flatten();
            let observed = preserve.then(|| self.observed_reply.clone()).flatten();
            self.inspect(row, cx);
            if preserve {
                self.reply = reply;
                self.observed_reply = observed;
            }
        }
    }

    fn current_agent_target(&self) -> Option<ObservationTarget> {
        let identity = &self.agent.as_ref()?.identity;
        self.rows(&HashSet::new()).into_iter().find_map(|row| {
            row.observation
                .filter(|target| &target.identity == identity)
        })
    }

    fn steer_target(&self) -> Option<ObservationTarget> {
        fn find<'a>(
            nodes: &'a [ObservationNode],
            identity: &ObservationIdentity,
        ) -> Option<&'a ObservationNode> {
            nodes.iter().find_map(|node| {
                if &node.identity == identity {
                    Some(node)
                } else {
                    find(&node.children, identity)
                }
            })
        }
        if !self.observation_connected {
            return None;
        }
        if !self.controller.upgrade().is_some_and(|owner| {
            owner.try_read().ok().is_some_and(|owner| {
                owner.child_control_available(&self.id)
                    && owner
                        .resource(&self.id)
                        .is_some_and(|resource| resource.entity_id() == self.resource.entity_id())
            })
        }) {
            return None;
        }
        let agent = self.agent.as_ref()?;
        let snapshot = self.observed.as_ref()?;
        let node = find(&snapshot.roots, &agent.identity)?;
        if node.kind != ObservationNodeKind::Agent
            || node.freshness != Some(ObservationFreshness::Live)
            || !matches!(node.state, SubagentState::Running | SubagentState::Queued)
            || !node
                .controls
                .as_ref()
                .is_some_and(|controls| controls.steer)
        {
            return None;
        }
        let target = ObservationTarget {
            identity: agent.identity.clone(),
            epoch: snapshot.epoch.clone(),
        };
        (self.selected.as_ref()?.observation.as_ref() == Some(&target)).then_some(target)
    }

    fn send_child_steer(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.steer_target() else {
            return;
        };
        let Some(agent) = &mut self.agent else {
            return;
        };
        if agent.uncertain || agent.request.is_some() && agent.receipt.is_none() {
            return;
        }
        let text = agent.draft.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        let result = self
            .controller
            .upgrade()
            .map(|owner| owner.try_begin_child_steering(&self.id, target, text));
        match result {
            Some(Ok(request)) => {
                let request_id = request.request_id.clone();
                agent.request = Some(request);
                agent.receipt = None;
                agent.started = Some(Instant::now());
                agent.uncertain = false;
                agent.refused = false;
                agent.querying_receipt = false;
                agent.deadline = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_secs(12))
                        .await;
                    let _ = this.update(cx, |surface, cx| {
                        if let Some(agent) = &mut surface.agent
                            && agent
                                .request
                                .as_ref()
                                .is_some_and(|request| request.request_id == request_id)
                            && agent.receipt.is_none()
                        {
                            agent.uncertain = true;
                            cx.notify();
                        }
                    });
                }));
            }
            _ => {
                agent.refused = true;
            }
        }
        cx.notify();
    }

    fn check_child_receipt(&mut self, cx: &mut Context<Self>) {
        if let Some(request) = self.agent.as_ref().and_then(|agent| agent.request.as_ref())
            && let Some(owner) = self.controller.upgrade()
            && owner
                .try_refresh_child_control_receipt(&self.id, request)
                .is_ok()
            && let Some(agent) = &mut self.agent
        {
            agent.querying_receipt = true;
        }
        cx.notify();
    }

    pub(super) fn sync_child_control(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(agent) = &mut self.agent else {
            return;
        };
        let Some(request) = &agent.request else {
            return;
        };
        let received = self.resource.read_with(cx, |resource, _| {
            resource.conversation().and_then(|conversation| {
                conversation
                    .subagent_observation
                    .control_receipts
                    .iter()
                    .rev()
                    .find(|receipt| request.matches(receipt))
                    .cloned()
            })
        });
        if let Some(receipt) = received {
            if agent.receipt.as_ref() != Some(&receipt) {
                if matches!(
                    receipt.state,
                    ControlDeliveryState::Queued | ControlDeliveryState::Delivered
                ) && agent.draft.read(cx).value().as_str() == request.message
                {
                    agent
                        .draft
                        .update(cx, |draft, cx| draft.set_value("", window, cx));
                }
                agent.uncertain = receipt.state == ControlDeliveryState::Unknown;
                agent.refused = receipt.state == ControlDeliveryState::Refused;
                agent.receipt = Some(receipt);
                agent.deadline = None;
                agent.querying_receipt = false;
            }
        } else if let Some(owner) = self.controller.upgrade()
            && let Ok(owner) = owner.try_read()
            && let Some(InspectionDispatchState::Unavailable(reason)) =
                owner.child_control_dispatch(&self.id, &request.request_id)
        {
            if !agent.querying_receipt
                && matches!(
                    reason,
                    minipi_sessions_ui::CommandFeedback::Busy
                        | minipi_sessions_ui::CommandFeedback::Backpressure
                        | minipi_sessions_ui::CommandFeedback::InvalidCommand
                        | minipi_sessions_ui::CommandFeedback::NotOpen
                        | minipi_sessions_ui::CommandFeedback::NotRunning
                        | minipi_sessions_ui::CommandFeedback::Stopping
                )
            {
                agent.refused = true;
                agent.request = None;
                agent.deadline = None;
            } else {
                // A transport failure alone does not prove that a prior write was absent.
                agent.uncertain = true;
            }
        } else if agent
            .started
            .is_some_and(|start| start.elapsed() >= Duration::from_secs(12))
        {
            agent.uncertain = true;
        }
    }

    pub(super) fn render_agent(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        if self.selected.is_none() {
            self.refresh_agent(cx);
        }
        let tokens = theme::MaterialTokens::current(cx);
        let target = self.steer_target();
        let agent = self.agent.as_ref().expect("agent view state");
        let draft = agent.draft.clone();
        let pending = agent.request.is_some() && agent.receipt.is_none() && !agent.uncertain;
        let send_disabled = target.is_none()
            || pending
            || agent.uncertain
            || draft.read(cx).value().trim().is_empty();
        let status = if agent.uncertain {
            Some(MessageId::SubagentsSteerUnknown)
        } else if agent.refused {
            Some(MessageId::SubagentsSteerRefused)
        } else if pending {
            Some(MessageId::SubagentsSteerPending)
        } else {
            agent.receipt.as_ref().map(|receipt| match receipt.state {
                ControlDeliveryState::Queued => MessageId::SubagentsSteerQueued,
                ControlDeliveryState::Delivered => MessageId::SubagentsSteerDelivered,
                ControlDeliveryState::Refused => MessageId::SubagentsSteerRefused,
                ControlDeliveryState::Unknown => MessageId::SubagentsSteerUnknown,
            })
        };
        let uncertain = agent.uncertain;
        let reason = agent
            .receipt
            .as_ref()
            .and_then(|receipt| receipt.reason.clone());
        let owner_label = format!(
            "{}: {}",
            self.text(MessageId::SubagentsConversation),
            self.id.0
        );
        let mut body = div()
            .id("agent-surface")
            .test_support()
            .v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .track_focus(&self.focus)
            .bg(tokens.surface)
            .text_color(tokens.on_surface)
            .child(
                div()
                    .id("agent-owner")
                    .test_support()
                    .role(gpui_kit::Role::Label)
                    .aria_value(owner_label.clone())
                    .text_size(px(11.))
                    .child(owner_label),
            );
        body = body.child(self.agent_stream(cx));
        let mut composer = div()
            .id("agent-composer")
            .test_support()
            .v_flex()
            .flex_shrink_0()
            .min_w_0()
            .p(theme::spacing::MD)
            .gap(theme::spacing::SM)
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(tokens.on_surface_variant)
                    .child(self.text(MessageId::SubagentsReadOnlySettings)),
            )
            .child(Textarea::new(&draft).disabled(target.is_none()).w_full());
        if target.is_none() {
            composer = composer.child(self.text(MessageId::SubagentsSteerUnavailable));
        }
        if let Some(status) = status {
            composer = composer.child(self.text(status));
        }
        if let Some(reason) = reason {
            composer = composer.child(div().min_w_0().text_size(px(11.)).child(reason));
        }
        composer = composer.child(
            div()
                .h_flex()
                .gap(theme::spacing::SM)
                .child(
                    Button::new("agent-send")
                        .label(self.text(MessageId::SubagentsSteer))
                        .disabled(send_disabled)
                        .on_click(cx.listener(|surface, _, _, cx| surface.send_child_steer(cx))),
                )
                .when(uncertain, |row| {
                    row.child(
                        Button::new("agent-receipt")
                            .label(self.text(MessageId::SubagentsSteerCheckReceipt))
                            .on_click(
                                cx.listener(|surface, _, _, cx| surface.check_child_receipt(cx)),
                            ),
                    )
                }),
        );
        body.child(composer).into_any_element()
    }

    fn agent_stream(&mut self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let tokens = theme::MaterialTokens::current(cx);
        let source = self
            .source(DetailTab::Transcript)
            .or_else(|| self.source(DetailTab::Output))
            .or_else(|| self.source(DetailTab::Task));
        let mut stream = div()
            .id("agent-stream")
            .test_support()
            .v_flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .gap(theme::spacing::SM)
            .overflow_y_scroll()
            .track_scroll(&self.detail_scroll)
            .p(theme::spacing::MD)
            .child(
                div()
                    .h_flex()
                    .gap(theme::spacing::SM)
                    .child(
                        Button::new("sa-refresh")
                            .icon(IconName::RefreshCw)
                            .label(self.text(MessageId::SubagentsRefresh))
                            .compact()
                            .on_click(cx.listener(|surface, _, _, cx| surface.refresh_agent(cx))),
                    )
                    .child(
                        Button::new("sa-copy")
                            .icon(IconName::Copy)
                            .label(self.text(MessageId::SubagentsCopy))
                            .compact()
                            .disabled(source.is_none())
                            .on_click(move |_, _, cx| {
                                if let Some(source) = &source {
                                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                        source.clone(),
                                    ));
                                }
                            }),
                    ),
            );
        if self.stale || !self.observation_connected {
            stream = stream.child(self.text(MessageId::SubagentsStale));
        }
        if let Some(error) = self.failure.clone().or_else(|| {
            self.observed_reply.as_ref().and_then(|reply| {
                reply
                    .reply
                    .error
                    .as_ref()
                    .map(|error| error.message.clone())
                    .or_else(|| reply.reply.field_errors.as_ref()?.transcript.clone())
                    .or_else(|| reply.reply.field_errors.as_ref()?.output.clone())
            })
        }) {
            stream = stream.child(div().text_color(tokens.error).child(error));
        }
        if let Some(inspection) = &self.observed_reply {
            let truncated = &inspection.reply.truncated;
            if truncated.messages > 0
                || truncated.transcript
                || truncated.task
                || truncated.final_output
            {
                stream = stream.child(self.text(MessageId::SubagentsTruncated));
            }
        }
        if let Some(inspection) = &self.observed_reply {
            // A view-specific document namespace keeps selection/Markdown state
            // independent even for same-name siblings in separate Dock groups.
            stream = stream.child(crate::render_subagent_stream(
                &format!("agent-{}", cx.entity_id()),
                inspection,
                self.i18n.locale(),
                cx,
            ));
        } else {
            stream = stream.child(self.text(if self.loading {
                MessageId::SubagentsLoading
            } else {
                MessageId::SubagentsStreamUnavailable
            }));
        }
        stream.into_any_element()
    }
}
