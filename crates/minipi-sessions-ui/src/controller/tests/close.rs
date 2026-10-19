use super::{
    ClosePhase, CloseRequest, Instant, Probe, SessionId, StopDirective, TestAppContext,
    VisualTestContext, attach, drain_all, generation, open, pi_event, probe, replace_generation,
    resource_entity, run_jobs, settle_settings,
};
use crate::pi::protocol::PiEvent;
use minipi_api::Backend as _;
use std::time::Duration;

/// An attached runtime whose native turn has settled and whose settings are
/// idle is the product's "idle attached runtime".
fn idle(probe: &Probe, id: &SessionId, cx: &mut VisualTestContext) {
    settle_settings(probe, id, cx);
    probe.controller.borrow_mut().route_event(
        pi_event(id, generation(probe, id), PiEvent::AgentSettled),
        cx,
    );
}

fn running(probe: &Probe, id: &SessionId, cx: &mut VisualTestContext) {
    settle_settings(probe, id, cx);
    probe
        .controller
        .borrow_mut()
        .route_event(pi_event(id, generation(probe, id), PiEvent::AgentStart), cx);
}

/// One typed Backend release for an exact generation, driven to its receipt.
fn release(
    probe: &Probe,
    id: &SessionId,
    generation: u64,
) -> Result<minipi_api::CommandResult, minipi_api::BackendError> {
    let (workspace, service) = {
        let controller = probe.controller.borrow();
        let (workspace, service) = controller.typed_client_scope().expect("typed scope");
        (workspace.clone(), service.clone())
    };
    let request = probe
        .owner
        .backend
        .command(minipi_api::Command::ReleaseSession {
            lease: minipi_api::identity::RuntimeLease {
                service,
                session: minipi_api::identity::SessionKey {
                    workspace,
                    session: id.clone(),
                },
                generation,
            },
        })
        .expect("the release request is admitted");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        probe.controller.borrow_mut().step();
        match request.try_poll().expect("retained release request") {
            minipi_api::RequestPoll::Pending => {
                assert!(Instant::now() < deadline, "the release receipt completed");
                std::thread::yield_now();
            }
            minipi_api::RequestPoll::Ready(result) => return result,
        }
    }
}

#[gpui_kit::test]
fn product_close_of_idle_attached_runtime_waits_for_matching_stop_ack(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    idle(&probe, &id, cx);
    let runtime_generation = generation(&probe, &id);

    // The product tab close callback enters the controller, not the
    // panel's directive-only request_close method. No decision prompt is
    // raised for an idle attached runtime.
    let request = probe
        .controller
        .borrow_mut()
        .request_close(&id, Instant::now(), cx);
    assert_eq!(
        request,
        Some(CloseRequest::ReleaseRuntime {
            generation: runtime_generation
        })
    );
    assert!(matches!(
        resource.read_with(cx, |r, _| r.close_phase()),
        ClosePhase::Stopping { .. }
    ));
    // The stop runs on a worker, never synchronously in the frame.
    assert!(
        probe
            .owner
            .runtime
            .lock()
            .expect("fake runtime")
            .stop_calls
            .is_empty()
    );
    assert!(
        run_jobs(&probe) >= 1,
        "the exact stop is dispatched by queued worker jobs"
    );
    assert_eq!(
        probe.owner.runtime.lock().expect("fake runtime").stop_calls,
        vec![(id.clone(), runtime_generation)]
    );
    // The worker returned, but the controller has not yet received its
    // generation-bearing acknowledgement. The tab is still retained.
    assert!(probe.controller.borrow().is_open(&id));
    assert!(matches!(
        resource.read_with(cx, |r, _| r.close_phase()),
        ClosePhase::Stopping { .. }
    ));
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.close_phase()),
        ClosePhase::Closed
    );
    assert!(!probe.controller.borrow().is_open(&id));
}

#[gpui_kit::test]
fn end_is_idempotent(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    idle(&probe, &id, cx);

    assert!(matches!(
        probe
            .controller
            .borrow_mut()
            .request_close(&id, Instant::now(), cx),
        Some(CloseRequest::ReleaseRuntime { .. })
    ));
    let scheduled = probe.owner.jobs.lock().expect("worker job queue").len();
    assert!(scheduled >= 1, "the first close schedules its preparation");
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .request_close(&id, Instant::now(), cx),
        Some(CloseRequest::AlreadyClosing)
    );
    assert_eq!(
        probe.owner.jobs.lock().expect("worker job queue").len(),
        scheduled,
        "a repeat End schedules no second stop"
    );
    assert!(probe.controller.borrow().is_open(&id));
}

#[gpui_kit::test]
fn canceling_an_active_close_changes_nothing(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    running(&probe, &id, cx);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "half typed".into();
    });
    let runtime_generation = generation(&probe, &id);

    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .request_close(&id, Instant::now(), cx),
        Some(CloseRequest::AwaitDecision)
    );
    assert!(matches!(
        resource.read_with(cx, |r, _| r.close_phase()),
        ClosePhase::Decision { .. }
    ));
    assert_eq!(
        probe.owner.jobs.lock().expect("worker job queue").len(),
        0,
        "an undecided close must not schedule a stop"
    );
    assert!(probe.controller.borrow_mut().cancel_close(&id, cx));
    assert_eq!(
        resource.read_with(cx, |r, _| r.close_phase()),
        ClosePhase::Open
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_generation()),
        Some(runtime_generation)
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "half typed"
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
    assert!(probe.controller.borrow().is_open(&id));
    assert_eq!(
        probe.owner.jobs.lock().expect("worker job queue").len(),
        0,
        "Cancel must not schedule a stop"
    );
}

#[gpui_kit::test]
fn confirm_stop_and_close_stops_the_live_generation(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    running(&probe, &id, cx);
    let runtime_generation = generation(&probe, &id);
    let now = Instant::now();

    assert_eq!(
        probe.controller.borrow_mut().request_close(&id, now, cx),
        Some(CloseRequest::AwaitDecision)
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .confirm_stop_and_close(&id, now, cx)
            .expect("confirmed"),
        StopDirective::Stop {
            generation: runtime_generation
        }
    );
    // The approved stop is presented as a bounded shutdown of exactly this
    // generation; the process is stopped by a worker, never in the frame.
    assert_eq!(
        resource.read_with(cx, |r, _| r.close_phase()),
        ClosePhase::Stopping {
            generation: runtime_generation,
            deadline: now + Duration::from_millis(750)
        }
    );
    assert_eq!(run_jobs(&probe), 1);
    drain_all(&probe, cx);
    assert!(!probe.controller.borrow().is_open(&id));
}

#[gpui_kit::test]
#[ignore = "B5: bounded stop retry moved to minipi_backend::sessions::service; needs authority-owner port"]
fn a_timed_out_stop_keeps_the_reservation_and_resource_then_retries(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    idle(&probe, &id, cx);
    let runtime_generation = generation(&probe, &id);

    // The process outlives the graceful window; the fake keeps it reserved.
    {
        let _controller = probe.controller.borrow();
        let mut runtime = probe.owner.runtime.lock().expect("fake runtime");
        runtime.reserved.insert(id.clone(), runtime_generation);
        runtime.stop_outcome = Some(super::RuntimeStopOutcome::TimedOut {
            session_id: id.clone(),
            generation: runtime_generation,
        });
    }
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .request_close(&id, Instant::now(), cx),
        Some(CloseRequest::ReleaseRuntime {
            generation: runtime_generation
        })
    );
    assert!(run_jobs(&probe) >= 1);
    drain_all(&probe, cx);

    // The timeout is not an exit acknowledgement: the reservation and the
    // resource both survive.
    assert!(probe.controller.borrow().is_open(&id));
    assert!(matches!(
        resource.read_with(cx, |r, _| r.close_phase()),
        ClosePhase::Stopping { .. }
    ));
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_generation()),
        Some(runtime_generation)
    );
    assert_eq!(
        probe
            .owner
            .runtime
            .lock()
            .expect("fake runtime")
            .stop_calls
            .len(),
        1
    );
}

#[gpui_kit::test]
fn a_stale_stop_result_never_releases_a_replacement_generation(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let (first, second) = replace_generation(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_generation()),
        Some(second)
    );

    // The superseded generation's acknowledgement reaches the Backend
    // authority, which refuses it before any release effect.
    let refused = release(&probe, &id, first).expect_err("a superseded stop is refused");
    assert_eq!(refused.code, minipi_api::ErrorCode::StaleGeneration);
    drain_all(&probe, cx);

    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_generation()),
        Some(second),
        "a superseded stop must not detach the replacement"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.close_phase()),
        ClosePhase::Open
    );
    assert!(probe.controller.borrow().is_open(&id));
}

#[gpui_kit::test]
#[ignore = "B5: staged stop acknowledgement and retry moved to minipi_backend::sessions::service; needs authority-owner port"]
fn a_stop_completion_for_another_generation_leaves_a_pending_close_open(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let (first, second) = replace_generation(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    idle(&probe, &id, cx);

    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .request_close(&id, Instant::now(), cx),
        Some(CloseRequest::ReleaseRuntime { generation: second })
    );
    let refused = release(&probe, &id, first).expect_err("a superseded stop is refused");
    assert_eq!(refused.code, minipi_api::ErrorCode::StaleGeneration);
    drain_all(&probe, cx);
    assert!(matches!(
        resource.read_with(cx, |r, _| r.close_phase()),
        ClosePhase::Stopping { .. }
    ));
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_generation()),
        Some(second)
    );
    assert!(probe.controller.borrow().is_open(&id));

    // The real acknowledgement releases it.
    run_jobs(&probe);
    drain_all(&probe, cx);
    assert!(!probe.controller.borrow().is_open(&id));
}
