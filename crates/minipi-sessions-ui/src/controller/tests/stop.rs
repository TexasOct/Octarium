use super::{
    PiEvent, RuntimeCommandError, RuntimeState, SessionId, TestAppContext, diagnostics, generation,
    json, open, pi_event, probe, push_event, resource_entity, response_event,
    settle_backend as drain_all,
};

fn attach(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext, id: &SessionId) {
    super::attach(probe, cx, id);
    super::settle_settings(probe, id, cx);
}

fn acknowledge_abort(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext, id: &SessionId) {
    let request = probe.owner.runtime.lock().unwrap().request_id_for("abort");
    push_event(
        probe,
        response_event(
            id,
            generation(probe, id),
            Some(&request),
            "abort",
            true,
            None,
            None,
        ),
    );
    drain_all(probe, cx);
}

/// The start intent publishes `Starting` before the routed turn event lands, so
/// the adopted lifecycle state needs bounded Backend steps of its own.
fn expect_state(
    probe: &super::Probe,
    cx: &mut gpui_kit::VisualTestContext,
    id: &SessionId,
    expected: RuntimeState,
) {
    for _ in 0..16 {
        if resource_entity(probe, id).read_with(cx, |resource, _| resource.runtime_state().clone())
            == expected
        {
            return;
        }
        drain_all(probe, cx);
    }
    assert_eq!(
        resource_entity(probe, id).read_with(cx, |resource, _| resource.runtime_state().clone()),
        expected
    );
}

#[gpui_kit::test]
fn empty_clear_queue_preserves_exact_unsent_drafts(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("stop-draft");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let resource = resource_entity(&p, &id);
    resource.update(cx, |r, _| {
        r.drafts_mut().steer = "unsubmitted draft \n\t".into();
        r.drafts_mut().follow_up = " \n\t".into();
    });
    p.controller.borrow_mut().stop_work(&id).unwrap();
    let clear = p
        .owner
        .runtime
        .lock()
        .unwrap()
        .request_id_for("clear_queue");
    push_event(
        &p,
        response_event(
            &id,
            generation(&p, &id),
            Some(&clear),
            "clear_queue",
            true,
            Some(json!({"steering":[], "followUp":[]})),
            None,
        ),
    );
    drain_all(&p, cx);
    resource.read_with(cx, |r, _| {
        assert_eq!(r.drafts().steer, "unsubmitted draft \n\t");
        assert_eq!(r.drafts().follow_up, " \n\t");
    });
    assert_eq!(
        p.owner
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .last()
            .map(String::as_str),
        Some("abort")
    );
}

#[gpui_kit::test]
fn nonempty_text_clear_merges_inflight_edits_with_exact_returned_whitespace(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("merge-text-clear");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let resource = resource_entity(&p, &id);
    // This oracle exercises queue-slot restoration during a live turn. A routed
    // turn start is the live-turn owner of the queue-slot projection.
    push_event(&p, pi_event(&id, generation(&p, &id), PiEvent::AgentStart));
    expect_state(&p, cx, &id, RuntimeState::Running);
    p.controller.borrow_mut().stop_work(&id).unwrap();
    resource.update(cx, |r, _| {
        r.drafts_mut().steer = "new steer \n\t".into();
        r.drafts_mut().follow_up = "new follow \n\t".into();
    });
    let clear = p
        .owner
        .runtime
        .lock()
        .unwrap()
        .request_id_for("clear_queue");
    let event = response_event(
        &id,
        generation(&p, &id),
        Some(&clear),
        "clear_queue",
        true,
        Some(json!({"steering":["queued \n\t", " \t", "second"], "followUp":["later \n\t"]})),
        None,
    );
    push_event(&p, event.clone());
    drain_all(&p, cx);
    acknowledge_abort(&p, cx, &id);
    resource.read_with(cx, |r, _| {
        assert_eq!(
            r.drafts().steer,
            "new steer \n\t\n\nqueued \n\t\n\n \t\n\nsecond"
        );
        assert_eq!(r.drafts().follow_up, "new follow \n\t\n\nlater \n\t");
    });
    push_event(&p, event);
    drain_all(&p, cx);
    assert_eq!(
        p.owner
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .iter()
            .filter(|s| s.as_str() == "abort")
            .count(),
        1
    );
    resource.read_with(cx, |r, _| {
        assert_eq!(
            r.drafts().steer,
            "new steer \n\t\n\nqueued \n\t\n\n \t\n\nsecond"
        )
    });
}

#[gpui_kit::test]
fn stop_clears_the_queue_first_and_then_aborts(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let runtime_generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    // A routed turn start is the live-turn owner of the queue projection.
    push_event(
        &probe,
        pi_event(&id, runtime_generation, PiEvent::AgentStart),
    );
    expect_state(&probe, cx, &id, RuntimeState::Running);

    probe
        .controller
        .borrow_mut()
        .stop_work(&id)
        .expect("clear queued");
    assert_eq!(
        probe
            .owner
            .runtime
            .lock()
            .expect("fake runtime")
            .command_types()
            .last()
            .map(String::as_str),
        Some("clear_queue")
    );
    let clear = probe
        .owner
        .runtime
        .lock()
        .expect("fake runtime")
        .request_id_for("clear_queue");

    push_event(
        &probe,
        response_event(
            &id,
            runtime_generation,
            Some(&clear),
            "clear_queue",
            true,
            Some(json!({"steering":["queued steer"],"followUp":["later"]})),
            None,
        ),
    );
    drain_all(&probe, cx);

    // Recovery is returned by the terminal receipt after clear and abort.
    acknowledge_abort(&probe, cx, &id);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().steer.clone()),
        "queued steer"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
        "later"
    );
    assert_eq!(
        probe
            .owner
            .runtime
            .lock()
            .expect("fake runtime")
            .command_types()
            .last()
            .map(String::as_str),
        Some("abort")
    );
    // The pending abort marker is consumed by its own clear receipt: it fires
    // once and a later drain never repeats it.
    let aborts = || {
        probe
            .owner
            .runtime
            .lock()
            .expect("fake runtime")
            .command_types()
            .iter()
            .filter(|kind| kind.as_str() == "abort")
            .count()
    };
    assert_eq!(aborts(), 1);
    drain_all(&probe, cx);
    assert_eq!(aborts(), 1, "the consumed abort marker is not replayed");
}

#[gpui_kit::test]
fn clear_queue_for_another_request_sends_no_abort(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let runtime_generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);

    probe
        .controller
        .borrow_mut()
        .stop_work(&id)
        .expect("clear queued");
    let delivered = probe.owner.runtime.lock().unwrap().commands.len();
    let own = probe
        .owner
        .runtime
        .lock()
        .unwrap()
        .request_id_for("clear_queue");

    // An uncorrelated id must not restore drafts or fire abort.
    push_event(
        &probe,
        response_event(
            &id,
            runtime_generation,
            Some("some-other-request"),
            "clear_queue",
            true,
            Some(json!({"steering":["queued"]})),
            None,
        ),
    );
    drain_all(&probe, cx);
    assert_eq!(resource.read_with(cx, |r, _| r.drafts().steer.clone()), "");
    assert_eq!(
        probe.owner.runtime.lock().unwrap().commands.len(),
        delivered
    );
    assert_eq!(
        probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .iter()
            .filter(|kind| kind.as_str() == "abort")
            .count(),
        0,
        "the pending abort survives until its own response arrives"
    );
    push_event(
        &probe,
        response_event(
            &id,
            runtime_generation,
            Some(&own),
            "clear_queue",
            true,
            Some(json!({"steering":[]})),
            None,
        ),
    );
    drain_all(&probe, cx);
    drain_all(&probe, cx);
    assert_eq!(
        probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .iter()
            .filter(|kind| kind.as_str() == "abort")
            .count(),
        1,
        "the surviving abort marker fires on its own receipt"
    );
}

#[gpui_kit::test]
fn stop_is_ignored_while_a_clear_is_already_pending(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);

    probe
        .controller
        .borrow_mut()
        .stop_work(&id)
        .expect("clear queued");
    probe.controller.borrow_mut().stop_work(&id).expect("no-op");
    let command_types = probe
        .owner
        .runtime
        .lock()
        .expect("fake runtime")
        .command_types();
    assert_eq!(
        command_types
            .iter()
            .filter(|kind| kind.as_str() == "clear_queue")
            .count(),
        1
    );
}

#[gpui_kit::test]
fn failed_queue_clear_still_aborts_once_and_preserves_drafts(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().steer = "draft steer".into();
        resource.drafts_mut().follow_up = "draft follow".into();
    });
    probe
        .controller
        .borrow_mut()
        .stop_work(&id)
        .expect("clear sent");
    let clear = probe
        .owner
        .runtime
        .lock()
        .unwrap()
        .request_id_for("clear_queue");
    push_event(
        &probe,
        response_event(
            &id,
            generation,
            Some(&clear),
            "clear_queue",
            false,
            None,
            Some("clear refused"),
        ),
    );
    probe.owner.runtime.lock().unwrap().send_error = Some(RuntimeCommandError::Backpressure {
        session_id: id.clone(),
        capacity: 10,
    });
    drain_all(&probe, cx);
    let _controller = probe.controller.borrow();
    assert_eq!(
        probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .iter()
            .filter(|kind| kind.as_str() == "abort")
            .count(),
        0,
        "failed delivery doesn't appear as sent"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().steer.clone()),
        "draft steer"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
        "draft follow"
    );
    assert!(
        diagnostics(&resource, cx)
            .iter()
            .any(|message| message.contains("Could not abort Pi"))
    );
}

#[gpui_kit::test]
fn failed_queue_clear_sends_one_abort_when_delivery_is_available(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().steer = "keep".into()
    });
    probe.controller.borrow_mut().stop_work(&id).unwrap();
    let clear = probe
        .owner
        .runtime
        .lock()
        .unwrap()
        .request_id_for("clear_queue");
    push_event(
        &probe,
        response_event(
            &id,
            generation,
            Some(&clear),
            "clear_queue",
            false,
            None,
            Some("clear refused"),
        ),
    );
    drain_all(&probe, cx);
    assert_eq!(
        probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .iter()
            .filter(|kind| kind.as_str() == "abort")
            .count(),
        1
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().steer.clone()),
        "keep"
    );
}
