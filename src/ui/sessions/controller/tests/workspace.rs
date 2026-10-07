use super::{
    ClosePhase, CloseRequest, CommandFeedback, Duration, Instant, RuntimeState, RuntimeStopOutcome,
    SessionId, StopDirective, TestAppContext, WorkspaceCommitOutcome, WorkspacePrepareOutcome,
    WorkspaceReleaseProgress, WorkspaceSwitchPrepare, WorkspaceValidateOutcome, attach, generation,
    open, probe, resource_entity, run_jobs,
};

#[gpui_kit::test]
fn workspace_switch_preflight_and_cancel_leave_both_runtimes_intact(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let active = SessionId::new("active");
    let idle = SessionId::new("idle");
    open(&probe, cx, "active");
    attach(&probe, cx, &active);
    open(&probe, cx, "idle");
    attach(&probe, cx, &idle);
    resource_entity(&probe, &active).update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Running);
    });
    resource_entity(&probe, &idle).update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Idle);
    });
    let active_generation = generation(&probe, &active);
    let idle_generation = generation(&probe, &idle);
    let mut controller = probe.controller.borrow_mut();
    controller.sessions.get_mut(&idle).unwrap().host.idle_since = Some(Instant::now());
    assert_eq!(
        controller.prepare_workspace_switch(&active, 42, cx),
        WorkspacePrepareOutcome::Prepared(WorkspaceSwitchPrepare::NeedsDecision {
            generation: Some(active_generation)
        })
    );
    assert_eq!(
        controller.prepare_workspace_switch(&idle, 42, cx),
        WorkspacePrepareOutcome::Prepared(WorkspaceSwitchPrepare::Ready {
            generation: Some(idle_generation)
        })
    );
    assert_eq!(
        controller.validate_workspace_switch(&active, 42, Some(active_generation), cx),
        WorkspaceValidateOutcome::DecisionRequired
    );
    assert_eq!(
        controller.validate_workspace_switch(&idle, 42, Some(idle_generation), cx),
        WorkspaceValidateOutcome::Ready
    );
    assert!(matches!(
        controller.approve_workspace_switch(&active, 42, Some(active_generation), cx),
        WorkspacePrepareOutcome::Prepared(WorkspaceSwitchPrepare::Ready { .. })
    ));
    assert_eq!(
        controller.submit_prompt(&active, "work after approval", cx),
        Err(CommandFeedback::Stopping)
    );
    assert_eq!(
        controller.respond_to_extension(&active, serde_json::Value::Bool(true), Instant::now(), cx),
        Err(CommandFeedback::Stopping)
    );
    controller.tick_idle(
        Instant::now() + Duration::from_secs(100),
        Duration::ZERO,
        cx,
    );
    assert_eq!(
        controller.cancel_workspace_switch(&active, 42, cx),
        WorkspacePrepareOutcome::Prepared(WorkspaceSwitchPrepare::Ready {
            generation: Some(active_generation)
        })
    );
    assert_eq!(
        controller.cancel_workspace_switch(&idle, 42, cx),
        WorkspacePrepareOutcome::Prepared(WorkspaceSwitchPrepare::Ready {
            generation: Some(idle_generation)
        })
    );
    assert!(controller.is_open(&active) && controller.is_open(&idle));
    assert!(probe.jobs.lock().unwrap().is_empty());
    assert!(controller.runtime.lock().unwrap().stop_calls.is_empty());
}

#[gpui_kit::test]
fn workspace_switch_commit_reports_only_exact_acked_resources(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let live = SessionId::new("live");
    let dormant = SessionId::new("dormant");
    open(&probe, cx, "live");
    attach(&probe, cx, &live);
    resource_entity(&probe, &live).update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Idle)
    });
    open(&probe, cx, "dormant");
    let live_generation = generation(&probe, &live);
    let mut controller = probe.controller.borrow_mut();
    assert_eq!(
        controller.workspace_release_progress(&SessionId::new("missing"), None, cx),
        WorkspaceReleaseProgress::Missing
    );
    assert_eq!(
        controller.prepare_workspace_switch(&live, 17, cx),
        WorkspacePrepareOutcome::Prepared(WorkspaceSwitchPrepare::Ready {
            generation: Some(live_generation)
        })
    );
    assert_eq!(
        controller.prepare_workspace_switch(&dormant, 17, cx),
        WorkspacePrepareOutcome::Prepared(WorkspaceSwitchPrepare::Ready { generation: None })
    );
    assert_eq!(
        controller.validate_workspace_switch(&live, 17, Some(live_generation), cx),
        WorkspaceValidateOutcome::Ready
    );
    assert_eq!(
        controller.validate_workspace_switch(&dormant, 17, None, cx),
        WorkspaceValidateOutcome::Ready
    );
    assert_eq!(
        controller.commit_workspace_switch(&dormant, 17, None, Instant::now(), cx),
        WorkspaceCommitOutcome::Released
    );
    assert_eq!(
        controller.workspace_release_progress(&dormant, None, cx),
        WorkspaceReleaseProgress::Released
    );
    assert_eq!(
        controller.commit_workspace_switch(&live, 17, Some(live_generation), Instant::now(), cx),
        WorkspaceCommitOutcome::StopScheduled {
            generation: live_generation
        }
    );
    assert_eq!(
        controller.workspace_release_progress(&live, Some(live_generation), cx),
        WorkspaceReleaseProgress::Stopping {
            generation: live_generation
        }
    );
    drop(controller);
    assert_eq!(run_jobs(&probe), 1);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        probe
            .controller
            .borrow()
            .workspace_release_progress(&live, Some(live_generation), cx),
        WorkspaceReleaseProgress::Released
    );
}

#[gpui_kit::test]
fn workspace_switch_approval_is_reversible_and_all_preflight_precedes_release(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let first = SessionId::new("first");
    let second = SessionId::new("second");
    for id in [&first, &second] {
        open(&probe, cx, &id.0);
        attach(&probe, cx, id);
        resource_entity(&probe, id).update(cx, |resource, _| {
            resource.set_runtime_state(RuntimeState::Running);
        });
    }
    let first_generation = generation(&probe, &first);
    let second_generation = generation(&probe, &second);
    let original = resource_entity(&probe, &first);
    let mut controller = probe.controller.borrow_mut();
    controller.prepare_workspace_switch(&first, 22, cx);
    controller.prepare_workspace_switch(&second, 22, cx);
    assert_eq!(
        controller.approve_workspace_switch(&first, 21, Some(first_generation), cx),
        WorkspacePrepareOutcome::Stale
    );
    assert_eq!(
        controller.approve_workspace_switch(&first, 22, Some(first_generation), cx),
        WorkspacePrepareOutcome::Prepared(WorkspaceSwitchPrepare::Ready {
            generation: Some(first_generation)
        })
    );
    assert_eq!(
        controller.validate_workspace_switch(&first, 22, Some(first_generation), cx),
        WorkspaceValidateOutcome::Ready
    );
    assert_eq!(
        controller.validate_workspace_switch(&second, 22, Some(second_generation), cx),
        WorkspaceValidateOutcome::DecisionRequired
    );
    assert_eq!(
        original.read_with(cx, |resource, _| resource.close_phase()),
        ClosePhase::Open
    );
    assert!(probe.jobs.lock().unwrap().is_empty());
    controller.cancel_workspace_switch(&first, 22, cx);
    controller.cancel_workspace_switch(&second, 22, cx);
    assert_eq!(
        controller.resource(&first).unwrap().entity_id(),
        original.entity_id()
    );
    assert_eq!(
        original.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(first_generation)
    );
    assert!(controller.runtime.lock().unwrap().stop_calls.is_empty());
}

#[gpui_kit::test]
fn workspace_switch_rejects_startup_and_waits_for_retiring_start(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("starting");
    open(&probe, cx, &id.0);
    let mut controller = probe.controller.borrow_mut();
    controller.ensure_runtime(&id, cx).unwrap();
    let token = controller.sessions[&id].host.start_token.unwrap();
    assert_eq!(
        controller.prepare_workspace_switch(&id, 44, cx),
        WorkspacePrepareOutcome::Stale
    );
    assert_eq!(
        controller.validate_workspace_switch(&id, 44, None, cx),
        WorkspaceValidateOutcome::Stale
    );
    assert_eq!(
        controller.request_close(&id, Instant::now(), cx),
        Some(CloseRequest::AwaitDecision)
    );
    assert_eq!(
        controller.confirm_stop_and_close(&id, Instant::now(), cx),
        Ok(StopDirective::ReleaseImmediately)
    );
    assert_eq!(
        controller.retiring_starts.get(&id),
        Some(&super::RetiringStart::Pending(token))
    );
    assert_eq!(
        controller.workspace_release_progress(&id, None, cx),
        WorkspaceReleaseProgress::RetiringStart
    );
    drop(controller);
    assert_eq!(run_jobs(&probe), 1);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        probe
            .controller
            .borrow()
            .workspace_release_progress(&id, None, cx),
        WorkspaceReleaseProgress::RetiringStart
    );
    assert_eq!(run_jobs(&probe), 1);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        probe
            .controller
            .borrow()
            .workspace_release_progress(&id, None, cx),
        WorkspaceReleaseProgress::Missing
    );
}

#[gpui_kit::test]
fn workspace_switch_timeout_does_not_undo_a_preceding_dormant_release(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let live = SessionId::new("live");
    let dormant = SessionId::new("dormant");
    open(&probe, cx, &live.0);
    attach(&probe, cx, &live);
    resource_entity(&probe, &live).update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Idle)
    });
    open(&probe, cx, &dormant.0);
    let generation = generation(&probe, &live);
    let mut controller = probe.controller.borrow_mut();
    controller.prepare_workspace_switch(&live, 8, cx);
    controller.prepare_workspace_switch(&dormant, 8, cx);
    assert_eq!(
        controller.validate_workspace_switch(&live, 8, Some(generation), cx),
        WorkspaceValidateOutcome::Ready
    );
    assert_eq!(
        controller.validate_workspace_switch(&dormant, 8, None, cx),
        WorkspaceValidateOutcome::Ready
    );
    controller.runtime.lock().unwrap().stop_outcome = Some(RuntimeStopOutcome::TimedOut {
        session_id: live.clone(),
        generation,
    });
    controller.commit_workspace_switch(&dormant, 8, None, Instant::now(), cx);
    controller.commit_workspace_switch(&live, 8, Some(generation), Instant::now(), cx);
    drop(controller);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    let controller = probe.controller.borrow();
    assert_eq!(
        controller.workspace_release_progress(&dormant, None, cx),
        WorkspaceReleaseProgress::Released
    );
    assert_eq!(
        controller.workspace_release_progress(&live, Some(generation), cx),
        WorkspaceReleaseProgress::TimedOut { generation }
    );
    assert!(controller.is_open(&live));
    assert!(!controller.is_open(&dormant));
    controller.runtime.lock().unwrap().stop_outcome = None;
    drop(controller);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        probe
            .controller
            .borrow()
            .workspace_release_progress(&live, Some(generation), cx),
        WorkspaceReleaseProgress::Released
    );
}

#[gpui_kit::test]
fn workspace_switch_mismatched_stop_is_reported_as_failure(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("live");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    resource_entity(&probe, &id).update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Idle)
    });
    let generation = generation(&probe, &id);
    let mut controller = probe.controller.borrow_mut();
    controller.prepare_workspace_switch(&id, 31, cx);
    assert_eq!(
        controller.validate_workspace_switch(&id, 31, Some(generation), cx),
        WorkspaceValidateOutcome::Ready
    );
    controller.commit_workspace_switch(&id, 31, Some(generation), Instant::now(), cx);
    controller
        .runtime
        .lock()
        .unwrap()
        .running
        .insert(id.clone(), generation + 1);
    drop(controller);
    assert_eq!(run_jobs(&probe), 1);
    probe.controller.borrow_mut().receive_workers(cx);
    let controller = probe.controller.borrow();
    assert_eq!(
        controller.workspace_release_progress(&id, Some(generation), cx),
        WorkspaceReleaseProgress::Failed { generation }
    );
    assert!(controller.is_open(&id));
    assert!(controller.runtime.lock().unwrap().stop_calls.is_empty());
}
