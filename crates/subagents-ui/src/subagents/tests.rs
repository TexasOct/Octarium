use super::SubagentsSurface;
use crate::{
    domain::{RuntimeState, SessionId, SessionSummary},
    pi::protocol::PiEvent,
    test_support::backend::ControlledBackend,
};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext, Window};
use minipi_api::snapshots::OpeningSnapshot;
use minipi_api::{BackendId, SessionKey, WorkspaceKey};
use minipi_domain::session::subagents::{
    SubagentEvent, SubagentInspectRequest, SubagentInspection, SubagentSnapshot,
};
use minipi_sessions_ui::{SessionObservation, SessionsHandle, WeakSessionsHandle};
use serde_json::json;
use std::{cell::RefCell, path::PathBuf, rc::Rc, sync::Arc};

type InspectionRequests = Rc<RefCell<Vec<SubagentInspectRequest>>>;
mod observation;

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

/// One session whose projection belongs to the controlled Backend.
///
/// The test seeds the authority-owned resource, publishes the exact
/// `SessionSnapshot` and lets the real `SessionsHandle` intake adopt it, so the
/// surface always reads an observed conversation instead of a UI-local copy.
struct SessionSource {
    backend: Arc<ControlledBackend>,
    sessions: SessionsHandle,
    authority: minipi_backend::sessions::SessionResource,
    key: SessionKey,
}

impl SessionSource {
    fn open(
        id: SessionId,
        workspace_root: PathBuf,
        window: &mut Window,
        cx: &mut impl gpui_kit::AppContext,
    ) -> Self {
        let backend_id = BackendId::parse("surface-owner").unwrap();
        let workspace = WorkspaceKey {
            backend: backend_id,
            workspace: minipi_domain::workspace::WorkspaceId::parse("surface-workspace").unwrap(),
        };
        let backend = ControlledBackend::for_workspace(16, workspace.clone());
        let sessions = SessionsHandle::from_backend(backend.handle(), workspace.clone(), None)
            .expect("controlled backend scope");
        let key = SessionKey {
            workspace,
            session: id.clone(),
        };
        let summary = SessionSummary {
            id,
            session_file: None,
            workspace_root,
            name: None,
            first_message: None,
            name_display: None,
            last_activity: 0,
            runtime_state: RuntimeState::Dormant,
            unread_activity: false,
        };
        sessions.open_retained_initialized(summary.clone(), None, window, cx);
        backend.complete_open();
        Self {
            backend,
            sessions,
            authority: minipi_backend::sessions::SessionResource::new(summary),
            key,
        }
    }

    fn resource(&self) -> SessionObservation {
        self.sessions
            .read()
            .resource(&self.key.session)
            .expect("the session is retained")
    }

    /// Applies one authority-owned mutation, then publishes the resulting
    /// snapshot so the retained surface observes it through the real intake.
    fn update<C: gpui_kit::AppContext>(
        &mut self,
        cx: &mut C,
        apply: impl FnOnce(&mut minipi_backend::sessions::SessionResource),
    ) {
        apply(&mut self.authority);
        self.publish(cx);
    }

    fn publish(&self, cx: &mut impl gpui_kit::AppContext) {
        let snapshot = minipi_backend::backend::session_snapshot(
            &self.authority,
            &self.key,
            self.backend.service(),
            Some(OpeningSnapshot {
                incarnation: 1,
                history_loading: false,
                history_error: None,
                source_revision: 0,
            }),
            None,
            None,
            false,
        );
        self.backend.publish_session(snapshot);
        self.sessions.drain(cx);
    }
}

fn setup(
    cx: &mut TestAppContext,
) -> (
    Entity<SubagentsSurface>,
    SessionSource,
    InspectionRequests,
    &mut VisualTestContext,
) {
    crate::test_support::app::init_themed_app(cx);
    let capture = Rc::new(RefCell::new(None));
    let saved = capture.clone();
    let requests = Rc::new(RefCell::new(Vec::new()));
    let sent = requests.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let id = SessionId::new("surface-owner");
        let mut source = SessionSource::open(id.clone(), PathBuf::from("/tmp"), window, cx);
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
        source.update(cx, |authority| {
            authority.apply_pi_event(PiEvent::Subagents(SubagentEvent::Snapshot(Some(
                Box::new(snapshot),
            ))));
        });
        let resource = source.resource();
        let surface = cx.new(|cx| {
            SubagentsSurface::new(id, resource.clone(), WeakSessionsHandle::default(), cx)
        });
        surface.update(cx, |surface, _| surface.sink = Rc::new(move |_, target, lines, _| {
            let minipi_domain::session::subagents::SubagentInspectionTarget::Legacy { async_id, child_id } = target else { panic!("legacy fixture") };
            let request = SubagentInspectRequest { request_id: format!("request-{}", sent.borrow().len() + 1), async_id: async_id.clone(), child_id: child_id.clone(), lines };
            sent.borrow_mut().push(request.clone()); Ok(minipi_domain::session::subagents::SubagentInspectionRequest::Legacy(request))
        }));
        *saved.borrow_mut() = Some((surface.clone(), source));
        gpui_kit::component::Root::new(surface, window, cx)
    });
    let (surface, source) = capture.borrow_mut().take().unwrap();
    draw(cx);
    (surface, source, requests, cx)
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
    assert!(surface.read_with(cx, |surface, _| surface.reply.is_none()));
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
fn raw_tab_copies_exact_reply_and_retains_state_across_rehosting(cx: &mut TestAppContext) {
    let (surface, mut source, requests, cx) = setup(cx);
    cx.update(|window, cx| window.click("sa-node-/3:one", cx));
    draw(cx);
    let request = requests.borrow()[0].clone();
    let value = json!({"kind":"pi-subagents.inspect-reply","version":1,"requestId":request.request_id,"asyncId":request.async_id,
        "task":"retained task", "messages":[{"role":"assistant","kind":"text","text":" transcript 😀  \n".repeat(300)}],
        "future":"paragraph with preserved spaces 😀\n".repeat(300)});
    let exact = format!("  {value}\n");
    let evidence = SubagentInspection {
        reply: serde_json::from_str(&exact).unwrap(),
        source: exact.clone(),
    };
    emit(&mut source, evidence, cx);
    cx.update(|window, cx| window.click("subagents-raw", cx));
    draw(cx);
    cx.update(|window, cx| window.click("sa-copy", cx));
    assert_eq!(
        cx.read(|cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        exact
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
    assert_ne!(selection, exact);
    assert!(exact.contains(&selection));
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
        "normal wheel must scroll actual long Raw content"
    );
    let rehost = surface.clone();
    cx.update(|window, cx| {
        window.replace_root(cx, move |window, cx| {
            gpui_kit::component::Root::new(rehost, window, cx)
        });
    });
    draw(cx);
    surface.read_with(cx, |view, _| {
        assert_eq!(view.tab, super::model::DetailTab::Raw);
        assert_eq!(view.source(view.tab).as_deref(), Some(exact.as_str()));
    });
    assert_eq!(retained.entity_id(), identity);
    draw(cx);
    retained.read_with(cx, |view, _| {
        assert_eq!(view.tab, super::model::DetailTab::Raw);
        assert_eq!(view.detail_scroll.offset(), scroll);
    });
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        selection
    );
    // Tab changes replace the source; only full-source Copy is promised here.
    let viewport = cx.update(|window, _| window.find("sa-inspector").bounds());
    cx.simulate_event(gpui_kit::ScrollWheelEvent {
        position: viewport.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
            gpui_kit::px(0.),
            gpui_kit::px(10000.),
        )),
        ..Default::default()
    });
    draw(cx);
    cx.update(|window, cx| window.click("subagents-transcript", cx));
    draw(cx);
    cx.update(|window, cx| window.click("sa-copy", cx));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        " transcript 😀  \n".repeat(300)
    );
    cx.simulate_event(gpui_kit::ScrollWheelEvent {
        position: viewport.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
            gpui_kit::px(0.),
            gpui_kit::px(-200.),
        )),
        ..Default::default()
    });
    draw(cx);
    let transcript_scroll = surface.read_with(cx, |view, _| view.detail_scroll.offset());
    assert!(transcript_scroll.y < gpui_kit::px(0.));
    let rehost = surface.clone();
    cx.update(|window, cx| {
        window.replace_root(cx, move |window, cx| {
            gpui_kit::component::Root::new(rehost, window, cx)
        });
    });
    draw(cx);
    surface.read_with(cx, |view, _| {
        assert_eq!(view.tab, super::model::DetailTab::Transcript);
        assert_eq!(view.detail_scroll.offset(), transcript_scroll);
    });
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
            .map_err(|_| minipi_sessions_ui::CommandFeedback::InvalidCommand)
        });
    });
    source.update(cx, |authority| {
        authority.apply_pi_event(PiEvent::Subagents(SubagentEvent::Observation(
            ObservationEvent::Snapshot(Some(Box::new(observation::snapshot(
                "negative-ui-phase",
                1,
            )))),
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
