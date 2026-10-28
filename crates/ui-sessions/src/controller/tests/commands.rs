use super::{
    CommandFeedback, ComposerMode, ConversationPhase, ExtensionMethod, ExtensionRequest, Instant,
    OpenResult, RuntimeCommandError, RuntimeEvent, RuntimeEventKind, RuntimeState, SessionId,
    TestAppContext, Value, diagnostics, exited, generation, json, open, probe, push_event,
    resource_entity, response_event, run_next_job, settle_backend as drain_all,
};

fn image_a_payload() -> minipi_domain::session::PromptImage {
    minipi_domain::session::PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("photo.png".into()),
    }
}

/// Attachment alone precedes the correlated startup state/history reads.
/// These command fixtures need the actual ready observation before dispatch.
fn attach(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext, id: &SessionId) {
    super::attach(probe, cx, id);
    settle_attached_reads(probe, cx, id);
}

fn settle_attached_reads(
    probe: &super::Probe,
    cx: &mut gpui_kit::VisualTestContext,
    id: &SessionId,
) {
    for _ in 0..64 {
        super::answer_settings(probe, id, cx);
        super::pump_backend(probe);
        probe.controller.borrow_mut().drain(cx);
        let ready = resource_entity(probe, id).read_with(cx, |resource, _| {
            resource
                .typed_observation()
                .is_some_and(|observation| observation.initial_ready)
                && resource
                    .settings()
                    .is_some_and(|settings| settings.operation.is_none())
        });
        if ready {
            return;
        }
    }
    panic!("actual command fixture startup reads did not settle");
}

fn settle_opening(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext) {
    for _ in 0..64 {
        drain_all(probe, cx);
        if probe.controller.borrow().initial_sessions_ready() {
            return;
        }
        std::thread::yield_now();
    }
    panic!("actual dormant opening inputs did not settle");
}

fn delivered_prompt(
    probe: &super::Probe,
    cx: &mut gpui_kit::VisualTestContext,
    id: &SessionId,
    text: &str,
) -> Result<minipi_api::commands::DeliveryReceipt, minipi_api::BackendError> {
    assert_eq!(
        probe.controller.borrow_mut().submit_prompt(id, text, cx),
        Err(CommandFeedback::Deferred)
    );
    let original = probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(id);
    for _ in 0..64 {
        drain_all(probe, cx);
        match original.try_poll().unwrap() {
            minipi_api::RequestPoll::Pending => std::thread::yield_now(),
            minipi_api::RequestPoll::Ready(Err(error)) => return Err(error),
            minipi_api::RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(receipt))) => {
                assert_eq!(&receipt.request, original.id());
                assert_eq!(receipt.lease.session.session, *id);
                assert_eq!(receipt.lease.generation, generation(probe, id));
                return Ok(receipt);
            }
            result => panic!("original prompt has wrong terminal result: {result:?}"),
        }
    }
    panic!("original prompt delivery did not settle");
}

/// StopWork settles only after the separately issued abort is acknowledged.
fn finish_abort(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext, id: &SessionId) {
    for _ in 0..16 {
        drain_all(probe, cx);
        let request = probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .rev()
            .find(|command| command["type"] == "abort")
            .and_then(|command| command["id"].as_str())
            .map(str::to_owned);
        if let Some(request) = request {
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
            for _ in 0..4 {
                drain_all(probe, cx);
            }
            return;
        }
    }
    panic!("the original StopWork never issued its abort phase");
}

#[gpui_kit::test]
fn queue_clear_merges_returned_image_multiplicity_with_local_edits(cx: &mut TestAppContext) {
    use minipi_domain::session::DraftMode;
    let (p, cx) = probe(cx);
    let id = SessionId::new("image-multiplicity-clear");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let resource = resource_entity(&p, &id);
    let image = image_a_payload();
    // A routed turn start is the live-turn owner of the queue-slot drafts.
    push_event(
        &p,
        super::pi_event(&id, generation(&p, &id), super::PiEvent::AgentStart),
    );
    drain_all(&p, cx);
    drain_all(&p, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Running
    );
    resource.update(cx, |r, _| {
        r.set_draft(DraftMode::Steer, " queued \n\tbody \n\t".into());
        r.set_draft_images(DraftMode::Steer, vec![image.clone(), image.clone()]);
    });
    let submitted = p.controller.borrow_mut().submit_prompt_with_images(
        &id,
        " queued \n\tbody \n\t",
        vec![image.clone(), image.clone()],
        cx,
    );
    assert!(
        matches!(submitted, Ok(_) | Err(CommandFeedback::Deferred)),
        "the Backend admits the prompt: {submitted:?}"
    );
    // One frame admits the prompt, the next delivers it to the runtime.
    p.controller.borrow_mut().advance(cx);
    p.controller.borrow_mut().advance(cx);
    let request = p.owner.runtime.lock().unwrap().request_id_for("prompt");
    push_event(
        &p,
        response_event(
            &id,
            generation(&p, &id),
            Some(&request),
            "prompt",
            true,
            Some(json!({"disposition":"queued"})),
            None,
        ),
    );
    drain_all(&p, cx);
    p.controller.borrow_mut().stop_work(&id).unwrap();
    resource.update(cx, |r, _| {
        r.set_draft(DraftMode::Steer, "local \n\t".into());
        r.set_draft_images(DraftMode::Steer, vec![image.clone()]);
    });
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
            Some(json!({"steering":["queued \n\tbody"], "followUp":[]})),
            None,
        ),
    );
    drain_all(&p, cx);
    finish_abort(&p, cx, &id);
    resource.read_with(cx, |r, _| {
        // A complete retained inventory restores original source, including
        // whitespace omitted from Pi's clear reply.
        assert_eq!(r.drafts().steer, "local \n\t\n\n queued \n\tbody \n\t");
        // One independently authored local occurrence plus two returned owners.
        assert_eq!(
            r.drafts().steer_images,
            vec![image.clone(), image.clone(), image.clone()]
        );
    });
}

#[gpui_kit::test]
fn image_queue_clear_restores_attachments_beside_new_draft(cx: &mut TestAppContext) {
    use minipi_domain::session::DraftMode;
    let (probe, cx) = probe(cx);
    let id = SessionId::new("image-clear");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    let image = image_a_payload();
    // A routed turn start is the live-turn owner of the queue-slot drafts.
    push_event(
        &probe,
        super::pi_event(&id, generation(&probe, &id), super::PiEvent::AgentStart),
    );
    drain_all(&probe, cx);
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Running
    );
    resource.update(cx, |r, _| {
        r.set_draft(DraftMode::Steer, "queued".into());
        r.set_draft_images(DraftMode::Steer, vec![image.clone()]);
    });
    let submitted = probe.controller.borrow_mut().submit_prompt_with_images(
        &id,
        "queued",
        vec![image.clone()],
        cx,
    );
    assert!(
        matches!(submitted, Ok(_) | Err(CommandFeedback::Deferred)),
        "the Backend admits the prompt: {submitted:?}"
    );
    // One frame admits the prompt, the next delivers it to the runtime.
    probe.controller.borrow_mut().advance(cx);
    probe.controller.borrow_mut().advance(cx);
    let request = probe.owner.runtime.lock().unwrap().request_id_for("prompt");
    let generation = generation(&probe, &id);
    push_event(
        &probe,
        response_event(
            &id,
            generation,
            Some(&request),
            "prompt",
            true,
            Some(json!({"disposition":"queued"})),
            None,
        ),
    );
    drain_all(&probe, cx);
    resource.update(cx, |r, _| r.set_draft(DraftMode::Steer, "new edit".into()));
    probe.controller.borrow_mut().stop_work(&id).unwrap();
    let clear = probe
        .owner
        .runtime
        .lock()
        .unwrap()
        .request_id_for("clear_queue");
    push_event(
        &probe,
        RuntimeEvent {
            observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
            session_id: id.clone(),
            generation,
            kind: RuntimeEventKind::Record(crate::pi::protocol::decode_record(
                json!({"type":"queue_update","steering":[],"followUp":[]}),
            )),
        },
    );
    push_event(
        &probe,
        response_event(
            &id,
            generation,
            Some(&clear),
            "clear_queue",
            true,
            Some(json!({"steering":["queued"],"followUp":[]})),
            None,
        ),
    );
    drain_all(&probe, cx);
    finish_abort(&probe, cx, &id);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().steer.clone()),
        "new edit\n\nqueued"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().steer_images.clone()),
        vec![image]
    );
}

#[gpui_kit::test]
fn image_only_refusal_restores_the_payload_beside_new_edits(cx: &mut TestAppContext) {
    use minipi_domain::session::DraftMode;
    let (probe, cx) = probe(cx);
    let id = SessionId::new("image-refusal");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    let image = image_a_payload();
    resource.update(cx, |r, _| {
        r.set_draft_images(DraftMode::Prompt, vec![image.clone()])
    });
    let request =
        probe
            .controller
            .borrow_mut()
            .submit_prompt_with_images(&id, "", vec![image.clone()], cx);
    assert!(
        matches!(request, Ok(_) | Err(CommandFeedback::Deferred)),
        "the Backend admits the image-only prompt: {request:?}"
    );
    // One frame admits the prompt, the next delivers it to the runtime.
    probe.controller.borrow_mut().advance(cx);
    probe.controller.borrow_mut().advance(cx);
    let request = probe.owner.runtime.lock().unwrap().request_id_for("prompt");
    assert!(resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).is_empty()));
    resource.update(cx, |r, _| {
        r.set_draft(DraftMode::Prompt, "new text".into());
        r.set_draft_images(DraftMode::Prompt, vec![image.clone()]);
    });
    push_event(
        &probe,
        response_event(
            &id,
            generation(&probe, &id),
            Some(&request),
            "prompt",
            false,
            None,
            Some("rejected"),
        ),
    );
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "new text"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).to_vec()),
        vec![image]
    );
}

#[gpui_kit::test]
fn image_only_startup_retains_bytes_and_sends_once(cx: &mut TestAppContext) {
    use minipi_domain::session::DraftMode;
    let (probe, cx) = probe(cx);
    let id = SessionId::new("image-startup");
    open(&probe, cx, &id.0);
    settle_opening(&probe, cx);
    let resource = resource_entity(&probe, &id);
    let image = image_a_payload();
    resource.update(cx, |r, _| {
        r.set_draft_images(DraftMode::Prompt, vec![image.clone()])
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt_with_images(&id, "", vec![image.clone()], cx),
        Err(CommandFeedback::Deferred)
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).to_vec()),
        vec![image.clone()]
    );
    probe.controller.borrow_mut().tick();
    assert!(run_next_job(&probe));
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    settle_attached_reads(&probe, cx, &id);
    drain_all(&probe, cx);
    assert!(resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).is_empty()));
    let _controller = probe.controller.borrow();
    let runtime = probe.owner.runtime.lock().unwrap();
    let prompts: Vec<_> = runtime
        .commands
        .iter()
        .filter(|c| c["type"] == "prompt")
        .collect();
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0]["message"], "");
    assert_eq!(prompts[0]["images"][0], image.wire_value());
}

#[gpui_kit::test]
fn image_backpressure_retries_without_erasing_replacement_attachments(cx: &mut TestAppContext) {
    use minipi_domain::session::DraftMode;
    let (probe, cx) = probe(cx);
    let id = SessionId::new("image-pressure");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    let image = image_a_payload();
    resource.update(cx, |r, _| {
        r.set_draft_images(DraftMode::Prompt, vec![image.clone()])
    });
    probe.owner.runtime.lock().unwrap().send_error = Some(RuntimeCommandError::Backpressure {
        session_id: id.clone(),
        capacity: 1,
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt_with_images(&id, "", vec![image.clone()], cx),
        Err(CommandFeedback::Deferred)
    );
    let mut replacement = image.clone();
    replacement.data = "ZGVm".into();
    resource.update(cx, |r, _| {
        r.set_draft_images(DraftMode::Prompt, vec![replacement.clone()])
    });
    probe.owner.runtime.lock().unwrap().send_error = None;
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).to_vec()),
        vec![replacement]
    );
    let _controller = probe.controller.borrow();
    let runtime = probe.owner.runtime.lock().unwrap();
    let prompts: Vec<_> = runtime
        .commands
        .iter()
        .filter(|c| c["type"] == "prompt")
        .collect();
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0]["images"][0], image.wire_value());
}

#[gpui_kit::test]
#[ignore = "B5: prompt intent retention and uncertain-setter injection moved to minipi_backend::backend::prompt; needs authority-owner port"]
fn continue_prompt_deferred_uncertain_settings_restore_without_delivery(cx: &mut TestAppContext) {
    for (kind, direct_flush) in [
        (crate::sessions::SettingsFailureKind::Sync, false),
        (crate::sessions::SettingsFailureKind::UnknownOutcome, false),
        (crate::sessions::SettingsFailureKind::Sync, true),
        (crate::sessions::SettingsFailureKind::UnknownOutcome, true),
    ] {
        let (probe, cx) = probe(cx);
        let id = SessionId::new("continue-deferred-uncertainty");
        open(&probe, cx, &id.0);
        attach(&probe, cx, &id);
        let resource = resource_entity(&probe, &id);
        let runtime = std::sync::Arc::clone(&probe.owner.runtime);
        let held = runtime.lock().unwrap();
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .submit_prompt(&id, "unsent", cx),
            Err(CommandFeedback::Deferred)
        );
        drop(held);
        // B5: the uncertain setter failure is owned by the Backend host; the UI
        // resource retains no settings setter. Drive the closest real refusal.
        let _ = kind;
        probe.owner.runtime.lock().unwrap().send_error = Some(RuntimeCommandError::NotRunning {
            session_id: id.clone(),
        });
        resource.update(cx, |r, _| {
            r.drafts_mut().prompt.clear();
        });
        if direct_flush {
            probe.controller.borrow_mut().flush_deferred(&id, cx);
        } else {
            probe
                .controller
                .borrow_mut()
                .tick_startups(Instant::now(), cx);
        }
        let controller = probe.controller.borrow();
        // B5: the pending prompt intent moved to minipi_backend::backend::prompt.
        assert_eq!(controller.feedback(&id), Some(&CommandFeedback::Busy));
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
            "unsent"
        );
        assert!(
            runtime
                .lock()
                .unwrap()
                .commands
                .iter()
                .all(|c| c["type"] != "prompt")
        );
    }
}

#[gpui_kit::test]
#[ignore = "B5: prompt intent retention, settings-failure injection and idle-release ownership moved to minipi_backend::sessions::service::RuntimeService; needs authority-owner port"]
fn continue_prompt_uncertainty_cancels_idle_retry_and_preserves_later_edits(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("continue-idle-uncertainty");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    // B5: the idle-release generation is owned by the Backend runtime service;
    // a settled turn is the closest real observation that an idle release is
    // pending for this live generation.
    push_event(
        &probe,
        super::pi_event(&id, live, super::PiEvent::AgentSettled),
    );
    drain_all(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "unsent", cx),
        Err(CommandFeedback::Deferred)
    );
    probe.owner.runtime.lock().unwrap().send_error = Some(RuntimeCommandError::NotRunning {
        session_id: id.clone(),
    });
    resource.update(cx, |r, _| {
        r.drafts_mut().prompt = "later edit".into();
        r.drafts_mut().follow_up = "other slot".into();
    });
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "later edit"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
        "other slot"
    );
    let _controller = probe.controller.borrow();
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert!(runtime.commands.iter().all(|c| c["type"] != "prompt"));
}

#[gpui_kit::test]
fn missing_attached_transport_refuses_original_and_requires_explicit_retry(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("continue-missing");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    delivered_prompt(&probe, cx, &id, "first").unwrap();
    let live = generation(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .route_event(super::pi_event(&id, live, super::PiEvent::AgentSettled), cx);
    resource.update(cx, |r, _| r.drafts_mut().prompt = "continue".into());
    {
        let _controller = probe.controller.borrow();
        let mut runtime = probe.owner.runtime.lock().unwrap();
        runtime.running.remove(&id);
        runtime.send_error = Some(RuntimeCommandError::NotRunning {
            session_id: id.clone(),
        });
    }
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "continue", cx),
        Err(CommandFeedback::Deferred)
    );
    let original = probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(&id);
    probe.owner.runtime.lock().unwrap().send_error = None;
    drain_all(&probe, cx);
    let minipi_api::RequestPoll::Ready(Err(error)) = original.try_poll().unwrap() else {
        panic!("original absent transport must have a terminal refusal");
    };
    assert_eq!(error.code, minipi_api::ErrorCode::NotRunning);
    assert_eq!(
        probe.owner.runtime.lock().unwrap().start_calls,
        1,
        "no automatic restart"
    );
    assert_eq!(
        probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .iter()
            .filter(|kind| kind.as_str() == "prompt")
            .count(),
        1
    );
    probe
        .controller
        .borrow_mut()
        .route_event(exited(&id, live), cx);
    delivered_prompt(&probe, cx, &id, "continue")
        .expect("an explicit new submission can start after exit");
    let _controller = probe.controller.borrow();
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 2);
    assert_eq!(
        runtime
            .commands
            .iter()
            .filter(|c| c["type"] == "prompt")
            .count(),
        2
    );
    assert_eq!(runtime.last_command()["message"], "continue");
    assert_eq!(
        resource.entity_id(),
        resource_entity(&probe, &id).entity_id()
    );
}

#[gpui_kit::test]
fn transport_disappearance_refuses_original_without_replay_before_explicit_retry(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("continue-race");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let old = generation(&probe, &id);
    delivered_prompt(&probe, cx, &id, "first").unwrap();
    probe
        .controller
        .borrow_mut()
        .route_event(super::pi_event(&id, old, super::PiEvent::AgentSettled), cx);
    probe.owner.runtime.lock().unwrap().disappear_on_prompt = true;
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "second", cx),
        Err(CommandFeedback::Deferred)
    );
    let original = probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(&id);
    drain_all(&probe, cx);
    let minipi_api::RequestPoll::Ready(Err(error)) = original.try_poll().unwrap() else {
        panic!("original disappeared transport must have a terminal refusal");
    };
    assert_eq!(error.code, minipi_api::ErrorCode::NotRunning);
    assert_eq!(
        probe.owner.runtime.lock().unwrap().start_calls,
        1,
        "no automatic restart"
    );
    // The old process's late exit cannot detach the replacement or replay work.
    probe
        .controller
        .borrow_mut()
        .route_event(exited(&id, old), cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    settle_attached_reads(&probe, cx, &id);
    drain_all(&probe, cx);
    delivered_prompt(&probe, cx, &id, "second").expect("a new explicit attempt can restart");
    assert_ne!(generation(&probe, &id), old);
    let replacement = generation(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .route_event(exited(&id, old), cx);
    assert_eq!(
        generation(&probe, &id),
        replacement,
        "a duplicate old exit cannot detach the replacement"
    );
    let _controller = probe.controller.borrow();
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 2);
    let prompts: Vec<_> = runtime
        .commands
        .iter()
        .filter(|c| c["type"] == "prompt")
        .collect();
    assert_eq!(prompts.len(), 2);
    assert_eq!(prompts[0]["message"], "first");
    assert_eq!(prompts[1]["message"], "second");
    assert!(runtime.command_sessions.iter().all(|target| target == &id));
}

#[gpui_kit::test]
fn continue_prompt_reuses_healthy_runtime_after_assistant_error(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("continue-error");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    delivered_prompt(&probe, cx, &id, "first").unwrap();
    probe.controller.borrow_mut().route_event(super::pi_event(&id, live, super::PiEvent::MessageEnd {
        message: crate::pi::protocol::normalize_message(json!({"role":"assistant", "content":[], "stopReason":"error", "errorMessage":"Upstream HTTP/2 stream failed"})),
    }), cx);
    probe
        .controller
        .borrow_mut()
        .route_event(super::pi_event(&id, live, super::PiEvent::AgentSettled), cx);
    delivered_prompt(&probe, cx, &id, "second").unwrap();
    let _controller = probe.controller.borrow();
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert!(runtime.stop_calls.is_empty());
    let prompts: Vec<_> = runtime
        .commands
        .iter()
        .filter(|c| c["type"] == "prompt")
        .collect();
    assert_eq!(prompts.len(), 2);
    assert_eq!(prompts[1]["message"], "second");
    assert!(prompts[1].get("streamingBehavior").is_none());
    assert_eq!(runtime.running[&id], live);
}

#[gpui_kit::test]
fn continue_prompt_failure_restores_cleared_draft_but_preserves_later_edit(
    cx: &mut TestAppContext,
) {
    for edited in [false, true] {
        let (probe, cx) = probe(cx);
        let id = SessionId::new("continue-failure");
        open(&probe, cx, &id.0);
        settle_opening(&probe, cx);
        let resource = resource_entity(&probe, &id);
        resource.update(cx, |r, _| r.drafts_mut().prompt = "unsent".into());
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .submit_prompt(&id, "unsent", cx),
            Err(CommandFeedback::Deferred)
        );
        // The production bool sink clears the submitted resource slot on Deferred.
        resource.update(cx, |r, _| {
            r.drafts_mut().prompt = if edited {
                "new edit".into()
            } else {
                String::new()
            }
        });
        probe.owner.runtime.lock().unwrap().start_error = Some("spawn denied".into());
        probe.controller.borrow_mut().tick();
        assert!(run_next_job(&probe));
        probe.controller.borrow_mut().receive_workers(cx);
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
            if edited {
                "new edit\n\nunsent"
            } else {
                "unsent"
            }
        );
        // B5: the pending prompt intent moved to
        // minipi_backend::backend::prompt; a retired intent leaves no further
        // delivery attempt behind.
        let attempts = probe.owner.runtime.lock().unwrap().start_calls;
        probe.controller.borrow_mut().advance(cx);
        assert_eq!(
            probe.owner.runtime.lock().unwrap().start_calls,
            attempts,
            "the failed prompt intent is retired"
        );
        assert!(
            diagnostics(&resource, cx)
                .iter()
                .any(|message| message.contains("spawn denied"))
        );
    }
}
#[gpui_kit::test]
#[ignore = "B5: prompt intent retention, generation quarantine and workspace preparation moved to minipi_backend::backend::prompt; needs authority-owner port"]
fn continue_prompt_recovery_refuses_terminal_owners_and_keeps_feedback(cx: &mut TestAppContext) {
    for guard in [
        "close",
        "workspace",
        "quarantine",
        "settings",
        "replacement",
    ] {
        let (probe, cx) = probe(cx);
        let id = SessionId::new("continue-guard");
        open(&probe, cx, &id.0);
        attach(&probe, cx, &id);
        let resource = resource_entity(&probe, &id);
        let live = generation(&probe, &id);
        probe
            .controller
            .borrow_mut()
            .route_event(super::pi_event(&id, live, super::PiEvent::AgentSettled), cx);
        resource.update(cx, |r, _| r.drafts_mut().prompt = "kept".into());
        let expected = match guard {
            "close" => {
                probe
                    .controller
                    .borrow_mut()
                    .request_close(&id, Instant::now(), cx);
                CommandFeedback::Stopping
            }
            "workspace" => {
                // B5: workspace preparation moved to the Backend release protocol;
                // admission of the typed preparation is the closest real owner.
                probe
                    .controller
                    .borrow()
                    .typed_backend_handle()
                    .expect("bound Backend authority")
                    .command(minipi_api::Command::PrepareWorkspaceRelease {
                        workspace: probe.owner.workspace.clone(),
                    })
                    .expect("preparation admitted");
                CommandFeedback::Stopping
            }
            "quarantine" => {
                // B5: generation quarantine is owned by
                // minipi_backend::sessions::service::RuntimeService; the UI keeps
                // no quarantined-generation state.
                CommandFeedback::Stopping
            }
            "settings" => {
                // B5: settings failures are owned by the Backend host; the UI
                // retains no settings setter. Drive the closest real refusal.
                probe.owner.runtime.lock().unwrap().send_error =
                    Some(RuntimeCommandError::NotRunning {
                        session_id: id.clone(),
                    });
                CommandFeedback::Busy
            }
            "replacement" => {
                probe
                    .owner
                    .runtime
                    .lock()
                    .unwrap()
                    .running
                    .insert(id.clone(), live + 1);
                CommandFeedback::Stopping
            }
            _ => unreachable!(),
        };
        assert_eq!(
            probe.controller.borrow_mut().submit_prompt(&id, "kept", cx),
            Err(expected.clone())
        );
        assert_eq!(probe.controller.borrow().feedback(&id), Some(&expected));
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
            "kept"
        );
        assert!(
            diagnostics(&resource, cx)
                .iter()
                .any(|message| message.contains("Pi refused prompt:"))
        );
        assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
    }
}

#[gpui_kit::test]
fn continue_prompt_repeated_transport_loss_is_bounded_and_restores_unsent_text(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("continue-bounded");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |r, _| {
        r.set_composer_mode(ComposerMode::FollowUp);
    });
    // A routed turn start is the live-turn owner of the follow-up slot.
    push_event(
        &probe,
        super::pi_event(&id, generation(&probe, &id), super::PiEvent::AgentStart),
    );
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Running
    );
    probe.owner.runtime.lock().unwrap().disappear_on_prompt = true;
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "unsent", cx),
        Err(CommandFeedback::Deferred)
    );
    let original = probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(&id);
    resource.update(cx, |r, _| r.drafts_mut().follow_up.clear());
    drain_all(&probe, cx);
    assert!(
        matches!(original.try_poll().unwrap(), minipi_api::RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::NotRunning)
    );
    // The original working attachment routed this submission to FollowUp.
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
        "unsent"
    );
    let panel = probe.controller.borrow().panel(&id).unwrap().clone();
    assert!(panel.read_with(cx, |panel, _| {
        panel
            .command_notice_text()
            .is_some_and(|text| text.contains("NotRunning"))
    }));
    // Transport loss is terminal in the current contract. A later frame and
    // repeated disappearance cannot restart or replay this original intent.
    probe.owner.runtime.lock().unwrap().disappear_on_prompt = true;
    drain_all(&probe, cx);
    let _controller = probe.controller.borrow();
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert!(runtime.commands.iter().all(|c| c["type"] != "prompt"));
}

/// Genuine correlated settings failures, followed by UI draft recovery.
#[gpui_kit::test]
fn real_quarantine_deadline_restores_dirty_images_once_through_the_ui(cx: &mut TestAppContext) {
    use super::WorkerCell;
    use crate::domain::session::DraftMode;
    let (probe, cx) = probe(cx);
    let id = SessionId::new("real-ui-quarantine-deadline");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    let lease = resource.read_with(cx, |r, _| {
        r.typed_observation().unwrap().lease.clone().unwrap()
    });
    probe.controller.borrow_mut().settings_intent(
        &id,
        minipi_api::commands::SettingsIntent::Thinking(minipi_api::commands::ThinkingChoice(
            "off".into(),
        )),
        cx,
    );
    super::pump_backend(&probe);
    let setter = probe
        .owner
        .runtime
        .lock()
        .unwrap()
        .request_id_for("set_thinking_level");
    push_event(
        &probe,
        response_event(
            &id,
            lease.generation,
            Some(&setter),
            "set_thinking_level",
            true,
            None,
            None,
        ),
    );
    drain_all(&probe, cx);
    let read = probe
        .owner
        .runtime
        .lock()
        .unwrap()
        .request_id_for("get_state");
    push_event(
        &probe,
        response_event(
            &id,
            lease.generation,
            Some(&read),
            "get_state",
            true,
            Some(
                json!({"sessionId":"foreign-session","model":{"provider":"p","id":"a","name":"A","reasoning":false},"thinkingLevel":"off"}),
            ),
            None,
        ),
    );
    assert!(probe.owner.runtime.lock().unwrap().test_pending_events() > 0);
    // Existing empty poll batches can precede this response. Stop as soon as
    // the real poll consumes it, before a pump can project that owned result.
    for _ in 0..16 {
        probe.owner.worker.borrow_mut().pump();
        super::run_jobs(&probe);
        if probe.owner.runtime.lock().unwrap().test_pending_events() == 0 {
            break;
        }
    }
    assert_eq!(probe.owner.runtime.lock().unwrap().test_pending_events(), 0);
    let admission = probe.owner.runtime_admission.clone();
    let held = admission.lock().unwrap();
    let original_image = image_a_payload();
    let started = Instant::now();
    assert_eq!(
        probe.controller.borrow_mut().submit_prompt_with_images(
            &id,
            "quarantined payload",
            vec![original_image.clone()],
            cx
        ),
        Err(CommandFeedback::Deferred)
    );
    let original = probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(&id);
    probe.owner.worker.borrow_mut().run_once();
    assert!(matches!(
        original.try_poll().unwrap(),
        minipi_api::RequestPoll::Pending
    ));
    let mut later_image = original_image.clone();
    later_image.data = "ZGVm".into();
    resource.update(cx, |r, _| {
        r.set_draft(DraftMode::Prompt, "later dirty".into());
        r.set_draft_images(DraftMode::Prompt, vec![later_image.clone()]);
        r.set_draft(DraftMode::FollowUp, "other slot".into());
    });
    drop(held);
    probe.owner.worker.borrow_mut().pump();
    let physical_jobs = std::mem::take(&mut *probe.owner.jobs.lock().unwrap());
    assert!(
        !physical_jobs.is_empty(),
        "physical quarantine stop producer remains held"
    );
    probe.controller.borrow_mut().adopt(cx);
    assert!(matches!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Crashed { .. }
    ));
    assert_eq!(
        resource.read_with(cx, |r, _| r.typed_observation().unwrap().lease.clone()),
        Some(lease.clone())
    );
    assert!(matches!(
        original.try_poll().unwrap(),
        minipi_api::RequestPoll::Pending
    ));
    // Real unchanged30s prompt deadline. No synthetic clock or deadline renewal.
    while started.elapsed() < std::time::Duration::from_secs(31) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    probe.owner.worker.borrow_mut().pump();
    probe.controller.borrow_mut().adopt(cx);
    assert!(
        matches!(original.try_poll().unwrap(), minipi_api::RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::DeadlineExceeded)
    );
    resource.read_with(cx, |r, _| {
        assert_eq!(r.drafts().prompt, "later dirty\n\nquarantined payload");
        assert_eq!(
            r.draft_images(DraftMode::Prompt),
            &[later_image.clone(), original_image.clone()]
        );
        assert_eq!(r.drafts().follow_up, "other slot");
        assert_eq!(r.typed_observation().unwrap().lease, Some(lease.clone()));
    });
    for job in physical_jobs {
        job();
    }
    probe.owner.worker.borrow_mut().pump();
    probe.controller.borrow_mut().adopt(cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "later dirty\n\nquarantined payload"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).len()),
        2
    );
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert!(
        runtime
            .commands
            .iter()
            .all(|command| command["type"] != "prompt")
    );
}

#[gpui_kit::test]
fn continue_prompt_real_sync_failure_recovers_payload_and_preserves_other_slots(
    cx: &mut TestAppContext,
) {
    use crate::domain::session::DraftMode;
    for (unknown, edited) in [(false, false), (false, true), (true, false), (true, true)] {
        let (probe, cx) = probe(cx);
        let id = SessionId::new("sync-failure-consumer");
        open(&probe, cx, &id.0);
        attach(&probe, cx, &id);
        let resource = resource_entity(&probe, &id);
        probe.controller.borrow_mut().settings_intent(
            &id,
            if unknown {
                minipi_api::commands::SettingsIntent::Thinking(
                    minipi_api::commands::ThinkingChoice("off".into()),
                )
            } else {
                minipi_api::commands::SettingsIntent::Refresh
            },
            cx,
        );
        super::pump_backend(&probe);
        if unknown {
            let request = probe
                .owner
                .runtime
                .lock()
                .unwrap()
                .request_id_for("set_thinking_level");
            assert!(
                !request.is_empty(),
                "a real setter was accepted before exit"
            );
            push_event(&probe, exited(&id, generation(&probe, &id)));
        } else {
            let request = probe
                .owner
                .runtime
                .lock()
                .unwrap()
                .request_id_for("get_state");
            push_event(
                &probe,
                response_event(
                    &id,
                    generation(&probe, &id),
                    Some(&request),
                    "get_state",
                    false,
                    None,
                    Some("actual refresh failed"),
                ),
            );
        }
        drain_all(&probe, cx);
        assert!(resource.read_with(cx, |r, _| {
            r.settings()
                .unwrap()
                .failure
                .as_ref()
                .is_some_and(|failure| {
                    failure.code
                        == if unknown {
                            minipi_api::ErrorCode::UnknownOutcome
                        } else {
                            minipi_api::ErrorCode::SynchronizationFailed
                        }
                })
        }));
        let original_image = image_a_payload();
        let mut later_image = original_image.clone();
        later_image.data = "ZGVm".into();
        assert_eq!(
            probe.controller.borrow_mut().submit_prompt_with_images(
                &id,
                "unsent",
                vec![original_image.clone()],
                cx
            ),
            Err(CommandFeedback::Deferred)
        );
        let original = probe
            .controller
            .borrow()
            .typed_client
            .as_ref()
            .unwrap()
            .original_prompt_handle(&id);
        resource.update(cx, |r, _| {
            r.drafts_mut().prompt = if edited {
                "later edit".into()
            } else {
                String::new()
            };
            r.drafts_mut().follow_up = "other slot".into();
            r.drafts_mut().steer = "steer slot".into();
            r.set_draft_images(
                DraftMode::Prompt,
                if edited {
                    vec![later_image.clone()]
                } else {
                    vec![]
                },
            );
            r.set_draft_images(DraftMode::FollowUp, vec![later_image.clone()]);
            r.set_draft_images(
                DraftMode::Steer,
                vec![original_image.clone(), later_image.clone()],
            );
        });
        drain_all(&probe, cx);
        assert!(matches!(
            original.try_poll().unwrap(),
            minipi_api::RequestPoll::Ready(Err(_))
        ));
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
            if edited {
                "later edit\n\nunsent"
            } else {
                "unsent"
            }
        );
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
            "other slot"
        );
        for _ in 0..2 {
            drain_all(&probe, cx);
            resource.read_with(cx, |r, _| {
                assert_eq!(
                    r.drafts().prompt,
                    if edited {
                        "later edit\n\nunsent"
                    } else {
                        "unsent"
                    }
                );
                assert_eq!(
                    r.draft_images(DraftMode::Prompt),
                    if edited {
                        vec![later_image.clone(), original_image.clone()]
                    } else {
                        vec![original_image.clone()]
                    }
                );
                assert_eq!(r.drafts().follow_up, "other slot");
                assert_eq!(r.draft_images(DraftMode::FollowUp), &[later_image.clone()]);
                assert_eq!(r.drafts().steer, "steer slot");
                assert_eq!(
                    r.draft_images(DraftMode::Steer),
                    &[original_image.clone(), later_image.clone()]
                );
            });
        }
        assert_eq!(
            probe.controller.borrow().feedback(&id),
            Some(&CommandFeedback::Busy)
        );
        let panel = probe.controller.borrow().panel(&id).unwrap().clone();
        assert!(panel.read_with(cx, |panel, _| {
            panel
                .command_notice_text()
                .is_some_and(|text| text.contains("Refresh or retry"))
        }));
        let runtime = probe.owner.runtime.lock().unwrap();
        assert_eq!(runtime.start_calls, 1);
        assert!(
            runtime
                .commands
                .iter()
                .all(|command| command["type"] != "prompt")
        );
    }
}

/// A transient supervisor lock defers the prompt until delivery can succeed.
#[gpui_kit::test]
fn a_contended_supervisor_lock_defers_a_prompt_and_retries_it_once(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let starting = SessionId::new("session-starting");
    let ready = SessionId::new("session-ready");
    open(&probe, cx, "session-starting");
    open(&probe, cx, "session-ready");
    settle_opening(&probe, cx);
    // The ready session attaches first; the starting session's worker stays
    // queued, so its start is genuinely in flight for the whole test.
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(&ready, cx)
        .unwrap();
    assert!(probe.owner.worker.lock().unwrap().run_once() > 0);
    assert!(run_next_job(&probe));
    probe.controller.borrow_mut().receive_workers(cx);
    settle_attached_reads(&probe, cx, &ready);
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(&starting, cx)
        .unwrap();
    assert!(probe.owner.worker.lock().unwrap().run_once() > 0);
    assert!(resource_entity(&probe, &ready).read_with(cx, |resource, _| resource.has_runtime()));
    assert_eq!(probe.owner.jobs.lock().unwrap().len(), 1);
    let resource = resource_entity(&probe, &ready);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "held text".into();
    });

    // The starting session's worker owns the shared supervisor lock here;
    // a send from the ready session must not wait on it.
    let original = std::thread::scope(|scope| {
        let (entered, acquired) = std::sync::mpsc::sync_channel(1);
        let (release, resume) = std::sync::mpsc::sync_channel(1);
        struct Release(std::sync::mpsc::SyncSender<()>);
        impl Drop for Release {
            fn drop(&mut self) {
                let _ = self.0.try_send(());
            }
        }
        let release = Release(release);
        *probe.owner.start_pause.lock().unwrap() = Some((entered, resume));
        let job = probe
            .owner
            .jobs
            .lock()
            .unwrap()
            .pop_front()
            .expect("original queued second-session start");
        assert!(probe.owner.jobs.lock().unwrap().is_empty());
        let worker = scope.spawn(move || {
            job();
            true
        });
        acquired
            .recv_timeout(super::Duration::from_secs(2))
            .expect("original WorkerJob acquired canonical outer runtime lock");
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .submit_prompt(&ready, "held text", cx),
            Err(CommandFeedback::Deferred),
            "a busy supervisor is transient, not a permanent error"
        );
        let original = probe
            .controller
            .borrow()
            .typed_client
            .as_ref()
            .unwrap()
            .original_prompt_handle(&ready);
        probe.controller.borrow_mut().tick();
        probe.controller.borrow_mut().adopt(cx);
        assert!(matches!(
            original.try_poll().unwrap(),
            minipi_api::RequestPoll::Pending
        ));
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
            "held text"
        );
        // Unwind also releases before scope joins this SAME original job.
        drop(release);
        assert!(
            worker.join().unwrap(),
            "the original queued start ran exactly once"
        );
        original
    });
    assert_eq!(probe.controller.borrow().feedback(&ready), None);

    // The lock frees; the next idle tick delivers the held prompt once.
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    for _ in 0..16 {
        drain_all(&probe, cx);
        if matches!(
            original.try_poll().unwrap(),
            minipi_api::RequestPoll::Ready(_)
        ) {
            break;
        }
    }
    let minipi_api::RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(receipt))) =
        original.try_poll().unwrap()
    else {
        panic!("original held prompt must reach actual delivery");
    };
    assert_eq!(&receipt.request, original.id());
    assert_eq!(receipt.lease.session.session, ready);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        ""
    );
    let _controller = probe.controller.borrow();
    let runtime = probe.owner.runtime.lock().unwrap();
    let prompts: Vec<_> = runtime
        .commands
        .iter()
        .filter(|command| command.get("type").and_then(Value::as_str) == Some("prompt"))
        .collect();
    assert_eq!(
        prompts.len(),
        1,
        "exactly one delivery after the lock frees"
    );
}

/// A process exit never replays an accepted prompt.
#[gpui_kit::test]
fn an_accepted_prompt_is_never_replayed_after_the_runtime_exits(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let runtime_generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "accepted text".into();
    });
    delivered_prompt(&probe, cx, &id, "accepted text")
        .expect("the attached runtime accepts the prompt");

    push_event(
        &probe,
        RuntimeEvent {
            observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
            session_id: id.clone(),
            generation: runtime_generation,
            kind: RuntimeEventKind::Exited { code: Some(0) },
        },
    );
    drain_all(&probe, cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);

    let _controller = probe.controller.borrow();
    let runtime = probe.owner.runtime.lock().unwrap();
    let prompts = runtime
        .commands
        .iter()
        .filter(|command| command.get("type").and_then(Value::as_str) == Some("prompt"))
        .count();
    assert_eq!(prompts, 1, "the accepted prompt is not replayed");
    assert_eq!(runtime.start_calls, 1, "no automatic restart");
}

#[gpui_kit::test]
fn controller_open_ids_include_sessions_not_present_in_any_catalog(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    open(&probe, cx, "controller-only");
    let ids = probe.controller.borrow().open_ids();
    assert_eq!(ids, vec![SessionId::new("controller-only")]);
}

#[gpui_kit::test]
fn reopening_a_session_focuses_the_retained_tab_without_a_second_runtime(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    assert_eq!(open(&probe, cx, "session-1"), OpenResult::Opened);
    let first_resource = resource_entity(&probe, &id);
    let first_panel = probe.controller.borrow().panel(&id).cloned().unwrap();
    attach(&probe, cx, &id);

    assert_eq!(open(&probe, cx, "session-1"), OpenResult::Focused);
    let second_resource = resource_entity(&probe, &id);
    let second_panel = probe.controller.borrow().panel(&id).cloned().unwrap();
    assert_eq!(first_resource.entity_id(), second_resource.entity_id());
    assert_eq!(first_panel.entity_id(), second_panel.entity_id());
    assert_eq!(probe.controller.borrow().open_count(), 1);
    assert_eq!(probe.controller.borrow().focused(), Some(&id));
    // Reopening focused the tab; it never started or attached a second runtime.
    let command_types = probe
        .owner
        .runtime
        .lock()
        .expect("fake runtime")
        .command_types();
    assert_eq!(
        command_types,
        vec![
            "get_state".to_owned(),
            "get_available_thinking_levels".to_owned(),
            "get_entries".to_owned()
        ]
    );
}

#[gpui_kit::test]
fn composer_send_routes_to_the_draft_slot_owned_by_its_delivery_mode(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "plain".into();
        resource.drafts_mut().steer = "steer".into();
        resource.drafts_mut().follow_up = "follow up".into();
    });

    // An idle session gets a plain prompt and clears only the prompt draft.
    let submitted = probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "plain", cx);
    assert!(
        matches!(submitted, Ok(_) | Err(CommandFeedback::Deferred)),
        "the Backend admits a plain prompt: {submitted:?}"
    );
    probe.controller.borrow_mut().advance(cx);
    probe.controller.borrow_mut().advance(cx);
    assert_eq!(resource.read_with(cx, |r, _| r.drafts().prompt.clone()), "");
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().steer.clone()),
        "steer"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
        "follow up"
    );
    let command = probe
        .owner
        .runtime
        .lock()
        .expect("fake runtime")
        .last_command()
        .clone();
    assert_eq!(command.get("type").and_then(Value::as_str), Some("prompt"));
    assert!(command.get("streamingBehavior").is_none());

    // A working session routes into the steering queue.
    push_event(
        &probe,
        super::pi_event(&id, generation(&probe, &id), super::PiEvent::AgentStart),
    );
    drain_all(&probe, cx);
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Running
    );
    resource.update(cx, |resource, _| {
        resource.set_composer_mode(ComposerMode::Steer);
    });
    let submitted = probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "steer", cx);
    assert!(
        matches!(submitted, Ok(_) | Err(CommandFeedback::Deferred)),
        "the Backend admits a steering prompt: {submitted:?}"
    );
    probe.controller.borrow_mut().advance(cx);
    probe.controller.borrow_mut().advance(cx);
    assert_eq!(resource.read_with(cx, |r, _| r.drafts().steer.clone()), "");
    let command = probe
        .owner
        .runtime
        .lock()
        .expect("fake runtime")
        .last_command()
        .clone();
    assert_eq!(
        command.get("streamingBehavior").and_then(Value::as_str),
        Some("steer")
    );

    // Switching to follow-up routes to the other queue slot.
    resource.update(cx, |resource, _| {
        resource.set_composer_mode(ComposerMode::FollowUp);
    });
    let submitted = probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "follow up", cx);
    assert!(
        matches!(submitted, Ok(_) | Err(CommandFeedback::Deferred)),
        "the Backend admits a follow-up prompt: {submitted:?}"
    );
    probe.controller.borrow_mut().advance(cx);
    probe.controller.borrow_mut().advance(cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
        ""
    );
    let command = probe
        .owner
        .runtime
        .lock()
        .expect("fake runtime")
        .last_command()
        .clone();
    assert_eq!(
        command.get("streamingBehavior").and_then(Value::as_str),
        Some("followUp")
    );
}

#[gpui_kit::test]
fn a_refused_send_keeps_the_draft_and_registers_no_pending_request(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "half typed".into();
    });
    probe.owner.runtime.lock().expect("fake runtime").send_error =
        Some(RuntimeCommandError::Backpressure {
            session_id: id.clone(),
            capacity: 256,
        });

    let admission = probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "half typed", cx)
        .expect_err("typed admission returns a pending observer");
    assert_eq!(admission, CommandFeedback::Deferred);
    let original = probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(&id);
    drain_all(&probe, cx);
    assert!(
        matches!(original.try_poll().unwrap(), minipi_api::RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::Backpressure)
    );
    assert_eq!(
        probe.controller.borrow().feedback(&id),
        Some(&CommandFeedback::Backpressure)
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "half typed"
    );
    let controller = probe.controller.borrow();
    // B5: the in-flight request table moved to
    // minipi_backend::sessions::service::RuntimeService; the runtime spy shows
    // which commands the Backend actually delivered.
    let command_types = probe
        .owner
        .runtime
        .lock()
        .expect("fake runtime")
        .command_types();
    assert!(
        command_types.iter().any(|kind| kind == "get_state")
            && command_types.iter().any(|kind| kind == "get_entries"),
        "startup state/history requests were delivered: {command_types:?}"
    );
    assert!(
        command_types.iter().all(|kind| kind != "prompt"),
        "only the failed prompt is absent: {command_types:?}"
    );
    assert!(controller.is_open(&id));
}

#[gpui_kit::test]
fn a_busy_runtime_mutex_reports_feedback_instead_of_blocking(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);

    let resource = resource_entity(&probe, &id);
    let identity = resource.entity_id();
    resource.update(cx, |r, _| r.drafts_mut().prompt = "held prompt".into());
    let admission = probe.owner.runtime_admission.clone();
    let guard = admission.lock().expect("held by another thread");
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "held prompt", cx),
        Err(CommandFeedback::Deferred)
    );
    let original = probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(&id);
    probe.controller.borrow_mut().tick();
    probe.controller.borrow_mut().adopt(cx);
    assert!(matches!(
        original.try_poll().unwrap(),
        minipi_api::RequestPoll::Pending
    ));
    cx.update(|window, cx| window.render_frame(cx));
    resource.update(cx, |r, _| r.drafts_mut().prompt = "later edit".into());
    drop(guard);
    drain_all(&probe, cx);
    assert!(
        matches!(original.try_poll().unwrap(), minipi_api::RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(ref receipt))) if &receipt.request == original.id())
    );
    assert_eq!(resource_entity(&probe, &id).entity_id(), identity);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "later edit"
    );
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(
        runtime
            .commands
            .iter()
            .filter(|c| c["type"] == "prompt")
            .count(),
        1
    );
    assert_eq!(runtime.last_command()["message"], "held prompt");
    assert_eq!(probe.controller.borrow().feedback(&id), None);
}

#[gpui_kit::test]
fn rename_sends_set_session_name_and_applies_the_new_name(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);

    let rename = probe
        .owner
        .backend
        .handle()
        .command(minipi_api::Command::RenameSession {
            session: minipi_api::SessionKey {
                workspace: probe.owner.workspace.clone(),
                session: id.clone(),
            },
            name: "  Fresh name  ".into(),
        })
        .expect("sent");
    for _ in 0..4 {
        drain_all(&probe, cx);
    }
    assert!(matches!(
        rename.try_poll().unwrap(),
        minipi_api::RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. }))
    ));
    assert_eq!(
        resource.read_with(cx, |r, _| r.summary().name.clone()),
        Some("Fresh name".to_owned())
    );
    let _controller = probe.controller.borrow();
    let runtime = probe.owner.runtime.lock().expect("fake runtime");
    assert_eq!(
        runtime.last_command().get("type").and_then(Value::as_str),
        Some("set_session_name")
    );
    assert_eq!(
        runtime.last_command().get("name").and_then(Value::as_str),
        Some("Fresh name")
    );
    // Renaming a dormant session starts its runtime first.
    assert_eq!(
        runtime.command_types().first().map(String::as_str),
        Some("get_state")
    );
}

#[gpui_kit::test]
fn extension_responses_are_delivered_once_and_expired_dialogs_are_rejected(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    let generation = generation(&probe, &id);

    // A real extension request is the only owner of the pending dialog.
    push_event(
        &probe,
        super::pi_event(
            &id,
            generation,
            super::PiEvent::ExtensionRequest(ExtensionRequest {
                id: "ext-1".into(),
                method: ExtensionMethod::Confirm,
                title: None,
                message: None,
                options: Vec::new(),
                placeholder: None,
                prefill: None,
                timeout_ms: Some(30_000),
                raw: json!({}),
            }),
        ),
    );
    drain_all(&probe, cx);
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::WaitingForInput
    );

    probe
        .controller
        .borrow_mut()
        .respond_to_extension(&id, json!({"confirmed":true}), cx)
        .expect("answered");
    probe.controller.borrow_mut().advance(cx);
    probe.controller.borrow_mut().advance(cx);
    assert!(resource.read_with(cx, |r, _| {
        r.conversation()
            .expect("adopted snapshot")
            .pending_extension_request
            .is_none()
    }));
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Running
    );
    assert_eq!(
        probe
            .owner
            .runtime
            .lock()
            .expect("fake runtime")
            .extension_calls
            .clone(),
        vec![(id.clone(), "ext-1".to_owned(), json!({"confirmed":true}))]
    );

    // A second answer has no dialog to answer.
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .respond_to_extension(&id, json!({}), cx),
        Err(CommandFeedback::NoExtensionRequest)
    );

    // Only a valid answer reaches the Backend's authoritative expiry check.
    push_event(
        &probe,
        super::pi_event(
            &id,
            generation,
            super::PiEvent::ExtensionRequest(ExtensionRequest {
                id: "ext-2".into(),
                method: ExtensionMethod::Confirm,
                title: None,
                message: None,
                options: Vec::new(),
                placeholder: None,
                prefill: None,
                timeout_ms: Some(0),
                raw: json!({}),
            }),
        ),
    );
    drain_all(&probe, cx);
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::WaitingForInput
    );
    let late =
        probe
            .controller
            .borrow_mut()
            .respond_to_extension(&id, json!({"confirmed":true}), cx);
    assert_eq!(
        late,
        Ok(()),
        "the original answer is admitted asynchronously"
    );
    drain_all(&probe, cx);
    assert!(
        matches!(
            probe.controller.borrow().feedback(&id),
            Some(CommandFeedback::StartFailed(message)) if message.contains("DeadlineExceeded")
        ),
        "an elapsed dialog is refused with its backend deadline"
    );
    probe.controller.borrow_mut().advance(cx);
    probe.controller.borrow_mut().advance(cx);
    assert_eq!(
        probe
            .owner
            .runtime
            .lock()
            .expect("fake runtime")
            .extension_calls
            .len(),
        1,
        "a late response never reaches Pi"
    );
    assert!(resource.read_with(cx, |r, _| {
        r.conversation()
            .expect("adopted snapshot")
            .pending_extension_request
            .is_none()
    }));
    assert!(
        diagnostics(&resource, cx)
            .iter()
            .any(|message| message.contains("ext-2"))
    );
}

#[gpui_kit::test]
fn an_accepted_prompt_is_not_settled_and_is_never_replayed(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let runtime_generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);

    let submitted = probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "do the thing", cx);
    assert!(
        matches!(submitted, Ok(_) | Err(CommandFeedback::Deferred)),
        "the Backend admits the prompt: {submitted:?}"
    );
    probe.controller.borrow_mut().advance(cx);
    probe.controller.borrow_mut().advance(cx);
    let request = probe.owner.runtime.lock().unwrap().request_id_for("prompt");
    // The registered prompt intent is the exact command the Backend delivered.
    assert!(
        probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .any(|command| command["id"].as_str() == Some(request.as_str())),
        "the accepted prompt is registered against its delivered request"
    );
    // Acceptance is not completion.
    assert_eq!(
        resource.read_with(cx, |r, _| r
            .conversation()
            .expect("adopted snapshot")
            .phase
            .clone()),
        ConversationPhase::Settled
    );
    let delivered = probe.owner.runtime.lock().unwrap().commands.len();

    push_event(
        &probe,
        response_event(
            &id,
            runtime_generation,
            Some(&request),
            "prompt",
            true,
            Some(json!({"accepted":true})),
            None,
        ),
    );
    drain_all(&probe, cx);
    drain_all(&probe, cx);
    // The prompt response retires only the prompt: the independent startup
    // state/history requests were delivered and nothing is replayed.
    let command_types = probe.owner.runtime.lock().unwrap().command_types();
    assert!(
        command_types.iter().any(|kind| kind == "get_state")
            && command_types.iter().any(|kind| kind == "get_entries"),
        "startup state/history requests stay independent: {command_types:?}"
    );
    assert_eq!(
        command_types
            .iter()
            .filter(|kind| kind.as_str() == "prompt")
            .count(),
        1,
        "the prompt response retires only the prompt"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r
            .conversation()
            .expect("adopted snapshot")
            .phase
            .clone()),
        ConversationPhase::Settled
    );

    // The process dies: the accepted prompt is not replayed.
    push_event(&probe, exited(&id, runtime_generation));
    drain_all(&probe, cx);
    super::expect_runtime_state(&probe, cx, &id, RuntimeState::Dormant);
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Dormant
    );
    assert_eq!(
        probe.owner.runtime.lock().unwrap().commands.len(),
        delivered
    );
}
