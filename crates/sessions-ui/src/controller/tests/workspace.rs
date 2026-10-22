//! Workspace switch and release are typed Backend commands and queries.
//!
//! Preparation captures the exact leases and openings of the retained
//! sessions; approval, validation, commitment and progress are original
//! Backend requests for the same session identities. Nothing here fabricates
//! execution: every stop is observed on the runtime spy and every capture on a
//! retained completion.

use super::WorkerCell;
use super::{
    ClosePhase, CloseRequest, CommandFeedback, PiEvent, RuntimeState, RuntimeStopOutcome,
    SessionId, StopDirective, TestAppContext, attach, drain_all, generation, open, pi_event, probe,
    push_event, resource_entity,
};
use minipi_api::{
    BackendError, Command, CommandResult, ErrorCode, Query, QueryResult, RequestHandle,
    RequestPoll, SessionKey, commands::ReleasePreparation, identity::PreparationToken,
    snapshots::ReleaseProgress,
};

fn settle_without_jobs<T: Clone>(
    probe: &super::Probe,
    request: &RequestHandle<T>,
) -> Result<T, BackendError> {
    for _ in 0..16 {
        if let RequestPoll::Ready(result) = request.try_poll().unwrap() {
            return result;
        }
        probe.owner.worker.borrow_mut().pump();
    }
    panic!("request did not settle while original worker closures were held");
}

#[gpui_kit::test]
fn workspace_release_retains_original_commit_until_exact_stop_runs(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let live = SessionId::new("held-live");
    let dormant = SessionId::new("held-dormant");
    open(&probe, cx, &live.0);
    attach(&probe, cx, &live);
    super::settle_settings(&probe, &live, cx);
    push_event(
        &probe,
        pi_event(&live, generation(&probe, &live), PiEvent::AgentSettled),
    );
    super::settle_backend(&probe, cx);
    open(&probe, cx, &dormant.0);
    super::settle_opening(&probe, &dormant, cx);
    let preparation = prepare_release(&probe);
    let lease = preparation
        .leases
        .iter()
        .find(|lease| lease.session.session == live)
        .unwrap()
        .clone();
    assert_eq!(lease.generation, generation(&probe, &live));
    assert!(
        preparation
            .openings
            .iter()
            .any(|o| o.session.session == dormant && o.lease.is_none())
    );
    validate_capture(&probe, &preparation.token).unwrap();
    assert_eq!(
        commit_immediately(&probe, &preparation.token)
            .unwrap_err()
            .code,
        ErrorCode::Rejected
    );
    approve_release(&probe, &preparation).unwrap();
    let commit = commit_request(&probe, &preparation.token);
    probe.owner.worker.borrow_mut().pump();
    probe.owner.worker.borrow_mut().pump();
    let progress_request = backend(&probe)
        .query(Query::WorkspaceReleaseProgress {
            token: preparation.token.clone(),
        })
        .unwrap();
    let QueryResult::ReleaseProgress(progress) =
        settle_without_jobs(&probe, &progress_request).unwrap()
    else {
        panic!("progress")
    };
    assert!(matches!(commit.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(progress.pending, vec![lease.clone()]);
    assert!(progress.released.is_empty());
    assert!(progress.failures.is_empty());
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
    let gone = backend(&probe)
        .query(Query::Session {
            session: session_key(&probe, &dormant),
        })
        .unwrap();
    assert_eq!(
        settle_without_jobs(&probe, &gone).unwrap_err().code,
        ErrorCode::NotOpen
    );
    let retained = backend(&probe)
        .query(Query::Session {
            session: session_key(&probe, &live),
        })
        .unwrap();
    assert!(settle_without_jobs(&probe, &retained).is_ok());
    assert!(matches!(
        settle(&probe, &commit).unwrap(),
        CommandResult::Applied { .. }
    ));
    let progress = release_progress(&probe, &preparation.token).unwrap();
    assert!(progress.pending.is_empty());
    assert_eq!(progress.released, vec![lease.clone()]);
    assert!(progress.failures.is_empty());
    assert_eq!(
        probe.owner.runtime.lock().unwrap().stop_calls,
        [(live, lease.generation)]
    );
}

#[gpui_kit::test]
fn workspace_preparation_refuses_actually_running_start_until_close_retires_it(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("held-start");
    open(&probe, cx, &id.0);
    super::settle_opening(&probe, &id, cx);
    super::run_jobs(&probe);
    let start_request = std::thread::scope(|scope| {
        let (run, receive) =
            std::sync::mpsc::sync_channel::<minipi_backend::sessions::service::WorkerJob>(1);
        let (entered, acquired) = std::sync::mpsc::sync_channel(1);
        let (release, resume) = std::sync::mpsc::sync_channel(1);
        struct Release(std::sync::mpsc::SyncSender<()>);
        impl Drop for Release {
            fn drop(&mut self) {
                let _ = self.0.try_send(());
            }
        }
        let _release = Release(release);
        *probe.owner.start_pause.lock().unwrap() = Some((entered, resume));
        *probe.owner.start_dispatch.lock().unwrap() = Some((run, acquired));
        scope.spawn(move || {
            receive
                .recv_timeout(super::Duration::from_secs(2))
                .expect("original start job")()
        });
        let original_start = backend(&probe)
            .command(Command::EnsureSessionRuntime {
                session: session_key(&probe, &id),
            })
            .unwrap();
        probe.owner.worker.borrow_mut().run_once();
        assert!(
            probe.owner.start_dispatch.lock().unwrap().is_none(),
            "start entered adapter and is held"
        );
        let preparation = backend(&probe)
            .command(Command::PrepareWorkspaceRelease {
                workspace: probe.owner.workspace.clone(),
            })
            .expect("workspace preparation admitted");
        assert_eq!(
            settle_without_jobs(&probe, &preparation).unwrap_err().code,
            ErrorCode::Starting
        );
        probe.controller.borrow_mut().adopt(cx);
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .request_close(&id, super::Instant::now(), cx),
            Some(CloseRequest::AwaitDecision)
        );
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .confirm_stop_and_close(&id, super::Instant::now(), cx),
            Ok(StopDirective::AlreadyStopping)
        );
        probe.owner.worker.borrow_mut().pump();
        probe.controller.borrow_mut().adopt(cx);
        let close = probe.controller.borrow().backend_close_key(&id).unwrap();
        assert!(
            matches!(probe.controller.borrow().backend_close_status(&close), Some(super::super::authority::CloseDecisionStatus::Refused(error)) if error.code == ErrorCode::Starting)
        );
        assert!(
            probe
                .controller
                .borrow_mut()
                .withdraw_native_preparation(&id, cx)
        );
        assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
        assert!(matches!(
            original_start.try_poll().unwrap(),
            RequestPoll::Pending
        ));
        original_start
    });
    super::settle_backend(&probe, cx);
    super::settle_settings(&probe, &id, cx);
    let live = generation(&probe, &id);
    let RequestPoll::Ready(Ok(CommandResult::RuntimeAttached { lease: started })) =
        start_request.try_poll().unwrap()
    else {
        panic!("same original start must attach its allocated lease")
    };
    assert_eq!(started.service, backend(&probe).identity());
    assert_eq!(started.session, session_key(&probe, &id));
    assert_eq!(started.generation, live);
    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    super::settle_backend(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .request_close(&id, super::Instant::now(), cx),
        Some(CloseRequest::ReleaseRuntime { generation: live })
    );
    super::settle_backend(&probe, cx);
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert_eq!(runtime.start_attempts.len(), 1);
    let attempt = runtime.start_attempts[0].clone();
    assert_eq!(attempt.session, id);
    let allocated = attempt.result.expect("original allocated generation");
    assert_eq!(allocated, live);
    assert_eq!(attempt.workspace, probe._session_root.path());
    assert_eq!(attempt.root, probe._session_root.path());
    assert_eq!(runtime.stop_calls, [(id.clone(), allocated)]);
    assert!(!runtime.running.contains_key(&id));
    assert!(!runtime.reserved.contains_key(&id));
    drop(runtime);
    assert_eq!(
        session_retained(&probe, &id).unwrap_err().code,
        ErrorCode::NotOpen
    );
    super::settle_backend(&probe, cx);
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(
        runtime.start_attempts.len(),
        1,
        "late completion cannot allocate new owner"
    );
    assert_eq!(runtime.stop_calls, [(id.clone(), allocated)]);
    assert!(!runtime.running.contains_key(&id));
    assert!(!runtime.reserved.contains_key(&id));
}

fn backend(probe: &super::Probe) -> minipi_api::BackendHandle {
    probe.owner.backend.handle()
}

fn session_key(probe: &super::Probe, id: &SessionId) -> SessionKey {
    SessionKey {
        workspace: probe.owner.workspace.clone(),
        session: id.clone(),
    }
}

/// Advances the real Backend until the original request has a terminal outcome.
fn settle<T: Clone>(probe: &super::Probe, request: &RequestHandle<T>) -> Result<T, BackendError> {
    for _ in 0..16 {
        if let RequestPoll::Ready(result) = request.try_poll().expect("retained request") {
            return result;
        }
        super::pump_backend(probe);
    }
    panic!("the Backend retained no terminal outcome for this request");
}

fn prepare_request(probe: &super::Probe) -> Result<ReleasePreparation, BackendError> {
    let request = backend(probe)
        .command(Command::PrepareWorkspaceRelease {
            workspace: probe.owner.workspace.clone(),
        })
        .expect("workspace preparation admitted");
    match settle(probe, &request)? {
        CommandResult::Prepared(preparation) => Ok(preparation),
        other => panic!("unexpected workspace preparation: {other:?}"),
    }
}

fn prepare_release(probe: &super::Probe) -> ReleasePreparation {
    prepare_request(probe).expect("the workspace preparation captures the retained sessions")
}

fn approve_with(
    probe: &super::Probe,
    token: &PreparationToken,
    leases: &[minipi_api::identity::RuntimeLease],
) -> Result<CommandResult, BackendError> {
    let request = backend(probe)
        .command(Command::ApproveWorkspaceRelease {
            token: token.clone(),
            leases: leases.to_vec(),
        })
        .expect("workspace approval admitted");
    settle(probe, &request)
}

fn approve_release(
    probe: &super::Probe,
    preparation: &ReleasePreparation,
) -> Result<CommandResult, BackendError> {
    approve_with(probe, &preparation.token, &preparation.leases)
}

fn validate_capture(
    probe: &super::Probe,
    token: &PreparationToken,
) -> Result<ReleasePreparation, BackendError> {
    let request = backend(probe)
        .query(Query::ValidateWorkspaceRelease {
            token: token.clone(),
        })
        .expect("workspace validation admitted");
    match settle(probe, &request)? {
        QueryResult::ReleaseValidated(preparation) => Ok(preparation),
        other => panic!("unexpected workspace validation: {other:?}"),
    }
}

fn cancel_release(
    probe: &super::Probe,
    token: &PreparationToken,
) -> Result<CommandResult, BackendError> {
    let request = backend(probe)
        .command(Command::CancelWorkspaceRelease {
            token: token.clone(),
        })
        .expect("workspace cancellation admitted");
    settle(probe, &request)
}

/// The original commitment receipt completes only when the captured resources
/// have terminal release outcomes.
fn commit_request(probe: &super::Probe, token: &PreparationToken) -> RequestHandle<CommandResult> {
    backend(probe)
        .command(Command::CommitWorkspaceRelease {
            token: token.clone(),
        })
        .expect("workspace commitment admitted")
}

fn commit_immediately(
    probe: &super::Probe,
    token: &PreparationToken,
) -> Result<CommandResult, BackendError> {
    let request = commit_request(probe, token);
    settle(probe, &request)
}

fn release_progress(
    probe: &super::Probe,
    token: &PreparationToken,
) -> Result<ReleaseProgress, BackendError> {
    let request = backend(probe)
        .query(Query::WorkspaceReleaseProgress {
            token: token.clone(),
        })
        .expect("workspace progress admitted");
    match settle(probe, &request)? {
        QueryResult::ReleaseProgress(progress) => Ok(progress),
        other => panic!("unexpected workspace release progress: {other:?}"),
    }
}

/// Whether the Backend still retains this session identity.
fn session_retained(probe: &super::Probe, id: &SessionId) -> Result<(), BackendError> {
    let request = backend(probe)
        .query(Query::Session {
            session: session_key(probe, id),
        })
        .expect("session query admitted");
    settle(probe, &request).map(|_| ())
}

#[gpui_kit::test]
fn workspace_switch_preflight_and_cancel_leave_both_runtimes_intact(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let active = SessionId::new("active");
    let idle = SessionId::new("idle");
    open(&probe, cx, "active");
    super::settle_opening(&probe, &active, cx);
    attach(&probe, cx, &active);
    super::settle_settings(&probe, &active, cx);
    open(&probe, cx, "idle");
    super::settle_opening(&probe, &idle, cx);
    attach(&probe, cx, &idle);
    // The attached runtime's startup settings reads settle before the session
    // can report no retained work.
    super::settle_settings(&probe, &idle, cx);
    // The idle session completed its own turn and settled.
    push_event(
        &probe,
        pi_event(&idle, generation(&probe, &idle), PiEvent::AgentStart),
    );
    drain_all(&probe, cx);
    push_event(
        &probe,
        pi_event(&idle, generation(&probe, &idle), PiEvent::AgentSettled),
    );
    drain_all(&probe, cx);
    super::expect_runtime_state(&probe, cx, &idle, RuntimeState::Idle);
    // The active session owns a live turn.
    push_event(
        &probe,
        pi_event(&active, generation(&probe, &active), PiEvent::AgentStart),
    );
    drain_all(&probe, cx);
    drain_all(&probe, cx);
    super::expect_runtime_state(&probe, cx, &active, RuntimeState::Running);
    let active_generation = generation(&probe, &active);
    let idle_generation = generation(&probe, &idle);

    // Preflight captures exactly the generations the sessions own now, and
    // stops or releases nothing.
    let preparation = prepare_release(&probe);
    let active_lease = preparation
        .leases
        .iter()
        .find(|lease| lease.session.session == active)
        .expect("the working session is captured");
    assert_eq!(active_lease.generation, active_generation);
    assert!(preparation.openings.iter().any(|opening| {
        opening.session.session == idle
            && opening.lease.as_ref().map(|lease| lease.generation) == Some(idle_generation)
    }));
    // The retained presentation owns the decision: a session with retained work
    // needs an owner approval before its captured generation may be stopped,
    // while a settled session is already ready.
    assert!(resource_entity(&probe, &active).read_with(cx, |r, _| r.has_retained_work()));
    assert!(!resource_entity(&probe, &idle).read_with(cx, |r, _| r.has_retained_work()));

    // Validation repeats the complete capture before any effect.
    let validated = validate_capture(&probe, &preparation.token).expect("the capture is current");
    assert_eq!(validated.token, preparation.token);
    assert_eq!(validated.leases, preparation.leases);
    assert_eq!(validated.openings, preparation.openings);

    approve_release(&probe, &preparation).expect("the owner approves the captured release");

    // A prepared release refuses prompts through the Backend.
    let submitted = probe
        .controller
        .borrow_mut()
        .submit_prompt(&active, "work after approval", cx);
    assert!(
        matches!(submitted, Ok(_) | Err(CommandFeedback::Deferred)),
        "the Backend admits the prompt request: {submitted:?}"
    );
    probe.controller.borrow_mut().advance(cx);
    probe.controller.borrow_mut().advance(cx);
    assert_eq!(
        probe
            .owner
            .runtime
            .lock()
            .expect("fake runtime")
            .command_types()
            .iter()
            .filter(|kind| kind.as_str() == "prompt")
            .count(),
        0,
        "a session prepared for release refuses prompts"
    );

    // No frame between preparation and cancellation stops either runtime.
    probe.controller.borrow_mut().advance(cx);
    assert!(
        probe
            .owner
            .runtime
            .lock()
            .expect("fake runtime")
            .stop_calls
            .is_empty()
    );

    cancel_release(&probe, &preparation.token).expect("the preparation is withdrawn");
    assert!(
        probe
            .owner
            .runtime
            .lock()
            .expect("fake runtime")
            .stop_calls
            .is_empty()
    );
    assert!(probe.controller.borrow().is_open(&active));
    assert!(probe.controller.borrow().is_open(&idle));
    assert!(resource_entity(&probe, &active).read_with(cx, |r, _| r.has_runtime()));
    assert!(resource_entity(&probe, &idle).read_with(cx, |r, _| r.has_runtime()));
    assert_eq!(generation(&probe, &active), active_generation);
    assert_eq!(generation(&probe, &idle), idle_generation);
    // The withdrawn token retains no release and no queued work.
    assert_eq!(
        release_progress(&probe, &preparation.token)
            .expect_err("the withdrawn preparation is gone")
            .code,
        ErrorCode::NotFound
    );
    assert!(probe.owner.jobs.lock().unwrap().is_empty());
}

#[gpui_kit::test]
#[ignore = "B5: workspace release scheduling and the released/live distinction across bounded steps are owned by \
            minipi-backend::backend::release; authority-owner port required"]
fn workspace_switch_commit_reports_only_exact_acked_resources(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let live = SessionId::new("live");
    let dormant = SessionId::new("dormant");
    open(&probe, cx, "live");
    attach(&probe, cx, &live);
    push_event(
        &probe,
        pi_event(&live, generation(&probe, &live), PiEvent::AgentSettled),
    );
    drain_all(&probe, cx);
    drain_all(&probe, cx);
    // A dormant identity is retained without a runtime.
    open(&probe, cx, "dormant");
    let live_generation = generation(&probe, &live);

    // A token that was never prepared retains no release.
    let unknown = PreparationToken {
        service: backend(&probe).identity(),
        sequence: 4096,
        revision: 4096,
    };
    assert_eq!(
        release_progress(&probe, &unknown)
            .expect_err("no preparation is retained for this token")
            .code,
        ErrorCode::NotFound
    );

    let preparation = prepare_release(&probe);
    let live_lease = preparation
        .leases
        .iter()
        .find(|lease| lease.session.session == live)
        .expect("the live session is captured")
        .clone();
    assert_eq!(live_lease.generation, live_generation);
    let dormant_opening = preparation
        .openings
        .iter()
        .find(|opening| opening.session.session == dormant)
        .expect("the dormant session is a captured resource");
    assert!(
        dormant_opening.lease.is_none(),
        "a dormant identity owns no generation to stop"
    );
    let validated = validate_capture(&probe, &preparation.token).expect("the capture is current");
    assert_eq!(validated.leases, preparation.leases);
    assert_eq!(validated.openings, preparation.openings);

    // Approval gates the release: an unapproved commitment is refused.
    assert_eq!(
        commit_immediately(&probe, &preparation.token)
            .expect_err("approval gates the release")
            .code,
        ErrorCode::Rejected
    );
    approve_release(&probe, &preparation).expect("the exact capture is approved");

    // The commitment reports the captured resources, and the dormant one is
    // released without a stop.
    let commit = commit_request(&probe, &preparation.token);
    // The commitment is scheduled by a bounded Backend step; wait for the stop
    // to become pending rather than assuming a single step.
    let mut progress = release_progress(&probe, &preparation.token).expect("progress is retained");
    for _ in 0..16 {
        if progress.pending.contains(&live_lease) {
            break;
        }
        super::pump_backend(&probe);
        progress = release_progress(&probe, &preparation.token).expect("progress is retained");
    }
    assert!(progress.pending.contains(&live_lease));
    assert!(progress.released.is_empty());
    assert_eq!(
        session_retained(&probe, &dormant)
            .expect_err("the dormant session is released")
            .code,
        ErrorCode::NotOpen
    );
    assert!(session_retained(&probe, &live).is_ok());

    // The captured stop completes on a bounded Backend step.
    match settle(&probe, &commit).expect("the release completed") {
        CommandResult::Applied { .. } => {}
        other => panic!("unexpected workspace release completion: {other:?}"),
    }
    let progress = release_progress(&probe, &preparation.token).expect("terminal progress");
    assert!(progress.pending.is_empty());
    assert!(progress.released.contains(&live_lease));
    assert!(progress.failures.is_empty());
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
        push_event(
            &probe,
            pi_event(id, generation(&probe, id), PiEvent::AgentStart),
        );
        drain_all(&probe, cx);
        drain_all(&probe, cx);
        super::expect_runtime_state(&probe, cx, id, RuntimeState::Running);
    }
    let first_generation = generation(&probe, &first);
    let second_generation = generation(&probe, &second);
    let first_resource = resource_entity(&probe, &first);

    let preparation = prepare_release(&probe);
    assert!(
        preparation.leases.iter().any(|lease| {
            lease.session.session == first && lease.generation == first_generation
        })
    );
    assert!(
        preparation.leases.iter().any(|lease| {
            lease.session.session == second && lease.generation == second_generation
        })
    );

    // A different token revision is stale.
    let mut stale = preparation.token.clone();
    stale.revision = stale.revision.wrapping_add(1);
    assert_eq!(
        approve_with(&probe, &stale, &preparation.leases)
            .expect_err("the preparation revision changed")
            .code,
        ErrorCode::StaleRevision
    );
    // Approval must name the exact captured lease set.
    let mut partial = preparation.leases.clone();
    partial.pop();
    assert_eq!(
        approve_with(&probe, &preparation.token, &partial)
            .expect_err("the approved lease set changed")
            .code,
        ErrorCode::StaleGeneration
    );

    approve_release(&probe, &preparation).expect("the exact capture is approved");
    let validated = validate_capture(&probe, &preparation.token).expect("the capture is valid");
    assert_eq!(validated.leases, preparation.leases);
    // All preflight precedes release: nothing is stopped or closed yet.
    assert_eq!(
        first_resource.read_with(cx, |resource, _| resource.close_phase()),
        ClosePhase::Open
    );
    assert!(
        probe
            .owner
            .runtime
            .lock()
            .expect("fake runtime")
            .stop_calls
            .is_empty()
    );
    assert!(probe.owner.jobs.lock().unwrap().is_empty());

    cancel_release(&probe, &preparation.token).expect("the approval is reversible");
    assert_eq!(
        probe
            .controller
            .borrow()
            .resource(&first)
            .unwrap()
            .entity_id(),
        first_resource.entity_id()
    );
    assert_eq!(
        first_resource.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(first_generation)
    );
    assert!(
        probe
            .owner
            .runtime
            .lock()
            .expect("fake runtime")
            .stop_calls
            .is_empty()
    );
}

#[gpui_kit::test]
#[ignore = "B5: a start intent that outlives one bounded step is owned by \
            minipi-backend::backend::preparation_admission; authority-owner port required"]
fn workspace_switch_rejects_startup_and_waits_for_retiring_start(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("starting");
    open(&probe, cx, &id.0);
    // The start intent is admitted without a frame, so it still owns
    // preparation admission when the same bounded step prepares the workspace.
    probe
        .controller
        .borrow_mut()
        .ensure_session_runtime(&id)
        .expect("the start request is accepted");
    assert_eq!(
        prepare_request(&probe)
            .expect_err("the start owns preparation admission")
            .code,
        ErrorCode::Starting
    );

    // The close protocol keeps its own decision for this identity.
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .request_close(&id, super::Instant::now(), cx),
        Some(CloseRequest::AwaitDecision)
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .confirm_stop_and_close(&id, super::Instant::now(), cx),
        Ok(StopDirective::AlreadyStopping),
        "a start in flight owns no attached generation to stop"
    );
    // Once the start retires the identity is released, so nothing can capture
    // it any more.
    super::pump_backend(&probe);
    super::pump_backend(&probe);
    assert_eq!(
        session_retained(&probe, &id)
            .expect_err("the released identity is gone")
            .code,
        ErrorCode::NotOpen
    );
}

#[gpui_kit::test]
fn workspace_switch_timeout_does_not_undo_a_preceding_dormant_release(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let live = SessionId::new("live");
    let dormant = SessionId::new("dormant");
    open(&probe, cx, &live.0);
    attach(&probe, cx, &live);
    push_event(
        &probe,
        pi_event(&live, generation(&probe, &live), PiEvent::AgentSettled),
    );
    drain_all(&probe, cx);
    drain_all(&probe, cx);
    open(&probe, cx, &dormant.0);
    let generation = generation(&probe, &live);

    let preparation = prepare_release(&probe);
    let live_lease = preparation
        .leases
        .iter()
        .find(|lease| lease.session.session == live)
        .expect("the live session is captured")
        .clone();
    validate_capture(&probe, &preparation.token).expect("the capture is current");
    approve_release(&probe, &preparation).expect("the exact capture is approved");

    // The captured stop times out for exactly this generation.
    probe.owner.runtime.lock().unwrap().stop_outcome = Some(RuntimeStopOutcome::TimedOut {
        session_id: live.clone(),
        generation,
    });
    let commit = commit_request(&probe, &preparation.token);
    let failure = settle(&probe, &commit).expect_err("the release reports its failed resource");
    assert_eq!(failure.code, ErrorCode::PartialTeardown);

    // The dormant resource was released without a stop and stays released.
    assert_eq!(
        session_retained(&probe, &dormant)
            .expect_err("the dormant session is released")
            .code,
        ErrorCode::NotOpen
    );
    let progress = release_progress(&probe, &preparation.token).expect("terminal progress");
    assert!(progress.released.is_empty());
    assert!(progress.pending.is_empty());
    assert_eq!(progress.failures.len(), 1);
    assert_eq!(progress.failures[0].code, ErrorCode::DeadlineExceeded);
    assert_eq!(
        progress.failures[0].resource.as_deref(),
        Some(&minipi_api::identity::ResourceKey::Session(session_key(
            &probe, &live
        ))),
        "the failure names the captured session"
    );
    // The live identity keeps its runtime: a timed out release is not a stop.
    assert_eq!(live_lease.generation, generation);
    assert!(session_retained(&probe, &live).is_ok());
    assert!(resource_entity(&probe, &live).read_with(cx, |resource, _| resource.has_runtime()));

    // Settling the stop afterwards never undoes the released resources.
    probe.owner.runtime.lock().unwrap().stop_outcome = None;
    super::pump_backend(&probe);
    super::pump_backend(&probe);
    let progress = release_progress(&probe, &preparation.token).expect("terminal progress");
    assert!(progress.released.is_empty());
    assert_eq!(progress.failures.len(), 1);
    assert_eq!(
        session_retained(&probe, &dormant)
            .expect_err("the dormant session stays released")
            .code,
        ErrorCode::NotOpen
    );
}

#[gpui_kit::test]
fn workspace_switch_mismatched_stop_is_reported_as_failure(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("live");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    push_event(
        &probe,
        pi_event(&id, generation(&probe, &id), PiEvent::AgentSettled),
    );
    drain_all(&probe, cx);
    drain_all(&probe, cx);
    let generation = generation(&probe, &id);

    let preparation = prepare_release(&probe);
    validate_capture(&probe, &preparation.token).expect("the capture is current");
    approve_release(&probe, &preparation).expect("the exact capture is approved");

    // The runtime is replaced after the capture was approved. Commitment
    // revalidates the captured generation instead of stopping a stranger.
    probe
        .owner
        .runtime
        .lock()
        .unwrap()
        .running
        .insert(id.clone(), generation + 1);
    assert_eq!(
        commit_immediately(&probe, &preparation.token)
            .expect_err("the captured generation is revalidated")
            .code,
        ErrorCode::StaleGeneration
    );
    assert!(
        probe
            .owner
            .runtime
            .lock()
            .expect("fake runtime")
            .stop_calls
            .is_empty(),
        "a mismatched generation schedules no stop"
    );
    assert!(
        session_retained(&probe, &id).is_ok(),
        "the session stays retained after a refused release"
    );
}
