use super::{
    Duration, EVENT_QUOTA, Instant, SessionId, TestAppContext, attach, diagnostic_event, drain_all,
    generation, open, pi_event, probe, resource_entity,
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
fn lifecycle_ack_is_serviced_while_poll_batch_is_deferred(cx: &mut TestAppContext) {
    use octarium_api::Backend as _;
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
        .command(octarium_api::Command::ReleaseSession {
            lease: octarium_api::identity::RuntimeLease {
                service,
                session: octarium_api::identity::SessionKey {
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
    // `octarium_sessions::service::RuntimeService::drain`.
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
        octarium_api::RequestPoll::Ready(Ok(_))
    ));
    assert!(
        resource_entity(&probe, &id).read_with(cx, |r, _| r.conversation().unwrap().timeline.len())
            < total,
        "lifecycle completions precede exhaustion of the retained batch"
    );
}
