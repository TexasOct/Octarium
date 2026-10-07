use super::{
    Arc, CommandFeedback, Duration, EVENT_BUDGET, EVENT_QUOTA, Instant, LIFECYCLE_QUOTA, Ordering,
    PiEvent, RuntimeEvent, RuntimeEventKind, RuntimeStopOutcome, SessionId, StartOutcome,
    TestAppContext, attach, diagnostics, drain_all, generation, open, pi_event, probe, push_event,
    resource_entity, run_jobs, run_next_job,
};

#[gpui_kit::test]
fn slow_poll_drains_startups_once_then_idle_tick_only_checks_idle_release(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, &id.0);
    let runtime = probe.controller.borrow().runtime.clone();
    let guard = runtime.lock().unwrap();
    assert_eq!(
        probe.controller.borrow_mut().ensure_runtime(&id, cx),
        Err(CommandFeedback::Busy)
    );
    let now = Instant::now();
    probe
        .controller
        .borrow_mut()
        .drain_with_budget(Duration::from_secs(1), || now, cx);
    assert_eq!(
        probe.controller.borrow().sessions[&id].host.start_retry,
        Some(1)
    );
    probe
        .controller
        .borrow_mut()
        .tick_idle(now, Duration::ZERO, cx);
    assert_eq!(
        probe.controller.borrow().sessions[&id].host.start_retry,
        Some(1),
        "a slow poll must not spend two retry attempts"
    );
    drop(guard);
    probe
        .controller
        .borrow_mut()
        .drain_with_budget(Duration::from_secs(1), || now, cx);
    assert_eq!(
        probe.jobs.lock().unwrap().len(),
        2,
        "one start and one poll"
    );
    assert_eq!(
        probe.controller.borrow().sessions[&id].host.start_retry,
        None
    );
}

#[gpui_kit::test]
fn event_after_empty_poll_wakes_one_frame_and_projects_only_matching_generation(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    let (wake_tx, wake_rx) = std::sync::mpsc::sync_channel(1);
    probe
        .controller
        .borrow_mut()
        .set_worker_wake(Arc::new(move || {
            let _ = wake_tx.try_send(());
        }));

    assert!(probe.controller.borrow_mut().request_poll());
    assert!(run_next_job(&probe), "the first poll runs on the worker");
    assert!(probe.controller.borrow_mut().receive_workers(cx));
    assert_eq!(wake_rx.try_recv(), Ok(()), "empty completion wakes once");
    assert!(wake_rx.try_recv().is_err());

    {
        let controller = probe.controller.borrow();
        let mut runtime = controller.runtime.lock().unwrap();
        runtime.enqueue_event(pi_event(
            &id,
            generation - 1,
            PiEvent::Diagnostic("stale event".into()),
        ));
        runtime.enqueue_event(pi_event(
            &id,
            generation,
            PiEvent::Diagnostic("late event".into()),
        ));
    }
    // The channel is AppView's capacity-one frame scheduling contract:
    // both producer notifications cost only one outstanding frame token.
    assert_eq!(wake_rx.try_recv(), Ok(()));
    assert!(wake_rx.try_recv().is_err());
    assert!(probe.controller.borrow_mut().request_poll());
    assert!(run_next_job(&probe));
    let result = drain_all(&probe, cx);
    assert_eq!(result.processed, 2);
    let diagnostics = diagnostics(&resource, cx);
    assert_eq!(
        diagnostics
            .iter()
            .filter(|d| d.contains("late event"))
            .count(),
        1
    );
    assert!(!diagnostics.iter().any(|d| d.contains("stale event")));
    assert!(result.poll_scheduled, "the next frame polls again");
}

#[gpui_kit::test]
fn enqueue_during_empty_poll_rearms_after_an_early_frame(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    let (wake_tx, wake_rx) = std::sync::mpsc::sync_channel(1);
    probe
        .controller
        .borrow_mut()
        .set_worker_wake(Arc::new(move || {
            let _ = wake_tx.try_send(());
        }));

    // The queued worker will return an empty result. Enqueue before it
    // runs, then consume the producer's frame token before the result is
    // available. Its snapshot still represents a poll that missed the
    // event, as can happen when a producer wakes during an active poll.
    assert!(probe.controller.borrow_mut().request_poll());
    let start_epoch = probe
        .controller
        .borrow()
        .event_wake_epoch
        .load(Ordering::SeqCst);
    let runtime = Arc::clone(&probe.controller.borrow().runtime);
    let event = pi_event(&id, generation, PiEvent::Diagnostic("raced event".into()));
    let callback = {
        let mut runtime = runtime.lock().unwrap();
        runtime.enqueue_event(event);
        runtime.event_ready_wake.clone().unwrap()
    };
    assert_eq!(wake_rx.try_recv(), Ok(()));
    // No controller borrow is taken by a producer callback. A held UI
    // borrow and repeated notifications still produce one frame token.
    let held_controller = probe.controller.borrow_mut();
    callback();
    callback();
    drop(held_controller);
    assert_eq!(wake_rx.try_recv(), Ok(()));
    assert!(wake_rx.try_recv().is_err());
    // Simulate an empty poll whose result arrives after the early frame.
    // The queued worker is replaced by a manually injected empty result,
    // while the fake's event remains available to the next worker poll.
    drop(probe.jobs.lock().unwrap().pop_front().expect("poll job"));
    probe
        .controller
        .borrow()
        .poll_tx
        .send((start_epoch, vec![]))
        .unwrap();
    let result = probe.controller.borrow_mut().drain(cx);
    assert_eq!(result.processed, 0);
    assert!(result.poll_scheduled, "late enqueue re-arms an empty poll");
    assert!(run_next_job(&probe));
    let result = probe.controller.borrow_mut().drain(cx);
    assert_eq!(result.processed, 1);
    assert_eq!(
        diagnostics(&resource, cx)
            .iter()
            .filter(|d| d.contains("raced event"))
            .count(),
        1
    );
}

#[gpui_kit::test]
fn installing_wake_while_runtime_is_locked_does_not_block(cx: &mut TestAppContext) {
    let (probe, _cx) = probe(cx);
    let runtime = Arc::clone(&probe.controller.borrow().runtime);
    let guard = runtime.lock().unwrap();
    let wake = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let callback = Arc::clone(&wake);
    probe
        .controller
        .borrow_mut()
        .set_worker_wake(Arc::new(move || {
            callback.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }));
    assert_eq!(probe.jobs.lock().unwrap().len(), 1);
    drop(guard);
    assert!(run_next_job(&probe));
    let event_callback = runtime.lock().unwrap().event_ready_wake.clone().unwrap();
    event_callback();
    assert!(wake.load(std::sync::atomic::Ordering::SeqCst) >= 1);
    // The GPUI window still retains its Harness/controller after `probe`
    // is dropped, so its callback cannot be used to assert teardown.
}

#[gpui_kit::test]
fn nonempty_poll_wakes_the_ui_and_reports_work(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let wake_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let wake = Arc::clone(&wake_count);
    probe
        .controller
        .borrow_mut()
        .set_worker_wake(Arc::new(move || {
            wake.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }));
    probe.controller.borrow_mut().request_poll();
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .queue_poll(vec![RuntimeEvent {
            session_id: SessionId::new("unopened"),
            generation: 1,
            kind: RuntimeEventKind::Stderr("queued".into()),
        }]);
    run_jobs(&probe);
    assert_eq!(wake_count.load(std::sync::atomic::Ordering::SeqCst), 1);
    let result = drain_all(&probe, cx);
    assert_eq!(result.processed, 1);
    assert!(result.needs_frame);
}

#[gpui_kit::test]
fn drain_defers_the_remainder_of_its_budget_and_reports_the_follow_up(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let runtime_generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    for index in 0..5 {
        push_event(
            &probe,
            pi_event(
                &id,
                runtime_generation,
                PiEvent::Diagnostic(format!("row {index}")),
            ),
        );
    }

    let clock_reads = std::cell::Cell::new(0);
    let start = Instant::now();
    let result = probe.controller.borrow_mut().drain_with_budget(
        Duration::from_millis(4),
        || {
            let reads = clock_reads.get() + 1;
            clock_reads.set(reads);
            start
                + if reads >= 2 {
                    Duration::from_millis(5)
                } else {
                    Duration::ZERO
                }
        },
        cx,
    );
    assert_eq!(
        result.processed, 1,
        "an over-budget event defers the remainder"
    );
    assert_eq!(result.deferred, 4);
    assert!(result.needs_frame, "deferred events need a follow-up frame");
    assert!(
        !result.poll_scheduled,
        "a non-empty queue applies backpressure instead of polling"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().timeline.len()),
        1
    );

    let result = drain_all(&probe, cx);
    assert_eq!(result.processed, 4);
    assert_eq!(result.deferred, 0);
    assert!(
        result.poll_scheduled,
        "an emptied queue schedules the next poll"
    );
    assert!(!result.needs_frame);
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().timeline.len()),
        5
    );
}

#[gpui_kit::test]
fn large_poll_retains_order_and_bounds_intake_and_projection(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let runtime_generation = generation(&probe, &id);
    let total = EVENT_QUOTA + 5;
    let batch = (0..total)
        .map(|index| {
            pi_event(
                &id,
                runtime_generation,
                PiEvent::Diagnostic(format!("batch {index}")),
            )
        })
        .collect();
    assert!(probe.controller.borrow_mut().request_poll());
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .queue_poll(batch);
    run_jobs(&probe);

    let reads = std::cell::Cell::new(0);
    let start = Instant::now();
    let result = probe.controller.borrow_mut().drain_with_budget(
        EVENT_BUDGET,
        || {
            let read = reads.get();
            reads.set(read + 1);
            start
                + if read >= 2 {
                    EVENT_BUDGET + Duration::from_millis(1)
                } else {
                    Duration::ZERO
                }
        },
        cx,
    );
    assert_eq!(result.processed, 1);
    assert_eq!(result.deferred, total - 1);
    assert!(result.needs_frame);
    let controller = probe.controller.borrow();
    assert_eq!(controller.events.len(), 0);
    assert_eq!(controller.poll_batch.len(), total - 1);
    drop(controller);
    assert!(!probe.controller.borrow_mut().request_poll());

    let result = drain_all(&probe, cx);
    assert_eq!(result.processed, EVENT_QUOTA);
    assert_eq!(result.deferred, 4);
    assert!(!probe.controller.borrow_mut().request_poll());
    let result = drain_all(&probe, cx);
    assert_eq!(result.processed, 4);
    assert_eq!(result.deferred, 0);
    assert!(
        result.poll_scheduled,
        "polling resumes only after the batch is consumed"
    );
    assert!(!probe.controller.borrow_mut().request_poll());

    let resource = resource_entity(&probe, &id);
    let texts: Vec<_> = resource.read_with(cx, |resource, _| {
        resource
            .conversation()
            .timeline
            .iter()
            .map(|item| format!("{item:?}"))
            .collect()
    });
    assert_eq!(texts.len(), total);
    for (index, text) in texts.iter().enumerate() {
        assert!(
            text.contains(&format!("batch {index}")),
            "out-of-order item {index}: {text}"
        );
    }
}

#[gpui_kit::test]
fn lifecycle_ack_is_serviced_while_poll_batch_is_deferred(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let generation = generation(&probe, &id);
    assert!(probe.controller.borrow_mut().request_poll());
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .queue_poll(
            (0..EVENT_QUOTA + 1)
                .map(|i| pi_event(&id, generation, PiEvent::Diagnostic(format!("event {i}"))))
                .collect(),
        );
    run_jobs(&probe);
    // An unrelated stop acknowledgement and an accepted start completion
    // must both be handled before the retained batch is exhausted.
    let token = 999;
    let next = SessionId::new("session-2");
    open(&probe, cx, "session-2");
    probe
        .controller
        .borrow_mut()
        .sessions
        .get_mut(&next)
        .unwrap()
        .host
        .start_token = Some(token);
    probe
        .controller
        .borrow()
        .start_tx
        .send(StartOutcome {
            session_id: next.clone(),
            token,
            result: Ok(42),
        })
        .unwrap();
    probe
        .controller
        .borrow()
        .stop_tx
        .send(RuntimeStopOutcome::Stopped {
            session_id: id.clone(),
            generation,
            code: None,
        })
        .unwrap();
    let result = probe
        .controller
        .borrow_mut()
        .drain_with_budget(Duration::ZERO, Instant::now, cx);
    assert_eq!(result.processed, 1);
    assert!(result.deferred > 0);
    assert!(resource_entity(&probe, &next).read_with(cx, |r, _| r.has_runtime()));
    assert!(!resource_entity(&probe, &id).read_with(cx, |r, _| r.has_runtime()));
}

#[gpui_kit::test]
fn lifecycle_completion_quota_defers_excess_and_requests_a_frame(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    for index in 0..LIFECYCLE_QUOTA + 2 {
        probe
            .controller
            .borrow()
            .stop_tx
            .send(RuntimeStopOutcome::Stopped {
                session_id: SessionId::new(format!("unopened-{index}")),
                generation: 1,
                code: None,
            })
            .unwrap();
    }
    let result =
        probe
            .controller
            .borrow_mut()
            .drain_with_budget(Duration::from_secs(1), Instant::now, cx);
    assert_eq!(result.processed, 0);
    assert!(result.needs_frame);
    assert_eq!(probe.controller.borrow().deferred_stops.len(), 1);
    let result = drain_all(&probe, cx);
    assert!(result.needs_frame);
    let result = drain_all(&probe, cx);
    assert!(!result.needs_frame);
}

#[gpui_kit::test]
fn an_empty_poll_batch_clears_the_in_flight_marker(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    assert!(probe.controller.borrow_mut().request_poll());
    assert!(
        !probe.controller.borrow_mut().request_poll(),
        "only one poll is in flight at a time"
    );
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .expect("fake runtime")
        .queue_poll(Vec::new());
    assert_eq!(run_jobs(&probe), 1);

    let result = probe
        .controller
        .borrow_mut()
        .drain_with_budget(Duration::ZERO, Instant::now, cx);
    assert_eq!(result.processed, 0);
    assert_eq!(result.deferred, 0);
    assert!(!result.needs_frame, "an empty poll cannot spin frames");
    assert!(!result.poll_scheduled);
    assert!(
        !probe.controller.borrow().poll_in_flight,
        "an empty batch must still clear the in-flight marker"
    );
    assert!(
        probe.controller.borrow_mut().request_poll(),
        "polling resumes on the next drain"
    );
}
