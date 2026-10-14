use super::{SubagentsSurface, model::DetailTab};
use crate::{
    domain::{RuntimeState, SessionId, SessionSummary},
    pi::protocol::PiEvent,
    ui::sessions::resource::SessionResource,
};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};
use minipi_domain::session::subagents::{
    SubagentEvent, SubagentInspectRequest, SubagentInspection, SubagentSnapshot,
};
use serde_json::json;
use std::{
    cell::RefCell,
    path::PathBuf,
    rc::{Rc, Weak},
};

type InspectionRequests = Rc<RefCell<Vec<SubagentInspectRequest>>>;
mod observation;

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}
fn setup(
    cx: &mut TestAppContext,
) -> (
    Entity<SubagentsSurface>,
    Entity<SessionResource>,
    InspectionRequests,
    &mut VisualTestContext,
) {
    crate::ui::test_support::app::init_themed_app(cx);
    let capture = Rc::new(RefCell::new(None));
    let saved = capture.clone();
    let requests = Rc::new(RefCell::new(Vec::new()));
    let sent = requests.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let id = SessionId::new("surface-owner");
        let resource = cx.new(|_| SessionResource::new(SessionSummary {
            id: id.clone(), session_file: None, workspace_root: PathBuf::from("/tmp"), name: None,
            first_message: None, name_display: None, last_activity: 0, runtime_state: RuntimeState::Dormant, unread_activity: false,
        }));
        let snapshot: SubagentSnapshot = serde_json::from_value(json!({
            "kind":"pi-subagents.async-status-snapshot","version":1,"generatedAt":1,
            "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,"maxStringLength":160,"maxSerializedBytes":32768},
            "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},
            "runs":[
                {"id":"one","kind":"subagent","label":"Build","state":"running", "children":[
                    {"id":"step:0","kind":"step","label":"Build","state":"running"}]},
                {"id":"two","kind":"workflow","label":"Review","state":"running", "children":[
                    {"id":"step:0","kind":"step","label":"Check","state":"queued"}]},
                {"id":"ci","kind":"host-step","label":"CI","state":"complete","hostStep":{"kind":"ci","state":"done","stale":true,"target":"local target","report":"  exact host report\n"}}
            ]
        })).unwrap();
        resource.update(cx, |resource, _| { resource.conversation_mut().apply(PiEvent::Subagents(SubagentEvent::Snapshot(Some(Box::new(snapshot))))); });
        let surface = cx.new(|cx| SubagentsSurface::new(id, resource.clone(), Weak::new(), cx));
        surface.update(cx, |surface, _| surface.sink = Rc::new(move |_, target, lines, _| {
            let minipi_domain::session::subagents::SubagentInspectionTarget::Legacy { async_id, child_id } = target else { panic!("legacy fixture") };
            let request = SubagentInspectRequest { request_id: format!("request-{}", sent.borrow().len() + 1), async_id: async_id.clone(), child_id: child_id.clone(), lines };
            sent.borrow_mut().push(request.clone()); Ok(minipi_domain::session::subagents::SubagentInspectionRequest::Legacy(request))
        }));
        *saved.borrow_mut() = Some((surface.clone(), resource));
        gpui_kit::component::Root::new(surface, window, cx)
    });
    let (surface, resource) = capture.borrow_mut().take().unwrap();
    draw(cx);
    (surface, resource, requests, cx)
}
fn reply(request: &SubagentInspectRequest, task: &str) -> SubagentInspection {
    let value = json!({"kind":"pi-subagents.inspect-reply","version":1,"requestId":request.request_id,
        "asyncId":request.async_id,"childId":request.child_id,"task":task,"finalOutput":" exact output\n", "future":17});
    let source = format!("  {value}\n");
    SubagentInspection {
        reply: serde_json::from_str(&source).unwrap(),
        source,
    }
}
fn emit(
    resource: &Entity<SessionResource>,
    inspection: SubagentInspection,
    cx: &mut VisualTestContext,
) {
    resource.update(cx, |resource, cx| {
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Inspection(Some(
                Box::new(inspection),
            ))));
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Inspection(None)));
        cx.notify();
    });
    draw(cx);
}

#[gpui_kit::test]
fn painted_inspector_correlates_reply_and_copies_exact_task_and_raw(cx: &mut TestAppContext) {
    let (surface, resource, requests, cx) = setup(cx);
    cx.update(|window, cx| window.click("sa-node-/3:one", cx));
    draw(cx);
    assert!(surface.read_with(cx, |surface, _| surface.loading));
    let request = requests.borrow()[0].clone();
    let mut foreign = request.clone();
    foreign.request_id = "foreign".into();
    emit(&resource, reply(&foreign, "foreign task"), cx);
    assert!(surface.read_with(cx, |surface, _| surface.reply.is_none()));
    let expected = reply(&request, "  task 😀\n  ");
    let raw = expected.source.clone();
    emit(&resource, expected, cx);
    assert!(!surface.read_with(cx, |surface, _| surface.loading));
    cx.update(|window, cx| window.click("sa-copy", cx));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        "  task 😀\n  "
    );
    cx.update(|window, cx| window.click("subagents-raw", cx));
    draw(cx);
    cx.update(|window, cx| window.click("sa-copy", cx));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        raw
    );
    assert_eq!(
        surface.read_with(cx, |surface, _| surface.tab),
        DetailTab::Raw
    );
    cx.update(|window, cx| window.click("sa-inspector-close", cx));
    draw(cx);
    emit(&resource, reply(&request, "late task"), cx);
    assert!(
        surface.read_with(cx, |surface, _| surface.selected.is_none()
            && surface.reply.is_none())
    );
}

#[gpui_kit::test]
fn selection_and_refresh_ignore_predecessor_and_host_monitor_never_uses_rpc(
    cx: &mut TestAppContext,
) {
    let (surface, resource, requests, cx) = setup(cx);
    cx.update(|window, cx| window.click("sa-node-/3:one", cx));
    draw(cx);
    let predecessor = requests.borrow()[0].clone();
    cx.update(|window, cx| window.click("sa-node-/3:two/6:step:0", cx));
    draw(cx);
    emit(&resource, reply(&predecessor, "wrong owner"), cx);
    assert!(surface.read_with(cx, |surface, _| surface.reply.is_none()));
    let current = requests.borrow()[1].clone();
    emit(&resource, reply(&current, "current task"), cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    assert_eq!(requests.borrow().len(), 3);
    emit(&resource, reply(&current, "old refresh"), cx);
    assert!(surface.read_with(cx, |surface, _| surface.reply.is_none()));
    cx.update(|window, cx| window.click("sa-node-/2:ci", cx));
    draw(cx);
    assert_eq!(requests.borrow().len(), 3);
    cx.update(|window, cx| window.click("subagents-output", cx));
    draw(cx);
    cx.update(|window, cx| window.click("sa-copy", cx));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        "  exact host report\n"
    );
    assert!(surface.read_with(cx, |surface, _| {
        !surface.loading
            && surface
                .selected
                .as_ref()
                .unwrap()
                .host
                .as_ref()
                .unwrap()
                .stale
                == Some(true)
    }));
}

#[gpui_kit::test]
fn status_retraction_cancels_pending_inspection_and_rejects_late_reply(cx: &mut TestAppContext) {
    let (surface, resource, requests, cx) = setup(cx);
    cx.update(|window, cx| window.click("sa-node-/3:one", cx));
    draw(cx);
    let request = requests.borrow()[0].clone();
    resource.update(cx, |resource, cx| {
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Snapshot(None)));
        cx.notify();
    });
    draw(cx);
    assert!(surface.read_with(cx, |surface, _| surface.request.is_none()
        && !surface.loading
        && surface.stale));
    emit(&resource, reply(&request, "late task"), cx);
    assert!(surface.read_with(cx, |surface, _| surface.reply.is_none()));
}

#[gpui_kit::test]
fn structured_transcript_preserves_message_text_and_tool_attribution(cx: &mut TestAppContext) {
    let (_surface, resource, requests, cx) = setup(cx);
    cx.update(|window, cx| window.click("sa-node-/3:one", cx));
    draw(cx);
    let request = requests.borrow()[0].clone();
    let value = json!({"kind":"pi-subagents.inspect-reply","version":1,"requestId":request.request_id,
    "asyncId":request.async_id,"messages":[
        {"role":"assistant","kind":"text","text":"  explanation 😀\n"},
        {"role":"assistant","kind":"toolCall","name":"read","text":" {\"path\":\"file.rs\"} "},
        {"role":"tool","kind":"toolResult","name":"read","isError":true,"text":" exact error\n  "}
    ]});
    let source = format!(" {value}\n");
    emit(
        &resource,
        SubagentInspection {
            reply: serde_json::from_str(&source).unwrap(),
            source,
        },
        cx,
    );
    cx.update(|window, cx| window.click("subagents-transcript", cx));
    draw(cx);
    assert_eq!(
        cx.update(|window, _| window
            .find(("sa-message-kind", 1usize))
            .label()
            .unwrap()
            .to_owned()),
        "Tool call"
    );
    assert_eq!(
        cx.update(|window, _| window
            .find(("sa-message-kind", 2usize))
            .label()
            .unwrap()
            .to_owned()),
        "Tool result"
    );
    cx.update(|window, cx| window.click("sa-copy", cx));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        "  explanation 😀\n\n\n {\"path\":\"file.rs\"} \n\n exact error\n  "
    );
}

#[gpui_kit::test]
fn failed_inspection_keeps_raw_reply_visible_and_copyable(cx: &mut TestAppContext) {
    let (_surface, resource, requests, cx) = setup(cx);
    cx.update(|window, cx| window.click("sa-node-/3:one", cx));
    draw(cx);
    let request = requests.borrow()[0].clone();
    let value = json!({"kind":"pi-subagents.inspect-reply","version":1,"requestId":request.request_id,
        "asyncId":request.async_id,"error":{"code":"not_found","message":"gone"},"future":"retained"});
    let source = format!("  {value}\n");
    emit(
        &resource,
        SubagentInspection {
            reply: serde_json::from_str(&source).unwrap(),
            source: source.clone(),
        },
        cx,
    );
    cx.update(|window, cx| window.click("subagents-raw", cx));
    draw(cx);
    assert!(cx.update(
        |window, _| window.find("sa-detail-source").bounds().size.height > gpui_kit::px(0.)
    ));
    cx.update(|window, cx| window.click("sa-copy", cx));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        source
    );
}

#[gpui_kit::test]
fn nested_selection_and_disclosure_preserve_the_exact_inspection_target(cx: &mut TestAppContext) {
    let (surface, _resource, requests, cx) = setup(cx);
    cx.update(|window, cx| window.click("sa-node-/3:two/6:step:0", cx));
    draw(cx);
    assert_eq!(
        surface.read_with(cx, |surface, _| surface
            .selected
            .as_ref()
            .unwrap()
            .key
            .clone()),
        "/3:two/6:step:0"
    );
    assert_eq!(requests.borrow()[0].async_id, "two");
    assert_eq!(requests.borrow()[0].child_id.as_deref(), Some("step:0"));
    for expanded in [false, true] {
        cx.update(|window, cx| window.click("sa-disclosure-/3:two", cx));
        draw(cx);
        assert_eq!(
            cx.update(|window, _| window.try_find("sa-node-/3:two/6:step:0").is_some()),
            expanded
        );
        assert_eq!(
            surface.read_with(cx, |surface, _| surface
                .selected
                .as_ref()
                .unwrap()
                .key
                .clone()),
            "/3:two/6:step:0"
        );
        assert_eq!(
            requests.borrow().len(),
            1,
            "disclosure must not dispatch another inspection"
        );
    }
}

#[gpui_kit::test]
fn running_status_schedules_frames_and_respects_reduced_motion(cx: &mut TestAppContext) {
    let (_surface, _resource, _requests, cx) = setup(cx);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    draw(cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(250));
    assert!(cx.update(|window, cx| window.simulate_next_frame(cx)) > 0);
    draw(cx);
    assert!(cx.update(|window, _| window.find("sa-row-/3:one").visible()));
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.update(|window, cx| {
        window.simulate_next_frame(cx);
        window.render_frame(cx);
    });
    draw(cx);
    assert_eq!(cx.update(|window, cx| window.simulate_next_frame(cx)), 0);
    assert!(cx.update(|window, _| window.find("sa-row-/3:one").visible()));
}

#[gpui_kit::test]
fn activity_hints_localize_beside_current_tool_without_changing_run_state_or_querying(
    cx: &mut TestAppContext,
) {
    let (surface, resource, requests, cx) = setup(cx);
    surface.update(cx, |surface, cx| {
        surface.set_locale(minipi_domain::settings::locale::SupportedLocale::ZhCn, cx);
    });
    for (state, label) in [
        ("needs_attention", "需要关注"),
        ("active_long_running", "长时运行"),
    ] {
        resource.update(cx, |resource, cx| {
            let root = &mut resource.conversation_mut().subagents.as_mut().unwrap().runs[0];
            root.activity =
                Some(serde_json::from_value(json!({"state":state,"currentTool":"read"})).unwrap());
            cx.notify();
        });
        draw(cx);
        if state == "needs_attention" {
            assert_eq!(
                cx.update(|window, _| window
                    .find("sa-activity-hint-/3:one")
                    .value()
                    .unwrap()
                    .to_owned()),
                label
            );
        } else {
            assert!(cx.update(|window, _| window.try_find("sa-activity-hint-/3:one").is_none()));
        }
        assert!(cx.update(|window, _| {
            window
                .find("sa-node-metadata-/3:one")
                .value()
                .unwrap()
                .contains("read")
        }));
        assert_eq!(
            surface.read_with(cx, |surface, _| surface.snapshot.as_ref().unwrap().runs[0]
                .state),
            minipi_domain::session::subagents::SubagentState::Running
        );
        assert!(requests.borrow().is_empty());
    }
}
