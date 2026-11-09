//! One retained session surface, transferred between workspace hosts.
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    Animation, AnimationExt as _, App, AppContext as _, Bounds, Context, Entity, FocusHandle,
    Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task,
    TestSupportExt as _, Transformation, Window, canvas,
    component::{
        Icon, IconName, StyledExt as _,
        button::{ButtonCustomVariant, ButtonVariants as _},
    },
    div, fill, linear, percentage, point,
    prelude::FluentBuilder as _,
    px, size,
};
use octarium_component::{controls::icon_action, menu::DropdownMenu as _};
use octarium_domain::{
    session::subagents::{
        SubagentInspection, SubagentInspectionRequest, SubagentInspectionTarget, SubagentSnapshot,
        SubagentState,
    },
    settings::locale::SupportedLocale,
};
use octarium_ui_sessions::{
    InspectionDispatchState, SessionObservation, SubagentInspectionSink, WeakSessionsHandle,
};

use crate::{
    domain::SessionId,
    i18n::{
        I18n,
        message::{MessageId, UiValue},
    },
    theme,
};
mod control;
mod details;
mod model;
#[cfg(test)]
mod tests;
mod tree;
use model::{DetailTab, Row};
#[cfg(test)]
use octarium_domain::session::subagents::observation::ObservationIdentity;
use octarium_domain::{
    session::subagents::observation::{
        ObservationFreshness, ObservationInspection, ObservationSnapshot,
    },
    workspace::AgentIdentity,
};

// Base-rem geometry shared by tree rows and grouped scroll reservation.
const TREE_ADVANCE: f32 = 16.;
const ROW_HEIGHT: f32 = 60.;

pub struct SubagentsSurface {
    id: SessionId,
    resource: SessionObservation,
    controller: WeakSessionsHandle,
    sink: SubagentInspectionSink,
    snapshot: Option<SubagentSnapshot>,
    observed: Option<ObservationSnapshot>,
    observation_connected: bool,
    protocol_error: Option<String>,
    collapsed: HashSet<String>,
    selected: Option<Row>,
    request: Option<SubagentInspectionRequest>,
    reply: Option<SubagentInspection>,
    child_observables: model::ChildObservables,
    observed_reply: Option<ObservationInspection>,
    /// Derived once per adopted inspection; see `refresh_child_evidence`.
    child_evidence: crate::stream::ChildEvidenceCache,
    failure: Option<String>,
    loading: bool,
    stale: bool,
    focus: FocusHandle,
    scroll: ScrollHandle,
    detail_scroll: ScrollHandle,
    pub(crate) full_tree: bool,
    child_transcript: Entity<crate::stream::canonical::ChildTranscript>,
    i18n: I18n,
    _observation: Option<Subscription>,
    timeout: Option<Task<()>>,
    agent: Option<control::AgentViewState>,
    open_agent: Option<OpenAgentSink>,
    browser_group: bool,
    origin_title: Option<String>,
    detail_dirty: bool,
    inspection_suspended: bool,
    refresh_scheduled: bool,
    /// Row key to the instant this surface first observed its terminal state.
    /// Display only: it records observation, never the producer's completion
    /// time, and grants no runtime or reader authority.
    finished_since: HashMap<String, Instant>,
    finished_linger: Duration,
    expiry: Option<Task<()>>,
}

pub type OpenAgentSink = Rc<dyn Fn(&SessionId, &AgentIdentity, String, &mut Window, &mut App)>;

/// What the launcher shows: captured conversations when independently observed,
/// otherwise inventory roots, plus whether any reported work is still live.
///
/// The docked panel and the launcher read the same conversation snapshot through
/// this one function, so the header count cannot disagree with the panel body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AgentSummary {
    pub agents: usize,
    pub running: bool,
}

pub fn agent_summary(
    conversation: &octarium_domain::session::projection::ConversationSnapshot,
) -> AgentSummary {
    let rows = model::inventory_rows(
        conversation.subagents.as_ref(),
        conversation.subagent_observation.snapshot.as_ref(),
        &HashSet::new(),
    );
    AgentSummary {
        agents: rows.iter().filter(|r| r.depth == 0).count(),
        running: rows
            .iter()
            .any(|r| matches!(r.state, SubagentState::Queued | SubagentState::Running)),
    }
}

impl SubagentsSurface {
    pub(crate) fn host_session_id(&self) -> &SessionId {
        &self.id
    }
    pub(crate) fn set_browser_group(&mut self, grouped: bool, cx: &mut Context<Self>) {
        if self.browser_group != grouped {
            self.browser_group = grouped;
            cx.notify();
        }
    }
    pub(crate) fn set_origin_title(&mut self, title: String, cx: &mut Context<Self>) {
        if self.origin_title.as_ref() != Some(&title) {
            self.origin_title = Some(title);
            cx.notify();
        }
    }
    pub(crate) fn set_full_tree(
        &mut self,
        full_tree: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.full_tree == full_tree {
            return;
        }
        let identity = self
            .selected
            .as_ref()
            .and_then(|row| self.row_identity(row));
        self.full_tree = full_tree;
        if !full_tree && self.selected.is_some() {
            let replacement = self
                .display_rows()
                .into_iter()
                .find(|row| identity.is_some() && self.row_identity(row) == identity);
            if let Some(row) = replacement {
                self.selected = Some(row);
            } else {
                self.close_inspection(cx);
                self.focus.focus(window, cx);
            }
        }
        cx.notify();
    }
    pub(crate) fn browser_group_height(&self) -> Option<f32> {
        let rows = self.display_rows().len();
        (rows > 0).then(|| {
            (rows as f32 * ROW_HEIGHT + rows.saturating_sub(1) as f32 * 8. + 56.).clamp(120., 620.)
        })
    }

    pub fn new(
        id: SessionId,
        resource: SessionObservation,
        controller: WeakSessionsHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let sink = controller.inspection_sink();
        let observation = resource.observe(cx, |surface, cx| {
            surface.sync(cx);
            cx.notify();
        });
        let locale = SupportedLocale::from_candidate(&gpui_kit::component::locale())
            .unwrap_or(SupportedLocale::EnUs);
        let mut surface = Self {
            id,
            resource,
            controller,
            sink,
            snapshot: None,
            observed: None,
            observation_connected: false,
            protocol_error: None,
            collapsed: HashSet::new(),
            selected: None,
            request: None,
            reply: None,
            child_observables: model::ChildObservables::default(),
            observed_reply: None,
            child_evidence: Default::default(),
            failure: None,
            loading: false,
            stale: false,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            detail_scroll: ScrollHandle::new(),
            full_tree: false,
            child_transcript: cx.new(crate::stream::canonical::ChildTranscript::new),
            i18n: I18n::new(locale),
            _observation: Some(observation),
            timeout: None,
            agent: None,
            open_agent: None,
            browser_group: false,
            origin_title: None,
            detail_dirty: false,
            inspection_suspended: false,
            refresh_scheduled: false,
            finished_since: HashMap::new(),
            finished_linger: crate::FINISHED_LINGER,
            expiry: None,
        };
        surface.sync(cx);
        // Session acquisition can publish its first projection in the same App
        // update that installs this observer. Read again after that update so a
        // coalesced initial notification cannot leave the new tree empty.
        let initial = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = initial.update(cx, |surface, cx| {
                surface.sync(cx);
                cx.notify();
            });
        });
        surface
    }
    /// Read a display label from this exact retained observation, never from a
    /// different session selected by its host.
    pub fn agent_label(&self, identity: &(impl Clone + Into<AgentIdentity>)) -> Option<String> {
        let identity = identity.clone().into();
        self.rows(&HashSet::new())
            .into_iter()
            .find(|row| self.row_identity(row).as_ref() == Some(&identity))
            .map(|row| row.label)
    }
    fn row_identity(&self, row: &Row) -> Option<AgentIdentity> {
        if let Some(target) = &row.observation {
            return Some(target.identity.clone().into());
        }
        if model::independent(self.observed.as_ref()) {
            return None;
        }
        let child = row.child.clone().or_else(|| {
            let run = self
                .snapshot
                .as_ref()?
                .runs
                .iter()
                .find(|run| run.id == row.run)?;
            let [child] = run.children.as_slice() else {
                return None;
            };
            (child.kind == octarium_domain::session::subagents::SubagentNodeKind::Step
                && child.label == run.label
                && child.state == run.state)
                .then(|| child.id.clone())
        });
        (row.host.is_none())
            .then_some(child)
            .flatten()
            .map(|child| AgentIdentity::legacy(&self.id, row.run.clone(), child))
    }
    /// Retire presentation reads, while leaving accepted control/receipt state
    /// on this original surface until its owner retires it.
    pub fn retire_presentation(&mut self, cx: &mut Context<Self>) {
        self.set_agent_active(false, cx);
        self._observation = None;
        self.suspend_inspection(cx);
        self.open_agent = None;
    }
    pub fn set_open_agent_sink(&mut self, sink: OpenAgentSink) {
        self.open_agent = Some(sink);
    }
    pub fn set_locale(&mut self, locale: SupportedLocale, cx: &mut Context<Self>) {
        if self.i18n.locale() == locale {
            return;
        }
        self.i18n = I18n::new(locale);
        cx.notify();
    }
    /// Set how long finished rows keep their place in this surface's list. The
    /// window is presentation only; runtime state stays execution-owned.
    pub fn set_finished_linger(&mut self, linger: Duration, cx: &mut Context<Self>) {
        if self.finished_linger == linger {
            return;
        }
        self.finished_linger = linger;
        self.track_finished(cx);
        cx.notify();
    }
    pub fn available(&self) -> bool {
        !self.rows(&HashSet::new()).is_empty() || self.protocol_error.is_some()
    }
    #[cfg(test)]
    pub fn set_test_inspection_sink(&mut self, sink: SubagentInspectionSink) {
        self.sink = sink;
    }
    pub fn close_inspection(&mut self, cx: &mut Context<Self>) {
        self.retire_refresh();
        self.detail_dirty = false;
        self.inspection_suspended = true;
        self.cancel_deferred(cx);
        self.selected = None;
        self.replace_reply(None);
        self.set_observed_reply(None);
        self.loading = false;
        self.failure = None;
        self.stale = false;
        cx.notify();
    }
    pub fn suspend_inspection(&mut self, cx: &mut Context<Self>) {
        self.retire_refresh();
        self.detail_dirty = false;
        self.inspection_suspended = true;
        self.cancel_deferred(cx);
        self.loading = false;
        cx.notify();
    }
    fn cancel(&mut self) {
        self.timeout = None;
        if let Some(request) = self.request.take()
            && let Some(controller) = self.controller.upgrade()
        {
            let _ = controller.try_cancel_inspection(&self.id, request.request_id());
        }
    }
    fn cancel_deferred(&mut self, cx: &mut Context<Self>) {
        self.timeout = None;
        if let Some(request) = self.request.take() {
            self.withdraw_request(&request, cx);
        }
    }
    fn withdraw_request(&self, request: &SubagentInspectionRequest, cx: &mut Context<Self>) {
        if self.controller.upgrade().is_some_and(|controller| {
            controller
                .try_cancel_inspection(&self.id, request.request_id())
                .is_ok()
        }) {
            return;
        }
        let controller = self.controller.clone();
        let id = self.id.clone();
        let request = request.request_id().to_owned();
        // This task owns the exact withdrawal even if the presentation drops.
        cx.spawn(async move |_, _| {
            if let Some(controller) = controller.upgrade() {
                let _ = controller.try_cancel_inspection(&id, &request);
            }
        })
        .detach();
    }
    fn sync(&mut self, cx: &mut Context<Self>) {
        let previous_revision = self
            .observed
            .as_ref()
            .map(|s| (s.epoch.clone(), s.revision));
        let previously_connected = self.observation_connected;
        let previous_inventory = self.snapshot.clone();
        let mut withdraw = false;
        let observation = self.resource.clone();
        observation.read_with(cx, |resource, _| {
            let Some(conversation) = resource.conversation() else {
                return;
            };
            if self.snapshot != conversation.subagents {
                self.snapshot.clone_from(&conversation.subagents);
            }
            self.observed
                .clone_from(&conversation.subagent_observation.snapshot);
            self.observation_connected = conversation.subagent_observation.connected;
            self.protocol_error
                .clone_from(&conversation.subagent_protocol_error);
            if self.protocol_error.is_none()
                && conversation.subagent_observation.history_error.is_some()
            {
                self.protocol_error =
                    Some(self.i18n.tr(MessageId::SubagentsHistoryUnavailable, &[]));
            }
            if let Some(request) = self.request.clone() {
                let received = match &request {
                    SubagentInspectionRequest::Observation(request) => {
                        let reply = conversation
                            .subagent_observation
                            .inspections
                            .iter()
                            .rev()
                            .find(|reply| request.matches(&reply.reply));
                        let reply = reply.filter(|reply| self.admit_stream(reply));
                        reply.map(|reply| {
                            let coherent = crate::stream::coherent_inspection(
                                self.observed_reply.as_ref(),
                                reply,
                            );
                            let adapted = model::adapt_inspection(&coherent);
                            self.set_observed_reply(Some(coherent));
                            adapted
                        })
                    }
                };
                if let Some(reply) = received {
                    if self.reply.as_ref() != Some(&reply) {
                        self.replace_reply(Some(reply));
                    }
                    self.loading = false;
                    self.failure = None;
                } else if let Some(controller) = self.controller.upgrade()
                    && let Ok(controller) = controller.try_read()
                    && let Some(InspectionDispatchState::Unavailable(reason)) =
                        controller.inspection_dispatch(&self.id, request.request_id())
                {
                    self.failure = Some(format!("{reason:?}"));
                    self.loading = false;
                }
            }
            if let Some(selected) = &self.selected {
                let live = self
                    .rows(&HashSet::new())
                    .into_iter()
                    .find(|row| row.key == selected.key);
                self.stale = live.as_ref().is_none_or(|row| {
                    row.state != selected.state
                        || row.updated_at != selected.updated_at
                        || row.activity != selected.activity
                        || row.host != selected.host
                        || row.observation != selected.observation
                        || row.freshness != selected.freshness
                });
                if live.is_none()
                    || (selected.observation.is_some()
                        && (!self.observation_connected
                            || live
                                .as_ref()
                                .is_some_and(|row| row.observation != selected.observation)))
                {
                    if self.loading {
                        self.failure = Some("NotRunning".into());
                    }
                    self.loading = false;
                    withdraw = true;
                }
            }
        });
        if withdraw {
            self.cancel_deferred(cx);
        }
        self.sync_refresh();
        let changed = previous_revision
            != self
                .observed
                .as_ref()
                .map(|s| (s.epoch.clone(), s.revision))
            || previously_connected != self.observation_connected
            || (self
                .selected
                .as_ref()
                .is_some_and(|r| r.observation.is_none())
                && previous_inventory != self.snapshot);
        if changed
            && self.selected.is_some()
            && !self.inspection_suspended
            && self.agent.as_ref().is_none_or(|a| a.active)
        {
            self.detail_dirty = true;
        }
        if self.detail_dirty
            && !self.loading
            && !self.inspection_suspended
            && !self.refresh_scheduled
        {
            self.refresh_scheduled = true;
            // Resource notifications may be delivered while the controller's
            // intake is borrowed. Admit commands after that update unwinds.
            cx.spawn(async move |this, cx| {
                let _ = this.update(cx, |surface, cx| {
                    surface.refresh_scheduled = false;
                    if !surface.detail_dirty || surface.loading || surface.inspection_suspended {
                        return;
                    }
                    let live = surface.selected.as_ref().and_then(|selected| {
                        surface.rows(&HashSet::new()).into_iter().find(|row| {
                            row.key == selected.key && row.observation == selected.observation
                        })
                    });
                    if let Some(row) = live
                        .filter(|row| row.observation.is_none() || surface.observation_connected)
                    {
                        surface.refresh_detail(row, cx);
                    }
                });
            })
            .detach();
        }
        self.track_finished(cx);
    }

    fn admit_stream(&self, incoming: &ObservationInspection) -> bool {
        let Some(old) = self
            .observed_reply
            .as_ref()
            .filter(|old| old.reply.target == incoming.reply.target)
        else {
            return true;
        };
        if incoming.reply.revision < old.reply.revision {
            return false;
        }
        if let (Some(old), Some(new)) = (&old.reply.stream, &incoming.reply.stream) {
            // Capture attempts are immutable for an exact producer target. A
            // replacement must supply a new explicit target/epoch, not reuse it.
            return old.attempt == new.attempt
                && old.session_id == new.session_id
                && new.sequence >= old.sequence;
        }
        true
    }

    fn refresh_detail(&mut self, row: Row, cx: &mut Context<Self>) {
        let reply = self.reply.clone();
        let observed = self.observed_reply.clone();
        self.inspect(row, cx);
        self.replace_reply(reply);
        self.set_observed_reply(observed);
    }

    fn replace_reply(&mut self, reply: Option<SubagentInspection>) {
        if self.reply.as_ref().and_then(|reply| reply.history.as_ref())
            != reply.as_ref().and_then(|reply| reply.history.as_ref())
        {
            self.child_observables = reply
                .as_ref()
                .map(model::child_observables)
                .unwrap_or_default();
        }
        self.reply = reply;
        self.refresh_child_evidence();
    }

    /// Adopt a producer inspection and derive its render inputs once.
    fn set_observed_reply(&mut self, reply: Option<ObservationInspection>) {
        self.observed_reply = reply;
        self.refresh_child_evidence();
    }

    /// Cache the live projection and canonical-history revision key for the
    /// current inspections. Both depend only on adopted observations, so the
    /// child conversation no longer rebuilds them on every rendered frame.
    fn refresh_child_evidence(&mut self) {
        if self.reply.is_none() && self.observed_reply.is_none() {
            self.child_observables = model::ChildObservables::default();
        }
        self.child_evidence =
            crate::stream::ChildEvidenceCache::derive(self.observed_reply.as_ref());
        if let Some(metadata) = self
            .observed_reply
            .as_ref()
            .and_then(|reply| reply.reply.stream.as_ref())
            .and_then(|stream| stream.metadata.as_ref())
        {
            self.child_observables.model = metadata
                .model
                .clone()
                .or(self.child_observables.model.take());
            self.child_observables.provider = metadata
                .provider
                .clone()
                .or(self.child_observables.provider.take());
            self.child_observables.thinking = metadata
                .thinking
                .clone()
                .or(self.child_observables.thinking.take());
            // Runtime context is a current estimate. Unknown (for example
            // after compaction) must not keep the previous token count alive.
            self.child_observables.context_tokens = metadata.context_tokens;
        }
    }

    fn inspect(&mut self, row: Row, cx: &mut Context<Self>) {
        let mut row = self
            .rows(&HashSet::new())
            .into_iter()
            .find(|live| live.key == row.key)
            .unwrap_or(row);
        if let Some(agent) = &self.agent
            && agent.identity.observed().is_none()
        {
            row.child = Some(agent.identity.node_id().to_owned());
        }
        self.detail_dirty = false;
        self.inspection_suspended = false;
        self.timeout = None;
        let previous_request = self.request.take();
        let preserve = self.selected.as_ref().is_some_and(|old| {
            old.key == row.key && old.observation == row.observation && old.child == row.child
        });
        self.selected = Some(row.clone());
        if !preserve {
            self.replace_reply(None);
            self.set_observed_reply(None);
        }
        self.failure = None;
        self.stale = false;
        if let Some(target) = row
            .observation
            .as_ref()
            .filter(|_| !self.observation_connected)
        {
            if let Some(request) = &previous_request {
                self.withdraw_request(request, cx);
            }
            let history = self.resource.read_with(cx, |resource, _| {
                resource.conversation().and_then(|conversation| {
                    conversation
                        .subagent_observation
                        .saved_details
                        .iter()
                        .find(|detail| detail.identity == target.identity)
                        .cloned()
                })
            });
            if let Some(history) = history {
                let reply = model::saved_inspection(&history, target.clone());
                self.replace_reply(Some(model::adapt_inspection(&reply)));
                self.set_observed_reply(Some(reply));
                self.loading = false;
                self.stale = true;
                cx.notify();
                return;
            }
            let retained = self.resource.read_with(cx, |resource, _| {
                resource.conversation().and_then(|conversation| {
                    conversation
                        .subagent_observation
                        .inspections
                        .iter()
                        .rev()
                        .find(|detail| &detail.reply.target == target)
                        .cloned()
                })
            });
            if let Some(reply) = retained {
                self.replace_reply(Some(model::adapt_inspection(&reply)));
                self.set_observed_reply(Some(reply));
            } else {
                self.failure = Some("NotRunning".into());
            }
            self.loading = false;
            self.stale = true;
            cx.notify();
            return;
        }
        if row.observation.is_none() {
            if let Some(request) = &previous_request {
                self.withdraw_request(request, cx);
            }
            self.loading = false;
            cx.notify();
            return;
        }
        let target = SubagentInspectionTarget::Observation(
            row.observation.clone().expect("observation checked above"),
        );
        match (self.sink)(&self.id, &target, 100, cx) {
            Ok(request) => {
                self.loading = true;
                self.request = Some(request.clone());
                if let Some(previous) = &previous_request {
                    self.withdraw_request(previous, cx);
                }
                self.timeout = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_secs(12))
                        .await;
                    let _ = this.update(cx, |surface, cx| {
                        if surface.loading
                            && surface
                                .request
                                .as_ref()
                                .is_some_and(|r| r.request_id() == request.request_id())
                        {
                            surface.cancel_deferred(cx);
                            surface.loading = false;
                            surface.failure = Some("TimedOut".into());
                            cx.notify();
                        }
                    });
                }));
            }
            Err(reason) => {
                self.request = previous_request;
                self.loading = false;
                self.failure = Some(format!("{reason:?}"));
            }
        }
        cx.notify();
    }
    fn text(&mut self, id: MessageId) -> SharedString {
        self.i18n.tr(id, &[]).into()
    }
    fn source(&self, tab: DetailTab) -> Option<String> {
        if let Some(reply) = &self.observed_reply {
            return model::observation_source(reply, tab);
        }
        if let Some(host) = self
            .selected
            .as_ref()
            .filter(|row| row.observation.is_none())
            .and_then(|row| row.host.as_ref())
        {
            return match tab {
                DetailTab::Task => host.target.clone(),
                DetailTab::Transcript => host.detail.clone(),
                DetailTab::Output => host.report.clone(),
            };
        }
        self.reply
            .as_ref()
            .and_then(|reply| model::source(reply, tab))
    }
    fn rows(&self, collapsed: &HashSet<String>) -> Vec<Row> {
        model::inventory_rows_with_tree(
            self.snapshot.as_ref(),
            self.observed.as_ref(),
            collapsed,
            self.full_tree,
        )
    }
    fn display_rows(&self) -> Vec<Row> {
        let rows = if self.full_tree {
            self.rows(&self.collapsed)
        } else {
            self.rows(&HashSet::new())
        };
        let live = self.retain_live(rows);
        if self.full_tree {
            live
        } else {
            model::task_rows(live)
        }
    }
    /// Finished rows leave the list once the linger window closes. A row keeps
    /// its place while it is the inspected row, and only a row whose ancestors
    /// are all terminal can leave, so a released child never orphans a running
    /// tree. This filters the display list; the retained snapshot is untouched.
    fn retain_live(&self, rows: Vec<Row>) -> Vec<Row> {
        let released = (0..rows.len())
            .map(|index| self.released(&rows, index))
            .collect::<Vec<_>>();
        rows.into_iter()
            .zip(released)
            .filter_map(|(row, released)| (!released).then_some(row))
            .collect()
    }
    fn released(&self, rows: &[Row], index: usize) -> bool {
        let row = &rows[index];
        if !is_terminal(row.state)
            || self
                .selected
                .as_ref()
                .is_some_and(|selected| selected.key == row.key)
            || !self
                .finished_since
                .get(&row.key)
                .is_some_and(|since| since.elapsed() >= self.finished_linger)
        {
            return false;
        }
        rows[..index]
            .iter()
            .filter(|parent| is_ancestor_key(&parent.key, &row.key))
            .all(|parent| is_terminal(parent.state))
    }
    /// Record terminal rows and arm one wake at the next release deadline, so a
    /// finished list settles even when the producer publishes nothing again.
    fn track_finished(&mut self, cx: &mut Context<Self>) {
        let rows = self.rows(&HashSet::new());
        let now = Instant::now();
        let keys = rows
            .iter()
            .map(|row| row.key.as_str())
            .collect::<HashSet<_>>();
        self.finished_since
            .retain(|key, _| keys.contains(key.as_str()));
        for row in &rows {
            if is_terminal(row.state) {
                self.finished_since.entry(row.key.clone()).or_insert(now);
            }
        }
        self.schedule_expiry(cx);
    }
    fn schedule_expiry(&mut self, cx: &mut Context<Self>) {
        self.expiry = None;
        let wait = self
            .finished_since
            .values()
            .map(|since| self.finished_linger.saturating_sub(since.elapsed()))
            .filter(|wait| !wait.is_zero())
            .min();
        let Some(wait) = wait else {
            return;
        };
        self.expiry = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        }));
    }
}
fn is_terminal(state: SubagentState) -> bool {
    matches!(
        state,
        SubagentState::Complete
            | SubagentState::Failed
            | SubagentState::Partial
            | SubagentState::Stopped
            | SubagentState::Rejected
    )
}
/// Row keys frame their parent chain (`{parent}/{len}:{id}`), so a prefix match
/// identifies an ancestor without a second tree walk.
fn is_ancestor_key(parent: &str, child: &str) -> bool {
    child.len() > parent.len()
        && child.starts_with(parent)
        && child.as_bytes()[parent.len()] == b'/'
}
fn state_message(state: SubagentState) -> MessageId {
    match state {
        SubagentState::Queued => MessageId::SubagentsQueued,
        SubagentState::Running => MessageId::SubagentsRunning,
        SubagentState::Complete => MessageId::SubagentsComplete,
        SubagentState::Failed => MessageId::SubagentsFailed,
        SubagentState::Partial => MessageId::SubagentsPartial,
        SubagentState::Paused => MessageId::SubagentsPaused,
        SubagentState::Stopped => MessageId::SubagentsStopped,
        SubagentState::Rejected => MessageId::SubagentsRejected,
    }
}
impl Focusable for SubagentsSurface {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl Drop for SubagentsSurface {
    fn drop(&mut self) {
        self.cancel();
    }
}
impl Render for SubagentsSurface {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.agent.is_some() {
            self.sync_child_control(window, cx);
            return self.render_agent(window, cx).into_any_element();
        }
        let tokens = theme::MaterialTokens::current(cx);
        let rows = self.display_rows();
        let independent = model::independent(self.observed.as_ref());
        let inventory = model::inventory_rows(
            self.snapshot.as_ref(),
            self.observed.as_ref(),
            &HashSet::new(),
        );
        let inventory = self.retain_live(inventory);
        let count = model::task_count(&inventory);
        let heading = self.i18n.tr(
            if independent {
                MessageId::SubagentsConversationsCount
            } else {
                MessageId::SubagentsTasksCount
            },
            &[("count", UiValue::Unsigned(count as u64))],
        );
        let total = self.i18n.tr(
            MessageId::SubagentsTaskCount,
            &[("count", UiValue::Unsigned(count as u64))],
        );
        let tree_label = self.text(if self.full_tree {
            MessageId::SubagentsTaskList
        } else {
            MessageId::SubagentsFullTree
        });
        let menu_owner = cx.weak_entity();
        let mut tree = div().v_flex().min_w_0().child(
            div()
                .id(if independent {
                    "sa-conversations-heading"
                } else {
                    "sa-task-heading"
                })
                .test_support()
                .aria_label(heading)
                .h_flex()
                .flex_wrap()
                .items_center()
                .gap(theme::spacing::XS)
                .min_w_0()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(theme::typography::INTERFACE_PRIMARY.size)
                        .line_height(theme::typography::INTERFACE_PRIMARY.line_height)
                        .text_color(tokens.on_surface_variant)
                        .child(self.text(if independent {
                            MessageId::SubagentsConversations
                        } else {
                            MessageId::SubagentsTask
                        })),
                )
                .child(
                    div()
                        .id(if independent {
                            "sa-conversations-count"
                        } else {
                            "sa-task-count"
                        })
                        .test_support()
                        .aria_label(total.clone())
                        .text_size(theme::typography::INTERFACE_SECONDARY.size)
                        .text_color(tokens.on_surface_variant)
                        .child(total),
                )
                .when(self.origin_title.is_none(), |heading| {
                    heading.child(
                        octarium_component::controls::quiet_action("sa-full-tree")
                            .icon(IconName::Ellipsis)
                            .tooltip(tree_label.clone())
                            .accessibility_label(tree_label.clone())
                            .dropdown_menu(move |menu, _, _| {
                                let owner = menu_owner.clone();
                                menu.item(
                                    gpui_kit::component::menu::PopupMenuItem::new(
                                        tree_label.clone(),
                                    )
                                    .on_click(
                                        move |_, window, cx| {
                                            let _ = owner.update(cx, |surface, cx| {
                                                surface.set_full_tree(
                                                    !surface.full_tree,
                                                    window,
                                                    cx,
                                                );
                                            });
                                        },
                                    ),
                                )
                            }),
                    )
                }),
        );
        if rows.is_empty() {
            tree = if self.protocol_error.is_some() {
                tree.child(self.text(MessageId::SubagentsSnapshotUnavailable))
            } else {
                tree.flex_1().min_h_0().child(crate::empty::render(
                    self.text(MessageId::SubagentsEmpty),
                    &tokens,
                ))
            };
        }
        for (index, row) in rows.into_iter().enumerate() {
            let separate_root = index > 0 && row.depth == 0;
            tree = tree.child(
                div()
                    .min_w_0()
                    .when(separate_root, |wrapper| wrapper.mt_2())
                    .child(self.render_row(row, cx)),
            );
        }
        if let Some(snapshot) = &self.observed {
            let omitted = &snapshot.omitted;
            if omitted.roots.saturating_add(omitted.history) > 0 || omitted.nodes > 0 {
                tree = tree.child(
                    div()
                        .text_size(px(11.))
                        .text_color(tokens.on_surface_variant)
                        .child(self.i18n.tr(
                            MessageId::SubagentsOmitted,
                            &[
                                (
                                    "runs",
                                    UiValue::Unsigned(
                                        omitted.roots.saturating_add(omitted.history),
                                    ),
                                ),
                                ("children", UiValue::Unsigned(omitted.nodes)),
                            ],
                        )),
                );
            }
            if !snapshot.coverage.complete {
                tree = tree.child(
                    div()
                        .text_size(px(11.))
                        .text_color(tokens.on_surface_variant)
                        .child(self.i18n.tr(MessageId::SubagentsPartialCoverage, &[])),
                );
            }
            if snapshot.history_error.is_some() {
                tree = tree.child(
                    div()
                        .text_size(px(11.))
                        .text_color(tokens.warning)
                        .child(self.i18n.tr(MessageId::SubagentsHistoryUnavailable, &[])),
                );
            }
        } else if let Some(snapshot) = &self.snapshot {
            let omitted = &snapshot.omitted;
            if omitted.runs > 0 || omitted.children > 0 || omitted.byte_limit_exceeded {
                tree = tree.child(
                    div()
                        .text_size(px(11.))
                        .text_color(tokens.on_surface_variant)
                        .child(self.i18n.tr(
                            MessageId::SubagentsOmitted,
                            &[
                                ("runs", UiValue::Unsigned(omitted.runs)),
                                ("children", UiValue::Unsigned(omitted.children)),
                            ],
                        )),
                );
            }
        }
        if let Some(error) = &self.protocol_error {
            tree = tree.child(error.clone());
        }
        let inspector = self
            .selected
            .is_some()
            .then(|| self.inspector(cx).into_any_element());
        div()
            .id("subagents-surface")
            .test_support()
            .v_flex()
            .w_full()
            .when(!self.browser_group, |root| root.h_full())
            .min_w_0()
            .min_h_0()
            .track_focus(&self.focus)
            .text_color(tokens.on_surface)
            .text_size(theme::typography::INTERFACE_PRIMARY.size)
            .line_height(theme::typography::INTERFACE_PRIMARY.line_height)
            .child(
                div()
                    .id("sa-tree-scroll")
                    .test_support()
                    .v_flex()
                    .flex_1()
                    .when(!self.browser_group, |tree| {
                        tree.min_h(gpui_kit::relative(0.4))
                    })
                    .when(self.browser_group, |tree| {
                        tree.flex_none()
                            .h(window.rem_size()
                                * (self.browser_group_height().unwrap_or(100.) / 16.))
                    })
                    .min_w_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p_4()
                    .child(tree),
            )
            .when_some(inspector, |root, inspector| root.child(inspector))
            .into_any_element()
    }
}
