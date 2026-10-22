use super::{
    CloseRequest, CommandFeedback, Duration, Instant, RuntimeState, SessionId, StopDirective,
    TestAppContext, WorkerCell, diagnostics, generation, probe, resource_entity, run_jobs,
    run_next_job,
};

fn open(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext, id: &str) {
    super::open(probe, cx, id);
    super::settle_opening(probe, &SessionId::new(id), cx);
}

fn job_count(probe: &super::Probe) -> usize {
    probe.owner.jobs.lock().expect("worker job queue").len()
}

/// One bounded Backend step without executing queued worker jobs, so the close
/// protocol can complete while a start worker is still queued.
fn pulse(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext) {
    probe.owner.worker.borrow_mut().pump();
    probe.controller.borrow_mut().adopt(cx);
}

/// Admits the typed start request and stops before its worker runs: the Backend
/// executes the command, publishes the `Starting` reservation, and leaves the
/// start job queued so a case can close first.
fn submit_start(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext, id: &SessionId) {
    probe
        .controller
        .borrow_mut()
        .ensure_session_runtime(id)
        .expect("the start request is admitted");
    for _ in 0..8 {
        probe.owner.worker.borrow_mut().pump();
        probe.controller.borrow_mut().adopt(cx);
        if resource_entity(probe, id).read_with(cx, |resource, _| {
            matches!(resource.runtime_state(), RuntimeState::Starting)
        }) {
            return;
        }
    }
    panic!("the Backend never published the startup reservation");
}

#[gpui_kit::test]
fn close_during_start_requires_fresh_approval_before_reopen(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let old = resource_entity(&probe, &id);
    run_jobs(&probe);
    let completed = std::thread::scope(|scope| {
        let (dispatch, receive) =
            std::sync::mpsc::sync_channel::<minipi_backend::sessions::service::WorkerJob>(1);
        let (entered, acquired) = std::sync::mpsc::sync_channel(1);
        let (release, resume) = std::sync::mpsc::sync_channel(1);
        let (done, completed) = std::sync::mpsc::sync_channel(1);
        struct Release(std::sync::mpsc::SyncSender<()>);
        impl Drop for Release {
            fn drop(&mut self) {
                let _ = self.0.try_send(());
            }
        }
        let _release = Release(release);
        *probe.owner.start_pause.lock().unwrap() = Some((entered, resume));
        *probe.owner.start_dispatch.lock().unwrap() = Some((dispatch, acquired));
        scope.spawn(move || {
            receive
                .recv_timeout(Duration::from_secs(2))
                .expect("same original start job")();
            let _ = done.send(());
        });
        probe
            .controller
            .borrow_mut()
            .ensure_session_runtime(&id)
            .expect("original UI start request admitted");
        // Consume the command before scheduling background poll work, so the
        // handoff captures the actual start factory rather than a poll job.
        probe.owner.worker.borrow_mut().run_once();
        probe.controller.borrow_mut().adopt(cx);
        assert!(probe.owner.start_dispatch.lock().unwrap().is_none());
        assert!(matches!(
            completed.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        ));
        // The original factory has entered under the canonical runtime mutex.
        // Closing cannot treat this physical start as an unentered queued token.
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .request_close(&id, Instant::now(), cx),
            Some(CloseRequest::AwaitDecision)
        );
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .confirm_stop_and_close(&id, Instant::now(), cx),
            Ok(StopDirective::AlreadyStopping)
        );
        let close = probe.controller.borrow().backend_close_key(&id).unwrap();
        // Refusal must leave the physically held worker and tab intact.
        for _ in 0..8 {
            pulse(&probe, cx);
        }
        let status = probe.controller.borrow().backend_close_status(&close);
        assert!(
            matches!(
                &status,
                Some(super::super::authority::CloseDecisionStatus::Refused(error))
                    if error.code == minipi_api::ErrorCode::Starting
            ),
            "original preparation outcome: {status:?}"
        );
        assert!(probe.controller.borrow().is_open(&id));
        // Background polls may queue while the factory is held; queue length
        // cannot identify a start. Observe the original physical worker and
        // verify exact start counts after all remaining jobs are drained.
        assert!(probe.owner.start_dispatch.lock().unwrap().is_none());
        assert_eq!(old.read_with(cx, |r, _| r.runtime_generation()), None);
        assert!(matches!(
            completed.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        ));
        assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
        assert!(
            probe.owner.runtime.lock().unwrap().commands.is_empty(),
            "a refused close cannot dispatch commands to the held start"
        );
        // Withdraw the refused UI intent explicitly before allowing the start to
        // settle. Its previous approval must never close a newly attached runtime.
        assert!(
            probe
                .controller
                .borrow_mut()
                .withdraw_native_preparation(&id, cx)
        );
        for _ in 0..4 {
            pulse(&probe, cx);
        }
        completed
    }); // Release and join the very same original factory before adoption.
    completed
        .recv_timeout(Duration::from_secs(2))
        .expect("original factory completed and joined");
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
    let old_generation = generation(&probe, &id);
    super::settle_backend(&probe, cx);
    super::settle_settings(&probe, &id, cx);
    assert!(probe.controller.borrow().is_open(&id));
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
    probe
        .controller
        .borrow_mut()
        .request_close(&id, Instant::now(), cx);
    probe
        .controller
        .borrow_mut()
        .confirm_stop_and_close(&id, Instant::now(), cx)
        .expect("fresh approval closes the actual attached generation");
    for _ in 0..8 {
        probe.controller.borrow_mut().advance(cx);
        if !probe.controller.borrow().is_open(&id) {
            break;
        }
    }
    assert!(!probe.controller.borrow().is_open(&id));
    assert_eq!(
        probe.owner.runtime.lock().unwrap().stop_calls,
        [(id.clone(), old_generation)]
    );
    open(&probe, cx, "session-1");
    let replacement = resource_entity(&probe, &id);
    assert_ne!(old.entity_id(), replacement.entity_id());
    let prior_commands = probe.owner.runtime.lock().unwrap().commands.len();
    probe
        .controller
        .borrow_mut()
        .ensure_session_runtime(&id)
        .expect("the replacement start request is admitted");
    run_jobs(&probe);
    for _ in 0..4 {
        probe.controller.borrow_mut().advance(cx);
        if replacement.read_with(cx, |r, _| r.has_runtime()) {
            break;
        }
    }
    assert_ne!(generation(&probe, &id), old_generation);
    assert_eq!(
        replacement.read_with(cx, |r, _| r.runtime_generation()),
        Some(generation(&probe, &id))
    );
    super::answer_settings(&probe, &id, cx);
    super::settle_backend(&probe, cx);
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 2);
    assert_eq!(runtime.stop_calls, [(id, old_generation)]);
    assert_eq!(
        runtime.command_types()[prior_commands..],
        ["get_state", "get_available_thinking_levels", "get_entries"]
    );
    assert!(
        runtime
            .commands
            .iter()
            .all(|command| command["type"] != "prompt")
    );
}

#[gpui_kit::test]
#[ignore = "B5: session_root moved to minipi_backend::sessions::service (captured at composition) and the fixture has no unusable-root seam; see backend::tests::first_prompt_start_failure_and_timeout_settle_original_handle_and_retire_late_start; authority-owner port required"]
fn failed_directory_or_runtime_start_reports_owner_error_without_pending_commands(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    // Authority-owner port must restore the unusable-start-root half: it needs a
    // fixture seam for the Backend service's captured session root.
    probe.owner.runtime.lock().unwrap().start_error = Some("spawn denied".into());
    submit_start(&probe, cx, &id);
    run_jobs(&probe);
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
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
    assert!(
        probe.owner.jobs.lock().unwrap().is_empty(),
        "a failed start leaves no unsent command queued"
    );
}

#[gpui_kit::test]
#[ignore = "B5: start deadline owned by minipi_backend::sessions::service::START_TIMEOUT / backend::tests::first_prompt_delivery_deadline_and_replaced_runtime_report_typed_terminal_outcomes; authority-owner port required"]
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
    // The client can no longer expire a start: the deadline is Backend real time.
    // Authority-owner port must re-assert the expiry: the reserved token is
    // cleared, the retained prompt is dropped without delivery, and a duplicate
    // late outcome for the old token cannot detach the replacement generation.
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now() + Duration::from_secs(30), cx);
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
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        probe.owner.runtime.lock().unwrap().command_types(),
        ["get_state", "get_entries", "prompt"],
        "the old generation was never seeded or sent a prompt"
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        ""
    );
}

#[gpui_kit::test]
#[ignore = "B5: start token and deadline bookkeeping moved to minipi_backend::sessions::service (attach_started_runtime, tick_startups); see backend::tests::first_prompt_start_failure_and_timeout_settle_original_handle_and_retire_late_start; authority-owner port required"]
fn matching_attached_runtime_is_not_failed_or_stopped_by_an_old_start_deadline(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, &id.0);
    probe
        .controller
        .borrow_mut()
        .ensure_session_runtime(&id)
        .expect("the start request is admitted");
    // Another path observes and attaches the very generation the queued start
    // worker will report. Keep the old deadline to exercise the
    // inconsistent/racing bookkeeping rather than masking the case.
    probe
        .owner
        .runtime
        .lock()
        .unwrap()
        .running
        .insert(id.clone(), 1);
    probe.controller.borrow_mut().advance(cx);
    // Authority-owner port must re-assert the retained start token/deadline and
    // that `attach_started_runtime` cleared them for the matching generation.
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now() + Duration::from_secs(30), cx);
    let resource = resource_entity(&probe, &id);
    assert!(probe.controller.borrow().feedback(&id).is_none());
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
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(1)
    );
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
}

#[gpui_kit::test]
fn dormant_start_retries_a_busy_supervisor_and_seeds_one_worker(cx: &mut TestAppContext) {
    use minipi_api::Backend as _;
    let (probe, cx) = probe(cx);
    let first = SessionId::new("first");
    let second = SessionId::new("second");
    open(&probe, cx, "first");
    open(&probe, cx, "second");
    super::attach(&probe, cx, &first);
    super::settle_settings(&probe, &first, cx);
    let runtime = probe.owner.runtime_admission.clone();
    let guard = runtime.lock().unwrap();
    let request = probe
        .owner
        .backend
        .command(minipi_api::Command::EnsureSessionRuntime {
            session: minipi_api::identity::SessionKey {
                workspace: probe.owner.workspace.clone(),
                session: second.clone(),
            },
        })
        .unwrap();
    for _ in 0..3 {
        pulse(&probe, cx);
        assert!(matches!(
            request.try_poll().unwrap(),
            minipi_api::RequestPoll::Pending
        ));
    }
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
    // The Backend worker itself consults the contended runtime, so the grace
    // tick must observe the released supervisor exactly as production would.
    drop(guard);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    for _ in 0..3 {
        probe
            .controller
            .borrow_mut()
            .tick_startups(Instant::now(), cx);
    }
    assert_eq!(job_count(&probe), 2, "one poll and exactly one start retry");
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    super::settle_backend(&probe, cx);
    assert!(resource_entity(&probe, &second).read_with(cx, |r, _| r.has_runtime()));
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 2);
    assert!(matches!(
        request.try_poll().unwrap(),
        minipi_api::RequestPoll::Ready(Ok(minipi_api::CommandResult::RuntimeAttached { .. }))
    ));
    super::settle_settings(&probe, &second, cx);
    let runtime = probe.owner.runtime.lock().unwrap();
    for id in [&first, &second] {
        let commands = runtime
            .commands
            .iter()
            .zip(&runtime.command_sessions)
            .filter(|(_, session)| *session == id)
            .map(|(command, _)| command["type"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            commands,
            ["get_state", "get_available_thinking_levels", "get_entries"]
        );
    }
}

#[gpui_kit::test]
#[ignore = "B5: start retry and close-decision holds moved to minipi_backend::sessions::service::tick_startups; the UI resource can no longer present a synthetic Running state; authority-owner port required"]
fn busy_start_retry_respects_close_decision_and_stopping_generation(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    let runtime = probe.owner.runtime.clone();
    let mut guard = runtime.lock().unwrap();
    assert_eq!(
        probe.controller.borrow_mut().ensure_runtime(&id, cx),
        Err(CommandFeedback::Busy)
    );
    assert_eq!(
        probe.controller.borrow().feedback(&id),
        Some(&CommandFeedback::Busy)
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .request_close(&id, Instant::now(), cx),
        Some(CloseRequest::AwaitDecision)
    );
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert_eq!(
        job_count(&probe),
        0,
        "a pending close decision defers the bounded start retry"
    );
    guard.reserved.insert(id.clone(), 7);
    drop(guard);
    assert!(probe.controller.borrow_mut().cancel_close(&id, cx));
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert!(matches!(
        probe.controller.borrow().feedback(&id),
        Some(CommandFeedback::StartFailed(_))
    ));
    assert!(!resource.read_with(cx, |r, _| r.has_runtime()));
    assert!(probe.owner.jobs.lock().unwrap().is_empty());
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
    submit_start(&probe, cx, &id);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "half typed", cx),
        Err(CommandFeedback::Deferred)
    );
    probe.owner.runtime.lock().unwrap().start_error = Some("spawn denied".into());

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
    assert!(probe.owner.runtime.lock().unwrap().commands.is_empty());
    assert!(
        probe.owner.jobs.lock().unwrap().is_empty(),
        "the failed start leaves no unsent command queued"
    );
}
