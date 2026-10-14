//! One retained session surface, transferred between workspace hosts.
use crate::ui::components::controls::icon_action;
use crate::ui::sessions::{
    controller::{InspectionDispatchState, SessionController, SubagentInspectionSink},
    resource::SessionResource,
};
use crate::{
    domain::SessionId,
    i18n::{
        I18n,
        message::{MessageId, UiValue},
    },
    theme,
};
use gpui_kit::base::SelectableText;
use gpui_kit::component::{
    Disableable as _, Icon, IconName, Selectable as _, StyledExt as _,
    button::{Button, ButtonCustomVariant, ButtonVariants as _},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Animation, AnimationExt as _, App, Bounds, Context, Entity, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, TestSupportExt as _,
    Transformation, Window, canvas, div, fill, linear, percentage, point, px, size,
};
use minipi_domain::{
    session::subagents::{
        InspectionMessageKind, SubagentInspection, SubagentInspectionRequest,
        SubagentInspectionTarget, SubagentSnapshot, SubagentState,
    },
    settings::locale::SupportedLocale,
};
use std::{
    cell::RefCell,
    collections::HashSet,
    rc::{Rc, Weak},
    time::Duration,
};
pub(in crate::ui) mod browser;
mod control;
mod model;
use minipi_domain::session::subagents::observation::{
    ObservationFreshness, ObservationIdentity, ObservationInspection, ObservationSnapshot,
};
use model::{DetailTab, Row};

// M3 Dock children: 10 px margin + 1 px guide + 8 px padding.
const TREE_ADVANCE: f32 = 19.;
// The reference has a 52px minimum; its 50px selector plus 2px
// top/bottom row padding measures 54px in the browser.
const ROW_HEIGHT: f32 = 54.;

pub(in crate::ui) struct SubagentsSurface {
    id: SessionId,
    resource: Entity<SessionResource>,
    controller: Weak<RefCell<SessionController>>,
    sink: SubagentInspectionSink,
    snapshot: Option<SubagentSnapshot>,
    observed: Option<ObservationSnapshot>,
    observation_connected: bool,
    protocol_error: Option<String>,
    collapsed: HashSet<String>,
    selected: Option<Row>,
    tab: DetailTab,
    request: Option<SubagentInspectionRequest>,
    reply: Option<SubagentInspection>,
    observed_reply: Option<ObservationInspection>,
    failure: Option<String>,
    loading: bool,
    stale: bool,
    focus: FocusHandle,
    scroll: ScrollHandle,
    detail_scroll: ScrollHandle,
    i18n: I18n,
    _observation: Option<Subscription>,
    timeout: Option<Task<()>>,
    agent: Option<control::AgentViewState>,
    open_agent: Option<OpenAgentSink>,
}

pub(in crate::ui) type OpenAgentSink =
    Rc<dyn Fn(&SessionId, &ObservationIdentity, String, &mut Window, &mut App)>;

impl SubagentsSurface {
    pub(in crate::ui) fn new(
        id: SessionId,
        resource: Entity<SessionResource>,
        controller: Weak<RefCell<SessionController>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let sink = SessionController::inspection_sink(controller.clone());
        let observation = cx.observe(&resource, |surface, _, cx| {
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
            tab: DetailTab::Task,
            request: None,
            reply: None,
            observed_reply: None,
            failure: None,
            loading: false,
            stale: false,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            detail_scroll: ScrollHandle::new(),
            i18n: I18n::new(locale),
            _observation: Some(observation),
            timeout: None,
            agent: None,
            open_agent: None,
        };
        surface.sync(cx);
        surface
    }
    pub(in crate::ui) fn set_open_agent_sink(&mut self, sink: OpenAgentSink) {
        self.open_agent = Some(sink);
    }
    pub(in crate::ui) fn set_locale(&mut self, locale: SupportedLocale, cx: &mut Context<Self>) {
        if self.i18n.locale() == locale {
            return;
        }
        self.i18n = I18n::new(locale);
        cx.notify();
    }
    pub(in crate::ui) fn available(&self) -> bool {
        self.observed.as_ref().map_or_else(
            || self.snapshot.as_ref().is_some_and(|s| !s.runs.is_empty()),
            |s| !s.roots.is_empty(),
        ) || self.protocol_error.is_some()
    }
    #[cfg(test)]
    pub(in crate::ui) fn set_test_inspection_sink(&mut self, sink: SubagentInspectionSink) {
        self.sink = sink;
    }
    pub(in crate::ui) fn close_inspection(&mut self, cx: &mut Context<Self>) {
        self.cancel();
        self.selected = None;
        self.reply = None;
        self.observed_reply = None;
        self.loading = false;
        self.failure = None;
        self.stale = false;
        cx.notify();
    }
    pub(in crate::ui) fn suspend_inspection(&mut self, cx: &mut Context<Self>) {
        self.cancel();
        self.loading = false;
        cx.notify();
    }
    fn cancel(&mut self) {
        self.timeout = None;
        if let Some(request) = self.request.take()
            && let Some(controller) = self.controller.upgrade()
            && let Ok(mut controller) = controller.try_borrow_mut()
        {
            controller.cancel_inspection(&self.id, request.request_id());
        }
    }
    fn sync(&mut self, cx: &mut Context<Self>) {
        let resource = self.resource.read(cx);
        let conversation = resource.conversation();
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
            self.protocol_error = Some(self.i18n.tr(MessageId::SubagentsHistoryUnavailable, &[]));
        }
        if let Some(request) = &self.request {
            let received = match request {
                SubagentInspectionRequest::Legacy(request) => conversation
                    .subagent_inspections
                    .iter()
                    .rev()
                    .find(|reply| request.matches(&reply.reply))
                    .cloned(),
                SubagentInspectionRequest::Observation(request) => {
                    let reply = conversation
                        .subagent_observation
                        .inspections
                        .iter()
                        .rev()
                        .find(|reply| request.matches(&reply.reply));
                    self.observed_reply = reply.cloned();
                    reply.map(model::adapt_inspection)
                }
            };
            if let Some(reply) = received {
                if self.reply.as_ref() != Some(&reply) {
                    self.reply = Some(reply);
                }
                self.loading = false;
                self.failure = None;
            } else if let Some(controller) = self.controller.upgrade()
                && let Ok(controller) = controller.try_borrow()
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
                self.cancel();
            }
        }
    }
    fn inspect(&mut self, row: Row, cx: &mut Context<Self>) {
        let row = self
            .rows(&HashSet::new())
            .into_iter()
            .find(|live| live.key == row.key)
            .unwrap_or(row);
        self.cancel();
        self.selected = Some(row.clone());
        self.reply = None;
        self.observed_reply = None;
        self.failure = None;
        self.stale = false;
        if let Some(target) = row
            .observation
            .as_ref()
            .filter(|_| !self.observation_connected)
        {
            let history = self
                .resource
                .read(cx)
                .conversation()
                .subagent_observation
                .saved_details
                .iter()
                .find(|detail| detail.identity == target.identity)
                .cloned();
            if let Some(history) = history {
                let reply = model::saved_inspection(&history, target.clone());
                self.reply = Some(model::adapt_inspection(&reply));
                self.observed_reply = Some(reply);
                self.loading = false;
                self.stale = true;
                cx.notify();
                return;
            }
            let retained = self
                .resource
                .read(cx)
                .conversation()
                .subagent_observation
                .inspections
                .iter()
                .rev()
                .find(|detail| &detail.reply.target == target)
                .cloned();
            if let Some(reply) = retained {
                self.reply = Some(model::adapt_inspection(&reply));
                self.observed_reply = Some(reply);
            } else {
                self.failure = Some("NotRunning".into());
            }
            self.loading = false;
            self.stale = true;
            cx.notify();
            return;
        }
        if row.host.is_some() && row.observation.is_none() {
            self.loading = false;
            cx.notify();
            return;
        }
        let target = row.observation.as_ref().map_or_else(
            || SubagentInspectionTarget::Legacy {
                async_id: row.run.clone(),
                child_id: row.child.clone(),
            },
            |target| SubagentInspectionTarget::Observation(target.clone()),
        );
        match (self.sink)(&self.id, &target, 100, cx) {
            Ok(request) => {
                self.loading = true;
                self.request = Some(request.clone());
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
                            surface.cancel();
                            surface.loading = false;
                            surface.failure = Some("TimedOut".into());
                            cx.notify();
                        }
                    });
                }));
            }
            Err(reason) => {
                self.loading = false;
                self.failure = Some(format!("{reason:?}"));
            }
        }
        cx.notify();
    }
    fn text(&mut self, id: MessageId) -> SharedString {
        self.i18n.tr(id, &[]).into()
    }
    fn source(&self) -> Option<String> {
        if let Some(reply) = &self.observed_reply {
            return model::observation_source(reply, self.tab);
        }
        if let Some(host) = self
            .selected
            .as_ref()
            .filter(|row| row.observation.is_none())
            .and_then(|row| row.host.as_ref())
        {
            return match self.tab {
                DetailTab::Task => host.target.clone(),
                DetailTab::Transcript => host.detail.clone(),
                DetailTab::Output => host.report.clone(),
                DetailTab::Raw => serde_json::to_string_pretty(host).ok(),
            };
        }
        self.reply
            .as_ref()
            .and_then(|reply| model::source(reply, self.tab))
    }
    fn rows(&self, collapsed: &HashSet<String>) -> Vec<Row> {
        if let Some(snapshot) = &self.observed {
            model::observed_rows(snapshot, collapsed)
        } else {
            self.snapshot
                .as_ref()
                .map(|snapshot| model::rows(snapshot, collapsed))
                .unwrap_or_default()
        }
    }
    fn render_row(
        &mut self,
        row: Row,
        select_gap: gpui_kit::Pixels,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let tokens = theme::MaterialTokens::current(cx);
        let selected = self.selected.as_ref().is_some_and(|s| s.key == row.key);
        let row_button = ButtonCustomVariant::new(cx).foreground(tokens.on_surface);
        let label = row.label.clone();
        let state = self.text(state_message(row.state));
        let (state_icon, state_color) = match row.state {
            SubagentState::Running => (IconName::LoaderCircle, tokens.primary),
            SubagentState::Complete => (IconName::Check, tokens.success),
            SubagentState::Failed | SubagentState::Rejected => (IconName::CircleX, tokens.error),
            SubagentState::Partial => (IconName::TriangleAlert, tokens.warning),
            SubagentState::Paused => (IconName::Pause, tokens.warning),
            SubagentState::Queued => (IconName::Dash, tokens.on_surface_variant),
            SubagentState::Stopped => (IconName::Ban, tokens.on_surface_variant),
        };
        let status_icon = Icon::new(state_icon)
            .size(px(if row.state == SubagentState::Running {
                10.
            } else {
                12.
            }))
            .text_color(state_color);
        let status_icon = if row.state == SubagentState::Running
            && row
                .freshness
                .is_none_or(|freshness| freshness == ObservationFreshness::Live)
        {
            status_icon
                .with_animation(
                    SharedString::from(format!("sa-spin-{}", row.key)),
                    Animation::new(Duration::from_secs(1))
                        .repeat_synced()
                        .with_easing(linear),
                    |icon, phase| icon.transform(Transformation::rotate(percentage(phase))),
                )
                .into_any_element()
        } else {
            status_icon.into_any_element()
        };
        let kind_icon = match row.kind {
            minipi_domain::session::subagents::SubagentNodeKind::Subagent => IconName::Bot,
            minipi_domain::session::subagents::SubagentNodeKind::Workflow => IconName::Network,
            minipi_domain::session::subagents::SubagentNodeKind::Step => IconName::Settings2,
            minipi_domain::session::subagents::SubagentNodeKind::HostStep => IconName::Info,
        };
        let kind = self.text(match row.kind {
            minipi_domain::session::subagents::SubagentNodeKind::Subagent => {
                MessageId::SubagentsKindSubagent
            }
            minipi_domain::session::subagents::SubagentNodeKind::Workflow => {
                MessageId::SubagentsKindWorkflow
            }
            minipi_domain::session::subagents::SubagentNodeKind::Step => {
                MessageId::SubagentsKindStep
            }
            minipi_domain::session::subagents::SubagentNodeKind::HostStep => {
                MessageId::SubagentsKindHost
            }
        });
        let key = row.key.clone();
        let mut header = div()
            .h_flex()
            .items_center()
            .gap(theme::spacing::XS)
            .min_w_0();
        if row.branch {
            let collapsed = self.collapsed.contains(&key);
            let disclosure = self.i18n.tr(
                if collapsed {
                    MessageId::SubagentsExpand
                } else {
                    MessageId::SubagentsCollapse
                },
                &[("name", UiValue::Text(label.clone()))],
            );
            header = header.child(
                icon_action(
                    SharedString::from(format!("sa-disclosure-{key}")),
                    Icon::new(if collapsed {
                        IconName::ChevronRight
                    } else {
                        IconName::ChevronDown
                    })
                    .size(px(14.)),
                    disclosure,
                )
                .custom(
                    ButtonCustomVariant::new(cx)
                        .foreground(tokens.on_surface_variant)
                        .hover(tokens.on_surface.alpha(0.06))
                        .active(tokens.on_surface.alpha(0.06)),
                )
                .w(px(20.))
                .h(px(28.))
                .on_click(cx.listener(move |surface, _, _, cx| {
                    if !surface.collapsed.remove(&key) {
                        surface.collapsed.insert(key.clone());
                    }
                    cx.notify();
                })),
            );
        } else {
            header = header.child(div().w(px(20.)).flex_shrink_0());
        }
        let activity = row.activity.as_ref().map(|activity| {
            let mut text = activity.current_tool.clone().unwrap_or_default();
            for (count, message) in [
                (activity.turn_count, MessageId::SubagentsTurns),
                (activity.tool_count, MessageId::SubagentsTools),
            ] {
                if let Some(count) = count {
                    if !text.is_empty() {
                        text.push_str(" · ");
                    }
                    text.push_str(
                        &self
                            .i18n
                            .tr(message, &[("count", UiValue::Unsigned(count))]),
                    );
                }
            }
            text
        });
        let hint = match row
            .activity
            .as_ref()
            .and_then(|activity| activity.state.as_deref())
        {
            Some("needs_attention") => Some((
                self.text(MessageId::SubagentsNeedsAttention),
                tokens.warning,
            )),
            _ => None,
        };
        let mut metadata = kind.to_string();
        if let Some(freshness) = row
            .freshness
            .filter(|freshness| *freshness != ObservationFreshness::Live)
        {
            metadata.push_str(" · ");
            metadata.push_str(&self.i18n.tr(
                if freshness == ObservationFreshness::Disconnected {
                    MessageId::SubagentsDisconnected
                } else {
                    MessageId::SubagentsLastKnown
                },
                &[],
            ));
        }
        if let Some(activity) = activity.filter(|activity| !activity.is_empty()) {
            metadata.push_str(" · ");
            metadata.push_str(&activity);
        }
        let target = row.clone();
        header = header
            .child(
                Button::new(SharedString::from(format!("sa-node-{}", row.key)))
                    // The outer row owns all fills; ghost buttons paint another
                    // hover/pressed surface in the pinned Kit implementation.
                    .custom(row_button)
                    .compact()
                    .tab_stop(true)
                    .flex_1()
                    .min_w_0()
                    .h(px(50.))
                    .rounded(theme::spacing::XS)
                    .px_0()
                    .accessibility_label(label.clone())
                    .tooltip(label.clone())
                    .child(
                        div()
                            .h_flex()
                            .w_full()
                            .min_w_0()
                            .items_start()
                            .font_weight(gpui_kit::FontWeight::NORMAL)
                            .gap(select_gap)
                            .child(Icon::new(kind_icon).size(px(16.)).mt(px(2.)).text_color(
                                if row.state == SubagentState::Running {
                                    tokens.primary
                                } else {
                                    tokens.on_surface_variant
                                },
                            ))
                            .child(
                                div()
                                    .v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .font_weight(gpui_kit::FontWeight::NORMAL)
                                            .line_height(px(20.))
                                            .text_ellipsis()
                                            .child(label),
                                    )
                                    .child(
                                        div()
                                            .h_flex()
                                            .min_w_0()
                                            .gap(px(6.))
                                            .text_size(px(10.))
                                            .line_height(px(16.))
                                            .text_color(tokens.on_surface_variant)
                                            .child(
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "sa-node-metadata-{}",
                                                        row.key
                                                    )))
                                                    .test_support()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .text_ellipsis()
                                                    .role(gpui_kit::Role::Label)
                                                    .aria_value(metadata.clone())
                                                    .child(metadata),
                                            )
                                            .when_some(hint, |metadata, (text, color)| {
                                                metadata.child(
                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "sa-activity-hint-{}",
                                                            row.key
                                                        )))
                                                        .test_support()
                                                        .flex_shrink_0()
                                                        .text_color(color)
                                                        .role(gpui_kit::Role::Label)
                                                        .aria_value(text.clone())
                                                        .child(text),
                                                )
                                            }),
                                    ),
                            ),
                    )
                    .on_click(
                        cx.listener(move |surface, _, _, cx| surface.inspect(target.clone(), cx)),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap(theme::spacing::XS)
                    .flex_shrink_0()
                    .text_size(theme::typography::LABEL_SMALL.size)
                    .line_height(theme::typography::LABEL_SMALL.line_height)
                    .text_color(state_color)
                    .child(status_icon)
                    .child(state),
            );
        let body = div()
            .id(SharedString::from(format!("sa-row-{}", row.key)))
            .test_support()
            .v_flex()
            .flex_1()
            .min_w_0()
            .h(px(ROW_HEIGHT))
            .pr(theme::spacing::XS)
            .py(px(2.))
            .rounded(theme::shape::ROW)
            .hover(move |style| {
                style.bg(if selected {
                    tokens.primary.alpha(0.07)
                } else {
                    tokens.on_surface.alpha(0.04)
                })
            })
            .when(selected, |body| body.bg(tokens.primary.alpha(0.07)))
            .child(header);
        let depth = row.depth;
        div()
            .h_flex()
            .min_w_0()
            .when(depth > 0, |wrapper| {
                wrapper.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            for level in 0..depth {
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(
                                            bounds.left() + px(level as f32 * TREE_ADVANCE + 10.),
                                            bounds.top(),
                                        ),
                                        size(px(1.), px(ROW_HEIGHT)),
                                    ),
                                    tokens.outline_variant,
                                ));
                            }
                        },
                    )
                    .w(px(depth as f32 * TREE_ADVANCE))
                    .h(px(ROW_HEIGHT))
                    .flex_shrink_0(),
                )
            })
            .child(body)
            .into_any_element()
    }
    fn inspector(&mut self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let tokens = theme::MaterialTokens::current(cx);
        let mut tabs = div().h_flex().items_center().gap(theme::spacing::XS);
        for (tab, label) in [
            (DetailTab::Task, MessageId::SubagentsTask),
            (DetailTab::Transcript, MessageId::SubagentsTranscript),
            (DetailTab::Output, MessageId::SubagentsOutput),
            (DetailTab::Raw, MessageId::SubagentsRaw),
        ] {
            let text = self.text(label);
            tabs = tabs.child(
                Button::new(label.key())
                    .custom(
                        ButtonCustomVariant::new(cx)
                            .foreground(if self.tab == tab {
                                tokens.primary
                            } else {
                                tokens.on_surface_variant
                            })
                            .color(if self.tab == tab {
                                tokens.primary.alpha(0.08)
                            } else {
                                tokens.on_surface.alpha(0.)
                            })
                            .hover(if self.tab == tab {
                                tokens.primary.alpha(0.08)
                            } else {
                                tokens.on_surface.alpha(0.04)
                            })
                            .active(if self.tab == tab {
                                tokens.primary.alpha(0.08)
                            } else {
                                tokens.on_surface.alpha(0.04)
                            }),
                    )
                    .compact()
                    .tab_stop(true)
                    .h(px(28.))
                    .accessibility_label(text.clone())
                    .child(
                        div()
                            .text_size(theme::typography::LABEL_MEDIUM.size)
                            .child(text),
                    )
                    .selected(self.tab == tab)
                    .when(self.tab == tab, |button| {
                        button
                            .bg(tokens.primary.alpha(0.08))
                            .text_color(tokens.primary)
                    })
                    .on_click(cx.listener(move |surface, _, _, cx| {
                        surface.tab = tab;
                        cx.notify();
                    })),
            );
        }
        let copy = self.text(MessageId::SubagentsCopy);
        let source = self.source();
        let copy_source = source.clone();
        let refresh = self.text(MessageId::SubagentsRefresh);
        let close = self.text(MessageId::SubagentsClose);
        let open_agent = self.text(MessageId::SubagentsOpenAgent);
        let can_open = self.agent.is_none()
            && self.open_agent.is_some()
            && self.selected.as_ref().is_some_and(|row| {
                row.kind == minipi_domain::session::subagents::SubagentNodeKind::Step
                    && row.observation.is_some()
            });
        let controls = div()
            .h_flex()
            .items_center()
            .gap(theme::spacing::XS)
            .child(
                icon_action(
                    "sa-refresh",
                    Icon::new(IconName::RefreshCw).size(px(14.)),
                    refresh,
                )
                .size(px(24.))
                .on_click(cx.listener(|surface, _, _, cx| {
                    if let Some(row) = surface.selected.clone() {
                        surface.inspect(row, cx);
                    }
                })),
            )
            .child(
                icon_action("sa-copy", Icon::new(IconName::Copy).size(px(14.)), copy)
                    .size(px(24.))
                    .disabled(source.is_none())
                    .on_click(move |_, _, cx| {
                        if let Some(source) = &copy_source {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                source.clone(),
                            ));
                        }
                    }),
            )
            .when(can_open, |controls| {
                controls.child(
                    icon_action(
                        "sa-open-agent",
                        Icon::new(IconName::ExternalLink).size(px(14.)),
                        open_agent,
                    )
                    .size(px(24.))
                    .on_click(cx.listener(|surface, _, window, cx| {
                        if let (Some(sink), Some(row)) = (&surface.open_agent, &surface.selected)
                            && let Some(target) = &row.observation
                        {
                            sink(&surface.id, &target.identity, row.label.clone(), window, cx);
                        }
                    })),
                )
            })
            .when(self.agent.is_none(), |controls| {
                controls.child(
                    icon_action(
                        "sa-inspector-close",
                        Icon::new(IconName::Close).size(px(14.)),
                        close,
                    )
                    .size(px(24.))
                    .on_click(cx.listener(|surface, _, _, cx| surface.close_inspection(cx))),
                )
            });
        let error = self
            .failure
            .clone()
            .or_else(|| {
                self.reply
                    .as_ref()
                    .and_then(|r| r.reply.error.as_ref().map(|e| e.message.clone()))
            })
            .or_else(|| {
                self.observed_reply
                    .as_ref()
                    .and_then(|reply| match self.tab {
                        DetailTab::Task => None,
                        DetailTab::Transcript => {
                            reply.reply.field_errors.as_ref()?.transcript.clone()
                        }
                        DetailTab::Output => reply.reply.field_errors.as_ref()?.output.clone(),
                        DetailTab::Raw => None,
                    })
            });
        let loading = self.loading;
        let truncated = self
            .reply
            .as_ref()
            .is_some_and(|r| model::truncated(r, self.tab));
        let stale = self.stale
            || (self
                .selected
                .as_ref()
                .is_some_and(|row| row.observation.is_some())
                && !self.observation_connected)
            || self
                .selected
                .as_ref()
                .and_then(|row| row.host.as_ref())
                .is_some_and(|host| host.stale == Some(true));
        let title = self
            .selected
            .as_ref()
            .map(|row| row.label.clone())
            .unwrap_or_default();
        let mut body = div()
            .v_flex()
            .gap(theme::spacing::XS)
            .min_w_0()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap(theme::spacing::SM)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_ellipsis()
                            .text_size(theme::typography::LABEL_MEDIUM.size)
                            .child(title),
                    )
                    .child(controls),
            )
            .child(tabs);
        for (shown, message) in [
            (stale, MessageId::SubagentsStale),
            (truncated, MessageId::SubagentsTruncated),
        ] {
            if shown {
                body = body.child(
                    div()
                        .text_size(px(11.))
                        .text_color(tokens.on_surface_variant)
                        .child(self.text(message)),
                );
            }
        }
        if let Some(error) = error {
            body = body.child(
                div()
                    .text_size(theme::typography::BODY_SMALL.size)
                    .text_color(tokens.error)
                    .child(self.i18n.tr(
                        MessageId::SubagentsUnavailable,
                        &[("reason", UiValue::Text(error))],
                    )),
            );
        }
        if loading {
            body = body.child(self.text(MessageId::SubagentsLoading));
        } else if let Some(source) = source {
            if self.tab == DetailTab::Transcript
                && self.selected.as_ref().is_some_and(|row| row.host.is_none())
                && self
                    .observed_reply
                    .as_ref()
                    .is_none_or(|reply| reply.reply.transcript.is_none())
            {
                body = body.child(self.render_transcript(cx));
            } else {
                body = body.child(
                    div()
                        .id("sa-detail-source")
                        .test_support()
                        .min_w_0()
                        .when(self.tab == DetailTab::Raw, |body| {
                            body.bg(tokens.surface_container_low)
                                .p(theme::spacing::SM)
                                .rounded(theme::shape::SURFACE)
                                .font_family("Menlo")
                                .text_size(theme::typography::LABEL_SMALL.size)
                        })
                        .child(SelectableText::new("sa-selectable-source", source)),
                );
            }
        } else {
            body = body.child(self.text(MessageId::SubagentsAbsent));
        }
        div()
            .id("sa-inspector")
            .test_support()
            .v_flex()
            .min_w_0()
            .min_h_0()
            .when(self.agent.is_none(), |body| body.max_h(px(420.)))
            .when(self.agent.is_some(), |body| body.flex_1())
            .overflow_y_scroll()
            .track_scroll(&self.detail_scroll)
            .border_t_1()
            .border_color(tokens.outline_variant)
            .bg(tokens.surface)
            .rounded_b(theme::shape::PANEL)
            .p(theme::spacing::MD)
            .child(body)
            .into_any_element()
    }
    fn render_transcript(&mut self, cx: &App) -> gpui_kit::AnyElement {
        let messages = self
            .reply
            .as_ref()
            .map(|reply| reply.reply.messages.clone())
            .unwrap_or_default();
        let tokens = theme::MaterialTokens::current(cx);
        let mut transcript = div().v_flex().gap(theme::spacing::SM).min_w_0();
        for (index, message) in messages.into_iter().enumerate() {
            let kind = self.text(match message.kind {
                InspectionMessageKind::Text => MessageId::SubagentsMessage,
                InspectionMessageKind::ToolCall => MessageId::SubagentsToolCall,
                InspectionMessageKind::ToolResult => MessageId::SubagentsToolResult,
            });
            let mut caption = div()
                .h_flex()
                .gap(theme::spacing::XS)
                .text_size(px(11.))
                .text_color(tokens.on_surface_variant)
                .child(message.role)
                .child(
                    div()
                        .id(("sa-message-kind", index))
                        .test_support()
                        .aria_label(kind.clone())
                        .child(kind),
                );
            if let Some(name) = message.name {
                caption = caption.child(name);
            }
            if message.is_error == Some(true) {
                caption = caption.child(self.text(MessageId::SubagentsToolError));
            }
            transcript = transcript.child(
                div().v_flex().min_w_0().child(caption).child(
                    div()
                        .min_w_0()
                        .when(message.kind != InspectionMessageKind::Text, |body| {
                            body.font_family("Menlo")
                        })
                        .child(SelectableText::new(
                            ("sa-transcript-source", index),
                            message.text,
                        )),
                ),
            );
        }
        transcript.into_any_element()
    }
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
        let rows = self.rows(&self.collapsed);
        let mut tree = div().v_flex().min_w_0();
        if rows.is_empty() {
            tree = tree.child(self.text(if self.protocol_error.is_some() {
                MessageId::SubagentsSnapshotUnavailable
            } else {
                MessageId::SubagentsEmpty
            }));
        }
        let select_gap = if window.viewport_size().width <= px(1100.) {
            theme::spacing::XS
        } else {
            theme::spacing::SM
        };
        for (index, row) in rows.into_iter().enumerate() {
            let separate_root = index > 0 && row.depth == 0;
            tree = tree.child(
                div()
                    .min_w_0()
                    .when(separate_root, |wrapper| wrapper.mt(theme::spacing::XS))
                    .child(self.render_row(row, select_gap, cx)),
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
            .size_full()
            .min_w_0()
            .min_h_0()
            .track_focus(&self.focus)
            .bg(tokens.surface)
            .rounded_b(theme::shape::PANEL)
            .text_color(tokens.on_surface)
            .text_size(px(13.))
            .child(
                div()
                    .id("sa-tree-scroll")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p(theme::spacing::MD)
                    .child(tree),
            )
            .when_some(inspector, |root, inspector| root.child(inspector))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests;
