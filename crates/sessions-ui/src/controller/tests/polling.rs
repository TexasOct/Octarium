use super::{
    Duration, EVENT_BUDGET, EVENT_QUOTA, Instant, SessionId, TestAppContext, attach,
    diagnostic_event, drain_all, generation, open, pi_event, probe, push_event, resource_entity,
    run_jobs,
};

// Intake receipts belong to RuntimeService::tests::intake_budget. These paired
// controls use the actual Backend subscription to check the visible projection.
fn backend_batch_projection(
    probe: &super::Probe,
    id: &SessionId,
    total: usize,
    cx: &mut super::VisualTestContext,
) {
    super::settle_settings(probe, id, cx);
    let live = generation(probe, id);
    probe.owner.runtime.lock().unwrap().queue_poll(
        (0..total)
            .map(|index| pi_event(id, live, diagnostic_event(format!("batch {index}"))))
            .collect(),
    );
    let resource = resource_entity(probe, id);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        drain_all(probe, cx);
        let texts: Vec<_> = resource.read_with(cx, |r, _| {
            r.conversation()
                .unwrap()
                .timeline
                .iter()
                .map(|item| format!("{item:?}"))
                .collect()
        });
        assert!(texts.len() <= total);
        for (index, text) in texts.iter().enumerate() {
            assert!(
                text.contains(&format!("batch {index}")),
                "out-of-order item {index}: {text}"
            );
        }
        if texts.len() == total {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "actual Backend batch projection completed"
        );
        std::thread::yield_now();
    }
}

#[gpui_kit::test]
fn budgeted_batch_reaches_the_retained_ui_projection(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    backend_batch_projection(&probe, &id, 5, cx);
}

#[gpui_kit::test]
fn large_backend_batch_reaches_the_ui_in_original_order(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    backend_batch_projection(&probe, &id, EVENT_QUOTA + 5, cx);
}

#[gpui_kit::test]
#[ignore = "B5: event intake budget/quota and poll_scheduled moved to minipi_backend::sessions::service::RuntimeService::drain; needs authority-owner port"]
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
                diagnostic_event(format!("row {index}")),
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
        resource.read_with(cx, |r, _| r
            .conversation()
            .expect("adopted snapshot")
            .timeline
            .len()),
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
        resource.read_with(cx, |r, _| r
            .conversation()
            .expect("adopted snapshot")
            .timeline
            .len()),
        5
    );
}

#[gpui_kit::test]
#[ignore = "B5: event intake quota and poll_batch retention moved to minipi_backend::sessions::service::RuntimeService::drain; needs authority-owner port"]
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
                diagnostic_event(format!("batch {index}")),
            )
        })
        .collect();
    assert!(probe.controller.borrow_mut().request_poll());
    probe.owner.runtime.lock().unwrap().queue_poll(batch);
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
    // The former UI-side `events`/`poll_batch` counters moved to
    // `minipi_backend::sessions::service::RuntimeService`; the retained
    // remainder is now only observable as the deferred receipt.
    assert_eq!(
        result.deferred,
        total - 1,
        "the batch remainder stays retained"
    );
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
            .expect("adopted snapshot")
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
    use minipi_api::Backend as _;
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let generation = generation(&probe, &id);
    super::settle_settings(&probe, &id, cx);
    let next = SessionId::new("session-2");
    open(&probe, cx, "session-2");
    super::settle_opening(&probe, &next, cx);
    let total = EVENT_QUOTA * 16 + 1;
    probe.owner.runtime.lock().unwrap().queue_poll(
        (0..total)
            .map(|i| pi_event(&id, generation, diagnostic_event(format!("event {i}"))))
            .collect(),
    );
    // An unrelated stop acknowledgement and an accepted start completion
    // must both be handled before the retained batch is exhausted.
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(&next, cx)
        .expect("the start request is accepted");
    let (workspace, service) = probe
        .controller
        .borrow()
        .typed_client_scope()
        .map(|(workspace, service)| (workspace.clone(), service.clone()))
        .unwrap();
    let release = probe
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
        .expect("the exact physical release is admitted");
    // Lifecycle acknowledgements are serviced by the Backend worker before its
    // bounded event intake, so both sessions settle while the retained poll
    // batch is still deferred. The former per-batch `processed`/`deferred`
    // accounting moved to
    // `minipi_backend::sessions::service::RuntimeService::drain`.
    for _ in 0..8 {
        drain_all(&probe, cx);
        if resource_entity(&probe, &next).read_with(cx, |r, _| r.has_runtime())
            && !resource_entity(&probe, &id).read_with(cx, |r, _| r.has_runtime())
        {
            break;
        }
    }
    assert!(resource_entity(&probe, &next).read_with(cx, |r, _| r.has_runtime()));
    assert!(!resource_entity(&probe, &id).read_with(cx, |r, _| r.has_runtime()));
    assert!(matches!(
        release.try_poll().unwrap(),
        minipi_api::RequestPoll::Ready(Ok(_))
    ));
    assert!(
        resource_entity(&probe, &id).read_with(cx, |r, _| r.conversation().unwrap().timeline.len())
            < total,
        "lifecycle completions precede exhaustion of the retained batch"
    );
}
