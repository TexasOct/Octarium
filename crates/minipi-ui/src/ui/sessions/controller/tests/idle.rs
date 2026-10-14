use super::{
    Arc, CommandFeedback, ConversationPhase, Duration, ExtensionMethod, ExtensionRequest, Instant,
    PiEvent, RuntimeState, SessionId, TestAppContext, attach, diagnostics, drain_all, generation,
    json, open, pi_event, probe, push_event, resource_entity, run_jobs,
};

fn reserve_idle_stop(
    probe: &super::Probe,
    cx: &mut gpui_kit::VisualTestContext,
    id: &SessionId,
) -> u64 {
    open(probe, cx, &id.0);
    attach(probe, cx, id);
    let live = generation(probe, id);
    probe
        .controller
        .borrow_mut()
        .route_event(pi_event(id, live, PiEvent::AgentSettled), cx);
    probe.controller.borrow_mut().tick_idle(
        Instant::now() + Duration::from_secs(2),
        Duration::ZERO,
        cx,
    );
    assert_eq!(
        probe.controller.borrow_mut().submit_prompt(id, "held", cx),
        Err(CommandFeedback::Deferred)
    );
    resource_entity(probe, id).update(cx, |r, _| r.drafts_mut().prompt.clear());
    live
}

#[gpui_kit::test]
fn idle_stop_recovery_not_running_ack_delivers_retained_prompt(cx: &mut TestAppContext) {
    for projected in [false, true] {
        let (probe, cx) = probe(cx);
        let id = SessionId::new("not-running-ack");
        let live = reserve_idle_stop(&probe, cx, &id);
        let resource = resource_entity(&probe, &id);
        resource.update(cx, |r, _| {
            if projected {
                r.drafts_mut().prompt = "later edit".into();
            }
            r.drafts_mut().follow_up = "other slot".into();
        });
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .stop_outcome = Some(super::RuntimeStopOutcome::NotRunning {
            session_id: id.clone(),
        });
        run_jobs(&probe);
        {
            let controller = probe.controller.borrow();
            let mut runtime = controller.runtime.lock().unwrap();
            runtime.running.remove(&id);
            runtime.stop_outcome = None;
        }
        if projected {
            probe
                .controller
                .borrow_mut()
                .route_event(super::exited(&id, live), cx);
        }
        probe.controller.borrow_mut().receive_workers(cx);
        assert_eq!(
            probe.controller.borrow().sessions[&id]
                .host
                .idle_release_generation,
            None
        );
        probe
            .controller
            .borrow_mut()
            .tick_startups(Instant::now(), cx);
        run_jobs(&probe);
        probe.controller.borrow_mut().receive_workers(cx);
        let controller = probe.controller.borrow();
        let runtime = controller.runtime.lock().unwrap();
        assert_eq!(runtime.start_calls, 2);
        let prompts: Vec<_> = runtime
            .commands
            .iter()
            .filter(|c| c["type"] == "prompt")
            .collect();
        assert_eq!(prompts.len(), 1);
        assert_eq!(prompts[0]["message"], "held");
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
            if projected { "later edit" } else { "" }
        );
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
            "other slot"
        );
    }
}

#[gpui_kit::test]
fn idle_stop_recovery_not_running_respects_owner_guards(cx: &mut TestAppContext) {
    for guard in [
        "close",
        "workspace",
        "quarantine",
        "resource-replacement",
        "transport-replacement",
        "live",
        "stale-timeout",
    ] {
        let (probe, cx) = probe(cx);
        let id = SessionId::new("idle-stop-guard");
        let live = reserve_idle_stop(&probe, cx, &id);
        let resource = resource_entity(&probe, &id);
        let version = probe
            .controller
            .borrow()
            .pending_prompt(&id)
            .unwrap()
            .version;
        if guard != "live" {
            probe
                .controller
                .borrow()
                .runtime
                .lock()
                .unwrap()
                .running
                .remove(&id);
        }
        match guard {
            "close" => {
                probe
                    .controller
                    .borrow_mut()
                    .request_close(&id, Instant::now(), cx);
            }
            "workspace" => {
                resource.update(cx, |r, _| r.prepare_workspace_switch(42).unwrap());
            }
            "quarantine" => {
                probe
                    .controller
                    .borrow_mut()
                    .sessions
                    .get_mut(&id)
                    .unwrap()
                    .host
                    .quarantine(live);
            }
            "resource-replacement" => {
                probe
                    .controller
                    .borrow_mut()
                    .route_event(super::exited(&id, live), cx);
                resource.update(cx, |r, _| r.attach_runtime(live + 1).unwrap());
            }
            "transport-replacement" => {
                probe
                    .controller
                    .borrow()
                    .runtime
                    .lock()
                    .unwrap()
                    .running
                    .insert(id.clone(), live + 1);
            }
            _ => {}
        }
        let before = resource.read_with(cx, |r, _| r.runtime_generation());
        let jobs = probe.jobs.lock().unwrap().len();
        let outcome = if guard == "stale-timeout" {
            super::RuntimeStopOutcome::TimedOut {
                session_id: id.clone(),
                generation: live + 1,
            }
        } else {
            super::RuntimeStopOutcome::NotRunning {
                session_id: id.clone(),
            }
        };
        probe
            .controller
            .borrow_mut()
            .apply_stop_outcome(outcome, cx);
        assert_eq!(
            probe.controller.borrow().sessions[&id]
                .host
                .idle_release_generation,
            Some(live),
            "{guard}"
        );
        assert_eq!(
            resource.read_with(cx, |r, _| r.runtime_generation()),
            before,
            "{guard}"
        );
        assert_eq!(
            probe
                .controller
                .borrow()
                .pending_prompt(&id)
                .unwrap()
                .version,
            version,
            "{guard}"
        );
        assert_eq!(probe.jobs.lock().unwrap().len(), jobs, "{guard}");
    }
}

#[gpui_kit::test]
fn idle_stop_recovery_busy_ack_rechecks_absence_off_frame(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("idle-stop-busy");
    let live = reserve_idle_stop(&probe, cx, &id);
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .stop_outcome = Some(super::RuntimeStopOutcome::NotRunning {
        session_id: id.clone(),
    });
    run_jobs(&probe);
    let runtime = Arc::clone(&probe.controller.borrow().runtime);
    let mut guard = runtime.lock().unwrap();
    guard.running.remove(&id);
    guard.stop_outcome = None;
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_release_generation,
        Some(live)
    );
    assert_eq!(probe.jobs.lock().unwrap().len(), 1);
    drop(guard);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_release_generation,
        None
    );
}

#[gpui_kit::test]
fn idle_stop_recovery_failed_restart_restores_original_slot(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("idle-stop-fail");
    reserve_idle_stop(&probe, cx, &id);
    {
        let controller = probe.controller.borrow();
        let mut runtime = controller.runtime.lock().unwrap();
        runtime.running.remove(&id);
        runtime.start_error = Some("restart denied".into());
    }
    probe.controller.borrow_mut().apply_stop_outcome(
        super::RuntimeStopOutcome::NotRunning {
            session_id: id.clone(),
        },
        cx,
    );
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |r, _| r.drafts().prompt.clone()),
        "held"
    );
    assert!(probe.controller.borrow().pending_prompt(&id).is_none());
}

#[gpui_kit::test]
fn idle_stop_recovery_timeout_after_projected_exit_retries_exact_stop(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("timeout-projected");
    let live = reserve_idle_stop(&probe, cx, &id);
    probe
        .controller
        .borrow_mut()
        .route_event(super::exited(&id, live), cx);
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .stop_outcome = Some(super::RuntimeStopOutcome::TimedOut {
        session_id: id.clone(),
        generation: live,
    });
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        probe.jobs.lock().unwrap().len(),
        1,
        "the exact retirement still owns cleanup after projected exit"
    );
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .stop_outcome = None;
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
    assert_eq!(
        runtime.stop_calls,
        vec![(id.clone(), live), (id.clone(), live)]
    );
    assert_eq!(runtime.start_calls, 2);
    assert_eq!(
        runtime
            .commands
            .iter()
            .filter(|c| c["type"] == "prompt")
            .count(),
        1
    );
}

#[gpui_kit::test]
fn continue_prompt_waits_for_exact_idle_retirement(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("continue-idle");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    let live = generation(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "first", cx)
        .unwrap();
    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    probe.controller.borrow_mut().tick_idle(
        Instant::now() + Duration::from_secs(2),
        Duration::from_secs(1),
        cx,
    );
    resource.update(cx, |r, _| r.drafts_mut().prompt = "continue".into());
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "continue", cx),
        Err(CommandFeedback::Deferred)
    );
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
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
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 2);
    assert_eq!(
        runtime
            .commands
            .iter()
            .filter(|c| c["type"] == "prompt")
            .count(),
        2
    );
    assert_eq!(runtime.last_command()["message"], "continue");
    assert_eq!(
        resource_entity(&probe, &id).entity_id(),
        resource.entity_id()
    );
}

#[gpui_kit::test]
fn continue_prompt_retirement_keeps_latest_intent_and_waits_past_projected_exit(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("continue-latest");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    let live = generation(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .route_event(pi_event(&id, live, PiEvent::AgentSettled), cx);
    probe.controller.borrow_mut().tick_idle(
        Instant::now() + Duration::from_secs(2),
        Duration::ZERO,
        cx,
    );
    assert_eq!(
        probe.controller.borrow_mut().submit_prompt(&id, "old", cx),
        Err(CommandFeedback::Deferred)
    );
    let old = probe
        .controller
        .borrow()
        .pending_prompt(&id)
        .unwrap()
        .version;
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "latest", cx),
        Err(CommandFeedback::Deferred)
    );
    let latest = probe
        .controller
        .borrow()
        .pending_prompt(&id)
        .unwrap()
        .version;
    assert_ne!(old, latest);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "latest", cx),
        Err(CommandFeedback::Deferred)
    );
    assert_eq!(
        probe
            .controller
            .borrow()
            .pending_prompt(&id)
            .unwrap()
            .version,
        latest
    );
    resource.update(cx, |r, _| {
        r.drafts_mut().prompt = "later edit".into();
        r.drafts_mut().follow_up = "other slot".into();
    });
    probe
        .controller
        .borrow_mut()
        .route_event(super::exited(&id, live), cx);
    probe.controller.borrow_mut().apply_stop_outcome(
        super::RuntimeStopOutcome::Stopped {
            session_id: id.clone(),
            generation: live + 1,
            code: Some(0),
        },
        cx,
    );
    for _ in 0..10 {
        probe
            .controller
            .borrow_mut()
            .tick_startups(Instant::now(), cx);
    }
    assert_eq!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_release_generation,
        Some(live)
    );
    assert_eq!(
        probe
            .controller
            .borrow()
            .pending_prompt(&id)
            .unwrap()
            .version,
        latest
    );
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
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 2);
    let prompts: Vec<_> = runtime
        .commands
        .iter()
        .filter(|c| c["type"] == "prompt")
        .collect();
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0]["message"], "latest");
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "later edit"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
        "other slot"
    );
}

#[gpui_kit::test]
fn continue_prompt_close_during_retirement_cannot_restart_from_late_ack(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("continue-close");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .route_event(pi_event(&id, live, PiEvent::AgentSettled), cx);
    probe.controller.borrow_mut().tick_idle(
        Instant::now() + Duration::from_secs(2),
        Duration::ZERO,
        cx,
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "cancelled", cx),
        Err(CommandFeedback::Deferred)
    );
    probe
        .controller
        .borrow_mut()
        .request_close(&id, Instant::now(), cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "refused", cx),
        Err(CommandFeedback::Stopping)
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .route_event(super::exited(&id, live), cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert!(!probe.controller.borrow().is_open(&id));
    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert!(runtime.commands.iter().all(|c| c["type"] != "prompt"));
}

#[gpui_kit::test]
fn settled_runtime_releases_after_grace_but_retains_session_state(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    open(&probe, cx, "idle-release");
    let id = SessionId::new("idle-release");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "kept draft".to_owned();
    });
    let generation = generation(&probe, &id);
    push_event(&probe, pi_event(&id, generation, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    let since = Instant::now();
    probe.controller.borrow_mut().tick_idle(
        since + Duration::from_secs(2),
        Duration::from_secs(1),
        cx,
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert!(probe.controller.borrow().is_open(&id));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "kept draft"
    );
    assert_eq!(
        resource_entity(&probe, &id).entity_id(),
        resource.entity_id()
    );
}

#[gpui_kit::test]
fn settled_timer_waits_for_grace_and_new_work_cancels_it(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    open(&probe, cx, "work-cancels");
    let id = SessionId::new("work-cancels");
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    let first = probe.controller.borrow().sessions[&id]
        .host
        .idle_since
        .unwrap();
    probe.controller.borrow_mut().tick_idle(
        first + Duration::from_millis(999),
        Duration::from_secs(1),
        cx,
    );
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_release_generation
            .is_none()
    );

    push_event(&probe, pi_event(&id, live, PiEvent::AgentStart));
    drain_all(&probe, cx);
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_since
            .is_none()
    );
    probe.controller.borrow_mut().tick_idle(
        first + Duration::from_secs(10),
        Duration::from_secs(1),
        cx,
    );
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_release_generation
            .is_none()
    );
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Running
    );

    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    let second = probe.controller.borrow().sessions[&id]
        .host
        .idle_since
        .unwrap();
    assert!(second >= first);
    probe.controller.borrow_mut().tick_idle(
        second + Duration::from_secs(1),
        Duration::from_secs(1),
        cx,
    );
    assert_eq!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_release_generation,
        Some(live)
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
}

fn async_snapshot(runs: serde_json::Value, omitted: serde_json::Value) -> PiEvent {
    let snapshot = serde_json::from_value(json!({
        "kind":"pi-subagents.async-status-snapshot", "version":1, "generatedAt":1,
        "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,
            "maxStringLength":160,"maxSerializedBytes":32768},
        "omitted":omitted,"runs":runs
    }))
    .unwrap();
    PiEvent::Subagents(minipi_domain::session::subagents::SubagentEvent::Snapshot(
        Some(Box::new(snapshot)),
    ))
}

fn async_runs(runs: serde_json::Value) -> PiEvent {
    async_snapshot(
        runs,
        json!({"runs":0,"children":0,"byteLimitExceeded":false}),
    )
}

fn async_node(state: &str) -> serde_json::Value {
    json!({"id":"run","kind":"subagent","label":"worker","state":state,"children":[]})
}

fn assert_async_retains_parent(cx: &mut TestAppContext, node: serde_json::Value, late: bool) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("async-parent");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    let settled = pi_event(&id, live, PiEvent::AgentSettled);
    let snapshot = pi_event(&id, live, async_runs(json!([node])));
    if late {
        push_event(&probe, settled);
        drain_all(&probe, cx);
        assert!(
            probe.controller.borrow().sessions[&id]
                .host
                .idle_since
                .is_some()
        );
        push_event(&probe, snapshot);
    } else {
        push_event(&probe, snapshot);
        push_event(&probe, settled);
    }
    drain_all(&probe, cx);
    let resource = resource_entity(&probe, &id);
    assert!(
        resource.read_with(cx, |r, _| r.conversation().activities.is_empty()),
        "the status snapshot must protect its parent without ordinary activities"
    );
    assert!(
        !resource.read_with(cx, |r, _| r.has_active_work()),
        "snapshot-only work"
    );
    assert!(resource.read_with(cx, |r, _| r.has_retained_work()));
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_since
            .is_none()
    );
    for seconds in [5, 10, 30] {
        probe.controller.borrow_mut().tick_idle(
            Instant::now() + Duration::from_secs(seconds),
            Duration::from_secs(5),
            cx,
        );
        run_jobs(&probe);
        probe.controller.borrow_mut().receive_workers(cx);
        assert_eq!(
            resource.read_with(cx, |r, _| r.runtime_generation()),
            Some(live)
        );
        assert!(
            probe.controller.borrow().sessions[&id]
                .host
                .idle_release_generation
                .is_none()
        );
    }
    assert!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .stop_calls
            .is_empty()
    );
}

#[gpui_kit::test]
fn async_running_before_settlement_retains_parent(cx: &mut TestAppContext) {
    assert_async_retains_parent(cx, async_node("running"), false);
}

#[gpui_kit::test]
fn async_queued_before_settlement_retains_parent(cx: &mut TestAppContext) {
    assert_async_retains_parent(cx, async_node("queued"), false);
}

#[gpui_kit::test]
fn async_running_after_settlement_clears_timer(cx: &mut TestAppContext) {
    assert_async_retains_parent(cx, async_node("running"), true);
}

#[gpui_kit::test]
fn async_queued_after_settlement_clears_timer(cx: &mut TestAppContext) {
    assert_async_retains_parent(cx, async_node("queued"), true);
}

#[gpui_kit::test]
fn async_terminal_root_with_nested_work_retains_parent(cx: &mut TestAppContext) {
    let mut root = async_node("complete");
    root["kind"] = json!("workflow");
    let mut step = async_node("failed");
    step["kind"] = json!("step");
    step["children"] = json!([async_node("running")]);
    root["children"] = json!([step]);
    assert_async_retains_parent(cx, root, false);
}

#[gpui_kit::test]
fn two_sessions_have_independent_settlement_timers(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let a = SessionId::new("a");
    let b = SessionId::new("b");
    open(&probe, cx, "a");
    attach(&probe, cx, &a);
    open(&probe, cx, "b");
    attach(&probe, cx, &b);
    push_event(
        &probe,
        pi_event(&a, generation(&probe, &a), PiEvent::AgentSettled),
    );
    drain_all(&probe, cx);
    let a_since = probe.controller.borrow().sessions[&a]
        .host
        .idle_since
        .unwrap();
    probe.controller.borrow_mut().tick_idle(
        a_since + Duration::from_secs(1),
        Duration::from_secs(1),
        cx,
    );
    assert_eq!(
        probe.controller.borrow().sessions[&a]
            .host
            .idle_release_generation,
        Some(generation(&probe, &a))
    );
    assert!(
        probe.controller.borrow().sessions[&b]
            .host
            .idle_release_generation
            .is_none()
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource_entity(&probe, &a).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
    assert!(resource_entity(&probe, &b).read_with(cx, |resource, _| resource.has_runtime()));
    push_event(
        &probe,
        pi_event(&b, generation(&probe, &b), PiEvent::AgentSettled),
    );
    drain_all(&probe, cx);
    let b_since = probe.controller.borrow().sessions[&b]
        .host
        .idle_since
        .unwrap();
    probe.controller.borrow_mut().tick_idle(
        b_since + Duration::from_secs(1),
        Duration::from_secs(1),
        cx,
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource_entity(&probe, &b).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
}

#[gpui_kit::test]
fn queue_dialog_and_running_activity_prevent_idle_release(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let queued = SessionId::new("queued");
    let dialog = SessionId::new("dialog");
    let activity = SessionId::new("activity");
    for id in [&queued, &dialog, &activity] {
        open(&probe, cx, &id.0);
        attach(&probe, cx, id);
    }
    let now = Instant::now();
    let queued_generation = generation(&probe, &queued);
    push_event(
        &probe,
        pi_event(&queued, queued_generation, PiEvent::AgentSettled),
    );
    push_event(
        &probe,
        pi_event(
            &queued,
            queued_generation,
            PiEvent::QueueUpdate {
                steering: vec!["next prompt".into()],
                follow_up: vec![],
            },
        ),
    );
    let dialog_generation = generation(&probe, &dialog);
    push_event(
        &probe,
        pi_event(&dialog, dialog_generation, PiEvent::AgentSettled),
    );
    push_event(
        &probe,
        pi_event(
            &dialog,
            dialog_generation,
            PiEvent::ExtensionRequest(ExtensionRequest {
                id: "request".into(),
                method: ExtensionMethod::Confirm,
                title: None,
                message: None,
                options: Vec::new(),
                placeholder: None,
                prefill: None,
                timeout_ms: None,
                raw: json!({}),
            }),
        ),
    );
    let activity_generation = generation(&probe, &activity);
    push_event(
        &probe,
        pi_event(&activity, activity_generation, PiEvent::AgentSettled),
    );
    push_event(
        &probe,
        pi_event(
            &activity,
            activity_generation,
            PiEvent::ToolStart {
                tool_call_id: "tool".into(),
                tool_name: "bash".into(),
                args: json!({}),
            },
        ),
    );
    drain_all(&probe, cx);
    probe.controller.borrow_mut().tick_idle(
        now + Duration::from_secs(30),
        Duration::from_secs(1),
        cx,
    );
    for id in [&queued, &dialog, &activity] {
        assert!(resource_entity(&probe, id).read_with(cx, |resource, _| resource.has_runtime()));
        assert!(
            probe.controller.borrow().sessions[id]
                .host
                .idle_since
                .is_none()
        );
    }
    assert!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .stop_calls
            .is_empty()
    );
}

#[gpui_kit::test]
fn late_active_event_cannot_clear_an_idle_stop_reservation(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("late-active");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    let settled = probe.controller.borrow().sessions[&id]
        .host
        .idle_since
        .unwrap();
    probe.controller.borrow_mut().tick_idle(
        settled + Duration::from_secs(1),
        Duration::from_secs(1),
        cx,
    );
    push_event(&probe, pi_event(&id, live, PiEvent::AgentStart));
    drain_all(&probe, cx);
    assert_eq!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_release_generation,
        Some(live)
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .send(&id, json!({"type":"prompt","message":"no"})),
        Err(CommandFeedback::Stopping)
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert!(probe.controller.borrow().is_open(&id));
    assert!(!resource_entity(&probe, &id).read_with(cx, |resource, _| resource.has_runtime()));
}

#[gpui_kit::test]
fn idle_tick_expires_extension_deadline_without_releasing_live_work(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("expired-dialog");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    let now = Instant::now();
    resource.update(cx, |resource, _| {
        resource.conversation_mut().pending_extension_request = Some(ExtensionRequest {
            id: "expired".into(),
            method: ExtensionMethod::Confirm,
            title: None,
            message: None,
            options: Vec::new(),
            placeholder: None,
            prefill: None,
            timeout_ms: None,
            raw: json!({}),
        });
        resource.conversation_mut().pending_extension_deadline = Some(now);
        resource.conversation_mut().phase = ConversationPhase::WaitingForInput;
        resource.set_runtime_state(RuntimeState::WaitingForInput);
    });
    probe
        .controller
        .borrow_mut()
        .tick_idle(now, Duration::ZERO, cx);
    assert!(resource.read_with(cx, |resource, _| {
        resource.conversation().pending_extension_request.is_none()
    }));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Running
    );
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_since
            .is_none()
    );
    assert!(resource.read_with(cx, |resource, _| resource.has_runtime()));
    assert!(
        diagnostics(&resource, cx)
            .iter()
            .any(|message| message.contains("expired"))
    );
}

#[gpui_kit::test]
fn idle_tick_defers_busy_runtime_lock_and_retries_without_losing_timer(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    open(&probe, cx, "busy-idle");
    let id = SessionId::new("busy-idle");
    attach(&probe, cx, &id);
    let generation = generation(&probe, &id);
    push_event(&probe, pi_event(&id, generation, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    let now = Instant::now() + Duration::from_secs(2);
    let runtime = Arc::clone(&probe.controller.borrow().runtime);
    let guard = runtime.lock().expect("runtime lock");
    probe
        .controller
        .borrow_mut()
        .tick_idle(now, Duration::from_secs(1), cx);
    let pending = probe.jobs.lock().unwrap().len();
    drop(guard);
    probe
        .controller
        .borrow_mut()
        .tick_idle(now, Duration::from_secs(1), cx);
    assert_eq!(probe.jobs.lock().unwrap().len(), pending + 1);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
}

#[cfg(unix)]
mod persistent_maintenance {
    use super::{Duration, Instant, PiEvent, SessionId, TestAppContext, json, pi_event};
    use crate::pi::runtime::{RuntimeStatus, RuntimeSupervisor};
    use crate::ui::app::AppView;
    use crate::ui::sessions::controller::{CommandFeedback, SessionController};
    use minipi_backend::app::{AppServices, StartupConfig};
    use minipi_domain::session::subagents::{SubagentEvent, SubagentSnapshot};
    use std::cell::RefCell;
    use std::os::unix::fs::PermissionsExt as _;
    use std::rc::Rc;

    fn snapshot(state: &str, nested: bool) -> PiEvent {
        let child = json!({"id":"child","kind":"step","label":"worker",
            "state":state,"activity":{"state":"needs_attention"},"children":[]});
        let runs = if nested {
            json!([{"id":"root","kind":"workflow","label":"workflow",
                "state":"complete","children":[child]}])
        } else {
            json!([child])
        };
        let snapshot: SubagentSnapshot = serde_json::from_value(json!({
            "kind":"pi-subagents.async-status-snapshot","version":1,"generatedAt":1,
            "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,
                "maxStringLength":160,"maxSerializedBytes":32768},
            "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},"runs":runs
        }))
        .unwrap();
        PiEvent::Subagents(SubagentEvent::Snapshot(Some(Box::new(snapshot))))
    }

    fn check_maintenance(cx: &mut TestAppContext, events: Vec<PiEvent>) {
        crate::ui::test_support::app::init_themed_app(cx);
        let directory = tempfile::tempdir().unwrap();
        let script = directory.path().join("resident-pi.sh");
        std::fs::write(
            &script,
            r#"#!/bin/sh
dir=$(dirname "$0")
printf '%s\n' "$$" >> "$dir/starts"
while IFS= read -r line; do
    printf '%s\n' "$line" >> "$dir/commands"
done
printf exited > "$dir/exited"
"#,
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let services = AppServices::from_config(StartupConfig {
            metadata_path: directory.path().join("metadata.json"),
            session_root_override: Some(directory.path().join("sessions")),
        });
        let (view, cx) = cx.add_window_view(move |window, cx| {
            let mut view = AppView::test_with_services(window, cx, services);
            view.saved.startup_metadata_request = None;
            view
        });
        let controller = Rc::new(RefCell::new(SessionController::new(
            RuntimeSupervisor::new(script),
            directory.path().join("sessions"),
        )));
        let id = SessionId::new("resident");
        view.update_in(cx, |view, window, cx| {
            view.session_ui.sessions = Some(controller.clone());
            let mut summary = crate::ui::test_support::pi::session_summary(&id.0);
            summary.workspace_root = directory.path().to_path_buf();
            controller.borrow_mut().open_retained(summary, window, cx);
            controller.borrow_mut().ensure_runtime(&id, cx).unwrap();
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        let resource = controller.borrow().resource(&id).unwrap().clone();
        while resource
            .read_with(cx, |r, _| r.runtime_generation())
            .is_none()
        {
            assert!(Instant::now() < deadline, "runtime did not attach");
            view.update_in(cx, |view, window, cx| {
                view.poll_updates(window, cx);
            });
            std::thread::yield_now();
        }
        let live = resource
            .read_with(cx, |r, _| r.runtime_generation())
            .unwrap();
        for event in events {
            view.update(cx, |_, cx| {
                controller
                    .borrow_mut()
                    .route_event(pi_event(&id, live, event), cx);
                controller
                    .borrow_mut()
                    .route_event(pi_event(&id, live, PiEvent::AgentSettled), cx);
            });
            assert!(!resource.read_with(cx, |r, _| r.has_active_work()));
            // Age an actually applied settlement, keeping every other deadline real.
            for quiet in [60, 3600, 86400] {
                controller
                    .borrow_mut()
                    .sessions
                    .get_mut(&id)
                    .unwrap()
                    .host
                    .idle_since = Some(Instant::now() - Duration::from_secs(quiet));
                for _ in 0..4 {
                    view.update_in(cx, |view, window, cx| {
                        view.poll_updates(window, cx);
                    });
                    assert_eq!(
                        controller.borrow().sessions[&id]
                            .host
                            .idle_release_generation,
                        None,
                        "maintenance retired a healthy runtime after {quiet}s"
                    );
                    assert_eq!(
                        resource.read_with(cx, |r, _| r.runtime_generation()),
                        Some(live)
                    );
                }
            }
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let result = view.update(cx, |_, cx| {
                controller.borrow_mut().submit_prompt(&id, "continue", cx)
            });
            match result {
                Ok(_) | Err(CommandFeedback::Deferred) => break,
                Err(CommandFeedback::Busy) => {
                    assert!(Instant::now() < deadline, "runtime remained busy");
                    view.update_in(cx, |view, window, cx| {
                        view.poll_updates(window, cx);
                    });
                    std::thread::yield_now();
                }
                Err(error) => panic!("later prompt failed: {error:?}"),
            }
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let commands =
                std::fs::read_to_string(directory.path().join("commands")).unwrap_or_default();
            let prompts: Vec<serde_json::Value> = commands
                .lines()
                .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
                .filter(|command| command["type"] == "prompt")
                .collect();
            if !prompts.is_empty() {
                assert_eq!(prompts.len(), 1);
                assert_eq!(prompts[0]["message"], "continue");
                break;
            }
            assert!(
                Instant::now() < deadline,
                "fake Pi did not receive the prompt"
            );
            view.update_in(cx, |view, window, cx| {
                view.poll_updates(window, cx);
            });
            std::thread::yield_now();
        }
        assert_eq!(
            resource.read_with(cx, |r, _| r.runtime_generation()),
            Some(live)
        );
        assert_eq!(
            std::fs::read_to_string(directory.path().join("starts"))
                .unwrap()
                .lines()
                .count(),
            1
        );
        view.update(cx, |view, cx| {
            controller
                .borrow_mut()
                .route_event(pi_event(&id, live, PiEvent::AgentSettled), cx);
            view.request_session_close(&id, cx);
        });
        assert!(matches!(resource.read_with(cx, |r, _| r.close_phase()),
            super::super::ClosePhase::Stopping { generation, .. } if generation == live));
        let deadline = Instant::now() + Duration::from_secs(5);
        while controller.borrow().is_open(&id) {
            assert!(
                Instant::now() < deadline,
                "explicit close did not release the runtime"
            );
            view.update_in(cx, |view, window, cx| {
                view.poll_updates(window, cx);
            });
            std::thread::yield_now();
        }
        assert_eq!(
            controller.borrow().runtime.lock().unwrap().status(&id),
            RuntimeStatus::NotRunning
        );
        assert_eq!(
            std::fs::read(directory.path().join("exited")).unwrap(),
            b"exited"
        );
    }

    #[gpui_kit::test]
    fn maintenance_keeps_settled_runtime_until_user_close(cx: &mut TestAppContext) {
        check_maintenance(cx, vec![PiEvent::AgentSettled]);
    }

    #[gpui_kit::test]
    fn maintenance_keeps_provider_error_runtime_until_user_close(cx: &mut TestAppContext) {
        check_maintenance(
            cx,
            vec![PiEvent::MessageEnd {
                message: crate::pi::protocol::normalize_message(json!({"role":"assistant",
                "content":[],"stopReason":"error","errorMessage":"Upstream HTTP/2 stream failed"})),
            }],
        );
    }

    #[gpui_kit::test]
    fn maintenance_keeps_runtime_independent_of_subagent_status(cx: &mut TestAppContext) {
        let mut events = vec![
            snapshot("running", false),
            snapshot("queued", false),
            snapshot("running", true),
        ];
        for state in [
            "complete", "failed", "partial", "paused", "stopped", "rejected",
        ] {
            events.push(snapshot(state, false));
        }
        if let PiEvent::Subagents(SubagentEvent::Snapshot(Some(mut empty))) =
            snapshot("complete", false)
        {
            empty.runs.clear();
            events.push(PiEvent::Subagents(SubagentEvent::Snapshot(Some(
                empty.clone(),
            ))));
            for (runs, children, bytes) in [(1, 0, false), (0, 1, false), (0, 0, true)] {
                empty.omitted.runs = runs;
                empty.omitted.children = children;
                empty.omitted.byte_limit_exceeded = bytes;
                events.push(PiEvent::Subagents(SubagentEvent::Snapshot(Some(
                    empty.clone(),
                ))));
            }
        }
        events.push(PiEvent::Subagents(SubagentEvent::Snapshot(None)));
        events.push(PiEvent::Subagents(SubagentEvent::Malformed {
            widget_key: "subagent-async".into(),
            message: "malformed snapshot".into(),
        }));
        check_maintenance(cx, events);
    }
}

fn native_liveness(id: &SessionId, active: bool, registered: bool) -> PiEvent {
    let raw = json!({"type":"extension_ui_request","method":"setStatus",
        "statusKey":"minipi-session-liveness",
        "statusText":json!({"kind":"minipi.session-liveness","version":1,
            "sessionId":id.0,"active":active,"subagentsRegistered":registered}).to_string()});
    let super::DecodedRecord::Event(event) = crate::pi::protocol::decode_record(raw) else {
        panic!("expected typed liveness observation")
    };
    *event
}

#[gpui_kit::test]
fn native_quiescence_cannot_replace_the_parents_original_settlement(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("quiet-native-parent");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |r, _| r.set_runtime_state(RuntimeState::Idle));
    assert!(resource.read_with(cx, |r, _| r.conversation().is_idle()));
    push_event(
        &probe,
        pi_event(&id, live, native_liveness(&id, false, true)),
    );
    drain_all(&probe, cx);
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_since
            .is_none(),
        "provider quiescence cannot manufacture a parent agent_settled event"
    );
}

#[gpui_kit::test]
fn native_notification_and_wake_ownership_survives_parent_settlement(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("native-parent");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    push_event(
        &probe,
        pi_event(&id, live, native_liveness(&id, true, true)),
    );
    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    let resource = resource_entity(&probe, &id);
    assert!(resource.read_with(cx, |r, _| r.conversation().activities.is_empty()));
    for seconds in [5, 10, 30] {
        probe.controller.borrow_mut().tick_idle(
            Instant::now() + Duration::from_secs(seconds),
            Duration::ZERO,
            cx,
        );
        run_jobs(&probe);
        probe.controller.borrow_mut().receive_workers(cx);
        assert_eq!(
            resource.read_with(cx, |r, _| r.runtime_generation()),
            Some(live)
        );
        assert!(
            probe
                .controller
                .borrow()
                .runtime
                .lock()
                .unwrap()
                .stop_calls
                .is_empty()
        );
    }
    push_event(
        &probe,
        pi_event(&id, live - 1, native_liveness(&id, false, true)),
    );
    push_event(
        &probe,
        pi_event(
            &id,
            live,
            native_liveness(&SessionId::new("foreign"), false, true),
        ),
    );
    drain_all(&probe, cx);
    assert!(resource.read_with(cx, |r, _| r.conversation().session_liveness.unwrap().active));
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_since
            .is_none()
    );
    push_event(
        &probe,
        pi_event(&id, live, native_liveness(&id, false, true)),
    );
    drain_all(&probe, cx);
    let since = probe.controller.borrow().sessions[&id]
        .host
        .idle_since
        .unwrap();
    probe
        .controller
        .borrow_mut()
        .tick_idle(since, Duration::from_secs(5), cx);
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_release_generation
            .is_none()
    );
    probe.controller.borrow_mut().tick_idle(
        since + Duration::from_secs(5),
        Duration::from_secs(5),
        cx,
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(resource.read_with(cx, |r, _| r.runtime_generation()), None);
    assert_eq!(
        probe.controller.borrow().runtime.lock().unwrap().stop_calls,
        [(id, live)]
    );
}

#[gpui_kit::test]
fn async_snapshot_work_keeps_a_settled_ui_parent_runtime_alive(cx: &mut TestAppContext) {
    use minipi_domain::session::subagents::{SubagentEvent, SubagentSnapshot};

    for state in ["queued", "running"] {
        for nested in [false, true] {
            let (probe, cx) = probe(cx);
            let id = SessionId::new("async-parent");
            open(&probe, cx, &id.0);
            attach(&probe, cx, &id);
            let live = generation(&probe, &id);
            let resource = resource_entity(&probe, &id);
            resource.update(cx, |r, _| r.drafts_mut().prompt = "later edit".into());
            probe
                .controller
                .borrow_mut()
                .route_event(pi_event(&id, live, PiEvent::AgentSettled), cx);
            let child = json!({"id":"child", "kind":"subagent", "label":"child",
                "state":state, "children":[]});
            let node = if nested {
                json!({"id":"workflow", "kind":"workflow", "label":"workflow",
                    "state":"complete", "children":[child]})
            } else {
                child
            };
            let observation: SubagentSnapshot = serde_json::from_value(json!({
                "kind":"pi-subagents.async-status-snapshot", "version":1, "generatedAt":1,
                "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,
                    "maxStringLength":160,"maxSerializedBytes":32768},
                "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},
                "runs":[node]
            }))
            .unwrap();
            probe.controller.borrow_mut().route_event(
                pi_event(
                    &id,
                    live,
                    PiEvent::Subagents(SubagentEvent::Snapshot(Some(Box::new(observation)))),
                ),
                cx,
            );
            assert!(resource.read_with(cx, |r, _| r.conversation().activities.is_empty()));
            for seconds in [5, 10, 30] {
                probe.controller.borrow_mut().tick_idle(
                    Instant::now() + Duration::from_secs(seconds),
                    Duration::ZERO,
                    cx,
                );
                run_jobs(&probe);
                probe.controller.borrow_mut().receive_workers(cx);
                assert_eq!(
                    resource.read_with(cx, |r, _| r.runtime_generation()),
                    Some(live)
                );
                assert!(
                    probe
                        .controller
                        .borrow()
                        .runtime
                        .lock()
                        .unwrap()
                        .stop_calls
                        .is_empty()
                );
                assert_eq!(
                    probe.controller.borrow().sessions[&id]
                        .host
                        .idle_release_generation,
                    None
                );
            }
            assert_eq!(
                resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
                "later edit"
            );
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
            assert_eq!(
                resource.update(cx, |r, _| r.request_close(Instant::now())),
                super::CloseRequest::AwaitDecision
            );
            assert!(resource.update(cx, |r, _| r.cancel_close()));
            probe.controller.borrow_mut().route_event(
                pi_event(&id, live, PiEvent::Subagents(SubagentEvent::Snapshot(None))),
                cx,
            );
            probe
                .controller
                .borrow_mut()
                .route_event(pi_event(&id, live, PiEvent::AgentSettled), cx);
            probe.controller.borrow_mut().tick_idle(
                Instant::now() + Duration::from_secs(5),
                Duration::ZERO,
                cx,
            );
            run_jobs(&probe);
            probe.controller.borrow_mut().receive_workers(cx);
            assert_eq!(resource.read_with(cx, |r, _| r.runtime_generation()), None);
            assert_eq!(
                probe.controller.borrow().runtime.lock().unwrap().stop_calls,
                [(id.clone(), live)]
            );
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
    }
}
