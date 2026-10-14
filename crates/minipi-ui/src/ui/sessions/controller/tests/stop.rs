use super::{
    RuntimeCommandError, SessionId, TestAppContext, attach, diagnostics, drain_all, generation,
    json, open, probe, push_event, resource_entity, response_event,
};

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
        .controller
        .borrow()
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
        p.controller
            .borrow()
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
    p.controller.borrow_mut().stop_work(&id).unwrap();
    resource.update(cx, |r, _| {
        r.drafts_mut().steer = "new steer \n\t".into();
        r.drafts_mut().follow_up = "new follow \n\t".into();
    });
    let clear = p
        .controller
        .borrow()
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
        p.controller
            .borrow()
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

    probe
        .controller
        .borrow_mut()
        .stop_work(&id)
        .expect("clear queued");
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
        Some("clear_queue")
    );
    let clear = probe
        .controller
        .borrow()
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

    // Queued prompts come back as drafts, then abort stops the live turn.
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
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .abort_after_clear
            .is_none()
    );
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
    let delivered = probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .commands
        .len();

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
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .commands
            .len(),
        delivered
    );
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .abort_after_clear
            .is_some(),
        "the marker survives until its own response arrives"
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
        .controller
        .borrow()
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
        .controller
        .borrow()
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
    probe.controller.borrow().runtime.lock().unwrap().send_error =
        Some(RuntimeCommandError::Backpressure {
            session_id: id.clone(),
            capacity: 10,
        });
    drain_all(&probe, cx);
    let runtime = probe.controller.borrow();
    assert_eq!(
        runtime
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
        .controller
        .borrow()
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
            .controller
            .borrow()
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
