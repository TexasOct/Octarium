use super::SubagentsSurface;
use crate::pi::protocol::PiEvent;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use minipi_domain::session::subagents::{
    SubagentEvent, SubagentInspectRequest, SubagentInspection,
};
use serde_json::json;
use std::{cell::RefCell, rc::Rc};

mod observation;
mod support;

use support::{SessionSource, draw, setup};

fn reply(request: &SubagentInspectRequest, task: &str) -> SubagentInspection {
    let value = json!({"kind":"pi-subagents.inspect-reply","version":1,"requestId":request.request_id,
        "asyncId":request.async_id,"childId":request.child_id,"task":task,"finalOutput":" exact output\n", "future":17});
    let source = format!("  {value}\n");
    SubagentInspection {
        history: None,
        reply: serde_json::from_str(&source).unwrap(),
        source,
    }
}
fn emit(source: &mut SessionSource, inspection: SubagentInspection, cx: &mut VisualTestContext) {
    source.update(cx, |authority| {
        authority.apply_pi_event(PiEvent::Subagents(SubagentEvent::Inspection(Some(
            Box::new(inspection),
        ))));
        authority.apply_pi_event(PiEvent::Subagents(SubagentEvent::Inspection(None)));
    });
    draw(cx);
}

#[gpui_kit::test]
fn painted_inspector_correlates_reply_and_copies_task_without_secondary_tabs(
    cx: &mut TestAppContext,
) {
    let (surface, mut source, requests, cx) = setup(cx);
    cx.update(|window, cx| window.click("sa-node-/3:one", cx));
    draw(cx);
    assert!(surface.read_with(cx, |surface, _| surface.loading));
    let request = requests.borrow()[0].clone();
    let mut foreign = request.clone();
    foreign.request_id = "foreign".into();
    emit(&mut source, reply(&foreign, "foreign task"), cx);
    assert!(surface.read_with(cx, |surface, _| surface.reply.is_none()));
    let expected = reply(&request, "  task 😀\n  ");
    let raw = expected.source.clone();
    emit(&mut source, expected, cx);
    assert!(!surface.read_with(cx, |surface, _| surface.loading));
    cx.update(|window, cx| window.click("sa-copy", cx));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        "  task 😀\n  "
    );
    assert_eq!(
        surface.read_with(cx, |surface, _| surface
            .reply
            .as_ref()
            .unwrap()
            .source
            .clone()),
        raw
    );
    cx.update(|window, cx| window.click("sa-inspector-close", cx));
    draw(cx);
    emit(&mut source, reply(&request, "late task"), cx);
    assert!(
        surface.read_with(cx, |surface, _| surface.selected.is_none()
            && surface.reply.is_none())
    );
    select_observation_phase(&surface, &mut source, cx);
    cx.update(|window, _| {
        for removed in [
            "subagents-task",
            "subagents-transcript",
            "subagents-output",
            "subagents-raw",
        ] {
            assert!(window.try_find(removed).is_none());
        }
    });
}

#[gpui_kit::test]
fn selection_and_refresh_ignore_predecessor_and_host_monitor_never_uses_rpc(
    cx: &mut TestAppContext,
) {
    let (surface, mut source, requests, cx) = setup(cx);
    cx.update(|window, cx| window.click("sa-node-/3:one", cx));
    draw(cx);
    let predecessor = requests.borrow()[0].clone();
    cx.update(|window, cx| window.click("sa-node-/3:two/6:step:0", cx));
    draw(cx);
    emit(&mut source, reply(&predecessor, "wrong owner"), cx);
    assert!(surface.read_with(cx, |surface, _| surface.reply.is_none()));
    let current = requests.borrow()[1].clone();
    emit(&mut source, reply(&current, "current task"), cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    assert_eq!(requests.borrow().len(), 3);
    emit(&mut source, reply(&current, "old refresh"), cx);
    assert_eq!(
        surface.read_with(cx, |surface, _| surface
            .reply
            .as_ref()
            .and_then(|reply| reply.reply.task.clone())),
        Some("current task".into()),
        "retain good evidence while rejecting the old request's replacement"
    );
    cx.update(|window, cx| window.click("sa-node-/2:ci", cx));
    draw(cx);
    assert_eq!(requests.borrow().len(), 3);
    cx.update(|window, cx| window.click("sa-copy", cx));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        "local target"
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
                .report
                .as_deref()
                == Some("  exact host report\n")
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
    let (surface, mut source, requests, cx) = setup(cx);
    cx.update(|window, cx| window.click("sa-node-/3:one", cx));
    draw(cx);
    let request = requests.borrow()[0].clone();
    source.update(cx, |authority| {
        authority.apply_pi_event(PiEvent::Subagents(SubagentEvent::Snapshot(None)));
    });
    draw(cx);
    assert!(surface.read_with(cx, |surface, _| surface.request.is_none()
        && !surface.loading
        && surface.stale));
    emit(&mut source, reply(&request, "late task"), cx);
    assert!(surface.read_with(cx, |surface, _| surface.reply.is_none()));
}

#[gpui_kit::test]
fn removed_transcript_tab_keeps_structured_evidence_without_presenting_it_in_task(
    cx: &mut TestAppContext,
) {
    let (surface, mut source, requests, cx) = setup(cx);
    cx.update(|window, cx| window.click("sa-node-/3:one", cx));
    draw(cx);
    let request = requests.borrow()[0].clone();
    let value = json!({"kind":"pi-subagents.inspect-reply","version":1,"requestId":request.request_id,
    "asyncId":request.async_id,"messages":[
        {"role":"assistant","kind":"text","text":"  explanation 😀\n"},
        {"role":"assistant","kind":"toolCall","name":"read","text":" {\"path\":\"file.rs\"} "},
        {"role":"tool","kind":"toolResult","name":"read","isError":true,"text":" exact error\n  "}
    ]});
    let source_text = format!(" {value}\n");
    emit(
        &mut source,
        SubagentInspection {
            history: None,
            reply: serde_json::from_str(&source_text).unwrap(),
            source: source_text,
        },
        cx,
    );
    let messages = surface.read_with(cx, |surface, _| {
        surface.reply.as_ref().unwrap().reply.messages.clone()
    });
    assert_eq!(messages[1].name.as_deref(), Some("read"));
    assert_eq!(messages[2].is_error, Some(true));
    assert_eq!(
        messages
            .iter()
            .map(|message| message.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n"),
        "  explanation 😀\n\n\n {\"path\":\"file.rs\"} \n\n exact error\n  "
    );
    select_observation_phase(&surface, &mut source, cx);
    cx.update(|window, _| assert!(window.try_find("subagents-transcript").is_none()));
}

#[gpui_kit::test]
fn failed_inspection_keeps_original_evidence_without_a_raw_tab(cx: &mut TestAppContext) {
    let (surface, mut source, requests, cx) = setup(cx);
    cx.update(|window, cx| window.click("sa-node-/3:one", cx));
    draw(cx);
    let request = requests.borrow()[0].clone();
    let value = json!({"kind":"pi-subagents.inspect-reply","version":1,"requestId":request.request_id,
        "asyncId":request.async_id,"error":{"code":"not_found","message":"gone"},"future":"retained"});
    let source_text = format!("  {value}\n");
    emit(
        &mut source,
        SubagentInspection {
            history: None,
            reply: serde_json::from_str(&source_text).unwrap(),
            source: source_text.clone(),
        },
        cx,
    );
    surface.read_with(cx, |surface, _| {
        let reply = surface.reply.as_ref().unwrap();
        assert_eq!(reply.source, source_text);
        assert_eq!(reply.reply.error.as_ref().unwrap().message, "gone");
    });
    select_observation_phase(&surface, &mut source, cx);
    cx.update(|window, _| assert!(window.try_find("subagents-raw").is_none()));
}

#[gpui_kit::test]
fn nested_selection_and_disclosure_preserve_the_exact_inspection_target(cx: &mut TestAppContext) {
    let (surface, _source, requests, cx) = setup(cx);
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
    let (_surface, _source, _requests, cx) = setup(cx);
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
    let (surface, mut source, requests, cx) = setup(cx);
    surface.update(cx, |surface, cx| {
        surface.set_locale(minipi_domain::settings::locale::SupportedLocale::ZhCn, cx);
    });
    for (state, label) in [
        ("needs_attention", "需要关注"),
        ("active_long_running", "长时运行"),
    ] {
        source.update(cx, |resource| {
            let root = &mut resource.conversation_mut().subagents.as_mut().unwrap().runs[0];
            root.activity =
                Some(serde_json::from_value(json!({"state":state,"currentTool":"read"})).unwrap());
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

#[gpui_kit::test]
fn task_copies_exact_source_and_retains_state_across_rehosting(cx: &mut TestAppContext) {
    let (surface, mut source, requests, cx) = setup(cx);
    cx.update(|window, cx| window.click("sa-node-/3:one", cx));
    draw(cx);
    let request = requests.borrow()[0].clone();
    let task = "retained task with preserved spaces 😀\n".repeat(300);
    let value = json!({"kind":"pi-subagents.inspect-reply","version":1,"requestId":request.request_id,"asyncId":request.async_id,
        "task":task, "messages":[{"role":"assistant","kind":"text","text":" transcript 😀  \n".repeat(300)}],
        "future":"paragraph with preserved spaces 😀\n".repeat(300)});
    let exact = format!("  {value}\n");
    let evidence = SubagentInspection {
        history: None,
        reply: serde_json::from_str(&exact).unwrap(),
        source: exact.clone(),
    };
    emit(&mut source, evidence, cx);
    cx.update(|window, cx| window.click("sa-copy", cx));
    assert_eq!(
        cx.read(|cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        task
    );
    // Normal mouse selection, then keyboard Copy: independent of the full-source button.
    let bounds = cx.update(|window, _| window.find("sa-detail-source").bounds());
    let start = gpui_kit::point(
        bounds.left() + gpui_kit::px(8.),
        bounds.top() + gpui_kit::px(8.),
    );
    let end = gpui_kit::point(start.x + gpui_kit::px(180.), start.y);
    cx.simulate_mouse_down(start, gpui_kit::MouseButton::Left, Default::default());
    cx.simulate_mouse_move(end, Some(gpui_kit::MouseButton::Left), Default::default());
    cx.simulate_mouse_up(end, gpui_kit::MouseButton::Left, Default::default());
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    let selection = cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap());
    assert!(!selection.is_empty());
    assert_ne!(selection, task);
    assert!(task.contains(&selection));
    let viewport = cx.update(|window, _| window.find("sa-inspector").bounds());
    cx.simulate_event(gpui_kit::ScrollWheelEvent {
        position: viewport.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
            gpui_kit::px(0.),
            gpui_kit::px(-200.),
        )),
        ..Default::default()
    });
    draw(cx);
    let identity = surface.entity_id();
    let retained = surface.clone();
    let scroll = surface.read_with(cx, |view, _| view.detail_scroll.offset());
    assert!(
        scroll.y < gpui_kit::px(0.),
        "normal wheel must scroll actual long Task content"
    );
    let rehost = surface.clone();
    cx.update(|window, cx| {
        window.replace_root(cx, move |window, cx| {
            gpui_kit::component::Root::new(rehost, window, cx)
        });
    });
    draw(cx);
    surface.read_with(cx, |view, _| {
        assert_eq!(
            view.source(super::model::DetailTab::Task).as_deref(),
            Some(task.as_str())
        );
    });
    assert_eq!(retained.entity_id(), identity);
    draw(cx);
    retained.read_with(cx, |view, _| {
        assert_eq!(view.detail_scroll.offset(), scroll);
    });
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        selection
    );
}

/// Select an actual published observation row after legacy evidence checks.
/// Both phases use the same retained surface and authority publication path.
fn select_observation_phase(
    surface: &Entity<SubagentsSurface>,
    source: &mut SessionSource,
    cx: &mut VisualTestContext,
) {
    use minipi_domain::session::subagents::{
        SubagentInspectionRequest, SubagentInspectionTarget, observation::ObservationEvent,
    };
    surface.update(cx, |surface, _| {
        surface.sink = Rc::new(|_, target, lines, _| {
            let SubagentInspectionTarget::Observation(target) = target else {
                panic!("observation phase")
            };
            crate::pi::protocol::subagents::observation::new_inspection_request(
                target.clone(),
                lines,
            )
            .map(SubagentInspectionRequest::Observation)
            .map_err(|_| minipi_ui_sessions::CommandFeedback::InvalidCommand)
        });
    });
    source.update(cx, |authority| {
        authority.apply_pi_event(PiEvent::Subagents(SubagentEvent::Observation(
            ObservationEvent::Snapshot(Some(Box::new(support::snapshot("negative-ui-phase", 1)))),
        )));
    });
    draw(cx);
    let row = surface.read_with(cx, |surface, _| {
        surface.rows(&Default::default())[0].clone()
    });
    let target = row
        .observation
        .clone()
        .expect("actual typed observation row");
    cx.update(|window, cx| window.click(format!("sa-node-{}", row.key), cx));
    draw(cx);
    surface.read_with(cx, |surface, _| {
        assert_eq!(
            surface.selected.as_ref().unwrap().observation.as_ref(),
            Some(&target)
        );
        assert!(matches!(
            surface.request,
            Some(minipi_domain::session::subagents::SubagentInspectionRequest::Observation(_))
        ));
    });
}

#[gpui_kit::test]
fn legacy_child_open_action_and_long_details_preserve_canvas(cx: &mut TestAppContext) {
    let (surface, mut source, requests, cx) = setup(cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(300.), gpui_kit::px(540.)));
    draw(cx);
    let opened = Rc::new(RefCell::new(0));
    let capture = opened.clone();
    surface.update(cx, |surface, _| {
        surface.set_open_agent_sink(Rc::new(move |_, _, _, _, _| *capture.borrow_mut() += 1))
    });
    cx.update(|window, cx| window.click("sa-node-/3:two/6:step:0", cx));
    draw(cx);
    let request = requests.borrow().last().unwrap().clone();
    emit(&mut source, reply(&request, &"long task\n".repeat(200)), cx);
    cx.update(|window, cx| {
        assert!(
            window.try_find("sa-open-agent").is_some(),
            "legacy child must offer Stream opening"
        );
        let tree = window.find("sa-tree-scroll").bounds();
        let detail = window.find("sa-inspector").bounds();
        assert!(
            tree.size.height >= gpui_kit::px(108.),
            "tree must retain usable rows: {tree:?}"
        );
        assert!(detail.top() >= tree.bottom());
        window.click("sa-open-agent", cx);
    });
    assert_eq!(*opened.borrow(), 1);
}

#[gpui_kit::test]
fn grouped_details_grow_from_content_below_reserved_tree(cx: &mut TestAppContext) {
    let (surface, mut source, requests, cx) = setup(cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(300.), gpui_kit::px(900.)));
    surface.update(cx, |surface, cx| surface.set_browser_group(true, cx));
    draw(cx);
    cx.update(|window, cx| window.click("sa-node-/3:two/6:step:0", cx));
    draw(cx);
    let request = requests.borrow().last().unwrap().clone();
    emit(&mut source, reply(&request, "short task"), cx);
    let (tree, short) = cx.update(|window, _| {
        (
            window.find("sa-tree-scroll").bounds(),
            window.find("sa-inspector").bounds(),
        )
    });
    emit(&mut source, reply(&request, &"long task\n".repeat(200)), cx);
    cx.update(|window, _| {
        let long = window.find("sa-inspector").bounds();
        assert_eq!(window.find("sa-tree-scroll").bounds(), tree);
        assert!(
            long.size.height > short.size.height,
            "details must size from their content"
        );
        assert!(long.top() >= tree.bottom());
        assert!(long.size.height <= window.rem_size() * 20.);
    });
}
