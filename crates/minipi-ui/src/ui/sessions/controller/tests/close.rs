use super::{
    ClosePhase, CloseRequest, Instant, RuntimeState, RuntimeStopOutcome, SessionId, StopDirective,
    TestAppContext, attach, drain_all, generation, open, probe, replace_generation,
    resource_entity, run_jobs,
};

#[gpui_kit::test]
fn product_close_of_idle_attached_runtime_waits_for_matching_stop_ack(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Idle)
    });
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
            .controller
            .borrow()
            .runtime
            .lock()
            .expect("fake runtime")
            .stop_calls
            .is_empty()
    );
    assert_eq!(run_jobs(&probe), 1);
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .expect("fake runtime")
            .stop_calls,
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
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Idle)
    });

    assert!(matches!(
        probe.controller.borrow_mut().end(&id, Instant::now(), cx),
        Some(CloseRequest::ReleaseRuntime { .. })
    ));
    assert_eq!(
        probe.controller.borrow_mut().end(&id, Instant::now(), cx),
        Some(CloseRequest::AlreadyClosing)
    );
    assert_eq!(
        probe.jobs.lock().expect("worker job queue").len(),
        1,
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
    resource.update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Running);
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
        probe.jobs.lock().expect("worker job queue").len(),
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
            .controller
            .borrow()
            .runtime
            .lock()
            .expect("fake runtime")
            .stop_calls
            .is_empty()
    );
    assert!(probe.controller.borrow().is_open(&id));
    assert_eq!(
        probe.jobs.lock().expect("worker job queue").len(),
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
    resource.update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Running)
    });
    let runtime_generation = generation(&probe, &id);
    let now = Instant::now();

    assert_eq!(
        probe.controller.borrow_mut().end(&id, now, cx),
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
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Stopping
    );
    // Stop is abort first, then bounded process shutdown on a worker.
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .expect("fake runtime")
            .command_types()
            .last()
            .map(String::as_str),
        Some("abort")
    );
    assert_eq!(run_jobs(&probe), 1);
    drain_all(&probe, cx);
    assert!(!probe.controller.borrow().is_open(&id));
}

#[gpui_kit::test]
fn a_timed_out_stop_keeps_the_reservation_and_resource_then_retries(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Idle)
    });
    let runtime_generation = generation(&probe, &id);

    // The process outlives the graceful window; the fake keeps it reserved.
    {
        let controller = probe.controller.borrow();
        let mut runtime = controller.runtime.lock().expect("fake runtime");
        runtime.reserved.insert(id.clone(), runtime_generation);
        runtime.stop_outcome = Some(RuntimeStopOutcome::TimedOut {
            session_id: id.clone(),
            generation: runtime_generation,
        });
    }
    assert_eq!(
        probe.controller.borrow_mut().end(&id, Instant::now(), cx),
        Some(CloseRequest::ReleaseRuntime {
            generation: runtime_generation
        })
    );
    assert_eq!(run_jobs(&probe), 1);
    drain_all(&probe, cx);

    // The timeout is not an exit acknowledgement: the reservation and the
    // resource both survive, and a bounded retry was scheduled.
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
            .controller
            .borrow()
            .runtime
            .lock()
            .expect("fake runtime")
            .stop_calls
            .len(),
        1
    );

    // The retry succeeds; only then is the resource released.
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .expect("fake runtime")
        .stop_outcome = None;
    run_jobs(&probe);
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .expect("fake runtime")
            .stop_calls
            .len(),
        2
    );
    drain_all(&probe, cx);
    assert!(!probe.controller.borrow().is_open(&id));
    assert_eq!(
        resource.read_with(cx, |r, _| r.close_phase()),
        ClosePhase::Closed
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

    probe
        .controller
        .borrow()
        .stop_tx
        .send(RuntimeStopOutcome::Stopped {
            session_id: id.clone(),
            generation: first,
            code: Some(0),
        })
        .expect("queued");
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
fn a_stop_completion_for_another_generation_leaves_a_pending_close_open(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let (first, second) = replace_generation(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Idle)
    });

    assert_eq!(
        probe.controller.borrow_mut().end(&id, Instant::now(), cx),
        Some(CloseRequest::ReleaseRuntime { generation: second })
    );
    probe
        .controller
        .borrow()
        .stop_tx
        .send(RuntimeStopOutcome::Stopped {
            session_id: id.clone(),
            generation: first,
            code: Some(0),
        })
        .expect("queued");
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
