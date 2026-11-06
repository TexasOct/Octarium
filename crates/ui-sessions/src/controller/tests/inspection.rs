use octarium_domain::session::subagents::{
    SubagentEvent, SubagentInspectionRequest, SubagentInspectionTarget, SubagentSnapshot,
    observation::{ObservationEvent, ObservationInspectRequest},
};

use super::*;
use crate::controller::InspectionDispatchState;
mod observation;

fn live_generation(probe: &Probe, id: &SessionId) -> Option<u64> {
    let runtime = probe.owner.runtime.lock().ok()?;
    runtime
        .running
        .get(id)
        .or_else(|| runtime.reserved.get(id))
        .copied()
}

/// Answers the attached runtime's outstanding settings read so the retained
/// observation reports no settings operation in flight.
fn settle_startup(probe: &Probe, id: &SessionId, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        let pending = resource_entity(probe, id).read_with(cx, |resource, _| {
            resource
                .settings()
                .is_some_and(|settings| settings.operation.is_some())
        });
        if !pending {
            return;
        }
        let Some(generation) = live_generation(probe, id) else {
            return;
        };
        let (kind, request) = {
            let runtime = probe.owner.runtime.lock().expect("fake runtime");
            let command = runtime
                .commands
                .iter()
                .rev()
                .find(|command| {
                    matches!(
                        command["type"].as_str(),
                        Some("get_state" | "get_available_thinking_levels" | "get_entries")
                    )
                })
                .expect("a settings read was delivered");
            (
                command["type"].as_str().unwrap().to_owned(),
                command["id"].as_str().unwrap().to_owned(),
            )
        };
        let data: Value = match kind.as_str() {
            "get_state" => json!({
                "sessionId": id.0,
                "model": {"provider":"p","id":"a","name":"A","reasoning":false},
                "thinkingLevel": "off"
            }),
            "get_available_thinking_levels" => json!({"levels":["off"]}),
            _ => json!({"entries":[],"leafId":null}),
        };
        push_event(
            probe,
            response_event(
                id,
                generation,
                Some(&request),
                &kind,
                true,
                Some(data),
                None,
            ),
        );
        drain_all(probe, cx);
    }
}

fn seed(probe: &Probe, id: &SessionId, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        drain_all(probe, cx);
    }
    settle_startup(probe, id, cx);
    if let Some(generation) = live_generation(probe, id) {
        let snapshot: SubagentSnapshot = serde_json::from_value(json!({
            "kind":"pi-subagents.async-status-snapshot","version":1,"generatedAt":1,
            "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,"maxStringLength":160,"maxSerializedBytes":32768},
            "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},
            "runs":[{"id":"run","kind":"workflow","label":"build","state":"running","children":[
                {"id":"step:0","kind":"step","label":"build","state":"running"},
                {"id":"ci","kind":"host-step","label":"CI","state":"complete","hostStep":{"kind":"ci","state":"done"}}
            ]}]
        }))
        .unwrap();
        probe.controller.borrow_mut().route_event(
            pi_event(
                id,
                generation,
                PiEvent::Subagents(SubagentEvent::Snapshot(Some(Box::new(snapshot)))),
            ),
            cx,
        );
        probe
            .controller
            .borrow_mut()
            .route_event(pi_event(id, generation, PiEvent::AgentSettled), cx);
    }
    for _ in 0..4 {
        drain_all(probe, cx);
    }
    if live_generation(probe, id).is_some() {
        observation::observed(probe, id, "epoch", cx);
    }
    resource_entity(probe, id).update(cx, |resource, _| {
        resource.drafts_mut().prompt = "unsent prompt".into();
        resource.drafts_mut().steer = "unsent steer".into();
        resource.drafts_mut().follow_up = "unsent follow up".into();
    });
}

fn typed_seed(
    backend: &super::super::typed_client::tests::CommandBackend,
    probe: &Probe,
    id: &SessionId,
    cx: &mut VisualTestContext,
) {
    backend.mutate_session(id, |snapshot| {
        snapshot.summary.workspace_root = probe._session_root.path().to_path_buf();
        snapshot.conversation.subagents = Some(serde_json::from_value(json!({
            "kind":"pi-subagents.async-status-snapshot","version":1,"generatedAt":1,
            "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,"maxStringLength":160,"maxSerializedBytes":32768},
            "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},
            "runs":[{"id":"run","kind":"workflow","label":"build","state":"running","children":[
                {"id":"step:0","kind":"step","label":"build","state":"running"},
                {"id":"ci","kind":"host-step","label":"CI","state":"complete","hostStep":{"kind":"ci","state":"done"}}
            ]}]
        })).unwrap());
        snapshot.conversation.phase = ConversationPhase::Settled;
    });
    // The bounded subscription may overflow while the original open receipt
    // is pending; drain the actual resynchronization before inspecting.
    for _ in 0..4 {
        drain_all(probe, cx);
    }
    assert_eq!(
        resource_entity(probe, id).read_with(cx, |r, _| r.runtime_generation()),
        Some(41)
    );
    seed(probe, id, cx);
    observation::typed_observed(backend, probe, id, "epoch", cx);
}
fn inspect(probe: &Probe, id: &SessionId, cx: &mut VisualTestContext) -> ObservationInspectRequest {
    let request = probe
        .controller
        .borrow_mut()
        .begin_subagent_inspection(id, &observation::observed_target(id, "epoch"), 100, cx)
        .unwrap();
    let SubagentInspectionRequest::Observation(request) = request;
    for _ in 0..4 {
        drain_all(probe, cx);
    }
    request
}
fn discovery(probe: &Probe) -> String {
    probe
        .owner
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
    for _ in 0..4 {
        drain_all(probe, cx);
    }
}
fn positive() -> Value {
    json!({"commands":[{"name":"octarium-subagents-inspect","source":"extension","description":"inspect","sourceInfo":{"path":"installed"}}]})
}
fn prompt_count(probe: &Probe) -> usize {
    probe
        .owner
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
    drain_all(probe, cx);
}
fn draft_parity(probe: &Probe, id: &SessionId, cx: &mut VisualTestContext) {
    resource_entity(probe, id).read_with(cx, |r, _| {
        assert_eq!(r.drafts().prompt, "unsent prompt");
        assert_eq!(r.drafts().steer, "unsent steer");
        assert_eq!(r.drafts().follow_up, "unsent follow up");
        let conversation = r.conversation().expect("adopted conversation");
        assert!(conversation.timeline.is_empty());
        assert!(conversation.streaming.is_none());
        assert_eq!(conversation.phase, ConversationPhase::Settled);
    });
}

/// Runs one typed Backend command to its receipt.
fn backend_command(probe: &Probe, command: octarium_api::Command) -> octarium_api::CommandResult {
    use octarium_api::Backend as _;
    let request = probe
        .owner
        .backend
        .command(command)
        .expect("the Backend admits the command");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        probe.controller.borrow_mut().step();
        match request.try_poll().expect("retained command") {
            octarium_api::RequestPoll::Pending => {
                assert!(Instant::now() < deadline, "the Backend command completed");
                std::thread::yield_now();
            }
            octarium_api::RequestPoll::Ready(Ok(result)) => return result,
            octarium_api::RequestPoll::Ready(Err(error)) => {
                panic!("the Backend refused the command: {error:?}")
            }
        }
    }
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
    let command = probe.owner.runtime.lock().unwrap().last_command().clone();
    assert_eq!(command["type"], "prompt");
    assert_eq!(
        command["message"],
        crate::pi::protocol::subagents::observation::inspection_command(&request).unwrap()["message"]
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
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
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
            json!({"commands":[{"name":"octarium-subagents-inspect","source":"prompt"}]}),
        ),
        (
            true,
            json!({"commands":[{"name":"octarium-subagents-inspect"}]}),
        ),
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
        probe.controller.borrow_mut().begin_subagent_inspection(
            &id,
            &observation::observed_target(&id, "epoch"),
            100,
            cx
        ),
        Err(CommandFeedback::NotRunning)
    );
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
    assert!(probe.owner.runtime.lock().unwrap().commands.is_empty());
    draft_parity(&probe, &id, cx);
    attach(&probe, cx, &id);
    seed(&probe, &id, cx);
    let count = probe.owner.runtime.lock().unwrap().commands.len();
    for (node, epoch, lines) in [
        ("missing", "epoch", 100),
        ("child:0", "stale", 100),
        ("child:0", "epoch", 201),
    ] {
        let SubagentInspectionTarget::Observation(mut target) =
            observation::observed_target(&id, epoch);
        target.identity.node_id = node.into();
        assert_eq!(
            probe.controller.borrow_mut().begin_subagent_inspection(
                &id,
                &SubagentInspectionTarget::Observation(target),
                lines,
                cx
            ),
            Err(CommandFeedback::InvalidCommand)
        );
    }
    assert_eq!(probe.owner.runtime.lock().unwrap().commands.len(), count);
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
        .owner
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
fn close_cancel_selection_and_reload_retire_discovery(cx: &mut TestAppContext) {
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
    inspect(&probe, &id, cx);
    let rpc = discovery(&probe);
    let count = prompt_count(&probe);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "/reload", cx),
        Err(CommandFeedback::Deferred)
    );
    drain_all(&probe, cx);
    run_jobs(&probe);
    drain_all(&probe, cx);
    answer(&probe, &id, &rpc, true, positive(), cx);
    assert_eq!(prompt_count(&probe), count + 1);
    let reload = probe.owner.runtime.lock().unwrap().request_id_for("prompt");
    complete_command(&probe, &id, &reload, "prompt", true, cx);
    inspect(&probe, &id, cx);
    let rpc = discovery(&probe);
    let live = generation(&probe, &id);
    probe.controller.borrow_mut().route_event(
        pi_event(
            &id,
            live,
            PiEvent::Subagents(SubagentEvent::Observation(ObservationEvent::Snapshot(None))),
        ),
        cx,
    );
    answer(&probe, &id, &rpc, true, positive(), cx);
    assert_eq!(prompt_count(&probe), count + 1);
    seed(&probe, &id, cx);
    inspect(&probe, &id, cx);
    let rpc = discovery(&probe);
    probe
        .controller
        .borrow_mut()
        .request_close(&id, Instant::now(), cx);
    answer(&probe, &id, &rpc, true, positive(), cx);
    assert_eq!(prompt_count(&probe), count + 1);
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
    probe.owner.runtime.lock().unwrap().send_error = Some(RuntimeCommandError::Backpressure {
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
    probe.owner.runtime.lock().unwrap().send_error = None;
    inspect(&probe, &id, cx);
    let rpc = discovery(&probe);
    // A retained workspace-release preparation blocks the inspection before any
    // prompt reaches Pi.
    let prepared = backend_command(
        &probe,
        octarium_api::Command::PrepareWorkspaceRelease {
            workspace: probe.owner.workspace.clone(),
        },
    );
    let octarium_api::CommandResult::Prepared(preparation) = prepared else {
        panic!("an actual workspace release preparation");
    };
    drain_all(&probe, cx);
    answer(&probe, &id, &rpc, true, positive(), cx);
    assert_eq!(prompt_count(&probe), 0);
    let cancelled = backend_command(
        &probe,
        octarium_api::Command::CancelWorkspaceRelease {
            token: preparation.token,
        },
    );
    assert!(matches!(
        cancelled,
        octarium_api::CommandResult::Applied { .. }
    ));
    drain_all(&probe, cx);
    draft_parity(&probe, &id, cx);
}

#[gpui_kit::test]
fn inspection_sink_is_weak_and_exit_retirement_discards_discovery(cx: &mut TestAppContext) {
    use octarium_api::{Backend as _, Query, QueryResult, RequestPoll};
    fn query(probe: &Probe, query: Query) -> QueryResult {
        let handle = probe
            .owner
            .backend
            .query(query)
            .expect("admitted evidence query");
        // Read authority state only; do not pump event intake or UI adoption.
        probe.owner.worker.lock().unwrap().run_once();
        match handle.try_poll().unwrap() {
            RequestPoll::Ready(Ok(result)) => result,
            other => panic!("evidence query was not completed: {other:?}"),
        }
    }
    let (probe, cx) = probe(cx);
    // Use the actual production sink and controller allocation. Retaining the
    // callback must not keep a controller (or its backend scope) alive.
    let controller = Rc::new(RefCell::new(
        SessionController::from_backend(
            probe.owner.backend.handle(),
            probe.owner.workspace.clone(),
            None,
        )
        .unwrap(),
    ));
    let weak = Rc::downgrade(&controller);
    let sink = SessionController::inspection_sink(weak.clone());
    drop(controller);
    assert!(weak.upgrade().is_none());
    cx.update(|_, cx| {
        let target = observation::observed_target(&SessionId::new("inspection-sink"), "epoch");
        assert_eq!(
            sink(&SessionId::new("inspection-sink"), &target, 100, cx),
            Err(CommandFeedback::NotOpen)
        );
    });
    let id = SessionId::new("inspection-sink");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    seed(&probe, &id, cx);
    let request = inspect(&probe, &id, cx);
    let rpc = discovery(&probe);
    let live = generation(&probe, &id);
    let original = probe
        .controller
        .borrow()
        .inspection_backend_request_id(&id, &request.request_id)
        .expect("original typed inspection RequestId is still retained");
    let lease = resource_entity(&probe, &id).read_with(cx, |r, _| {
        r.typed_observation().unwrap().lease.clone().unwrap()
    });
    assert_eq!(lease.generation, live);
    assert_eq!(lease.session.session, id);
    assert_eq!(lease.session.workspace, probe.owner.workspace);
    assert_eq!(original.service, lease.service);
    // A foreign-generation exit cannot invalidate the current request.
    probe
        .controller
        .borrow_mut()
        .route_event(exited(&id, live + 1), cx);
    assert_eq!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, &request.request_id),
        Some(&InspectionDispatchState::Discovering)
    );
    let QueryResult::Session(snapshot) = query(
        &probe,
        Query::Session {
            session: lease.session.clone(),
        },
    ) else {
        panic!("session snapshot");
    };
    assert_eq!(snapshot.key, lease.session);
    assert_eq!(snapshot.generation, Some(lease.generation));
    resource_entity(&probe, &id).read_with(cx, |r, _| {
        assert_eq!(r.typed_observation().unwrap().lease.as_ref(), Some(&lease));
    });
    assert_eq!(prompt_count(&probe), 0);
    assert!(matches!(
        query(
            &probe,
            Query::RequestOutcome {
                request: original.clone()
            }
        ),
        QueryResult::RequestOutcome(octarium_api::requests::RetainedOutcome::Pending(_))
    ));
    probe
        .controller
        .borrow_mut()
        .route_event(exited(&id, live), cx);
    let QueryResult::Session(snapshot) = query(
        &probe,
        Query::Session {
            session: lease.session.clone(),
        },
    ) else {
        panic!("session snapshot");
    };
    assert_eq!(snapshot.key, lease.session);
    assert_eq!(
        snapshot.generation, None,
        "the actual owner released the original generation"
    );
    assert!(matches!(
        query(
            &probe,
            Query::RequestOutcome {
                request: original.clone()
            }
        ),
        QueryResult::RequestOutcome(octarium_api::requests::RetainedOutcome::Command(Err(
            octarium_api::BackendError {
                code: octarium_api::ErrorCode::NotRunning,
                ..
            }
        )))
    ));
    resource_entity(&probe, &id).read_with(cx, |r, _| {
        assert!(r.typed_observation().unwrap().lease.is_none());
        assert_eq!(r.runtime_generation(), None);
    });
    assert_eq!(prompt_count(&probe), 0);
    assert!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, &request.request_id)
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
    assert!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, &request.request_id)
            .is_none()
    );
    assert!(matches!(
        query(&probe, Query::RequestOutcome { request: original }),
        QueryResult::RequestOutcome(octarium_api::requests::RetainedOutcome::Command(Err(
            octarium_api::BackendError {
                code: octarium_api::ErrorCode::NotRunning,
                ..
            }
        )))
    ));
    assert_eq!(prompt_count(&probe), 0);
    resource_entity(&probe, &id).read_with(cx, |r, _| {
        assert!(r.typed_observation().unwrap().lease.is_none());
        assert_eq!(r.runtime_generation(), None);
    });
    draft_parity(&probe, &id, cx);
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
    for _ in 0..4 {
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .submit_prompt(&id, "/reload", cx),
            Err(CommandFeedback::Deferred)
        );
        drain_all(&probe, cx);
        run_jobs(&probe);
        drain_all(&probe, cx);
        let receipt = probe.owner.runtime.lock().unwrap().request_id_for("prompt");
        let before = prompt_count(&probe);
        let blocked = probe
            .controller
            .borrow_mut()
            .begin_subagent_inspection(&id, &observation::observed_target(&id, "epoch"), 100, cx)
            .expect("typed inspection admission retains its original completion");
        let SubagentInspectionRequest::Observation(blocked) = blocked;
        drain_all(&probe, cx);
        assert_eq!(
            probe
                .controller
                .borrow()
                .inspection_dispatch(&id, &blocked.request_id),
            Some(&InspectionDispatchState::Unavailable(CommandFeedback::Busy))
        );
        // A stale positive inventory cannot manufacture an admitted request.
        answer(&probe, &id, "old-inventory", true, positive(), cx);
        assert_eq!(prompt_count(&probe), before);
        draft_parity(&probe, &id, cx);
        complete_command(&probe, &id, &receipt, "prompt", true, cx);
        let request = inspect(&probe, &id, cx);
        let fresh = discovery(&probe);
        assert_ne!(fresh, "old-inventory");
        answer(&probe, &id, &fresh, true, positive(), cx);
        assert_eq!(
            prompt_count(&probe),
            before + 1,
            "dispatch: {:?}",
            probe
                .controller
                .borrow()
                .inspection_dispatch(&id, &request.request_id)
        );
        assert_eq!(
            probe
                .controller
                .borrow()
                .inspection_dispatch(&id, &request.request_id),
            Some(&InspectionDispatchState::Sent)
        );
        let sent = probe.owner.runtime.lock().unwrap().request_id_for("prompt");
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
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "/reload", cx),
        Err(CommandFeedback::Deferred)
    );
    drain_all(&probe, cx);
    run_jobs(&probe);
    drain_all(&probe, cx);
    let receipt = probe.owner.runtime.lock().unwrap().request_id_for("prompt");
    let reload_prompts = prompt_count(&probe);
    assert_eq!(
        reload_prompts, 1,
        "the original reload alone reached transport"
    );
    let blocked = probe
        .controller
        .borrow_mut()
        .begin_subagent_inspection(&id, &observation::observed_target(&id, "epoch"), 100, cx)
        .unwrap();
    let SubagentInspectionRequest::Observation(blocked) = blocked;
    for _ in 0..4 {
        drain_all(&probe, cx);
    }
    assert_eq!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, &blocked.request_id),
        Some(&InspectionDispatchState::Unavailable(CommandFeedback::Busy))
    );
    assert_eq!(prompt_count(&probe), reload_prompts);
    draft_parity(&probe, &id, cx);
    complete_command(&probe, &id, &receipt, "prompt", false, cx);
    let baseline = resource_entity(&probe, &id).read_with(cx, |r, _| {
        r.conversation()
            .expect("adopted conversation")
            .timeline
            .len()
    });
    inspect(&probe, &id, cx);
    assert_eq!(prompt_count(&probe), reload_prompts);
    let fresh = discovery(&probe);
    answer(&probe, &id, &fresh, true, json!({"commands":[]}), cx);
    assert_eq!(prompt_count(&probe), reload_prompts);
    resource_entity(&probe, &id).read_with(cx, |r, _| {
        assert_eq!(r.drafts().prompt, "unsent prompt");
        assert_eq!(r.drafts().steer, "unsent steer");
        assert_eq!(r.drafts().follow_up, "unsent follow up");
        let conversation = r.conversation().expect("adopted conversation");
        assert_eq!(conversation.timeline.len(), baseline);
        assert!(conversation.streaming.is_none());
        assert_eq!(conversation.phase, ConversationPhase::Settled);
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
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "/reload", cx),
        Err(CommandFeedback::Deferred)
    );
    drain_all(&probe, cx);
    run_jobs(&probe);
    drain_all(&probe, cx);
    answer(&probe, &id, &rpc, true, positive(), cx);
    assert_eq!(prompt_count(&probe), 1);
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
    use octarium_api::{Command, CommandResult};

    use super::super::typed_client::tests::CommandBackend;
    let backend = CommandBackend::new(8);
    let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("backend-inspection");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(summary(&id.0), false, None);
    typed_seed(&backend, &probe, &id, cx);
    let request = inspect(&probe, &id, cx);
    let original = backend.next();
    assert!(
        matches!(original.payload, Command::InspectSubagentObservation { ref lease, request: ref actual } if lease == &backend.lease(&id.0, 41) && actual == &request)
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
        .complete(Ok(CommandResult::ObservationInspectionDispatched {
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
    assert!(probe.owner.runtime.lock().unwrap().commands.is_empty());
}

#[gpui_kit::test]
fn backend_inspection_deadline_completion_preserves_ui_drafts(cx: &mut TestAppContext) {
    use octarium_api::{BackendError, Command, CommandResult, ErrorCode};

    use super::super::typed_client::tests::CommandBackend;
    let backend = CommandBackend::new(8);
    let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("backend-inspection-timeout");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(summary(&id.0), false, None);
    typed_seed(&backend, &probe, &id, cx);
    let request = inspect(&probe, &id, cx);
    let original = backend.next();
    assert!(
        matches!(original.payload, Command::InspectSubagentObservation { request: ref actual, .. } if actual == &request)
    );
    let error = BackendError::new(ErrorCode::DeadlineExceeded, "inspection discovery expired");
    let expected = CommandFeedback::StartFailed(error.to_string());
    original.completion.complete(Err(error)).unwrap();
    drain_all(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow()
            .inspection_dispatch(&id, &request.request_id),
        Some(&InspectionDispatchState::Unavailable(expected))
    );
    draft_parity(&probe, &id, cx);
    assert_eq!(run_jobs(&probe), 0);
    assert_eq!(prompt_count(&probe), 0);
}
