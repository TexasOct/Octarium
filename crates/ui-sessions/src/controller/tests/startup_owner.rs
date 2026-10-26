//! B5-37-B successors through the real Backend and typed UI consumer.
//! Historical ignored bodies remain in startup/deferred until review retires them.
use minipi_api::{Backend as _, Command, CommandResult, ErrorCode, RequestHandle, RequestPoll};

use super::{
    CommandFeedback, Duration, Instant, Probe, RuntimeState, SessionId, TestAppContext,
    VisualTestContext, WorkerCell, diagnostics, generation, probe, resource_entity, run_jobs,
};

fn open(probe: &Probe, cx: &mut VisualTestContext, id: &SessionId) {
    super::open(probe, cx, &id.0);
    super::settle_opening(probe, id, cx);
}

/// Advance authority and adopt projections without running held worker jobs.
fn pulse(probe: &Probe, cx: &mut VisualTestContext) {
    probe.owner.worker.borrow_mut().pump();
    probe.controller.borrow_mut().adopt(cx);
}

fn original_prompt(probe: &Probe, id: &SessionId) -> RequestHandle<CommandResult> {
    probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(id)
}

fn terminal_error(
    request: &RequestHandle<CommandResult>,
    code: ErrorCode,
) -> minipi_api::BackendError {
    let RequestPoll::Ready(Err(error)) = request.try_poll().unwrap() else {
        panic!("original request {:?} did not fail", request.id());
    };
    assert_eq!(error.code, code);
    error
}

fn retained_outcome(
    probe: &Probe,
    request: &minipi_api::RequestId,
) -> minipi_api::requests::RetainedOutcome {
    let query = probe
        .owner
        .backend
        .query(minipi_api::Query::RequestOutcome {
            request: request.clone(),
        })
        .unwrap();
    assert_eq!(probe.owner.worker.borrow_mut().run_once(), 1);
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::RequestOutcome(outcome))) =
        query.try_poll().unwrap()
    else {
        panic!("original request outcome unavailable");
    };
    outcome
}

fn held_prompt(
    probe: &Probe,
    cx: &mut VisualTestContext,
    id: &SessionId,
) -> (RequestHandle<CommandResult>, RequestHandle<CommandResult>) {
    // Complete the real opening jobs before selecting a startup worker. run_once
    // processes the sole Ensure command without drain's incidental poll jobs.
    super::settle_backend(probe, cx);
    assert!(probe.owner.jobs.lock().unwrap().is_empty());
    let start = probe
        .owner
        .backend
        .command(Command::EnsureSessionRuntime {
            session: minipi_api::SessionKey {
                workspace: probe.owner.workspace.clone(),
                session: id.clone(),
            },
        })
        .unwrap();
    assert_eq!(probe.owner.worker.borrow_mut().run_once(), 1);
    let held_start = {
        let mut jobs = probe.owner.jobs.lock().unwrap();
        assert_eq!(jobs.len(), 1, "only this Ensure scheduled a worker");
        jobs.pop_front().unwrap()
    };
    // The exact original start stays outside the executor while the genuine
    // Starting transition and its catalog/opening jobs settle normally.
    super::settle_backend(probe, cx);
    assert!(matches!(start.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(
        resource_entity(probe, id).read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Starting
    );
    resource_entity(probe, id).update(cx, |r, _| r.drafts_mut().prompt = "unsent".into());
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(id, "unsent", cx),
        Err(CommandFeedback::Deferred)
    );
    let request = original_prompt(probe, id);
    pulse(probe, cx);
    assert!(matches!(request.try_poll().unwrap(), RequestPoll::Pending));
    assert!(matches!(start.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
    assert!(probe.owner.runtime.lock().unwrap().commands.is_empty());
    probe.owner.jobs.lock().unwrap().push_front(held_start);
    (request, start)
}

fn assert_unsent(probe: &Probe, cx: &mut VisualTestContext, id: &SessionId) {
    assert!(!resource_entity(probe, id).read_with(cx, |r, _| r.has_runtime()));
    assert_eq!(
        resource_entity(probe, id).read_with(cx, |r, _| r.drafts().prompt.clone()),
        "unsent"
    );
    assert!(probe.owner.runtime.lock().unwrap().commands.is_empty());
}

#[gpui_kit::test]
fn owner_directory_failure_reaches_ui_without_calling_runtime(cx: &mut TestAppContext) {
    let isolated = tempfile::tempdir().unwrap();
    let blocked = isolated.path().join("ordinary-file");
    std::fs::write(&blocked, b"not a directory").unwrap();
    let (probe, cx) = super::probe_with_owner(cx, |root| {
        super::owner::FixtureOwner::with_session_root(root, &blocked)
    });
    let id = SessionId::new("directory-failure");
    open(&probe, cx, &id);
    let (request, start) = held_prompt(&probe, cx, &id);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    let error = terminal_error(&request, ErrorCode::WorkerFailed);
    let start_error = terminal_error(&start, ErrorCode::WorkerFailed);
    assert_eq!(
        error.detail,
        format!("StartFailed({:?})", start_error.detail)
    );
    assert!(!error.detail.is_empty());
    assert!(matches!(
        probe.controller.borrow().feedback(&id),
        Some(CommandFeedback::StartFailed(_))
    ));
    assert!(
        diagnostics(&resource_entity(&probe, &id), cx)
            .iter()
            .any(|d| d.contains(&error.detail))
    );
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
    assert!(probe.owner.jobs.lock().unwrap().is_empty());
    assert_unsent(&probe, cx, &id);
    assert_eq!(std::fs::read(&blocked).unwrap(), b"not a directory");
}

#[gpui_kit::test]
fn owner_runtime_failure_reaches_original_request_and_preserves_ui_draft(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("spawn-failure");
    open(&probe, cx, &id);
    probe.owner.runtime.lock().unwrap().start_error = Some("spawn denied".into());
    let (request, start) = held_prompt(&probe, cx, &id);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    let error = terminal_error(&request, ErrorCode::WorkerFailed);
    assert!(error.detail.contains("spawn denied"));
    assert!(
        terminal_error(&start, ErrorCode::WorkerFailed)
            .detail
            .contains("spawn denied")
    );
    assert!(
        diagnostics(&resource_entity(&probe, &id), cx)
            .iter()
            .any(|d| d.contains("spawn denied"))
    );
    assert!(matches!(
        probe.controller.borrow().feedback(&id),
        Some(CommandFeedback::StartFailed(_))
    ));
    // FakeRuntime counts attempted spawn calls, including failures.
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
    assert!(probe.owner.jobs.lock().unwrap().is_empty());
    assert_unsent(&probe, cx, &id);
}

#[gpui_kit::test]
fn owner_start_deadline_keeps_draft_reserves_worker_and_allows_fresh_submit_after_reap(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("deadline");
    open(&probe, cx, &id);
    let (request, start) = held_prompt(&probe, cx, &id);
    let queued = probe.owner.jobs.lock().unwrap().len();
    // A real owner deadline, no ignored client Instant and no renewed lease.
    std::thread::sleep(
        minipi_backend::sessions::service::START_TIMEOUT + Duration::from_millis(20),
    );
    pulse(&probe, cx);
    let original_error = terminal_error(&request, ErrorCode::DeadlineExceeded);
    let start_error = terminal_error(&start, ErrorCode::WorkerFailed);
    assert!(start_error.detail.contains("timed out"));
    assert_unsent(&probe, cx, &id);
    assert_eq!(probe.owner.jobs.lock().unwrap().len(), queued);
    assert!(matches!(
        resource_entity(&probe, &id).read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Crashed { .. }
    ));
    // A fresh observer cannot bypass the genuinely outstanding old worker.
    let retry = probe
        .owner
        .backend
        .command(Command::EnsureSessionRuntime {
            session: minipi_api::identity::SessionKey {
                workspace: probe.owner.workspace.clone(),
                session: id.clone(),
            },
        })
        .unwrap();
    pulse(&probe, cx);
    terminal_error(&retry, ErrorCode::Stopping);
    assert_eq!(probe.owner.jobs.lock().unwrap().len(), queued);
    // Execute the original late producer and the service's retirement job.
    super::settle_backend(&probe, cx);
    assert_unsent(&probe, cx, &id);
    assert!(!resource_entity(&probe, &id).read_with(cx, |r, _| r.has_runtime()));
    let old_generation = {
        let runtime = probe.owner.runtime.lock().unwrap();
        assert_eq!(runtime.start_calls, 1);
        assert_eq!(runtime.stop_calls.len(), 1);
        assert_eq!(runtime.stop_calls[0].0, id);
        assert!(runtime.stop_calls[0].1 > 0);
        runtime.stop_calls[0].1
    };
    assert_eq!(terminal_error(&start, ErrorCode::WorkerFailed), start_error);
    assert_eq!(
        terminal_error(&request, ErrorCode::DeadlineExceeded),
        original_error
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "unsent", cx),
        Err(CommandFeedback::Deferred)
    );
    let fresh = original_prompt(&probe, &id);
    assert_ne!(request.id(), fresh.id());
    super::settle_backend(&probe, cx);
    let RequestPoll::Ready(Ok(CommandResult::Delivered(receipt))) = fresh.try_poll().unwrap()
    else {
        panic!("fresh submission must deliver");
    };
    assert_eq!(&receipt.request, fresh.id());
    assert_eq!(receipt.lease.session.session, id);
    assert_ne!(receipt.lease.generation, old_generation);
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 2);
    assert_eq!(runtime.stop_calls, [(id.clone(), old_generation)]);
    assert_eq!(
        runtime
            .commands
            .iter()
            .filter(|c| c["type"] == "prompt")
            .count(),
        1
    );
    assert_eq!(runtime.commands.last().unwrap()["message"], "unsent");
    drop(runtime);
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |r, _| r.drafts().prompt.clone()),
        ""
    );
    assert_eq!(
        terminal_error(&request, ErrorCode::DeadlineExceeded),
        original_error
    );
}

#[gpui_kit::test]
fn owner_matching_attachment_survives_original_start_deadline(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("attached-deadline");
    open(&probe, cx, &id);
    let request = probe
        .owner
        .backend
        .command(Command::EnsureSessionRuntime {
            session: minipi_api::identity::SessionKey {
                workspace: probe.owner.workspace.clone(),
                session: id.clone(),
            },
        })
        .unwrap();
    pulse(&probe, cx);
    assert!(matches!(request.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
    super::settle_backend(&probe, cx);
    let RequestPoll::Ready(Ok(CommandResult::RuntimeAttached { lease })) =
        request.try_poll().unwrap()
    else {
        panic!("original start must attach");
    };
    let attached = generation(&probe, &id);
    assert_eq!(lease.generation, attached);
    assert_eq!(lease.session.session, id);
    super::settle_settings(&probe, &id, cx);
    let commands = probe.owner.runtime.lock().unwrap().commands.clone();
    let attachment_state =
        resource_entity(&probe, &id).read_with(cx, |r, _| r.runtime_state().clone());
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |r, _| r.runtime_generation()),
        Some(lease.generation)
    );
    // Waiting a full timeout from attachment also crosses the earlier reservation.
    std::thread::sleep(
        minipi_backend::sessions::service::START_TIMEOUT + Duration::from_millis(20),
    );
    pulse(&probe, cx);
    assert_eq!(generation(&probe, &id), attached);
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |r, _| r.runtime_generation()),
        Some(lease.generation)
    );
    assert!(!matches!(
        resource_entity(&probe, &id).read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Crashed { .. }
    ));
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |r, _| r.runtime_state().clone()),
        attachment_state
    );
    assert_eq!(probe.controller.borrow().feedback(&id), None);
    assert!(
        matches!(request.try_poll().unwrap(), RequestPoll::Ready(Ok(CommandResult::RuntimeAttached { lease: after })) if after == lease)
    );
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert!(runtime.stop_calls.is_empty());
    assert_eq!(runtime.commands, commands);
    drop(runtime);
    // Only after the old deadline is crossed, exercise semantic Running through
    // the real producer and the attached generation's routing fence.
    super::push_event(
        &probe,
        super::pi_event(&id, attached, super::PiEvent::AgentStart),
    );
    super::settle_backend(&probe, cx);
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Running
    );
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |r, _| r.runtime_generation()),
        Some(attached)
    );
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
}

#[gpui_kit::test]
fn owner_busy_admission_exhausts_and_cannot_revive_reopened_tab(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("bounded-busy");
    open(&probe, cx, &id);
    let old = resource_entity(&probe, &id);
    old.update(cx, |r, _| r.drafts_mut().prompt = "unsent".into());
    let admission = probe.owner.runtime_admission.clone();
    let guard = admission.lock().unwrap();
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "unsent", cx),
        Err(CommandFeedback::Deferred)
    );
    let request = original_prompt(&probe, &id);
    for _ in 0..=super::MAX_START_RETRIES + 2 {
        pulse(&probe, cx);
    }
    let error = terminal_error(&request, ErrorCode::WorkerFailed);
    assert!(error.detail.contains("busy"));
    assert!(matches!(
        probe.controller.borrow().feedback(&id),
        Some(CommandFeedback::StartFailed(_))
    ));
    assert_unsent(&probe, cx, &id);
    drop(guard);
    probe
        .controller
        .borrow_mut()
        .request_close(&id, Instant::now(), cx);
    super::settle_backend(&probe, cx);
    assert!(!probe.controller.borrow().is_open(&id));
    open(&probe, cx, &id);
    assert_ne!(old.entity_id(), resource_entity(&probe, &id).entity_id());
    super::settle_backend(&probe, cx);
    assert_eq!(terminal_error(&request, ErrorCode::WorkerFailed), error);
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
    assert!(probe.owner.runtime.lock().unwrap().commands.is_empty());
    assert!(probe.owner.jobs.lock().unwrap().is_empty());
}

/// Current contract: a contended owner cannot prove dormant release. The
/// refused decision must be withdrawn before attachment and fresh approval.
#[gpui_kit::test]
fn owner_close_during_busy_admission_requires_withdrawal_and_fresh_approval(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("close-busy");
    open(&probe, cx, &id);
    let admission = probe.owner.runtime_admission.clone();
    let guard = admission.lock().unwrap();
    let start = probe
        .owner
        .backend
        .command(Command::EnsureSessionRuntime {
            session: minipi_api::SessionKey {
                workspace: probe.owner.workspace.clone(),
                session: id.clone(),
            },
        })
        .unwrap();
    pulse(&probe, cx);
    assert!(matches!(start.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
    probe
        .controller
        .borrow_mut()
        .request_close(&id, Instant::now(), cx);
    let key = probe.controller.borrow().backend_close_key(&id).unwrap();
    let prepare = probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prepare_close_handle(&id);
    // Process this original Prepare now, before waiting. Actual mutex contention
    // parks it Queued under its already-captured immutable admission deadline.
    assert_eq!(probe.owner.worker.borrow_mut().run_once(), 1);
    assert!(matches!(prepare.try_poll().unwrap(), RequestPoll::Pending));
    assert!(matches!(
        retained_outcome(&probe, prepare.id()),
        // Query visibility currently excludes parked preparation completions;
        // Expired does not cancel the original handle's Pending work.
        minipi_api::requests::RetainedOutcome::Expired
    ));
    assert!(matches!(
        probe.controller.borrow().backend_close_status(&key),
        Some(super::super::authority::CloseDecisionStatus::Submitting)
    ));
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
    assert!(probe.owner.runtime.lock().unwrap().commands.is_empty());
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
    std::thread::sleep(
        minipi_api::requests::PREPARATION_ADMISSION_BUDGET + Duration::from_millis(20),
    );
    pulse(&probe, cx);
    let expired = terminal_error(&prepare, ErrorCode::DeadlineExceeded);
    assert!(
        matches!(retained_outcome(&probe, prepare.id()), minipi_api::requests::RetainedOutcome::Command(Err(error)) if error == expired)
    );
    assert_eq!(
        probe.controller.borrow().backend_close_key(&id),
        Some(key.clone())
    );
    let status = probe.controller.borrow().backend_close_status(&key);
    assert!(
        matches!(status, Some(super::super::authority::CloseDecisionStatus::Refused(ref error)) if error == &expired),
        "{status:?}"
    );
    assert!(matches!(start.try_poll().unwrap(), RequestPoll::Pending));
    assert!(probe.controller.borrow().is_open(&id));
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
    assert!(
        probe
            .controller
            .borrow_mut()
            .withdraw_native_preparation(&id, cx)
    );
    pulse(&probe, cx);
    assert_eq!(
        terminal_error(&prepare, ErrorCode::DeadlineExceeded),
        expired
    );
    assert!(
        matches!(retained_outcome(&probe, prepare.id()), minipi_api::requests::RetainedOutcome::Command(Err(error)) if error == expired)
    );
    drop(guard);
    super::settle_backend(&probe, cx);
    let attached = generation(&probe, &id);
    assert!(
        matches!(start.try_poll().unwrap(), RequestPoll::Ready(Ok(CommandResult::RuntimeAttached { lease })) if lease.generation == attached && lease.session.session == id)
    );
    super::settle_settings(&probe, &id, cx);
    assert!(probe.controller.borrow().is_open(&id));
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
    probe
        .controller
        .borrow_mut()
        .request_close(&id, Instant::now(), cx);
    probe
        .controller
        .borrow_mut()
        .confirm_stop_and_close(&id, Instant::now(), cx)
        .unwrap();
    super::settle_backend(&probe, cx);
    assert!(!probe.controller.borrow().is_open(&id));
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
    assert_eq!(
        probe.owner.runtime.lock().unwrap().stop_calls,
        [(id, attached)]
    );
    assert!(
        probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .all(|c| c["type"] != "prompt")
    );
    assert!(probe.owner.jobs.lock().unwrap().is_empty());
    assert_eq!(
        terminal_error(&prepare, ErrorCode::DeadlineExceeded),
        expired
    );
}

/// A real attached generation owns a queued physical stop; startup admission
/// cannot create a competing worker while that generation is being released.
#[gpui_kit::test]
fn owner_stopping_generation_refuses_start_without_an_extra_job(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("stopping-generation");
    open(&probe, cx, &id);
    super::attach(&probe, cx, &id);
    super::settle_settings(&probe, &id, cx);
    let attached = generation(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .request_close(&id, Instant::now(), cx);
    probe
        .controller
        .borrow_mut()
        .confirm_stop_and_close(&id, Instant::now(), cx)
        .unwrap();
    for _ in 0..4 {
        pulse(&probe, cx);
    }
    assert!(probe.controller.borrow().is_open(&id));
    assert_eq!(generation(&probe, &id), attached);
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
    let queued = probe.owner.jobs.lock().unwrap().len();
    assert!(queued > 0, "physical release remains queued");
    let request = probe
        .owner
        .backend
        .command(Command::EnsureSessionRuntime {
            session: minipi_api::identity::SessionKey {
                workspace: probe.owner.workspace.clone(),
                session: id.clone(),
            },
        })
        .unwrap();
    pulse(&probe, cx);
    terminal_error(&request, ErrorCode::Stopping);
    assert_eq!(probe.owner.jobs.lock().unwrap().len(), queued);
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
    super::settle_backend(&probe, cx);
    assert!(!probe.controller.borrow().is_open(&id));
    assert_eq!(
        probe.owner.runtime.lock().unwrap().stop_calls,
        [(id, attached)]
    );
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
    assert!(probe.owner.jobs.lock().unwrap().is_empty());
}
