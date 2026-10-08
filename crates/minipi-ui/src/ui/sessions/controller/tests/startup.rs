use super::{
    CloseRequest, CommandFeedback, Duration, Instant, RuntimeState, SessionId, StartOutcome,
    StopDirective, TestAppContext, attach, diagnostics, generation, open, probe, resource_entity,
    run_jobs, run_next_job,
};

#[gpui_kit::test]
fn close_and_reopen_during_start_retires_old_generation_before_restart(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let old = resource_entity(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(&id, cx)
        .unwrap();
    // Simulate a slow worker: close while the job is queued. Starting is
    // treated as active, and confirmation cannot send any pending prompt.
    assert_eq!(
        probe.controller.borrow_mut().end(&id, Instant::now(), cx),
        Some(CloseRequest::AwaitDecision)
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .confirm_stop_and_close(&id, Instant::now(), cx),
        Ok(StopDirective::ReleaseImmediately)
    );
    assert!(!probe.controller.borrow().is_open(&id));
    open(&probe, cx, "session-1");
    let replacement = resource_entity(&probe, &id);
    assert_ne!(old.entity_id(), replacement.entity_id());
    assert_eq!(
        probe.controller.borrow_mut().ensure_runtime(&id, cx),
        Err(CommandFeedback::Stopping)
    );

    assert!(run_next_job(&probe));
    let old_generation = generation(&probe, &id);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(probe.jobs.lock().unwrap().len(), 1);
    assert_eq!(
        probe.controller.borrow().retiring_starts.get(&id),
        Some(&super::RetiringStart::Stopping(old_generation))
    );
    assert!(!replacement.read_with(cx, |r, _| r.has_runtime()));
    assert!(
        probe
            .controller
            .borrow()
            .sessions
            .get(&id)
            .unwrap()
            .host
            .pending
            .is_empty()
    );
    assert_eq!(
        probe.controller.borrow_mut().ensure_runtime(&id, cx),
        Err(CommandFeedback::Stopping)
    );
    assert!(run_next_job(&probe));
    probe.controller.borrow_mut().receive_workers(cx);
    assert!(!probe.controller.borrow().retiring_starts.contains_key(&id));
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(&id, cx)
        .unwrap();
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_ne!(generation(&probe, &id), old_generation);
    assert_eq!(
        replacement.read_with(cx, |r, _| r.runtime_generation()),
        Some(generation(&probe, &id))
    );
    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 2);
    assert_eq!(runtime.stop_calls, [(id, old_generation)]);
    assert_eq!(runtime.command_types(), ["get_state", "get_entries"]);
}

#[gpui_kit::test]
fn failed_directory_or_runtime_start_reports_owner_error_without_pending_commands(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    let file = probe._session_root.path().join("not-a-directory");
    std::fs::write(&file, b"file").unwrap();
    probe.controller.borrow_mut().session_root = file;
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(&id, cx)
        .unwrap();
    assert!(run_next_job(&probe));
    probe.controller.borrow_mut().receive_workers(cx);
    assert!(matches!(
        probe.controller.borrow().feedback(&id),
        Some(CommandFeedback::StartFailed(_))
    ));
    assert!(matches!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Crashed { .. }
    ));
    assert!(
        probe
            .controller
            .borrow()
            .sessions
            .get(&id)
            .unwrap()
            .host
            .pending
            .is_empty()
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

    probe.controller.borrow_mut().session_root = probe._session_root.path().to_path_buf();
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .start_error = Some("spawn denied".into());
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(&id, cx)
        .unwrap();
    run_next_job(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        probe.controller.borrow().feedback(&id),
        Some(&CommandFeedback::StartFailed("spawn denied".into()))
    );
    assert!(
        diagnostics(&resource, cx)
            .iter()
            .any(|message| message.contains("spawn denied"))
    );
    assert!(
        probe
            .controller
            .borrow()
            .sessions
            .get(&id)
            .unwrap()
            .host
            .pending
            .is_empty()
    );
}

/// A start worker that misses its deadline must not leave the tab in `Starting`
/// forever. The caller's deadline retires the token, and the late success
/// is stopped off-thread instead of attaching or restarting.
#[gpui_kit::test]
fn a_start_worker_past_its_deadline_leaves_starting_and_retires_its_late_generation(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(&id, cx)
        .expect("the start request is accepted");
    assert_eq!(probe.jobs.lock().unwrap().len(), 1, "start job is queued");
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Starting
    );
    let token = probe.controller.borrow().sessions[&id]
        .host
        .start_token
        .expect("a start is in flight");

    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now() + Duration::from_secs(30), cx);

    assert_eq!(
        probe.controller.borrow().sessions[&id].host.start_token,
        None,
        "the timed-out token is cleared"
    );
    assert!(matches!(
        probe.controller.borrow().feedback(&id),
        Some(CommandFeedback::StartFailed(_))
    ));
    assert!(
        matches!(
            resource.read_with(cx, |resource, _| resource.runtime_state().clone()),
            RuntimeState::Crashed { .. }
        ),
        "the tab leaves Starting with a typed failure"
    );
    assert_eq!(
        probe.controller.borrow().retiring_starts.get(&id),
        Some(&super::RetiringStart::Pending(token)),
        "the unreaped identity stays reserved"
    );
    assert_eq!(
        probe.controller.borrow_mut().ensure_runtime(&id, cx),
        Err(CommandFeedback::Stopping),
        "no replacement may start while the old identity is unreaped"
    );

    // The late worker finally succeeds. It must never attach or restart.
    assert!(run_next_job(&probe));
    probe.controller.borrow_mut().receive_workers(cx);
    let late = generation(&probe, &id);
    assert!(
        !resource.read_with(cx, |resource, _| resource.has_runtime()),
        "a post-timeout generation is never attached"
    );
    assert_eq!(
        probe.controller.borrow().retiring_starts.get(&id),
        Some(&super::RetiringStart::Stopping(late))
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert!(!probe.controller.borrow().retiring_starts.contains_key(&id));
    assert!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .is_empty(),
        "an unattached generation receives no seed commands"
    );
    assert_eq!(
        probe.controller.borrow_mut().ensure_runtime(&id, cx),
        Ok(()),
        "once reaped, a fresh start is allowed"
    );
}

#[gpui_kit::test]
fn timed_out_prompt_keeps_its_draft_and_a_new_submit_starts_after_retirement(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, &id.0);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "unsent".into()
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "unsent", cx),
        Err(CommandFeedback::Deferred)
    );
    let old_token = probe.controller.borrow().sessions[&id]
        .host
        .start_token
        .unwrap();
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now() + Duration::from_secs(30), cx);
    assert_eq!(
        probe.controller.borrow().sessions[&id].host.start_token,
        None
    );
    assert!(probe.controller.borrow().pending_prompt(&id).is_none());
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "unsent"
    );
    assert!(matches!(
        resource.read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Crashed { .. }
    ));
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "unsent", cx),
        Err(CommandFeedback::Stopping),
        "a timed-out worker still reserves the identity until reaped"
    );

    assert!(run_next_job(&probe));
    probe.controller.borrow_mut().receive_workers(cx);
    let old_generation = generation(&probe, &id);
    assert!(!resource.read_with(cx, |resource, _| resource.has_runtime()));
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        probe.controller.borrow().runtime.lock().unwrap().stop_calls,
        vec![(id.clone(), old_generation)]
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "unsent", cx),
        Err(CommandFeedback::Deferred)
    );
    let new_token = probe.controller.borrow().sessions[&id]
        .host
        .start_token
        .unwrap();
    assert_ne!(old_token, new_token);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(generation(&probe, &id), old_generation + 1);
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .command_types(),
        ["get_state", "get_entries", "prompt"],
        "the old generation was never seeded or sent a prompt"
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        ""
    );
    // A duplicate late outcome for the old token cannot detach or change
    // the new generation even if it arrives after the new start.
    probe.controller.borrow_mut().apply_start_outcome(
        StartOutcome {
            session_id: id.clone(),
            token: old_token,
            result: Ok(old_generation),
        },
        cx,
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(old_generation + 1)
    );
    assert_eq!(
        probe.controller.borrow().sessions[&id].host.start_token,
        None
    );
    assert_eq!(
        probe.controller.borrow().runtime.lock().unwrap().stop_calls,
        vec![(id, old_generation)],
        "a stale stop worker cannot stop the replacement"
    );
}

#[gpui_kit::test]
fn matching_attached_runtime_is_not_failed_or_stopped_by_an_old_start_deadline(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, &id.0);
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(&id, cx)
        .unwrap();
    let token = probe.controller.borrow().sessions[&id]
        .host
        .start_token
        .unwrap();
    // Another path observes and attaches the very generation the queued
    // start worker will report. Keep the old deadline to exercise the
    // inconsistent/racing bookkeeping rather than masking the case.
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .running
        .insert(id.clone(), 1);
    probe
        .controller
        .borrow_mut()
        .attach_started_runtime(&id, 1, cx)
        .unwrap();
    assert_eq!(
        probe.controller.borrow().sessions[&id].host.start_token,
        None
    );
    assert_eq!(
        probe.controller.borrow().sessions[&id].host.start_deadline,
        None
    );
    // Also cover a stale deadline left behind by inconsistent bookkeeping.
    probe
        .controller
        .borrow_mut()
        .sessions
        .get_mut(&id)
        .unwrap()
        .host
        .start_token = Some(token);
    probe
        .controller
        .borrow_mut()
        .sessions
        .get_mut(&id)
        .unwrap()
        .host
        .start_deadline = Some(Instant::now());
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now() + Duration::from_secs(30), cx);
    let resource = resource_entity(&probe, &id);
    assert_eq!(
        probe.controller.borrow().sessions[&id].host.start_token,
        None
    );
    assert!(probe.controller.borrow().feedback(&id).is_none());
    assert!(!probe.controller.borrow().retiring_starts.contains_key(&id));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(1)
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Running,
        "an already-running attachment leaves Starting without a startup failure"
    );
    assert!(run_next_job(&probe));
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        probe.controller.borrow().sessions[&id].host.start_token,
        None
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(1)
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
    assert_eq!(token, 1);
}

#[gpui_kit::test]
fn dormant_start_retries_a_busy_supervisor_and_seeds_one_worker(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let first = SessionId::new("first");
    let second = SessionId::new("second");
    open(&probe, cx, "first");
    open(&probe, cx, "second");
    attach(&probe, cx, &first);
    let runtime = probe.controller.borrow().runtime.clone();
    let guard = runtime.lock().unwrap();
    for _ in 0..3 {
        assert_eq!(
            probe.controller.borrow_mut().ensure_runtime(&second, cx),
            Err(CommandFeedback::Busy)
        );
    }
    assert!(
        probe.controller.borrow().sessions[&second]
            .host
            .start_token
            .is_none()
    );
    assert!(probe.jobs.lock().unwrap().is_empty());
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    drop(guard);
    for _ in 0..3 {
        probe
            .controller
            .borrow_mut()
            .tick_startups(Instant::now(), cx);
    }
    assert_eq!(probe.jobs.lock().unwrap().len(), 1);
    assert_eq!(runtime.lock().unwrap().start_calls, 1);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert!(resource_entity(&probe, &second).read_with(cx, |r, _| r.has_runtime()));
    assert_eq!(runtime.lock().unwrap().start_calls, 2);
    assert_eq!(
        runtime.lock().unwrap().command_types(),
        ["get_state", "get_entries", "get_state", "get_entries"]
    );
}

#[gpui_kit::test]
fn busy_start_retry_respects_close_decision_and_stopping_generation(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    let runtime = probe.controller.borrow().runtime.clone();
    let mut guard = runtime.lock().unwrap();
    assert_eq!(
        probe.controller.borrow_mut().ensure_runtime(&id, cx),
        Err(CommandFeedback::Busy)
    );
    resource.update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Running)
    });
    assert_eq!(
        probe.controller.borrow_mut().end(&id, Instant::now(), cx),
        Some(CloseRequest::AwaitDecision)
    );
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert_eq!(
        probe.controller.borrow().sessions[&id].host.start_retry,
        Some(0)
    );
    guard.reserved.insert(id.clone(), 7);
    drop(guard);
    assert!(probe.controller.borrow_mut().cancel_close(&id, cx));
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .start_retry
            .is_none()
    );
    assert!(matches!(
        probe.controller.borrow().feedback(&id),
        Some(CommandFeedback::StartFailed(_))
    ));
    assert!(!resource.read_with(cx, |r, _| r.has_runtime()));
    assert!(probe.jobs.lock().unwrap().is_empty());
    assert_eq!(runtime.lock().unwrap().start_calls, 0);
}

/// A failed start leaves the unsent draft intact and delivers nothing.
#[gpui_kit::test]
fn a_failed_start_preserves_the_unsent_draft_and_delivers_nothing(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "half typed".into();
    });
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(&id, cx)
        .unwrap();
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "half typed", cx),
        Err(CommandFeedback::Deferred)
    );
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .start_error = Some("spawn denied".into());

    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);

    assert!(matches!(
        probe.controller.borrow().feedback(&id),
        Some(CommandFeedback::StartFailed(_))
    ));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "half typed"
    );
    let controller = probe.controller.borrow();
    assert!(controller.sessions[&id].host.pending_prompt.is_none());
    assert!(controller.runtime.lock().unwrap().commands.is_empty());
    assert!(controller.sessions[&id].host.pending.is_empty());
}
