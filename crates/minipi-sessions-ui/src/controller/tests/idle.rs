use super::{
    CloseRequest, CommandFeedback, ConversationPhase, Duration, ExtensionMethod, ExtensionRequest,
    Instant, PiEvent, RuntimeState, SessionId, TestAppContext, WorkerCell, attach, diagnostics,
    drain_all, generation, json, open, pi_event, probe_with_lifetime, push_event, resource_entity,
    run_jobs,
};

/// Backend-owned idle grace these cases drive.
///
/// Settlement, the grace deadline and the exact-stop reservation all live in
/// `minipi_backend::backend::idle` and use real time, so the fixture supplies a
/// millisecond policy instead of a wall-clock wait.
fn idle_probe(cx: &mut TestAppContext) -> (super::Probe, &mut gpui_kit::VisualTestContext) {
    probe_with_lifetime(
        cx,
        minipi_api::LocalLifetimePolicy {
            idle_grace: Duration::from_millis(2),
            ..minipi_api::LocalLifetimePolicy::desktop()
        },
    )
}

fn job_count(probe: &super::Probe) -> usize {
    probe.owner.jobs.lock().expect("worker job queue").len()
}

/// One bounded Backend step without executing queued worker jobs, so a case can
/// plant an exact stop outcome before the stop worker runs.
fn pump_without_jobs(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext) {
    probe.owner.worker.borrow_mut().pump();
    probe.controller.borrow_mut().adopt(cx);
}

/// Elapses the real grace and lets the Backend reserve the exact idle stop; the
/// queued stop worker is the reservation.
fn schedule_idle_stop(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext) -> usize {
    let before = job_count(probe);
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(2));
        pump_without_jobs(probe, cx);
        if job_count(probe) > before {
            return job_count(probe);
        }
    }
    panic!("the Backend never scheduled the exact idle stop");
}

/// Runs the reserved exact stop and its acknowledgement until the Backend has
/// detached the generation; bounded so a missing release fails fast.
fn finish_idle_stop(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext, id: &SessionId) {
    for _ in 0..8 {
        probe.controller.borrow_mut().advance(cx);
        if !resource_entity(probe, id).read_with(cx, |resource, _| resource.has_runtime()) {
            return;
        }
    }
    panic!("the reserved idle stop never detached the generation");
}

/// Elapses the grace several times over. A session that still owns retained work
/// must not reserve any exact stop inside that window.
fn elapse_grace_without_stop(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext) {
    for _ in 0..4 {
        std::thread::sleep(Duration::from_millis(3));
        probe.controller.borrow_mut().advance(cx);
    }
}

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
    schedule_idle_stop(probe, cx);
    assert_eq!(
        probe.controller.borrow_mut().submit_prompt(id, "held", cx),
        Err(CommandFeedback::Deferred)
    );
    resource_entity(probe, id).update(cx, |r, _| r.drafts_mut().prompt.clear());
    live
}

#[gpui_kit::test]
#[ignore = "B5: idle NotRunning repair moved to minipi_backend::backend::idle; see backend::idle::tests::repair_actual_not_running_at_due_preserves_origin_and_authority; authority-owner port required"]
fn idle_stop_recovery_not_running_ack_delivers_retained_prompt(cx: &mut TestAppContext) {
    for projected in [false, true] {
        let (probe, cx) = idle_probe(cx);
        let id = SessionId::new("not-running-ack");
        let live = reserve_idle_stop(&probe, cx, &id);
        let resource = resource_entity(&probe, &id);
        resource.update(cx, |r, _| {
            if projected {
                r.drafts_mut().prompt = "later edit".into();
            }
            r.drafts_mut().follow_up = "other slot".into();
        });
        probe.owner.runtime.lock().unwrap().stop_outcome =
            Some(super::RuntimeStopOutcome::NotRunning {
                session_id: id.clone(),
            });
        run_jobs(&probe);
        {
            let mut runtime = probe.owner.runtime.lock().unwrap();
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
        probe
            .controller
            .borrow_mut()
            .tick_startups(Instant::now(), cx);
        run_jobs(&probe);
        probe.controller.borrow_mut().receive_workers(cx);
        let runtime = probe.owner.runtime.lock().unwrap();
        assert_eq!(runtime.start_calls, 2);
        let prompts: Vec<_> = runtime
            .commands
            .iter()
            .filter(|c| c["type"] == "prompt")
            .collect();
        assert_eq!(prompts.len(), 1);
        assert_eq!(prompts[0]["message"], "held");
        drop(runtime);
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
#[ignore = "B5: idle release guards moved to minipi_backend::backend::idle and sessions::service::apply_stop_outcome (host quarantine, workspace-switch, idle_release_generation are private); authority-owner port required"]
fn idle_stop_recovery_not_running_respects_owner_guards(cx: &mut TestAppContext) {
    // The quarantine, workspace-switch and attached-resource-replacement guards
    // belong to the Backend's own idle admission; only the guards a client can
    // still express are driven here.
    for guard in ["close", "transport-replacement", "live", "stale-timeout"] {
        let (probe, cx) = idle_probe(cx);
        let id = SessionId::new("idle-stop-guard");
        let live = reserve_idle_stop(&probe, cx, &id);
        let resource = resource_entity(&probe, &id);
        if guard != "live" {
            probe.owner.runtime.lock().unwrap().running.remove(&id);
        }
        match guard {
            "close" => {
                probe
                    .controller
                    .borrow_mut()
                    .request_close(&id, Instant::now(), cx);
            }
            "transport-replacement" => {
                probe
                    .owner
                    .runtime
                    .lock()
                    .unwrap()
                    .running
                    .insert(id.clone(), live + 1);
            }
            _ => {}
        }
        let before = resource.read_with(cx, |r, _| r.runtime_generation());
        let jobs = job_count(&probe);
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
        probe.owner.runtime.lock().unwrap().stop_outcome = Some(outcome);
        run_jobs(&probe);
        probe.owner.runtime.lock().unwrap().stop_outcome = None;
        probe.controller.borrow_mut().receive_workers(cx);
        assert_eq!(
            resource.read_with(cx, |r, _| r.runtime_generation()),
            before,
            "{guard}"
        );
        assert_eq!(job_count(&probe), jobs, "{guard}");
    }
}

#[gpui_kit::test]
#[ignore = "B5: the off-frame absence re-check lived in the UI controller; its owner is minipi_backend::backend::idle (idle_release_generation/jobs bookkeeping); authority-owner port required"]
fn idle_stop_recovery_busy_ack_rechecks_absence_off_frame(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("idle-stop-busy");
    let live = reserve_idle_stop(&probe, cx, &id);
    probe.owner.runtime.lock().unwrap().stop_outcome =
        Some(super::RuntimeStopOutcome::NotRunning {
            session_id: id.clone(),
        });
    run_jobs(&probe);
    let runtime = std::sync::Arc::clone(&probe.owner.runtime);
    let mut guard = runtime.lock().unwrap();
    guard.running.remove(&id);
    guard.stop_outcome = None;
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(job_count(&probe), 1);
    drop(guard);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert!(resource_entity(&probe, &id).read_with(cx, |r, _| r.has_runtime()));
    assert_eq!(live, generation(&probe, &id));
}

#[gpui_kit::test]
#[ignore = "B5: the failed-restart slot restoration is owned by minipi_backend::backend::prompt (PromptFailure + reject_prompt); it depends on the removed idle NotRunning repair; authority-owner port required"]
fn idle_stop_recovery_failed_restart_restores_original_slot(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("idle-stop-fail");
    reserve_idle_stop(&probe, cx, &id);
    {
        let mut runtime = probe.owner.runtime.lock().unwrap();
        runtime.running.remove(&id);
        runtime.start_error = Some("restart denied".into());
    }
    probe.owner.runtime.lock().unwrap().stop_outcome =
        Some(super::RuntimeStopOutcome::NotRunning {
            session_id: id.clone(),
        });
    run_jobs(&probe);
    probe.owner.runtime.lock().unwrap().stop_outcome = None;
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
    assert!(
        probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .all(|c| c["type"] != "prompt"),
        "a failed restart never replays the retained prompt"
    );
}

#[gpui_kit::test]
#[ignore = "B5: a timed-out exact stop is no longer retried; that authority moved to minipi_backend::backend::idle; see backend::idle::tests::foreign_undrained_and_timed_out_real_stop_results_never_detach_or_retry; authority-owner port required"]
fn idle_stop_recovery_timeout_after_projected_exit_retries_exact_stop(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("timeout-projected");
    let live = reserve_idle_stop(&probe, cx, &id);
    probe
        .controller
        .borrow_mut()
        .route_event(super::exited(&id, live), cx);
    probe.owner.runtime.lock().unwrap().stop_outcome = Some(super::RuntimeStopOutcome::TimedOut {
        session_id: id.clone(),
        generation: live,
    });
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        job_count(&probe),
        1,
        "the exact retirement still owns cleanup after projected exit"
    );
    probe.owner.runtime.lock().unwrap().stop_outcome = None;
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    let runtime = probe.owner.runtime.lock().unwrap();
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
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("continue-idle");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    let live = generation(&probe, &id);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "first", cx),
        Err(CommandFeedback::Deferred)
    );
    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    schedule_idle_stop(&probe, cx);
    resource.update(cx, |r, _| r.drafts_mut().prompt = "continue".into());
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "continue", cx),
        Err(CommandFeedback::Deferred)
    );
    // The reserved retirement still owns the identity: no second start yet.
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
    finish_idle_stop(&probe, cx, &id);
    for _ in 0..4 {
        probe.controller.borrow_mut().advance(cx);
    }
    let runtime = probe.owner.runtime.lock().unwrap();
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
    drop(runtime);
    assert_eq!(
        resource_entity(&probe, &id).entity_id(),
        resource.entity_id()
    );
}

#[gpui_kit::test]
#[ignore = "B5: retained prompt intent versions moved to minipi_backend::sessions::runtime::host PromptReceipt.version; no UI-observable intent identity remains; authority-owner port required"]
fn continue_prompt_retirement_keeps_latest_intent_and_waits_past_projected_exit(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("continue-latest");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    let live = generation(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .route_event(pi_event(&id, live, PiEvent::AgentSettled), cx);
    schedule_idle_stop(&probe, cx);
    assert_eq!(
        probe.controller.borrow_mut().submit_prompt(&id, "old", cx),
        Err(CommandFeedback::Deferred)
    );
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
            .borrow_mut()
            .submit_prompt(&id, "latest", cx),
        Err(CommandFeedback::Deferred)
    );
    resource.update(cx, |r, _| {
        r.drafts_mut().prompt = "later edit".into();
        r.drafts_mut().follow_up = "other slot".into();
    });
    probe
        .controller
        .borrow_mut()
        .route_event(super::exited(&id, live), cx);
    probe.owner.runtime.lock().unwrap().stop_outcome = Some(super::RuntimeStopOutcome::Stopped {
        session_id: id.clone(),
        generation: live + 1,
        code: Some(0),
    });
    for _ in 0..10 {
        probe
            .controller
            .borrow_mut()
            .tick_startups(Instant::now(), cx);
    }
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 2);
    let prompts: Vec<_> = runtime
        .commands
        .iter()
        .filter(|c| c["type"] == "prompt")
        .collect();
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0]["message"], "latest");
    drop(runtime);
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
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("continue-close");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .route_event(pi_event(&id, live, PiEvent::AgentSettled), cx);
    schedule_idle_stop(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "cancelled", cx),
        Err(CommandFeedback::Deferred)
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .request_close(&id, Instant::now(), cx),
        Some(CloseRequest::ReleaseRuntime { generation: live })
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "refused", cx),
        Err(CommandFeedback::Stopping)
    );
    probe
        .controller
        .borrow_mut()
        .route_event(super::exited(&id, live), cx);
    for _ in 0..8 {
        probe.controller.borrow_mut().advance(cx);
        if !probe.controller.borrow().is_open(&id) {
            break;
        }
    }
    assert!(
        !probe.controller.borrow().is_open(&id),
        "the close intent completed"
    );
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert!(runtime.commands.iter().all(|c| c["type"] != "prompt"));
}

#[gpui_kit::test]
fn settled_runtime_releases_after_grace_but_retains_session_state(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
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
    schedule_idle_stop(&probe, cx);
    finish_idle_stop(&probe, cx, &id);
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
    // A wider grace, so the boundary itself is observable: nothing releases
    // before it elapses, and a cancelled settlement releases nothing after it.
    let (probe, cx) = probe_with_lifetime(
        cx,
        minipi_api::LocalLifetimePolicy {
            idle_grace: Duration::from_millis(50),
            ..minipi_api::LocalLifetimePolicy::desktop()
        },
    );
    open(&probe, cx, "work-cancels");
    let id = SessionId::new("work-cancels");
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    assert!(
        probe.owner.runtime.lock().unwrap().stop_calls.is_empty(),
        "a settlement alone releases nothing inside the grace"
    );
    push_event(&probe, pi_event(&id, live, PiEvent::AgentStart));
    drain_all(&probe, cx);
    std::thread::sleep(Duration::from_millis(60));
    probe.controller.borrow_mut().advance(cx);
    assert!(
        probe.owner.runtime.lock().unwrap().stop_calls.is_empty(),
        "new work cancels the settlement timer"
    );
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Running
    );

    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    std::thread::sleep(Duration::from_millis(60));
    probe.controller.borrow_mut().advance(cx);
    assert_eq!(
        probe.owner.runtime.lock().unwrap().stop_calls,
        [(id.clone(), live)],
        "a fresh settlement releases after the grace"
    );
    finish_idle_stop(&probe, cx, &id);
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
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("async-parent");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    let settled = pi_event(&id, live, PiEvent::AgentSettled);
    let snapshot = pi_event(&id, live, async_runs(json!([node])));
    if late {
        push_event(&probe, settled);
        drain_all(&probe, cx);
        push_event(&probe, snapshot);
    } else {
        push_event(&probe, snapshot);
        push_event(&probe, settled);
    }
    drain_all(&probe, cx);
    let resource = resource_entity(&probe, &id);
    assert!(
        resource.read_with(cx, |r, _| r.conversation().unwrap().activities.is_empty()),
        "the status snapshot must protect its parent without ordinary activities"
    );
    assert!(
        !resource.read_with(cx, |r, _| r.has_active_work()),
        "snapshot-only work"
    );
    assert!(resource.read_with(cx, |r, _| r.has_retained_work()));
    elapse_grace_without_stop(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_generation()),
        Some(live)
    );
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
    assert_eq!(job_count(&probe), 0);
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
    let (probe, cx) = idle_probe(cx);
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
    let a_generation = generation(&probe, &a);
    let b_generation = generation(&probe, &b);
    schedule_idle_stop(&probe, cx);
    finish_idle_stop(&probe, cx, &a);
    assert_eq!(
        resource_entity(&probe, &a).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
    assert!(resource_entity(&probe, &b).read_with(cx, |resource, _| resource.has_runtime()));
    assert_eq!(
        probe.owner.runtime.lock().unwrap().stop_calls,
        [(a.clone(), a_generation)],
        "only the settled session was released"
    );
    push_event(
        &probe,
        pi_event(&b, generation(&probe, &b), PiEvent::AgentSettled),
    );
    drain_all(&probe, cx);
    schedule_idle_stop(&probe, cx);
    finish_idle_stop(&probe, cx, &b);
    assert_eq!(
        resource_entity(&probe, &b).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
    assert_eq!(
        probe.owner.runtime.lock().unwrap().stop_calls,
        [(a, a_generation), (b, b_generation)]
    );
}

#[gpui_kit::test]
fn queue_dialog_and_running_activity_prevent_idle_release(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let queued = SessionId::new("queued");
    let dialog = SessionId::new("dialog");
    let activity = SessionId::new("activity");
    for id in [&queued, &dialog, &activity] {
        open(&probe, cx, &id.0);
        attach(&probe, cx, id);
    }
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
    elapse_grace_without_stop(&probe, cx);
    for id in [&queued, &dialog, &activity] {
        assert!(resource_entity(&probe, id).read_with(cx, |resource, _| resource.has_runtime()));
    }
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
}

#[gpui_kit::test]
#[ignore = "B5: idle reservation holds are owned by minipi_backend::backend::idle; see backend::idle::tests::late_applied_activity_cannot_reopen_admission_after_idle_reservation; a prompt is no longer refused synchronously by the UI; authority-owner port required"]
fn late_active_event_cannot_clear_an_idle_stop_reservation(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("late-active");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    schedule_idle_stop(&probe, cx);
    push_event(&probe, pi_event(&id, live, PiEvent::AgentStart));
    drain_all(&probe, cx);
    finish_idle_stop(&probe, cx, &id);
    assert!(probe.controller.borrow().is_open(&id));
    assert!(!resource_entity(&probe, &id).read_with(cx, |resource, _| resource.has_runtime()));
    assert_eq!(probe.owner.runtime.lock().unwrap().stop_calls, [(id, live)]);
}

#[gpui_kit::test]
#[ignore = "B5: extension deadline expiry now happens at response time in minipi_backend::backend::extension (DeadlineExceeded); no periodic sweeper owner"]
fn idle_tick_expires_extension_deadline_without_releasing_live_work(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("expired-dialog");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    let live = generation(&probe, &id);
    let now = Instant::now();
    // A dialog that is already due enters through the real event producer.
    push_event(
        &probe,
        pi_event(
            &id,
            live,
            PiEvent::ExtensionRequest(ExtensionRequest {
                id: "expired".into(),
                method: ExtensionMethod::Confirm,
                title: None,
                message: None,
                options: Vec::new(),
                placeholder: None,
                prefill: None,
                timeout_ms: Some(0),
                raw: json!({}),
            }),
        ),
    );
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource
            .conversation()
            .unwrap()
            .phase
            .clone()),
        ConversationPhase::WaitingForInput
    );
    probe
        .controller
        .borrow_mut()
        .tick_idle(now, Duration::ZERO, cx);
    assert!(resource.read_with(cx, |resource, _| {
        resource
            .conversation()
            .unwrap()
            .pending_extension_request
            .is_none()
    }));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Running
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
    let (probe, cx) = idle_probe(cx);
    open(&probe, cx, "busy-idle");
    let id = SessionId::new("busy-idle");
    attach(&probe, cx, &id);
    let generation = generation(&probe, &id);
    push_event(&probe, pi_event(&id, generation, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    // The shared runtime mutex is the Backend's own contention point: while it
    // is held no exact stop can be scheduled and the settlement is retained.
    let runtime = std::sync::Arc::clone(&probe.owner.runtime);
    let guard = runtime.lock().expect("runtime lock");
    std::thread::sleep(Duration::from_millis(6));
    pump_without_jobs(&probe, cx);
    let pending = job_count(&probe);
    assert_eq!(pending, 0, "a contended runtime schedules nothing");
    drop(guard);
    schedule_idle_stop(&probe, cx);
    assert_eq!(job_count(&probe), pending + 1);
    finish_idle_stop(&probe, cx, &id);
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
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
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("quiet-native-parent");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    push_event(
        &probe,
        pi_event(&id, live, native_liveness(&id, false, true)),
    );
    drain_all(&probe, cx);
    elapse_grace_without_stop(&probe, cx);
    assert!(
        probe.owner.runtime.lock().unwrap().stop_calls.is_empty(),
        "provider quiescence cannot manufacture a parent agent_settled event"
    );
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |resource, _| resource.runtime_generation()),
        Some(live)
    );
}

#[gpui_kit::test]
fn native_notification_and_wake_ownership_survives_parent_settlement(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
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
    assert!(resource.read_with(cx, |r, _| r.conversation().unwrap().activities.is_empty()));
    elapse_grace_without_stop(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_generation()),
        Some(live)
    );
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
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
    assert!(resource.read_with(cx, |r, _| {
        r.conversation().unwrap().session_liveness.unwrap().active
    }));
    elapse_grace_without_stop(&probe, cx);
    assert!(
        probe.owner.runtime.lock().unwrap().stop_calls.is_empty(),
        "the pending native notification still retains the parent runtime"
    );
    push_event(
        &probe,
        pi_event(&id, live, native_liveness(&id, false, true)),
    );
    drain_all(&probe, cx);
    schedule_idle_stop(&probe, cx);
    finish_idle_stop(&probe, cx, &id);
    assert_eq!(resource.read_with(cx, |r, _| r.runtime_generation()), None);
    assert_eq!(probe.owner.runtime.lock().unwrap().stop_calls, [(id, live)]);
}

#[gpui_kit::test]
fn async_snapshot_work_keeps_a_settled_ui_parent_runtime_alive(cx: &mut TestAppContext) {
    use minipi_domain::session::subagents::{SubagentEvent, SubagentSnapshot};

    for state in ["queued", "running"] {
        for nested in [false, true] {
            let (probe, cx) = idle_probe(cx);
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
            assert!(resource.read_with(cx, |r, _| r.conversation().unwrap().activities.is_empty()));
            elapse_grace_without_stop(&probe, cx);
            assert_eq!(
                resource.read_with(cx, |r, _| r.runtime_generation()),
                Some(live)
            );
            assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
            assert_eq!(
                resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
                "later edit"
            );
            assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
            assert_eq!(
                probe
                    .controller
                    .borrow_mut()
                    .request_close(&id, Instant::now(), cx),
                Some(CloseRequest::ReleaseRuntime { generation: live })
            );
            assert!(probe.controller.borrow_mut().cancel_close(&id, cx));
            probe.controller.borrow_mut().route_event(
                pi_event(&id, live, PiEvent::Subagents(SubagentEvent::Snapshot(None))),
                cx,
            );
            probe
                .controller
                .borrow_mut()
                .route_event(pi_event(&id, live, PiEvent::AgentSettled), cx);
            schedule_idle_stop(&probe, cx);
            finish_idle_stop(&probe, cx, &id);
            assert_eq!(resource.read_with(cx, |r, _| r.runtime_generation()), None);
            assert_eq!(
                probe.owner.runtime.lock().unwrap().stop_calls,
                [(id.clone(), live)]
            );
            assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
        }
    }
}
