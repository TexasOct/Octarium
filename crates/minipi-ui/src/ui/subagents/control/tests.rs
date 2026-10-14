use super::*;
use crate::pi::protocol::PiEvent;
use crate::ui::sessions::controller::typed_client::tests::CommandBackend;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, VisualTestContext};
use minipi_api::{Command, CommandResult};
use minipi_domain::session::subagents::{SubagentEvent, observation::ObservationEvent};
use serde_json::json;
use std::sync::Arc;

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}
type Fixture = (
    Entity<SubagentsSurface>,
    Rc<RefCell<SessionController>>,
    Arc<CommandBackend>,
    Entity<SessionResource>,
);

fn setup(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    crate::ui::test_support::app::init_themed_app(cx);
    let capture = Rc::new(RefCell::new(None));
    let saved = capture.clone();
    let (_,cx) = cx.add_window_view(move |window,cx| {
        let backend = CommandBackend::new(16);
        let controller = Rc::new(RefCell::new(SessionController::new(crate::pi::runtime::RuntimeSupervisor::new(std::path::PathBuf::from("/private/tmp/minipi-never-start")), std::path::PathBuf::from("/private/tmp/minipi-agent-test-sessions"))));
        controller.borrow_mut().bind_backend_authority(backend.clone(),backend.workspace.clone(),None).unwrap();
        let summary = crate::ui::test_support::pi::session_summary("agent-owner");
        let id = summary.id.clone();
        controller.borrow_mut().open_retained(summary.clone(),window,cx);
        backend.next().completion.complete(Ok(CommandResult::SessionOpened(backend.session(&id.0)))).unwrap();
        backend.publish_session(summary,false,None);
        for _ in 0..4 { controller.borrow_mut().drain(cx); }
        let resource = controller.borrow().resource(&id).unwrap().clone();
        let identity: ObservationIdentity = serde_json::from_value(json!({"ownerSessionUuid":id.0,"providerId":"pi-subagents","runId":"opaque run","nodeId":"child:0"})).unwrap();
        let snapshot = serde_json::from_value(json!({"kind":"minipi.subagents.snapshot","version":1,"ownerSessionUuid":id.0,"epoch":"epoch","revision":1,
            "coverage":{"complete":false,"modes":[],"limitations":[]},"roots":[{"identity":identity,"kind":"agent","label":"worker","state":"running","freshness":"live","controls":{"steer":true},"children":[]}],
            "activeExecutions":1,"omitted":{"roots":0,"nodes":0,"history":0}})).unwrap();
        resource.update(cx,|resource,cx| {
            resource.conversation_mut().apply(PiEvent::Subagents(SubagentEvent::Observation(ObservationEvent::Snapshot(Some(Box::new(snapshot))))));
            resource.drafts_mut().prompt = "parent draft".into(); cx.notify();
        });
        let surface = cx.new(|cx|SubagentsSurface::new_agent(id,resource.clone(),Rc::downgrade(&controller),identity,window,cx));
        surface.update(cx,|surface,cx|surface.set_agent_active(true,cx));
        *saved.borrow_mut() = Some((surface.clone(),controller,backend,resource));
        gpui_kit::component::Root::new(surface,window,cx)
    });
    let fixture = capture.borrow_mut().take().unwrap();
    draw(cx);
    (fixture, cx)
}

fn type_draft(surface: &Entity<SubagentsSurface>, text: &str, cx: &mut VisualTestContext) {
    let input = surface.read_with(cx, |surface, _| surface.agent_draft());
    cx.update(|window, cx| {
        window.click(("input", input.entity_id()), cx);
        window.press("cmd-a", cx);
        window.input(text, cx);
    });
    draw(cx);
}
fn receipt(
    resource: &Entity<SessionResource>,
    request: &ObservationSteerRequest,
    state: ControlDeliveryState,
    cx: &mut VisualTestContext,
) {
    resource.update(cx, |resource, cx| {
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Control(Some(Box::new(ObservationControlReceipt {
                    kind: "minipi.subagents.control-reply".into(),
                    version: 1,
                    request_id: request.request_id.clone(),
                    target: request.target.clone(),
                    state,
                    reason: None,
                }))),
            )));
        cx.notify();
    });
    draw(cx);
}

#[gpui_kit::test]
fn exact_send_keeps_edits_and_parent_draft_and_clears_only_matching_accepted_text(
    cx: &mut TestAppContext,
) {
    let ((surface, controller, backend, resource), cx) = setup(cx);
    let inspection = backend.next();
    assert!(matches!(
        inspection.payload,
        Command::InspectSubagentObservation { .. }
    ));
    type_draft(&surface, " original 😀\n", cx);
    cx.update(|window, cx| {
        window.click("agent-send", cx);
        window.click("agent-send", cx);
    });
    draw(cx);
    let command = backend.next();
    let Command::SteerSubagentObservation { request, .. } = command.payload else {
        panic!("child command only")
    };
    assert_eq!(request.message, " original 😀\n");
    assert_eq!(
        surface
            .read_with(cx, |surface, _| surface
                .agent
                .as_ref()
                .unwrap()
                .request
                .clone())
            .unwrap(),
        request
    );
    command
        .completion
        .complete(Ok(CommandResult::ChildSteeringDispatched {
            lease: backend.lease("agent-owner", 41),
            request: request.clone(),
        }))
        .unwrap();
    for _ in 0..4 {
        controller.borrow_mut().drain(cx);
    }
    type_draft(&surface, "edited while pending", cx);
    receipt(&resource, &request, ControlDeliveryState::Delivered, cx);
    assert_eq!(
        surface.read_with(cx, |surface, cx| surface
            .agent_draft()
            .read(cx)
            .value()
            .to_string()),
        "edited while pending"
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "parent draft"
    );
    type_draft(&surface, "exact next", cx);
    cx.update(|window, cx| window.click("agent-send", cx));
    draw(cx);
    let next = backend.next();
    let Command::SteerSubagentObservation { request: next, .. } = next.payload else {
        panic!()
    };
    assert_ne!(next.request_id, request.request_id);
    receipt(&resource, &next, ControlDeliveryState::Queued, cx);
    assert!(surface.read_with(cx, |surface, cx| {
        surface.agent_draft().read(cx).value().is_empty()
    }));
}

#[gpui_kit::test]
fn failed_receipt_read_preserves_unknown_original_and_never_reenables_resend(
    cx: &mut TestAppContext,
) {
    let ((surface, controller, backend, resource), cx) = setup(cx);
    let _ = backend.next();
    type_draft(&surface, "uncertain original", cx);
    cx.update(|window, cx| window.click("agent-send", cx));
    draw(cx);
    let command = backend.next();
    let Command::SteerSubagentObservation { request, .. } = command.payload else {
        panic!()
    };
    command
        .completion
        .complete(Ok(CommandResult::ChildSteeringDispatched {
            lease: backend.lease("agent-owner", 41),
            request: request.clone(),
        }))
        .unwrap();
    for _ in 0..4 {
        controller.borrow_mut().drain(cx);
    }
    receipt(&resource, &request, ControlDeliveryState::Unknown, cx);
    cx.update(|window, cx| window.click("agent-receipt", cx));
    draw(cx);
    let query = backend.next();
    assert!(
        matches!(query.payload,Command::SteerSubagentObservation {request:ref actual,..} if actual.receipt_only && actual.request_id==request.request_id)
    );
    resource.update(cx, |resource, _| {
        resource
            .conversation_mut()
            .subagent_observation
            .control_receipts
            .clear()
    });
    query
        .completion
        .complete(Err(minipi_api::BackendError::new(
            minipi_api::ErrorCode::InvalidInput,
            "query target unavailable",
        )))
        .unwrap();
    for _ in 0..4 {
        controller.borrow_mut().drain(cx);
    }
    draw(cx);
    surface.read_with(cx, |surface, cx| {
        let agent = surface.agent.as_ref().unwrap();
        assert!(agent.uncertain);
        assert!(!agent.refused);
        assert_eq!(
            agent.request.as_ref().unwrap().request_id,
            request.request_id
        );
        assert_eq!(agent.draft.read(cx).value().as_str(), "uncertain original");
    });
}

#[gpui_kit::test]
fn terminal_agent_disables_retained_keyboard_input_and_keeps_readable_details(
    cx: &mut TestAppContext,
) {
    let ((surface, _controller, _backend, resource), cx) = setup(cx);
    type_draft(&surface, "retained draft", cx);
    resource.update(cx, |resource, cx| {
        resource
            .conversation_mut()
            .subagent_observation
            .snapshot
            .as_mut()
            .unwrap()
            .roots[0]
            .state = SubagentState::Complete;
        cx.notify();
    });
    draw(cx);
    cx.update(|window, cx| window.input("must not insert", cx));
    draw(cx);
    surface.read_with(cx, |surface, cx| {
        assert!(surface.steer_target().is_none());
        assert!(surface.selected.is_some());
        assert_eq!(
            surface.agent_draft().read(cx).value().as_str(),
            "retained draft"
        );
    });
}

#[gpui_kit::test]
fn inactive_agent_pauses_reads_preserves_draft_and_withdraws_only_inspection(
    cx: &mut TestAppContext,
) {
    let ((surface, _controller, backend, _resource), cx) = setup(cx);
    let inspection = backend.next();
    let Command::InspectSubagentObservation {
        request: reading, ..
    } = inspection.payload
    else {
        panic!()
    };
    type_draft(&surface, "close during send", cx);
    cx.update(|window, cx| window.click("agent-send", cx));
    draw(cx);
    let sending = backend.next();
    let Command::SteerSubagentObservation {
        request: control, ..
    } = sending.payload
    else {
        panic!()
    };
    surface.update(cx, |surface, cx| surface.set_agent_active(false, cx));
    let cancellation = backend.next();
    assert!(
        matches!(cancellation.payload,Command::CancelSubagentInspection {ref request_id,..} if request_id == &reading.request_id)
    );
    surface.read_with(cx, |surface, cx| {
        let agent = surface.agent.as_ref().unwrap();
        assert!(!agent.active);
        assert!(agent.poll.is_none());
        assert!(surface._observation.is_none());
        assert_eq!(agent.request.as_ref().unwrap(), &control);
        assert_eq!(agent.draft.read(cx).value().as_str(), "close during send");
    });
}
