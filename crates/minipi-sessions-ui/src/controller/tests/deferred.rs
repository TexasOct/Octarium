use super::{
    CommandFeedback, Instant, Probe, RuntimeCommandError, SessionId, TestAppContext, Value,
    VisualTestContext, attach, diagnostics, open, probe, resource_entity, run_jobs, run_next_job,
};

/// Drives the Backend-owned close until the tab is released.
///
/// A close that still awaits the user's decision keeps the tab open, so a
/// released tab proves the dormant request needed no approval.
fn close_dormant(probe: &Probe, cx: &mut VisualTestContext, id: &SessionId) {
    probe
        .controller
        .borrow_mut()
        .request_close(id, Instant::now(), cx);
    for _ in 0..8 {
        if !probe.controller.borrow().is_open(id) {
            break;
        }
        probe.controller.borrow_mut().advance(cx);
    }
    assert!(
        !probe.controller.borrow().is_open(id),
        "a dormant close releases the tab without a decision"
    );
}

#[gpui_kit::test]
fn unnamed_creation_does_not_start_or_name_pi(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    close_dormant(&probe, cx, &id);
    open(&probe, cx, "session-1");
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |r, _| r.summary().name.clone()),
        None
    );
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
    probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "hello", cx)
        .unwrap_err();
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        probe.owner.runtime.lock().unwrap().command_types(),
        ["get_state", "get_entries", "prompt"]
    );
}

#[gpui_kit::test]
fn rejected_prompt_preserves_drafts_and_other_session(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    open(&probe, cx, "session-2");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |r, _| r.drafts_mut().prompt = "keep prompt".into());
    let other = resource_entity(&probe, &SessionId::new("session-2"));
    let other_name = other.read_with(cx, |r, _| r.summary().name.clone());
    probe.owner.runtime.lock().unwrap().send_error = Some(RuntimeCommandError::Disconnected {
        session_id: id.clone(),
    });
    assert!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "keep prompt", cx)
            .is_err()
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "keep prompt"
    );
    assert_eq!(
        other.read_with(cx, |r, _| r.summary().name.clone()),
        other_name
    );
    assert!(
        !probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .iter()
            .any(|kind| kind == "set_session_name"),
        "a rejected prompt never issues an automatic rename"
    );
}

#[gpui_kit::test]
fn first_prompt_is_delivered_once_without_automatic_rename(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |r, _| {
        r.drafts_mut().prompt = "hello".into();
        r.drafts_mut().steer = "keep steer".into();
    });
    assert!(probe.owner.jobs.lock().unwrap().is_empty());
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "hello", cx),
        Err(CommandFeedback::Deferred)
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    probe.controller.borrow_mut().flush_deferred(&id, cx);
    let controller = probe.controller.borrow();
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(
        runtime.command_types(),
        ["get_state", "get_entries", "prompt"]
    );
    assert_eq!(runtime.last_command()["type"], "prompt");
    drop(runtime);
    drop(controller);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().steer.clone()),
        "keep steer"
    );
    assert_eq!(resource.read_with(cx, |r, _| r.drafts().prompt.clone()), "");
}

#[gpui_kit::test]
fn explicit_rename_is_delivered(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    // A settled dormant title is a Backend-owned display update, not deferred
    // controller state: admission succeeds and the Backend applies it.
    probe.controller.borrow_mut().advance(cx);
    assert_eq!(
        probe.controller.borrow_mut().rename(&id, "My work", cx),
        Ok(())
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |r, _| r.summary().name.clone()),
        Some("My work".into())
    );
    assert!(
        !probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .iter()
            .any(|kind| kind == "set_session_name"),
        "a dormant title reaches no Pi rename RPC"
    );
}

#[gpui_kit::test]
fn start_worker_is_deferred_deduplicated_and_seeds_once(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "keep me".into()
    });

    for _ in 0..3 {
        probe
            .controller
            .borrow_mut()
            .ensure_runtime(&id, cx)
            .unwrap();
    }
    assert_eq!(probe.owner.jobs.lock().unwrap().len(), 1);
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
    // A prompt arriving while the start worker is in flight is held as one
    // deferred intent instead of being refused outright or delivered twice.
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "keep me", cx),
        Err(CommandFeedback::Deferred)
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "keep me"
    );
    assert!(
        !probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .iter()
            .any(|kind| kind == "prompt"),
        "the pending prompt stays unsent while the start worker owns the session"
    );

    assert!(run_next_job(&probe));
    assert!(!resource.read_with(cx, |r, _| r.has_runtime()));
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(&id, cx)
        .unwrap();
    let controller = probe.controller.borrow();
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert_eq!(
        runtime.command_types(),
        ["get_state", "get_entries", "prompt"],
        "seeding happens once and the held prompt is delivered once"
    );
    drop(runtime);
    drop(controller);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "",
        "the accepted delivery clears the prompt draft"
    );
    assert_eq!(
        probe.owner.runtime.lock().unwrap().commands.len(),
        3,
        "the attached generation holds exactly the seeded commands"
    );
}

/// A first Enter during a slow start is a one-shot deferred intent, not a
/// refused command and not a replay. It is delivered exactly once when the
/// matching generation attaches, clearing only its own draft slot.
#[gpui_kit::test]
fn a_prompt_submitted_during_a_slow_start_is_deferred_and_delivered_exactly_once(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "slow hello".into();
        resource.drafts_mut().steer = "unrelated steer".into();
    });
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(&id, cx)
        .unwrap();

    for _ in 0..2 {
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .submit_prompt(&id, "slow hello", cx),
            Err(CommandFeedback::Deferred),
            "a second Enter before attach is not a second submission"
        );
    }
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "slow hello",
        "the draft survives until a send is actually accepted"
    );
    assert!(
        probe.owner.runtime.lock().unwrap().commands.is_empty(),
        "nothing reaches Pi before attach"
    );

    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);

    let controller = probe.controller.borrow();
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(
        runtime.command_types(),
        ["get_state", "get_entries", "prompt"]
    );
    let prompts: Vec<_> = runtime
        .commands
        .iter()
        .filter(|command| command.get("type").and_then(Value::as_str) == Some("prompt"))
        .collect();
    assert_eq!(prompts.len(), 1, "exactly one delivery");
    assert!(prompts[0].get("streamingBehavior").is_none());
    drop(runtime);
    drop(controller);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "",
        "accepted delivery clears the prompt draft"
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().steer.clone()),
        "unrelated steer",
        "the steer draft is untouched"
    );
    assert_eq!(
        probe.controller.borrow().feedback(&id),
        None,
        "a deferred intent is not an error"
    );
}

#[gpui_kit::test]
#[ignore = "B5: dormantly deferred renames are gone; the Backend refuses a title while a start or generation is live — owned by minipi-backend/src/backend/tests/rename.rs::title_refuses_real_starting_attached_and_closed_without_execution_effects"]
fn a_rename_during_startup_is_deferred_and_only_applied_after_delivery(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(&id, cx)
        .unwrap();

    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .rename(&id, "  Fresh name  ", cx),
        Err(CommandFeedback::Deferred)
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.summary().name.clone()),
        None,
        "no optimistic rename before Pi accepted it"
    );

    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.summary().name.clone()),
        Some("Fresh name".to_owned())
    );
    assert_eq!(
        probe.owner.runtime.lock().unwrap().command_types(),
        ["get_state", "get_entries", "set_session_name"]
    );
}

#[gpui_kit::test]
#[ignore = "B5: unsent-prompt receipt versions moved to minipi-backend::backend::prompt and dormant/starting rename deferral is gone; owned by minipi-backend/src/backend/tests.rs::first_prompt_attached_busy_later_drains_and_never_replays_after_acceptance"]
fn deferred_prompt_and_rename_retry_backpressure_then_deliver_once(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "queued once".into()
    });
    let runtime = probe.owner.runtime.clone();
    let guard = runtime.lock().unwrap();
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "queued once", cx),
        Err(CommandFeedback::Deferred)
    );
    // Admission is a typed Backend request; the live generation refuses the
    // title later instead of deferring it to a controller-side queue.
    assert_eq!(
        probe.controller.borrow_mut().rename(&id, "New name", cx),
        Ok(())
    );
    drop(guard);
    runtime.lock().unwrap().send_error = Some(RuntimeCommandError::Backpressure {
        session_id: id.clone(),
        capacity: 1,
    });
    for _ in 0..3 {
        probe
            .controller
            .borrow_mut()
            .tick_startups(Instant::now(), cx);
        assert!(
            !runtime
                .lock()
                .unwrap()
                .command_types()
                .iter()
                .any(|kind| kind == "prompt"),
            "backpressure keeps the unsent prompt retained"
        );
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
            "queued once"
        );
    }
    assert_eq!(
        runtime.lock().unwrap().command_types(),
        ["get_state", "get_entries"]
    );
    assert!(diagnostics(&resource, cx).is_empty());
    runtime.lock().unwrap().send_error = None;
    for _ in 0..3 {
        probe
            .controller
            .borrow_mut()
            .tick_startups(Instant::now(), cx);
    }
    assert_eq!(
        runtime.lock().unwrap().command_types(),
        ["get_state", "get_entries", "prompt"],
        "the retained prompt is delivered once; the live generation refuses the title"
    );
    assert_eq!(resource.read_with(cx, |r, _| r.drafts().prompt.clone()), "");
    assert_eq!(
        resource.read_with(cx, |r, _| r.summary().name.clone()),
        None,
        "a live generation refuses a dormant-only title update"
    );
}

#[gpui_kit::test]
#[ignore = "B5: terminal prompt and rename failures are owned by minipi-backend::backend::prompt; the UI no longer defers a rename — owned by minipi-backend/src/backend/tests.rs::first_prompt_transport_failures_are_terminal_and_retained_without_replay"]
fn deferred_terminal_failures_are_visible_keep_drafts_and_do_not_retry(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    for feedback in [CommandFeedback::Disconnected, CommandFeedback::Stopping] {
        let label = format!("session-{feedback:?}");
        let id = SessionId::new(label.clone());
        open(&probe, cx, &label);
        attach(&probe, cx, &id);
        let resource = resource_entity(&probe, &id);
        resource.update(cx, |resource, _| {
            resource.drafts_mut().prompt = "unsent text".into()
        });
        let runtime = probe.owner.runtime.clone();
        let guard = runtime.lock().unwrap();
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .submit_prompt(&id, "unsent text", cx),
            Err(CommandFeedback::Deferred)
        );
        drop(guard);
        runtime.lock().unwrap().send_error = Some(match feedback {
            CommandFeedback::Disconnected => RuntimeCommandError::Disconnected {
                session_id: id.clone(),
            },
            _ => RuntimeCommandError::Stopping {
                session_id: id.clone(),
            },
        });
        probe
            .controller
            .borrow_mut()
            .tick_startups(Instant::now(), cx);
        assert_eq!(probe.controller.borrow().feedback(&id), Some(&feedback));
        assert!(
            !runtime
                .lock()
                .unwrap()
                .command_types()
                .iter()
                .any(|kind| kind == "prompt"),
            "a terminal failure never replays the unsent prompt"
        );
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
            "unsent text"
        );
        assert_eq!(
            resource.read_with(cx, |r, _| r.summary().name.clone()),
            None
        );
        assert_eq!(diagnostics(&resource, cx).len(), 1);
        assert!(
            diagnostics(&resource, cx)
                .iter()
                .all(|message| message.contains(&format!("{feedback:?}")))
        );
        runtime.lock().unwrap().send_error = None;
        let count = runtime.lock().unwrap().commands.len();
        for _ in 0..3 {
            probe
                .controller
                .borrow_mut()
                .tick_startups(Instant::now(), cx);
        }
        assert_eq!(runtime.lock().unwrap().commands.len(), count);
        assert_eq!(diagnostics(&resource, cx).len(), 1);
    }
}

#[gpui_kit::test]
fn deferred_backpressure_exhaustion_keeps_draft_and_requires_explicit_retry(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "keep on exhaustion".into()
    });
    let runtime = probe.owner.runtime.clone();
    let guard = runtime.lock().unwrap();
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "keep on exhaustion", cx),
        Err(CommandFeedback::Deferred)
    );
    drop(guard);
    runtime.lock().unwrap().send_error = Some(RuntimeCommandError::Backpressure {
        session_id: id.clone(),
        capacity: 1,
    });
    for _ in 0..=super::MAX_START_RETRIES {
        probe
            .controller
            .borrow_mut()
            .tick_startups(Instant::now(), cx);
    }
    assert!(
        !runtime
            .lock()
            .unwrap()
            .command_types()
            .iter()
            .any(|kind| kind == "prompt"),
        "exhausted backpressure never delivers the unsent prompt"
    );
    assert_eq!(
        probe.controller.borrow().feedback(&id),
        Some(&CommandFeedback::Backpressure)
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "keep on exhaustion"
    );
    assert_eq!(diagnostics(&resource, cx).len(), 1);
    runtime.lock().unwrap().send_error = None;
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert_eq!(
        runtime.lock().unwrap().command_types(),
        ["get_state", "get_entries"]
    );
}

#[gpui_kit::test]
fn dormant_prompt_retries_start_then_sends_only_the_latest_intent(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    let runtime = probe.owner.runtime.clone();
    let guard = runtime.lock().unwrap();
    for text in ["first", "latest"] {
        resource.update(cx, |resource, _| resource.drafts_mut().prompt = text.into());
        assert_eq!(
            probe.controller.borrow_mut().submit_prompt(&id, text, cx),
            Err(CommandFeedback::Deferred)
        );
    }
    drop(guard);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert_eq!(probe.owner.jobs.lock().unwrap().len(), 1);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert_eq!(runtime.lock().unwrap().start_calls, 1);
    assert_eq!(
        runtime.lock().unwrap().command_types(),
        ["get_state", "get_entries", "prompt"]
    );
    assert_eq!(runtime.lock().unwrap().last_command()["message"], "latest");
    assert_eq!(resource.read_with(cx, |r, _| r.drafts().prompt.clone()), "");
}

#[gpui_kit::test]
#[ignore = "B5: start-retry state moved to minipi-backend::backend::runtime_intent and EnsureSessionRuntime admission is Backend-owned; bounded contention is owned by minipi-backend/src/backend/tests.rs::first_prompt_start_contention_and_attached_delivery_contention_are_bounded"]
fn busy_dormant_start_is_bounded_and_cannot_revive_a_closed_tab(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "still unsent".into()
    });
    let runtime = probe.owner.runtime.clone();
    let guard = runtime.lock().unwrap();
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "still unsent", cx),
        Err(CommandFeedback::Deferred)
    );
    for _ in 0..=super::MAX_START_RETRIES {
        probe
            .controller
            .borrow_mut()
            .tick_startups(Instant::now(), cx);
    }
    assert!(matches!(
        probe.controller.borrow().feedback(&id),
        Some(CommandFeedback::StartFailed(_))
    ));
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "still unsent"
    );
    // The Backend owns start-retry state; the UI admits a further start request
    // and the exhausted ownership refuses it there.
    assert_eq!(
        probe.controller.borrow_mut().ensure_runtime(&id, cx),
        Ok(())
    );
    drop(guard);
    close_dormant(&probe, cx, &id);
    open(&probe, cx, "session-1");
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert!(probe.owner.jobs.lock().unwrap().is_empty());
    assert_eq!(runtime.lock().unwrap().start_calls, 0);
}

#[gpui_kit::test]
#[ignore = "B5: unsent-prompt receipt versions moved to minipi-backend::backend::prompt; draft-supersede identity is owned by minipi-backend/src/backend/tests.rs::first_prompt_changed_intent_cancels_old_observers_and_preserves_captured_selection"]
fn changed_deferred_submission_replaces_unsent_prompt_and_dedupes_same_text(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "first".into()
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "first", cx),
        Err(CommandFeedback::Deferred)
    );
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "latest".into()
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "latest", cx),
        Err(CommandFeedback::Deferred)
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "latest", cx),
        Err(CommandFeedback::Deferred),
        "an identical resubmission is not a second delivery"
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    for _ in 0..3 {
        probe
            .controller
            .borrow_mut()
            .tick_startups(Instant::now(), cx);
    }
    assert_eq!(resource.read_with(cx, |r, _| r.drafts().prompt.clone()), "");
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(
        runtime.command_types(),
        ["get_state", "get_entries", "prompt"]
    );
    assert_eq!(runtime.last_command()["message"], "latest");
}

#[gpui_kit::test]
#[ignore = "B5: unsent-prompt replacement and its delivery request id moved to minipi-backend::backend::prompt; owned by minipi-backend/src/backend/tests.rs::first_prompt_changed_intent_cancels_old_observers_and_preserves_captured_selection"]
fn changed_submission_after_lock_release_replaces_pending_before_attaching(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "old unsent".into()
    });
    let runtime = probe.owner.runtime.clone();
    let mut guard = runtime.lock().unwrap();
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "old unsent", cx),
        Err(CommandFeedback::Deferred)
    );
    // A process is already running when the contended lock becomes free.
    guard.running.insert(id.clone(), 1);
    drop(guard);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "replacement".into()
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "replacement", cx),
        Err(CommandFeedback::Deferred)
    );
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert_eq!(
        runtime.lock().unwrap().command_types(),
        ["get_state", "get_entries", "prompt"]
    );
    assert_eq!(
        runtime.lock().unwrap().last_command()["message"],
        "replacement"
    );
    assert!(probe.owner.jobs.lock().unwrap().is_empty());
    assert_eq!(resource.read_with(cx, |r, _| r.drafts().prompt.clone()), "");
}

#[gpui_kit::test]
#[ignore = "B5: draft-version identity moved to minipi-backend::backend::prompt; distinct-draft supersede is owned by minipi-backend/src/backend/tests.rs::image_changes_supersede_same_text_while_opening_delivery_is_held"]
fn deferred_submissions_with_same_trimmed_wire_message_are_distinct_drafts(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "same".into()
    });
    assert_eq!(
        probe.controller.borrow_mut().submit_prompt(&id, "same", cx),
        Err(CommandFeedback::Deferred)
    );
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "same\n".into()
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "same\n", cx),
        Err(CommandFeedback::Deferred)
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        probe.owner.runtime.lock().unwrap().last_command()["message"],
        "same"
    );
    assert_eq!(resource.read_with(cx, |r, _| r.drafts().prompt.clone()), "");
}

#[gpui_kit::test]
fn deferred_delivery_does_not_clear_later_unsubmitted_edits(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "submitted".into()
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "submitted", cx),
        Err(CommandFeedback::Deferred)
    );
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "submitted\n".into()
    });
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "submitted\n"
    );
    assert_eq!(
        probe.owner.runtime.lock().unwrap().last_command()["message"],
        "submitted",
        "the accepted delivery carried the submitted text"
    );
}
