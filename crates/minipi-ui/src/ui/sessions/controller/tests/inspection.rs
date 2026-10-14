use super::*;
use crate::ui::sessions::controller::InspectionDispatchState;
use minipi_domain::session::subagents::{SubagentEvent, SubagentInspectRequest, SubagentSnapshot};
mod observation;

fn seed(probe: &Probe, id: &SessionId, cx: &mut VisualTestContext) {
    let snapshot: SubagentSnapshot = serde_json::from_value(json!({
        "kind":"pi-subagents.async-status-snapshot","version":1,"generatedAt":1,
        "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,"maxStringLength":160,"maxSerializedBytes":32768},
        "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},
        "runs":[{"id":"run","kind":"workflow","label":"build","state":"running","children":[
            {"id":"step:0","kind":"step","label":"build","state":"running"},
            {"id":"ci","kind":"host-step","label":"CI","state":"complete","hostStep":{"kind":"ci","state":"done"}}
        ]}]
    })).unwrap();
    resource_entity(probe, id).update(cx, |resource, _| {
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Snapshot(Some(Box::new(
                snapshot,
            )))));
        resource.drafts_mut().prompt = "unsent prompt".into();
        resource.drafts_mut().steer = "unsent steer".into();
        resource.drafts_mut().follow_up = "unsent follow up".into();
        if resource.has_runtime() {
            resource.set_runtime_state(RuntimeState::Idle);
        }
    });
}
fn inspect(probe: &Probe, id: &SessionId, cx: &mut VisualTestContext) -> SubagentInspectRequest {
    probe
        .controller
        .borrow_mut()
        .inspect_subagent(id, "run", Some("step:0"), 100, cx)
        .unwrap()
}
fn discovery(probe: &Probe) -> String {
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .request_id_for("get_commands")
}
fn answer(
    probe: &Probe,
    id: &SessionId,
    request: &str,
    success: bool,
    data: Value,
    cx: &mut VisualTestContext,
) {
    let event = response_event(
        id,
        generation(probe, id),
        Some(request),
        "get_commands",
        success,
        Some(data),
        None,
    );
    probe.controller.borrow_mut().route_event(event, cx);
}
fn positive() -> Value {
    json!({"commands":[{"name":"subagents-inspect-rpc","source":"extension","description":"inspect","sourceInfo":{"path":"installed"}}]})
}
fn prompt_count(probe: &Probe) -> usize {
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .commands
        .iter()
        .filter(|c| c["type"] == "prompt")
        .count()
}
fn complete_command(
    probe: &Probe,
    id: &SessionId,
    request: &str,
    kind: &str,
    success: bool,
    cx: &mut VisualTestContext,
) {
    let live = generation(probe, id);
    probe.controller.borrow_mut().route_event(
        response_event(
            id,
            live,
            Some(request),
            kind,
            success,
            None,
            (!success).then_some("reload failed"),
        ),
        cx,
    );
}
fn draft_parity(probe: &Probe, id: &SessionId, cx: &mut VisualTestContext) {
    resource_entity(probe, id).read_with(cx, |r, _| {
        assert_eq!(r.drafts().prompt, "unsent prompt");
        assert_eq!(r.drafts().steer, "unsent steer");
        assert_eq!(r.drafts().follow_up, "unsent follow up");
        assert!(r.conversation().timeline.is_empty());
        assert!(r.conversation().streaming.is_none());
        assert_eq!(r.conversation().phase, ConversationPhase::Settled);
    });
}

#[gpui_kit::test]
fn inspection_requires_fresh_positive_extension_registration(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("inspection-positive");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    seed(&probe, &id, cx);
    let request = inspect(&probe, &id, cx);
    let rpc = discovery(&probe);
    assert_eq!(prompt_count(&probe), 0);
    answer(&probe, &id, &rpc, true, positive(), cx);
    assert_eq!(prompt_count(&probe), 1);
    assert_eq!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, &request.request_id),
        Some(&InspectionDispatchState::Sent)
    );
    let command = probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .last_command()
        .clone();
    assert_eq!(
        command["message"],
        format!(
            "/subagents-inspect-rpc {} run step:0 --lines 100",
            request.request_id
        )
    );
    assert!(command.get("streamingBehavior").is_none());
    draft_parity(&probe, &id, cx);
    complete_command(
        &probe,
        &id,
        command["id"].as_str().unwrap(),
        "prompt",
        true,
        cx,
    );
    let second = inspect(&probe, &id, cx);
    assert_ne!(second.request_id, request.request_id);
    assert_ne!(discovery(&probe), rpc);
    assert_eq!(prompt_count(&probe), 1);
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .start_calls,
        1
    );
}

#[gpui_kit::test]
fn missing_malformed_failed_and_wrong_source_discovery_never_send_prompt(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("inspection-negative");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    seed(&probe, &id, cx);
    for (success, data) in [
        (true, json!({"commands":[]})),
        (true, json!({})),
        (false, positive()),
        (
            true,
            json!({"commands":[{"name":"subagents-inspect-rpc","source":"prompt"}]}),
        ),
        (true, json!({"commands":[{"name":"subagents-inspect-rpc"}]})),
    ] {
        let request = inspect(&probe, &id, cx);
        let rpc = discovery(&probe);
        answer(&probe, &id, &rpc, success, data, cx);
        assert_eq!(
            probe
                .controller
                .borrow()
                .inspection_dispatch(&id, &request.request_id),
            Some(&InspectionDispatchState::Unavailable(
                CommandFeedback::InvalidCommand
            ))
        );
        assert_eq!(prompt_count(&probe), 0);
        draft_parity(&probe, &id, cx);
    }
}

#[gpui_kit::test]
fn dormant_host_step_and_invalid_identifier_inspection_are_observational(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("inspection-dormant");
    open(&probe, cx, &id.0);
    seed(&probe, &id, cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .inspect_subagent(&id, "run", None, 100, cx),
        Err(CommandFeedback::NotRunning)
    );
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .start_calls,
        0
    );
    assert!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .commands
            .is_empty()
    );
    draft_parity(&probe, &id, cx);
    attach(&probe, cx, &id);
    seed(&probe, &id, cx);
    let count = probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .commands
        .len();
    for (run, child, lines) in [
        ("run", Some("ci"), 100),
        ("--lines", None, 100),
        ("run", None, 201),
    ] {
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .inspect_subagent(&id, run, child, lines, cx),
            Err(CommandFeedback::InvalidCommand)
        );
    }
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .commands
            .len(),
        count
    );
    draft_parity(&probe, &id, cx);
}

#[gpui_kit::test]
fn stale_foreign_duplicate_and_replaced_generation_discovery_are_ignored(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("inspection-stale");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    seed(&probe, &id, cx);
    let first = inspect(&probe, &id, cx);
    let old_rpc = discovery(&probe);
    probe
        .controller
        .borrow_mut()
        .cancel_inspection(&id, &first.request_id);
    let current = inspect(&probe, &id, cx);
    let rpc = discovery(&probe);
    answer(&probe, &id, &old_rpc, true, positive(), cx);
    let live = generation(&probe, &id);
    probe.controller.borrow_mut().route_event(
        response_event(
            &id,
            live + 1,
            Some(&rpc),
            "get_commands",
            true,
            Some(positive()),
            None,
        ),
        cx,
    );
    assert_eq!(prompt_count(&probe), 0);
    assert!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, &first.request_id)
            .is_none()
    );
    assert_eq!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, &current.request_id),
        Some(&InspectionDispatchState::Discovering)
    );
    // A transport replacement without a resource attachment is also refused.
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .running
        .insert(id.clone(), live + 1);
    probe.controller.borrow_mut().route_event(
        response_event(
            &id,
            live,
            Some(&rpc),
            "get_commands",
            true,
            Some(positive()),
            None,
        ),
        cx,
    );
    assert_eq!(prompt_count(&probe), 0);
    draft_parity(&probe, &id, cx);
}

#[gpui_kit::test]
fn close_cancel_selection_reload_and_timeout_retire_discovery(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("inspection-cancel");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    seed(&probe, &id, cx);
    let request = inspect(&probe, &id, cx);
    let rpc = discovery(&probe);
    probe
        .controller
        .borrow_mut()
        .cancel_inspection(&id, &request.request_id);
    answer(&probe, &id, &rpc, true, positive(), cx);
    assert_eq!(prompt_count(&probe), 0);
    let request = inspect(&probe, &id, cx);
    let rpc = discovery(&probe);
    probe
        .controller
        .borrow_mut()
        .tick_inspections(Instant::now() + Duration::from_secs(11), cx);
    answer(&probe, &id, &rpc, true, positive(), cx);
    assert_eq!(prompt_count(&probe), 0);
    assert_eq!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, &request.request_id),
        Some(&InspectionDispatchState::Unavailable(
            CommandFeedback::InvalidCommand
        ))
    );
    inspect(&probe, &id, cx);
    let rpc = discovery(&probe);
    probe
        .controller
        .borrow_mut()
        .send(&id, json!({"type":"prompt","message":"/reload"}))
        .unwrap();
    let count = prompt_count(&probe);
    answer(&probe, &id, &rpc, true, positive(), cx);
    assert_eq!(prompt_count(&probe), count);
    let reload = probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .request_id_for("prompt");
    complete_command(&probe, &id, &reload, "prompt", true, cx);
    inspect(&probe, &id, cx);
    let rpc = discovery(&probe);
    let live = generation(&probe, &id);
    probe.controller.borrow_mut().route_event(
        pi_event(&id, live, PiEvent::Subagents(SubagentEvent::Snapshot(None))),
        cx,
    );
    answer(&probe, &id, &rpc, true, positive(), cx);
    assert_eq!(prompt_count(&probe), count);
    seed(&probe, &id, cx);
    inspect(&probe, &id, cx);
    let rpc = discovery(&probe);
    probe
        .controller
        .borrow_mut()
        .request_close(&id, Instant::now(), cx);
    answer(&probe, &id, &rpc, true, positive(), cx);
    assert_eq!(prompt_count(&probe), count);
    draft_parity(&probe, &id, cx);
}

#[gpui_kit::test]
fn transport_backpressure_and_workspace_preparation_send_no_inspection(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("inspection-admission");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    seed(&probe, &id, cx);
    let request = inspect(&probe, &id, cx);
    let rpc = discovery(&probe);
    probe.controller.borrow().runtime.lock().unwrap().send_error =
        Some(RuntimeCommandError::Backpressure {
            session_id: id.clone(),
            capacity: 256,
        });
    answer(&probe, &id, &rpc, true, positive(), cx);
    assert_eq!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, &request.request_id),
        Some(&InspectionDispatchState::Unavailable(
            CommandFeedback::Backpressure
        ))
    );
    probe.controller.borrow().runtime.lock().unwrap().send_error = None;
    inspect(&probe, &id, cx);
    let rpc = discovery(&probe);
    assert!(matches!(
        probe
            .controller
            .borrow_mut()
            .prepare_workspace_switch(&id, 99, cx),
        WorkspacePrepareOutcome::Prepared(_)
    ));
    probe
        .controller
        .borrow_mut()
        .cancel_workspace_switch(&id, 99, cx);
    answer(&probe, &id, &rpc, true, positive(), cx);
    assert_eq!(prompt_count(&probe), 0);
    draft_parity(&probe, &id, cx);
}

#[gpui_kit::test]
fn inspection_sink_is_weak_and_exit_retirement_discards_discovery(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("inspection-sink");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    seed(&probe, &id, cx);
    let sink = SessionController::inspection_sink(Rc::downgrade(&probe.controller));
    let request = cx
        .update(|_, app| {
            sink(
                &id,
                &minipi_domain::session::subagents::SubagentInspectionTarget::Legacy {
                    async_id: "run".into(),
                    child_id: Some("step:0".into()),
                },
                100,
                app,
            )
        })
        .unwrap();
    let rpc = discovery(&probe);
    let live = generation(&probe, &id);
    // A foreign-generation exit cannot invalidate the current request.
    probe
        .controller
        .borrow_mut()
        .route_event(exited(&id, live + 1), cx);
    assert_eq!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, request.request_id()),
        Some(&InspectionDispatchState::Discovering)
    );
    probe
        .controller
        .borrow_mut()
        .route_event(exited(&id, live), cx);
    assert!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, request.request_id())
            .is_none()
    );
    probe.controller.borrow_mut().route_event(
        response_event(
            &id,
            live,
            Some(&rpc),
            "get_commands",
            true,
            Some(positive()),
            None,
        ),
        cx,
    );
    assert_eq!(prompt_count(&probe), 0);
    draft_parity(&probe, &id, cx);
    drop(probe);
    assert_eq!(
        cx.update(|_, app| sink(
            &id,
            &minipi_domain::session::subagents::SubagentInspectionTarget::Legacy {
                async_id: "run".into(),
                child_id: None
            },
            100,
            app
        )),
        Err(CommandFeedback::NotOpen)
    );
}

#[gpui_kit::test]
fn earlier_registration_commands_block_discovery_until_confirmed_completion(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("inspection-earlier-reload");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    seed(&probe, &id, cx);
    for kind in ["prompt", "reload", "new_session", "switch_session"] {
        let receipt = probe
            .controller
            .borrow_mut()
            .send(&id, json!({"type":kind,"message":"/reload"}))
            .unwrap();
        let before = prompt_count(&probe);
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .inspect_subagent(&id, "run", None, 100, cx),
            Err(CommandFeedback::Busy)
        );
        // A stale positive inventory cannot manufacture an admitted request.
        answer(&probe, &id, "old-inventory", true, positive(), cx);
        assert_eq!(prompt_count(&probe), before);
        draft_parity(&probe, &id, cx);
        complete_command(&probe, &id, &receipt, kind, true, cx);
        let request = inspect(&probe, &id, cx);
        let fresh = discovery(&probe);
        assert_ne!(fresh, "old-inventory");
        answer(&probe, &id, &fresh, true, positive(), cx);
        assert_eq!(prompt_count(&probe), before + 1);
        assert_eq!(
            probe
                .controller
                .borrow()
                .inspection_dispatch(&id, &request.request_id),
            Some(&InspectionDispatchState::Sent)
        );
        let sent = probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .request_id_for("prompt");
        complete_command(&probe, &id, &sent, "prompt", true, cx);
        draft_parity(&probe, &id, cx);
    }
}

#[gpui_kit::test]
fn uncertain_reload_remains_a_barrier_and_failed_reload_requires_fresh_discovery(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("inspection-uncertain-reload");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    seed(&probe, &id, cx);
    let receipt = probe
        .controller
        .borrow_mut()
        .send(&id, json!({"type":"reload"}))
        .unwrap();
    probe
        .controller
        .borrow_mut()
        .sessions
        .get_mut(&id)
        .unwrap()
        .host
        .pending
        .get_mut(&receipt)
        .unwrap()
        .deadline = Instant::now() - Duration::from_secs(1);
    probe
        .controller
        .borrow_mut()
        .tick_settings(Instant::now(), cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .inspect_subagent(&id, "run", None, 100, cx),
        Err(CommandFeedback::Busy)
    );
    assert_eq!(prompt_count(&probe), 0);
    draft_parity(&probe, &id, cx);
    complete_command(&probe, &id, &receipt, "reload", false, cx);
    let baseline =
        resource_entity(&probe, &id).read_with(cx, |r, _| r.conversation().timeline.len());
    inspect(&probe, &id, cx);
    assert_eq!(prompt_count(&probe), 0);
    let fresh = discovery(&probe);
    answer(&probe, &id, &fresh, true, json!({"commands":[]}), cx);
    assert_eq!(prompt_count(&probe), 0);
    resource_entity(&probe, &id).read_with(cx, |r, _| {
        assert_eq!(r.drafts().prompt, "unsent prompt");
        assert_eq!(r.drafts().steer, "unsent steer");
        assert_eq!(r.drafts().follow_up, "unsent follow up");
        assert_eq!(r.conversation().timeline.len(), baseline);
        assert!(r.conversation().streaming.is_none());
        assert_eq!(r.conversation().phase, ConversationPhase::Settled);
    });
}

#[gpui_kit::test]
fn final_dispatch_rechecks_registration_barrier(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("inspection-final-barrier");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    seed(&probe, &id, cx);
    let request = inspect(&probe, &id, cx);
    let rpc = discovery(&probe);
    probe
        .controller
        .borrow_mut()
        .sessions
        .get_mut(&id)
        .unwrap()
        .host
        .accepted("registration-change".into(), "reload".into(), false);
    answer(&probe, &id, &rpc, true, positive(), cx);
    assert_eq!(prompt_count(&probe), 0);
    assert_eq!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, &request.request_id),
        Some(&InspectionDispatchState::Unavailable(CommandFeedback::Busy))
    );
    draft_parity(&probe, &id, cx);
}

#[gpui_kit::test]
fn backend_inspection_uses_typed_dispatch_and_original_completion_without_legacy_jobs(
    cx: &mut TestAppContext,
) {
    use super::super::typed_client::tests::CommandBackend;
    use minipi_api::{Command, CommandResult};
    let (probe, cx) = probe(cx);
    let backend = CommandBackend::new(8);
    probe
        .controller
        .borrow_mut()
        .bind_backend_authority(backend.clone(), backend.workspace.clone(), None)
        .unwrap();
    let id = SessionId::new("backend-inspection");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(summary(&id.0), false, None);
    drain_all(&probe, cx);
    seed(&probe, &id, cx);
    let request = inspect(&probe, &id, cx);
    let original = backend.next();
    assert!(
        matches!(original.payload, Command::InspectSubagent { ref lease, request: ref actual } if lease == &backend.lease(&id.0, 41) && actual == &request)
    );
    drain_all(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, &request.request_id),
        Some(&InspectionDispatchState::Discovering)
    );
    original
        .completion
        .complete(Ok(CommandResult::InspectionDispatched {
            lease: backend.lease(&id.0, 41),
            request: request.clone(),
        }))
        .unwrap();
    drain_all(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, &request.request_id),
        Some(&InspectionDispatchState::Sent)
    );
    draft_parity(&probe, &id, cx);
    assert_eq!(run_jobs(&probe), 0);
    assert_eq!(prompt_count(&probe), 0);
    assert!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .commands
            .is_empty()
    );
}
