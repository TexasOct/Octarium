//! Independent child drafts and explicit exact-target controls. No parent submission.
use super::*;
#[cfg(test)]
mod tests;
use std::time::Instant;

use gpui_kit::component::input::TextareaState;
use minipi_domain::session::subagents::observation::{
    ControlDeliveryState, ObservationControlReceipt, ObservationSteerRequest, ObservationTarget,
};
#[cfg(test)]
use minipi_domain::session::subagents::observation::{ObservationNode, ObservationNodeKind};

pub(super) struct AgentViewState {
    pub(super) identity: AgentIdentity,
    draft: Entity<TextareaState>,
    _draft_observation: Subscription,
    request: Option<ObservationSteerRequest>,
    receipt: Option<ObservationControlReceipt>,
    started: Option<Instant>,
    uncertain: bool,
    refused: bool,
    pub(super) active: bool,
    deadline: Option<Task<()>>,
    querying_receipt: bool,
    refresh: Option<ChildRefresh>,
}

struct ChildRefresh {
    receipt: minipi_ui_sessions::ObservationRefreshReceipt,
    target: ObservationTarget,
    pending: bool,
    error: Option<String>,
    deadline: Option<Task<()>>,
}

impl SubagentsSurface {
    pub(crate) fn host_agent_identity(&self) -> Option<&AgentIdentity> {
        self.agent.as_ref().map(|agent| &agent.identity)
    }
    /// This exact agent's rows are all terminal, or its adopted evidence no
    /// longer lists it. Only an agent dock surface answers from its own
    /// identity, and the answer is presentation-scoped: it releases the
    /// retained view, never a runtime.
    pub fn agent_finished(&self) -> bool {
        let Some(identity) = self.agent.as_ref().map(|agent| &agent.identity) else {
            return false;
        };
        let mut listed = false;
        for row in self.rows(&HashSet::new()) {
            if self.row_identity(&row).as_ref() != Some(identity) {
                continue;
            }
            if !is_terminal(row.state) {
                return false;
            }
            listed = true;
        }
        listed || self.snapshot.is_some() || self.observed.is_some()
    }
    /// The state this exact agent's own row reports, if the retained snapshot
    /// still lists it.
    fn agent_row_state(&self) -> Option<SubagentState> {
        let identity = self.agent.as_ref().map(|agent| &agent.identity)?;
        self.rows(&HashSet::new())
            .into_iter()
            .find(|row| self.row_identity(row).as_ref() == Some(identity))
            .map(|row| row.state)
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
        identity: impl Into<AgentIdentity>,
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
            identity: identity.into(),
            draft,
            _draft_observation: draft_observation,
            request: None,
            receipt: None,
            started: None,
            uncertain: false,
            refused: false,
            active: false,
            deadline: None,
            querying_receipt: false,
            refresh: None,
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
        if active {
            self.inspection_suspended = false;
            self._observation = Some(self.resource.observe(cx, |surface, cx| {
                surface.sync(cx);
                cx.notify();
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
        if self.loading {
            return;
        }
        let Some(identity) = self.agent.as_ref().map(|agent| &agent.identity) else {
            return;
        };
        if let Some(row) = self
            .rows(&HashSet::new())
            .into_iter()
            .find(|row| self.row_identity(row).as_ref() == Some(identity))
        {
            if (identity.observed().is_none() || self.observation_connected)
                && !self.agent.as_ref().is_some_and(|agent| agent.active)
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
            let mut row = row;
            if let AgentIdentity::Legacy(_) = identity {
                row.child = Some(identity.node_id().to_owned());
            }
            self.inspect(row, cx);
            if preserve {
                self.replace_reply(reply);
                self.set_observed_reply(observed);
            }
        }
    }

    pub(crate) fn manual_refresh_agent(&mut self, cx: &mut Context<Self>) {
        if self.loading
            || self.refresh_pending()
            || !self.agent.as_ref().is_some_and(|agent| agent.active)
        {
            return;
        }
        if !self.observation_connected
            && self
                .agent
                .as_ref()
                .is_some_and(|a| a.identity.observed().is_some())
        {
            let Some(target) = self
                .selected
                .as_ref()
                .and_then(|row| row.observation.clone())
            else {
                return;
            };
            let result = self
                .controller
                .upgrade()
                .ok_or(minipi_ui_sessions::CommandFeedback::NotOpen)
                .and_then(|controller| {
                    let current = controller.try_read().ok().is_some_and(|owner| {
                        owner.resource(&self.id).is_some_and(|resource| {
                            resource.entity_id() == self.resource.entity_id()
                        })
                    });
                    if !current {
                        return Err(minipi_ui_sessions::CommandFeedback::NotOpen);
                    }
                    controller.try_refresh_subagent_observation(&self.id)
                });
            match result {
                Ok(receipt) => {
                    let request = receipt.request_id().clone();
                    let deadline = cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(Duration::from_secs(12))
                            .await;
                        let _ = this.update(cx, |surface, cx| {
                            if let Some(refresh) = surface
                                .agent
                                .as_mut()
                                .and_then(|agent| agent.refresh.as_mut())
                                && refresh.pending
                                && refresh.receipt.request_id() == &request
                            {
                                refresh.pending = false;
                                refresh.error =
                                    Some("Refresh timed out. Try Refresh again.".into());
                                refresh.deadline = None;
                                cx.notify();
                            }
                        });
                    });
                    self.agent.as_mut().unwrap().refresh = Some(ChildRefresh {
                        receipt,
                        target,
                        pending: true,
                        error: None,
                        deadline: Some(deadline),
                    });
                    self.inspection_suspended = false;
                    self.detail_dirty = true;
                    self.failure = None;
                }
                Err(reason) => {
                    let error = format!("{reason:?}");
                    self.failure = Some(error.clone());
                    if let Some(refresh) =
                        self.agent.as_mut().and_then(|agent| agent.refresh.as_mut())
                    {
                        refresh.error = Some(error);
                    }
                }
            }
            cx.notify();
        } else {
            self.retire_refresh();
            self.refresh_agent(cx);
        }
    }

    fn refresh_pending(&self) -> bool {
        self.agent
            .as_ref()
            .and_then(|agent| agent.refresh.as_ref())
            .is_some_and(|refresh| refresh.pending)
    }

    pub(super) fn retire_refresh(&mut self) {
        if let Some(agent) = &mut self.agent {
            agent.refresh = None;
        }
    }

    pub(super) fn sync_refresh(&mut self, cx: &mut Context<Self>) {
        let Some(refresh) = self.agent.as_ref().and_then(|agent| agent.refresh.as_ref()) else {
            return;
        };
        if !refresh.pending {
            return;
        }
        let generation = self
            .resource
            .read_with(cx, |resource, _| resource.runtime_generation());
        let target_current = self
            .selected
            .as_ref()
            .and_then(|row| row.observation.as_ref())
            == Some(&refresh.target)
            && self
                .agent
                .as_ref()
                .and_then(|agent| agent.identity.observed())
                == Some(&refresh.target.identity);
        let reconciled = self.observation_connected
            && self
                .rows(&HashSet::new())
                .iter()
                .any(|row| row.observation.as_ref() == Some(&refresh.target));
        let result = if generation != Some(refresh.receipt.generation()) || !target_current {
            Some(Err(
                "Refresh belongs to a retired child or runtime. Try Refresh again.".into(),
            ))
        } else {
            match refresh.receipt.outcome() {
                Some(Err(error)) => Some(Err(error.to_string())),
                Some(Ok(())) if reconciled => Some(Ok(())),
                _ => None,
            }
        };
        if let Some(result) = result {
            let refresh = self.agent.as_mut().unwrap().refresh.as_mut().unwrap();
            refresh.pending = false;
            refresh.error = result.err();
            refresh.deadline = None;
        }
    }

    // The read-only child page does not install input commands. Keep the exact
    // control harness until a supported composer is exposed again; runtime
    // authority and retained in-flight receipt handling remain below this view.
    #[cfg(test)]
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
        let identity = agent.identity.observed()?;
        let node = find(&snapshot.roots, identity)?;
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
            identity: identity.clone(),
            epoch: snapshot.epoch.clone(),
        };
        (self.selected.as_ref()?.observation.as_ref() == Some(&target)).then_some(target)
    }

    #[cfg(test)]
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

    #[cfg(test)]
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
                    minipi_ui_sessions::CommandFeedback::Busy
                        | minipi_ui_sessions::CommandFeedback::Backpressure
                        | minipi_ui_sessions::CommandFeedback::InvalidCommand
                        | minipi_ui_sessions::CommandFeedback::NotOpen
                        | minipi_ui_sessions::CommandFeedback::NotRunning
                        | minipi_ui_sessions::CommandFeedback::Stopping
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
        let mut body = div()
            .id("agent-surface")
            .test_support()
            .v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .track_focus(&self.focus)
            .bg(tokens.surface)
            .text_color(tokens.on_surface);
        if let Some(state) = self.agent_row_state().filter(|state| is_terminal(*state)) {
            // A finished child keeps its conversation readable; the strip names
            // the outcome instead of letting a frozen stream look live.
            let (icon, color) = match state {
                SubagentState::Complete => (IconName::Check, tokens.success),
                SubagentState::Failed | SubagentState::Rejected => {
                    (IconName::CircleX, tokens.error)
                }
                SubagentState::Partial => (IconName::TriangleAlert, tokens.warning),
                _ => (IconName::Ban, tokens.on_surface_variant),
            };
            let outcome = self.text(state_message(state));
            body = body.child(
                div()
                    .id("sa-agent-outcome")
                    .test_support()
                    .h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(theme::spacing::XS)
                    .px(theme::spacing::SM)
                    .py(theme::spacing::XS)
                    .text_size(theme::typography::INTERFACE_SECONDARY.size)
                    .text_color(tokens.on_surface_variant)
                    .aria_label(outcome.clone())
                    .child(
                        Icon::new(icon)
                            .size(theme::typography::CHROME_ICON)
                            .text_color(color),
                    )
                    .child(outcome),
            );
        }
        body = body.child(self.agent_stream(cx));
        body.into_any_element()
    }

    pub(crate) fn agent_source(&self) -> Option<String> {
        self.source(DetailTab::Transcript)
            .or_else(|| self.source(DetailTab::Output))
            .or_else(|| self.source(DetailTab::Task))
    }

    pub(crate) fn agent_refreshing(&self) -> bool {
        self.loading || self.refresh_pending()
    }

    pub(crate) fn agent_is_bounded(&self) -> bool {
        let canonical = self
            .observed_reply
            .as_ref()
            .is_some_and(|reply| reply.history.is_some())
            || self
                .reply
                .as_ref()
                .is_some_and(|reply| reply.history.is_some());
        !canonical
            && (self.observed_reply.as_ref().is_some_and(|reply| {
                !reply.reply.messages.is_empty() || reply.reply.stream.is_some()
            }) || self
                .reply
                .as_ref()
                .is_some_and(|reply| !reply.reply.messages.is_empty()))
    }

    #[cfg(test)]
    pub(crate) fn render_agent_toolbar(&mut self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let source = self.agent_source();
        div()
            .id("agent-toolbar")
            .test_support()
            .h_flex()
            .flex_shrink_0()
            .gap(theme::spacing::XS)
            .flex_wrap()
            .min_w_0()
            .child(
                minipi_component::controls::quiet_action("sa-refresh")
                    .icon(IconName::RefreshCw)
                    .label(self.text(MessageId::SubagentsRefresh))
                    .compact()
                    .loading(self.loading || self.refresh_pending())
                    .on_click(cx.listener(|surface, _, _, cx| surface.manual_refresh_agent(cx))),
            )
            .child(
                minipi_component::clipboard::CopyButton::new(
                    "sa-copy",
                    source.map(Into::into),
                    self.text(MessageId::SubagentsCopy),
                )
                .caption(self.text(MessageId::SubagentsCopy)),
            )
            .into_any_element()
    }

    fn agent_stream(&mut self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let tokens = theme::MaterialTokens::current(cx);
        let canonical = self
            .observed_reply
            .as_ref()
            .and_then(|reply| reply.history.as_ref().zip(reply.reply.history.as_ref()))
            .or_else(|| {
                self.reply
                    .as_ref()
                    .and_then(|reply| reply.history.as_ref().zip(reply.reply.history.as_ref()))
            });
        if let Some((batch, history)) = canonical {
            let identity = format!(
                "{:?}:{:?}:{}",
                self.agent.as_ref().map(|agent| &agent.identity),
                self.observed_reply
                    .as_ref()
                    .map(|reply| &reply.reply.target.epoch),
                history.session_id.as_deref().unwrap_or("unknown")
            );
            // Derived once when the inspection was adopted; rebuilding the live
            // projection and hashing the whole history per frame is what this
            // cache replaces. The batch/source precedence above is mirrored by
            // `ChildEvidenceCache::derive`.
            let evidence = self.child_evidence.history_key.clone();
            let live = &self.child_evidence.live;
            self.child_transcript.update(cx, |view, cx| {
                view.sync_observation(
                    identity,
                    evidence,
                    &self.child_evidence.canonical_key,
                    batch,
                    live,
                    self.child_evidence.task_entry_id.as_deref(),
                    self.i18n.locale(),
                    cx,
                )
            });
        }
        if canonical.is_none()
            && let Some(inspection) = &self.observed_reply
        {
            // Derived per adoption: the live projection and its revision key are
            // not rebuilt while only the frame changes.
            let (evidence, key) = if inspection.reply.stream.is_some() {
                (
                    &self.child_evidence.messages[..],
                    &self.child_evidence.messages_key,
                )
            } else {
                (
                    &inspection.reply.messages[..],
                    &self.child_evidence.reply_messages_key,
                )
            };
            if inspection.reply.stream.is_some() || !evidence.is_empty() {
                let identity = format!(
                    "{:?}:{:?}:{}",
                    self.agent.as_ref().map(|agent| &agent.identity),
                    Some(&inspection.reply.target.epoch),
                    inspection
                        .reply
                        .stream
                        .as_ref()
                        .map(|stream| stream.session_id.as_str())
                        .unwrap_or("unknown")
                );
                let key = key.clone();
                self.child_transcript.update(cx, |view, cx| {
                    if inspection.reply.stream.is_some() {
                        let batch = minipi_domain::session::history::HistoryBatch {
                            entries: vec![],
                            leaf_id: None,
                        };
                        view.sync_observation(
                            identity,
                            key,
                            "empty-history",
                            &batch,
                            &self.child_evidence.live,
                            self.child_evidence.task_entry_id.as_deref(),
                            self.i18n.locale(),
                            cx,
                        );
                    } else {
                        view.sync_messages(identity, evidence, &key, self.i18n.locale(), cx);
                    }
                });
            }
        }
        let canonical = canonical.map(|(_, history)| history.clone());
        let has_canonical = canonical.is_some();
        let has_messages = self.observed_reply.as_ref().is_some_and(|reply| {
            !reply.reply.messages.is_empty() || !self.child_evidence.live.is_empty()
        }) || self
            .reply
            .as_ref()
            .is_some_and(|reply| !reply.reply.messages.is_empty());
        let error = self
            .agent
            .as_ref()
            .and_then(|agent| agent.refresh.as_ref())
            .and_then(|refresh| refresh.error.clone())
            .or_else(|| self.failure.clone())
            .or_else(|| {
                self.observed_reply.as_ref().and_then(|reply| {
                    reply
                        .reply
                        .error
                        .as_ref()
                        .map(|error| error.message.clone())
                        .or_else(|| reply.reply.field_errors.as_ref()?.transcript.clone())
                        .or_else(|| reply.reply.field_errors.as_ref()?.output.clone())
                })
            })
            .or_else(|| {
                self.reply
                    .as_ref()?
                    .reply
                    .error
                    .as_ref()
                    .map(|error| error.message.clone())
            });
        let execution_error = self
            .observed_reply
            .as_ref()
            .and_then(|reply| reply.reply.execution_error.clone());
        let content_loss = self
            .child_evidence
            .unrecovered_content_loss
            .then(|| self.i18n.tr(MessageId::SubagentsTranscriptLoss, &[]));
        let history_error = self
            .observed_reply
            .as_ref()
            .and_then(|r| r.reply.history.as_ref())
            .or_else(|| self.reply.as_ref().and_then(|r| r.reply.history.as_ref()))
            .and_then(|history| history.error.clone());
        let chrome = (error.is_some()
            || history_error.is_some()
            || execution_error.is_some()
            || content_loss.is_some())
        .then(|| {
            div()
                .id("agent-chrome")
                .test_support()
                .v_flex()
                .flex_shrink_0()
                .min_w_0()
                .p(theme::spacing::MD)
                .gap(theme::spacing::SM)
                .text_sm()
                .text_color(tokens.error)
                .children(execution_error.map(|error| {
                    div()
                        .id("agent-execution-error")
                        .min_w_0()
                        .test_support()
                        .aria_label(error.clone())
                        .child(error)
                }))
                .children(content_loss.map(|notice| {
                    div()
                        .id("agent-content-loss")
                        .min_w_0()
                        .test_support()
                        .aria_label(notice.clone())
                        .child(notice)
                }))
                .children(error.map(|error| {
                    div()
                        .id("agent-error")
                        .min_w_0()
                        .test_support()
                        .aria_label(error.clone())
                        .child(error)
                }))
                .children(history_error.map(|error| {
                    div()
                        .id("agent-history-error")
                        .min_w_0()
                        .test_support()
                        .aria_label(error.clone())
                        .child(error)
                }))
        });
        let mut stream = div()
            .id("agent-stream")
            .test_support()
            .v_flex()
            .flex_1()
            .min_h_0()
            .min_w_0();
        let mut content = div()
            .id("agent-stream-body")
            .test_support()
            .v_flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .when(!has_canonical && !has_messages, |body| {
                body.overflow_y_scroll()
                    .track_scroll(&self.detail_scroll)
                    .p(theme::spacing::MD)
            });
        if has_canonical || (has_messages && self.observed_reply.is_some()) {
            content = content.child(self.child_transcript.clone());
        } else if let Some(inspection) = &self.observed_reply {
            // A view-specific document namespace keeps selection/Markdown state
            // independent even for same-name siblings in separate Dock groups.
            content = content.child(crate::stream::render_observed_body(
                &format!("agent-{}", cx.entity_id()),
                inspection,
                self.i18n.locale(),
                cx,
            ));
        } else if let Some(inspection) = &self.reply {
            content = content.child(crate::stream::render_legacy_stream(
                &format!("agent-{}", cx.entity_id()),
                inspection,
                self.i18n.locale(),
                cx,
            ));
        } else {
            content = content.child(self.text(if self.loading {
                MessageId::SubagentsLoading
            } else {
                MessageId::SubagentsStreamUnavailable
            }));
        }
        stream = stream.children(chrome).child(content);
        stream.into_any_element()
    }
}
