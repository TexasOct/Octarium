use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Styled as _, TestAppContext, TestSupportExt as _, VisualTestContext, Window,
    component::{StyledExt as _, dock::BasePanel},
    div,
    prelude::FluentBuilder as _,
    test::TestWindowExt as _,
};
use octarium_domain::session::message::{
    ContentBlock, ExtensionMethod, ExtensionRequest, MessageRole, NormalizedMessage,
};
use octarium_ui_framework::encode_panel_state;
use serde_json::{Value, json};

use super::{DraftSlot, ExtensionSink, SessionPanel, StopSink, SubmitSink};
use crate::{
    domain::{
        ActivityItem, ActivityKind, ActivityState, ConversationPhase, ExtensionWidgetState,
        RuntimeState, SessionId, SessionSummary, TimelineItem, TimelineMarker,
        workspace::{SESSION_PANEL_NAME, WorkspacePanelPayload},
    },
    pi::{
        process::{RuntimeEvent, RuntimeEventKind},
        protocol::PiEvent,
    },
    resource::{CloseRequest, ComposerMode, SessionResource},
    sessions::RoutedEvent,
};

mod composer;
mod composer_layout;
mod composer_transitions;
mod draft_event_continuity;
mod extensions;
mod images;
mod lifecycle;
mod locale;
mod markdown_rendering;
mod notices;
mod opening;
mod permissions;
mod queue_items;
// Shared reading-column geometry tests.
mod reading_layout;
mod retained_commands;
mod retry;
mod row_layout;
mod scroll_layout;
mod settings;
mod split_copy;
mod stream_adapters;
mod stream_projection;
mod text_layout;
mod transcript;
mod vertical_layout;
mod work_time;

pub(super) struct Harness {
    resource: Entity<SessionResource>,
    pub(super) panel: Option<Entity<SessionPanel>>,
    right_pane: bool,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .h_flex()
            .child(
                div()
                    .id("session-pane-left")
                    .test_support()
                    .w_1_2()
                    .h_full()
                    .when(!self.right_pane, |pane| {
                        pane.when_some(self.panel.clone(), |pane, panel| pane.child(panel))
                    }),
            )
            .child(
                div()
                    .id("session-pane-right")
                    .test_support()
                    .w_1_2()
                    .h_full()
                    .when(self.right_pane, |pane| {
                        pane.when_some(self.panel.clone(), |pane, panel| pane.child(panel))
                    }),
            )
    }
}

fn summary(name: &str) -> SessionSummary {
    SessionSummary {
        id: SessionId::new("session-probe"),
        session_file: None,
        workspace_root: PathBuf::from("/workspace"),
        name: Some(name.to_owned()),
        first_message: None,
        name_display: None,
        last_activity: 0,
        runtime_state: RuntimeState::Idle,
        unread_activity: false,
    }
}

fn message(text: &str) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Text(text.to_owned())],
        json!({ "role": "assistant" }),
    ))
}

fn seed(
    resource: &Entity<SessionResource>,
    rows: usize,
    cx: &mut VisualTestContext,
) -> crate::resource::fixture::PresentationSource {
    let mut source = crate::resource::fixture::PresentationSource::new(
        resource.read_with(cx, |r, _| r.summary().clone()),
    );
    let timeline = &mut source.resource.conversation_mut().timeline;
    for index in 0..rows {
        timeline.push(message(&format!("timeline row {index}")));
    }
    source.publish(resource, cx);
    source
}

pub(super) fn setup(
    cx: &mut TestAppContext,
    timeline_rows: usize,
) -> (
    Entity<SessionResource>,
    Entity<SessionPanel>,
    &mut VisualTestContext,
) {
    let (_, resource, panel, cx) = setup_with_root(cx, timeline_rows);
    (resource, panel, cx)
}

#[gpui_kit::test]
fn large_first_prompt_remains_shared_across_summary_clones_and_title_paints(
    cx: &mut TestAppContext,
) {
    use gpui_kit::component::dock::Panel as _;
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    let raw = json!({"role":"user","content":"large prompt ".repeat(10_000)});
    {
        let r = &mut presentation_source.resource;
        r.set_name(None);
        r.apply_session_event(
            (PiEvent::MessageEnd {
                message: crate::pi::protocol::normalize_message(raw.clone()),
            })
            .into(),
        );
    }
    presentation_source.publish(&resource, cx);
    let summary = resource.read_with(cx, |r, _| r.summary().clone());
    let clone = summary.clone();
    assert!(std::sync::Arc::ptr_eq(
        summary.first_message.as_ref().unwrap(),
        clone.first_message.as_ref().unwrap()
    ));
    let title = panel.read_with(cx, |panel, cx| panel.tab_name(cx).unwrap());
    for _ in 0..4 {
        let again = panel.read_with(cx, |panel, cx| panel.tab_name(cx).unwrap());
        assert_eq!(title.as_ptr(), again.as_ptr());
    }
    presentation_source.resource.apply_session_event(
        (PiEvent::MessageEnd {
            message: crate::pi::protocol::normalize_message(
                json!({"role":"user","content":"later"}),
            ),
        })
        .into(),
    );
    presentation_source.publish(&resource, cx);
    assert!(resource.read_with(cx, |r, _| std::sync::Arc::ptr_eq(
        summary.first_message.as_ref().unwrap(),
        r.summary().first_message.as_ref().unwrap()
    )));
    assert_eq!(
        resource.read_with(cx, |r, _| match &r.conversation().unwrap().timeline[0] {
            TimelineItem::Message(message) => message.raw.clone(),
            _ => panic!("user message retained"),
        }),
        raw
    );
}

#[gpui_kit::test]
fn title_consumers_follow_first_prompt_explicit_name_and_clear(cx: &mut TestAppContext) {
    use gpui_kit::component::dock::Panel as _;
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    {
        let r = &mut presentation_source.resource;
        r.set_name(None);
        r.apply_session_event(
            (PiEvent::MessageEnd {
                message: crate::pi::protocol::normalize_message(
                    json!({"role":"user","content":"First  prompt\ncontinued"}),
                ),
            })
            .into(),
        );
    }
    presentation_source.publish(&resource, cx);
    for (name, expected) in [
        (None, "First  prompt continued"),
        (Some("Saved"), "Saved"),
        (Some("\u{feff}"), "First  prompt continued"),
    ] {
        presentation_source
            .resource
            .set_name(name.map(str::to_owned));
        presentation_source.publish(&resource, cx);
        assert_eq!(
            panel.read_with(cx, |panel, cx| panel.tab_name(cx).unwrap().to_string()),
            expected
        );
        cx.update(|window, cx| window.render_frame(cx));
    }
}

pub(super) fn setup_with_root(
    cx: &mut TestAppContext,
    timeline_rows: usize,
) -> (
    Entity<Harness>,
    Entity<SessionResource>,
    Entity<SessionPanel>,
    &mut VisualTestContext,
) {
    let (root, _, resource, panel, cx) = setup_with_source(cx, timeline_rows);
    (root, resource, panel, cx)
}

pub(super) fn setup_source(
    cx: &mut TestAppContext,
    timeline_rows: usize,
) -> (
    crate::resource::fixture::PresentationSource,
    Entity<SessionResource>,
    Entity<SessionPanel>,
    &mut VisualTestContext,
) {
    let (_, source, resource, panel, cx) = setup_with_source(cx, timeline_rows);
    (source, resource, panel, cx)
}

fn setup_with_source(
    cx: &mut TestAppContext,
    timeline_rows: usize,
) -> (
    Entity<Harness>,
    crate::resource::fixture::PresentationSource,
    Entity<SessionResource>,
    Entity<SessionPanel>,
    &mut VisualTestContext,
) {
    cx.update(gpui_kit::init);
    let created = Rc::new(RefCell::new(None));
    let captured = created.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let harness = cx.new(|cx| Harness {
            resource: cx.new(|_| SessionResource::new(summary("Probe session"))),
            panel: None,
            right_pane: false,
        });
        *captured.borrow_mut() = Some(harness.clone());
        gpui_kit::component::Root::new(harness, window, cx)
    });
    let root = created
        .borrow_mut()
        .take()
        .expect("native Root creates the harness");
    let resource = root.read_with(cx, |harness, _| harness.resource.clone());
    let source = seed(&resource, timeline_rows, cx);
    let panel = cx.update(|window, cx| {
        root.update(cx, |harness, cx| {
            let session_id = harness.resource.read(cx).session_id().clone();
            let panel =
                cx.new(|cx| SessionPanel::new(session_id, harness.resource.clone(), window, cx));
            harness.panel = Some(panel.clone());
            cx.notify();
            panel
        })
    });
    cx.run_until_parked();
    (root, source, resource, panel, cx)
}

/// Clears the row trace, paints one frame, and reports which rows painted.
pub(super) fn paint(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) -> Vec<usize> {
    panel.update(cx, |panel, _| {
        panel.transcript.rendered_rows.borrow_mut().clear()
    });
    cx.update(|window, cx| window.render_frame(cx));
    panel.read_with(cx, |panel, _| {
        panel.transcript.rendered_rows.borrow().clone()
    })
}

/// Paints enough frames for deferred layout work to settle.
pub(super) fn draw(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        paint(panel, cx);
    }
}

/// Child-renderer regressions explicitly open the new outer disclosure. Keep
/// `paint` itself at production defaults for the action-group interaction tests.
pub(super) fn reveal_activity_groups(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
    panel.update(cx, |panel, cx| {
        let following = panel.transcript.scroller.read(cx).is_following_tail();
        let keys = panel
            .transcript
            .activity_groups
            .borrow()
            .headers
            .keys()
            .copied()
            .collect::<Vec<_>>();
        for key in keys {
            if !panel.resource.read(cx).is_expanded(&key.disclosure()) {
                panel.toggle_activity_group(key, cx);
            }
        }
        if following {
            panel
                .transcript
                .scroller
                .update(cx, |state, _| state.list().scroll_to_end());
        }
    });
}

pub(super) fn paint_revealed(
    panel: &Entity<SessionPanel>,
    cx: &mut VisualTestContext,
) -> Vec<usize> {
    reveal_activity_groups(panel, cx);
    paint(panel, cx)
}

pub(super) fn activate(panel: &Entity<SessionPanel>, active: bool, cx: &mut VisualTestContext) {
    panel.update_in(cx, |panel, window, cx| panel.set_active(active, window, cx));
}

pub(super) fn focus_composer(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
    paint(panel, cx);
    let focus = panel.read_with(cx, |panel, cx| {
        panel
            .composer_state
            .composer
            .read(cx)
            .presentation()
            .focus_handle()
            .clone()
    });
    cx.update(|window, cx| focus.focus(window, cx));
}

fn visible_draft(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) -> String {
    panel.read_with(cx, |panel, cx| {
        panel.composer_state.composer.read(cx).value().to_string()
    })
}

/// Two independently retained session panels in one window.
struct AbHarness {
    resource_a: Entity<SessionResource>,
    resource_b: Entity<SessionResource>,
    panel_a: Option<Entity<SessionPanel>>,
    panel_b: Option<Entity<SessionPanel>>,
}

impl Render for AbHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .h_flex()
            .child(
                div()
                    .id("ab-pane-a")
                    .test_support()
                    .w_1_2()
                    .h_full()
                    .when_some(self.panel_a.clone(), |pane, panel| pane.child(panel)),
            )
            .child(
                div()
                    .id("ab-pane-b")
                    .test_support()
                    .w_1_2()
                    .h_full()
                    .when_some(self.panel_b.clone(), |pane, panel| pane.child(panel)),
            )
    }
}

#[allow(clippy::type_complexity)]
fn setup_ab(
    cx: &mut TestAppContext,
) -> (
    Entity<AbHarness>,
    Entity<SessionResource>,
    Entity<SessionResource>,
    Entity<SessionPanel>,
    Entity<SessionPanel>,
    &mut VisualTestContext,
) {
    cx.update(gpui_kit::init);
    let (root, cx) = cx.add_window_view(|_, cx| {
        let mut summary_a = summary("Session A");
        summary_a.id = SessionId::new("session-a");
        let mut summary_b = summary("Session B");
        summary_b.id = SessionId::new("session-b");
        AbHarness {
            resource_a: cx.new(|_| SessionResource::new(summary_a)),
            resource_b: cx.new(|_| SessionResource::new(summary_b)),
            panel_a: None,
            panel_b: None,
        }
    });
    let (resource_a, resource_b) = root.read_with(cx, |harness, _| {
        (harness.resource_a.clone(), harness.resource_b.clone())
    });
    let (panel_a, panel_b) = root.update_in(cx, |harness, window, cx| {
        let panel_a = cx.new(|cx| {
            SessionPanel::new(
                harness.resource_a.read(cx).session_id().clone(),
                harness.resource_a.clone(),
                window,
                cx,
            )
        });
        let panel_b = cx.new(|cx| {
            SessionPanel::new(
                harness.resource_b.read(cx).session_id().clone(),
                harness.resource_b.clone(),
                window,
                cx,
            )
        });
        harness.panel_a = Some(panel_a.clone());
        harness.panel_b = Some(panel_b.clone());
        cx.notify();
        (panel_a, panel_b)
    });
    cx.run_until_parked();
    (root, resource_a, resource_b, panel_a, panel_b, cx)
}

fn render_frame(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.render_frame(cx));
}

fn set_extension_request(
    source: &mut crate::resource::fixture::PresentationSource,
    resource: &Entity<SessionResource>,
    request: ExtensionRequest,
    cx: &mut VisualTestContext,
) {
    let deadline = request
        .timeout_ms
        .map(|ms| Instant::now() + Duration::from_millis(ms));
    {
        let conversation = source.resource.conversation_mut();
        conversation.pending_extension_request = Some(request);
        conversation.pending_extension_deadline = deadline;
    }
    source.publish(resource, cx);
    cx.run_until_parked();
}

fn extension_request(id: &str, method: ExtensionMethod) -> ExtensionRequest {
    ExtensionRequest {
        id: id.to_owned(),
        method,
        title: Some("Choose an option".into()),
        message: None,
        options: vec!["alpha".into(), "beta".into()],
        placeholder: None,
        prefill: None,
        timeout_ms: None,
        raw: json!({}),
    }
}

fn focus_extension_input(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
    let focus = panel.read_with(cx, |panel, cx| {
        panel
            .extension_input
            .read(cx)
            .presentation()
            .focus_handle()
            .clone()
    });
    cx.update(|window, cx| focus.focus(window, cx));
}

mod typed_read;

fn decode_agent_model(
    value: serde_json::Value,
) -> Result<octarium_agent_protocol::AvailableModel, String> {
    crate::pi::protocol::decode_model(value).map(Into::into)
}
fn decode_agent_selection(
    value: serde_json::Value,
) -> Result<octarium_agent_protocol::SessionSelection, String> {
    crate::pi::protocol::decode_selection(value).map(Into::into)
}
