use super::{
    CommandFeedback, ComposerMode, ConversationPhase, Duration, ExtensionMethod, ExtensionRequest,
    Instant, OpenResult, RuntimeCommandError, RuntimeEvent, RuntimeEventKind, RuntimeState,
    SessionId, TestAppContext, Value, attach, diagnostics, drain_all, exited, generation, json,
    open, probe, push_event, resource_entity, response_event, run_next_job,
};

fn image_a_payload() -> minipi_domain::session::PromptImage {
    minipi_domain::session::PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("photo.png".into()),
    }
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
    resource.update(cx, |r, _| {
        r.set_runtime_state(RuntimeState::Running);
        r.set_draft(DraftMode::Steer, " queued \n\tbody \n\t".into());
        r.set_draft_images(DraftMode::Steer, vec![image.clone(), image.clone()]);
    });
    let request = p
        .controller
        .borrow_mut()
        .submit_prompt_with_images(
            &id,
            " queued \n\tbody \n\t",
            vec![image.clone(), image.clone()],
            cx,
        )
        .unwrap();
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
            Some(json!({"steering":["queued \n\tbody"], "followUp":[]})),
            None,
        ),
    );
    drain_all(&p, cx);
    resource.read_with(cx, |r, _| {
        assert_eq!(r.drafts().steer, "local \n\t\n\nqueued \n\tbody");
        assert_eq!(r.drafts().steer_images, vec![image.clone(), image.clone()]);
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
    resource.update(cx, |r, _| {
        r.set_runtime_state(RuntimeState::Running);
        r.set_draft(DraftMode::Steer, "queued".into());
        r.set_draft_images(DraftMode::Steer, vec![image.clone()]);
    });
    let request = probe
        .controller
        .borrow_mut()
        .submit_prompt_with_images(&id, "queued", vec![image.clone()], cx)
        .unwrap();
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
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .request_id_for("clear_queue");
    push_event(
        &probe,
        RuntimeEvent {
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
    let request = probe
        .controller
        .borrow_mut()
        .submit_prompt_with_images(&id, "", vec![image.clone()], cx)
        .unwrap();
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
    assert!(run_next_job(&probe));
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert!(resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).is_empty()));
    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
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
    probe.controller.borrow().runtime.lock().unwrap().send_error =
        Some(RuntimeCommandError::Backpressure {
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
    probe.controller.borrow().runtime.lock().unwrap().send_error = None;
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).to_vec()),
        vec![replacement]
    );
    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
    let prompts: Vec<_> = runtime
        .commands
        .iter()
        .filter(|c| c["type"] == "prompt")
        .collect();
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0]["images"][0], image.wire_value());
}

#[gpui_kit::test]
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
        let runtime = std::sync::Arc::clone(&probe.controller.borrow().runtime);
        let held = runtime.lock().unwrap();
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .submit_prompt(&id, "unsent", cx),
            Err(CommandFeedback::Deferred)
        );
        drop(held);
        resource.update(cx, |r, _| {
            r.drafts_mut().prompt.clear();
            r.settings.fail(kind, "setter outcome uncertain");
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
        assert!(controller.pending_prompt(&id).is_none());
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
fn continue_prompt_uncertainty_cancels_idle_retry_and_preserves_later_edits(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("continue-idle-uncertainty");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .sessions
        .get_mut(&id)
        .unwrap()
        .host
        .idle_release_generation = Some(live);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "unsent", cx),
        Err(CommandFeedback::Deferred)
    );
    resource.update(cx, |r, _| {
        r.drafts_mut().prompt = "later edit".into();
        r.drafts_mut().follow_up = "other slot".into();
        r.settings.fail(
            crate::sessions::SettingsFailureKind::UnknownOutcome,
            "setter uncertain",
        );
    });
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert!(probe.controller.borrow().pending_prompt(&id).is_none());
    assert_eq!(
        probe.controller.borrow().sessions[&id].host.start_retry,
        None
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "later edit"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
        "other slot"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.settings.failure.as_ref().unwrap().kind.clone()),
        crate::sessions::SettingsFailureKind::UnknownOutcome
    );
    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert!(runtime.commands.iter().all(|c| c["type"] != "prompt"));
}

#[gpui_kit::test]
fn continue_prompt_recovers_a_missing_attached_transport(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("continue-missing");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "first", cx)
        .unwrap();
    let live = generation(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .route_event(super::pi_event(&id, live, super::PiEvent::AgentSettled), cx);
    resource.update(cx, |r, _| r.drafts_mut().prompt = "continue".into());
    {
        let controller = probe.controller.borrow();
        let mut runtime = controller.runtime.lock().unwrap();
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
    probe.controller.borrow().runtime.lock().unwrap().send_error = None;
    assert!(run_next_job(&probe));
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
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
fn continue_prompt_recovers_disappearance_between_readiness_and_send(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("continue-race");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let old = generation(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "first", cx)
        .unwrap();
    probe
        .controller
        .borrow_mut()
        .route_event(super::pi_event(&id, old, super::PiEvent::AgentSettled), cx);
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .disappear_on_prompt = true;
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "second", cx),
        Err(CommandFeedback::Deferred)
    );
    assert!(run_next_job(&probe));
    probe.controller.borrow_mut().receive_workers(cx);
    // The old process's late exit cannot detach the replacement or replay work.
    probe
        .controller
        .borrow_mut()
        .route_event(exited(&id, old), cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert_ne!(generation(&probe, &id), old);
    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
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
    probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "first", cx)
        .unwrap();
    probe.controller.borrow_mut().route_event(super::pi_event(&id, live, super::PiEvent::MessageEnd {
        message: crate::pi::protocol::normalize_message(json!({"role":"assistant", "content":[], "stopReason":"error", "errorMessage":"Upstream HTTP/2 stream failed"})),
    }), cx);
    probe
        .controller
        .borrow_mut()
        .route_event(super::pi_event(&id, live, super::PiEvent::AgentSettled), cx);
    probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "second", cx)
        .unwrap();
    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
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
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .start_error = Some("spawn denied".into());
        assert!(run_next_job(&probe));
        probe.controller.borrow_mut().receive_workers(cx);
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
            if edited { "new edit" } else { "unsent" }
        );
        assert!(probe.controller.borrow().pending_prompt(&id).is_none());
        assert!(
            diagnostics(&resource, cx)
                .iter()
                .any(|message| message.contains("spawn denied"))
        );
    }
}

#[gpui_kit::test]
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
                resource.update(cx, |r, _| r.prepare_workspace_switch(42).unwrap());
                CommandFeedback::Stopping
            }
            "quarantine" => {
                probe
                    .controller
                    .borrow_mut()
                    .sessions
                    .get_mut(&id)
                    .unwrap()
                    .host
                    .quarantine(live);
                CommandFeedback::Stopping
            }
            "settings" => {
                resource.update(cx, |r, _| {
                    r.settings.fail(
                        crate::sessions::SettingsFailureKind::UnknownOutcome,
                        "accepted setter uncertain",
                    )
                });
                CommandFeedback::Busy
            }
            "replacement" => {
                probe
                    .controller
                    .borrow()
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
        assert!(probe.controller.borrow().pending_prompt(&id).is_none());
        assert!(
            diagnostics(&resource, cx)
                .iter()
                .any(|message| message.contains("Pi refused prompt:"))
        );
        assert_eq!(
            probe
                .controller
                .borrow()
                .runtime
                .lock()
                .unwrap()
                .start_calls,
            1
        );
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
        r.set_runtime_state(RuntimeState::Running);
        r.set_composer_mode(ComposerMode::FollowUp);
    });
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .disappear_on_prompt = true;
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "unsent", cx),
        Err(CommandFeedback::Deferred)
    );
    resource.update(cx, |r, _| r.drafts_mut().follow_up.clear());
    for _ in 0..=super::MAX_INTENT_ATTEMPTS {
        if probe.controller.borrow().pending_prompt(&id).is_none() {
            break;
        }
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .disappear_on_prompt = true;
        assert!(run_next_job(&probe));
        probe.controller.borrow_mut().receive_workers(cx);
    }
    assert!(probe.controller.borrow().pending_prompt(&id).is_none());
    // The original working attachment routed this submission to FollowUp.
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
        "unsent"
    );
    assert!(
        diagnostics(&resource, cx)
            .iter()
            .any(|message| message.contains("deferred command"))
    );
    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
    assert!(runtime.start_calls <= usize::from(super::MAX_INTENT_ATTEMPTS) + 2);
    assert!(runtime.commands.iter().all(|c| c["type"] != "prompt"));
}

/// A transient supervisor lock defers the prompt until delivery can succeed.
#[gpui_kit::test]
fn a_contended_supervisor_lock_defers_a_prompt_and_retries_it_once(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let starting = SessionId::new("session-starting");
    let ready = SessionId::new("session-ready");
    open(&probe, cx, "session-starting");
    open(&probe, cx, "session-ready");
    // The ready session attaches first; the starting session's worker stays
    // queued, so its start is genuinely in flight for the whole test.
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(&ready, cx)
        .unwrap();
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(&starting, cx)
        .unwrap();
    assert!(run_next_job(&probe));
    probe.controller.borrow_mut().receive_workers(cx);
    assert!(resource_entity(&probe, &ready).read_with(cx, |resource, _| resource.has_runtime()));
    assert_eq!(probe.jobs.lock().unwrap().len(), 1);
    let resource = resource_entity(&probe, &ready);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "held text".into();
    });

    // The starting session's worker owns the shared supervisor lock here;
    // a send from the ready session must not wait on it.
    let runtime = probe.controller.borrow().runtime.clone();
    let guard = runtime.lock().expect("held by the other session's worker");
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&ready, "held text", cx),
        Err(CommandFeedback::Deferred),
        "a busy supervisor is transient, not a permanent error"
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "held text"
    );
    drop(guard);
    assert_eq!(probe.controller.borrow().feedback(&ready), None);

    // The lock frees; the next idle tick delivers the held prompt once.
    assert!(run_next_job(&probe));
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        ""
    );
    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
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
    probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "accepted text", cx)
        .expect("the attached runtime accepts the prompt");

    push_event(
        &probe,
        RuntimeEvent {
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

    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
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
        .controller
        .borrow()
        .runtime
        .lock()
        .expect("fake runtime")
        .command_types();
    assert_eq!(
        command_types,
        vec!["get_state".to_owned(), "get_entries".to_owned()]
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
    probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "plain", cx)
        .expect("accepted");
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
        .controller
        .borrow()
        .runtime
        .lock()
        .expect("fake runtime")
        .last_command()
        .clone();
    assert_eq!(command.get("type").and_then(Value::as_str), Some("prompt"));
    assert!(command.get("streamingBehavior").is_none());

    // A working session routes into the steering queue.
    resource.update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Running);
        resource.set_composer_mode(ComposerMode::Steer);
    });
    probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "steer", cx)
        .expect("accepted");
    assert_eq!(resource.read_with(cx, |r, _| r.drafts().steer.clone()), "");
    let command = probe
        .controller
        .borrow()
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
    probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "follow up", cx)
        .expect("accepted");
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
        ""
    );
    let command = probe
        .controller
        .borrow()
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
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .expect("fake runtime")
        .send_error = Some(RuntimeCommandError::Backpressure {
        session_id: id.clone(),
        capacity: 256,
    });

    let error = probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "half typed", cx)
        .expect_err("a full queue refuses the prompt");
    assert_eq!(error, CommandFeedback::Backpressure);
    assert_eq!(
        probe.controller.borrow().feedback(&id),
        Some(&CommandFeedback::Backpressure)
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "half typed"
    );
    let controller = probe.controller.borrow();
    assert_eq!(
        controller.sessions[&id].host.pending.len(),
        2,
        "only the failed prompt is absent; startup state/history requests were delivered"
    );
    assert!(controller.is_open(&id));
}

#[gpui_kit::test]
fn a_busy_runtime_mutex_reports_feedback_instead_of_blocking(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);

    let runtime = probe.controller.borrow().runtime.clone();
    let guard = runtime.lock().expect("held by another thread");
    let error = probe
        .controller
        .borrow_mut()
        .send(&id, json!({"type":"get_state"}))
        .expect_err("a busy mutex must not stall a frame");
    assert_eq!(error, CommandFeedback::Busy);
    assert_eq!(
        probe.controller.borrow().feedback(&id),
        Some(&CommandFeedback::Busy)
    );
    drop(guard);
    assert!(
        probe
            .controller
            .borrow_mut()
            .send(&id, json!({"type":"get_state"}))
            .is_ok()
    );
    assert_eq!(probe.controller.borrow().feedback(&id), None);
}

#[gpui_kit::test]
fn rename_sends_set_session_name_and_applies_the_new_name(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);

    probe
        .controller
        .borrow_mut()
        .rename(&id, "  Fresh name  ", cx)
        .expect("sent");
    assert_eq!(
        resource.read_with(cx, |r, _| r.summary().name.clone()),
        Some("Fresh name".to_owned())
    );
    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().expect("fake runtime");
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
    let now = Instant::now();

    resource.update(cx, |resource, _| {
        resource.conversation_mut().pending_extension_request = Some(ExtensionRequest {
            id: "ext-1".into(),
            method: ExtensionMethod::Confirm,
            title: None,
            message: None,
            options: Vec::new(),
            placeholder: None,
            prefill: None,
            timeout_ms: None,
            raw: json!({}),
        });
        resource.conversation_mut().pending_extension_deadline =
            Some(now + Duration::from_secs(30));
        resource.set_runtime_state(RuntimeState::WaitingForInput);
    });

    probe
        .controller
        .borrow_mut()
        .respond_to_extension(&id, json!({"confirmed":true}), now, cx)
        .expect("answered");
    assert!(resource.read_with(cx, |r, _| {
        r.conversation().pending_extension_request.is_none()
    }));
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Running
    );
    assert_eq!(
        probe
            .controller
            .borrow()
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
            .respond_to_extension(&id, json!({}), now, cx),
        Err(CommandFeedback::NoExtensionRequest)
    );

    // An elapsed dialog clears itself and rejects the late response.
    resource.update(cx, |resource, _| {
        resource.conversation_mut().pending_extension_request = Some(ExtensionRequest {
            id: "ext-2".into(),
            method: ExtensionMethod::Confirm,
            title: None,
            message: None,
            options: Vec::new(),
            placeholder: None,
            prefill: None,
            timeout_ms: None,
            raw: json!({}),
        });
        resource.conversation_mut().pending_extension_deadline = Some(now - Duration::from_secs(1));
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .respond_to_extension(&id, json!({}), now, cx),
        Err(CommandFeedback::ExpiredExtension)
    );
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .expect("fake runtime")
            .extension_calls
            .len(),
        1,
        "a late response never reaches Pi"
    );
    assert!(resource.read_with(cx, |r, _| {
        r.conversation().pending_extension_request.is_none()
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

    let request = probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "do the thing", cx)
        .expect("accepted");
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .pending
            .contains_key(&request)
    );
    // Acceptance is not completion.
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().phase.clone()),
        ConversationPhase::Settled
    );
    let delivered = probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .commands
        .len();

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
    assert_eq!(
        probe.controller.borrow().sessions[&id].host.pending.len(),
        2,
        "prompt response retires only the prompt; startup requests are independent"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().phase.clone()),
        ConversationPhase::Settled
    );

    // The process dies: the accepted prompt is not replayed.
    push_event(&probe, exited(&id, runtime_generation));
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Dormant
    );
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
}
