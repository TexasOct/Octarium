use super::{
    CloseRequest, CommandFeedback, Instant, RuntimeCommandError, SessionId, TestAppContext, Value,
    attach, diagnostics, open, probe, resource_entity, run_jobs, run_next_job,
};

#[gpui_kit::test]
fn unnamed_creation_does_not_start_or_name_pi(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    probe
        .controller
        .borrow_mut()
        .request_close(&id, Instant::now(), cx);
    assert!(!probe.controller.borrow().is_open(&id));
    open(&probe, cx, "session-1");
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |r, _| r.summary().name.clone()),
        None
    );
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .start_calls,
        0
    );
    probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "hello", cx)
        .unwrap_err();
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .command_types(),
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
    probe.controller.borrow().runtime.lock().unwrap().send_error =
        Some(RuntimeCommandError::Disconnected {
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
        probe
            .controller
            .borrow()
            .sessions
            .get(&id)
            .unwrap()
            .host
            .pending_rename
            .is_none()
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
    assert!(probe.jobs.lock().unwrap().is_empty());
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .start_calls,
        0
    );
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
    let runtime = controller.runtime.lock().unwrap();
    assert_eq!(
        runtime.command_types(),
        ["get_state", "get_entries", "prompt"]
    );
    assert_eq!(runtime.last_command()["type"], "prompt");
    assert!(
        controller
            .sessions
            .get(&id)
            .unwrap()
            .host
            .pending_rename
            .is_none()
    );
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
    assert_eq!(
        probe.controller.borrow_mut().rename(&id, "My work", cx),
        Err(CommandFeedback::Deferred)
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .last_command()["name"],
        "My work"
    );
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |r, _| r.summary().name.clone()),
        Some("My work".into())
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
    assert_eq!(probe.jobs.lock().unwrap().len(), 1);
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .start_calls,
        0
    );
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
        probe
            .controller
            .borrow()
            .sessions
            .get(&id)
            .unwrap()
            .host
            .pending
            .is_empty()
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
    let runtime = controller.runtime.lock().unwrap();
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
        probe
            .controller
            .borrow()
            .sessions
            .get(&id)
            .unwrap()
            .host
            .pending
            .len(),
        3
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
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .commands
            .is_empty(),
        "nothing reaches Pi before attach"
    );

    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);

    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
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
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .command_types(),
        ["get_state", "get_entries", "set_session_name"]
    );
}

#[gpui_kit::test]
fn deferred_prompt_and_rename_retry_backpressure_then_deliver_once(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "queued once".into()
    });
    let runtime = probe.controller.borrow().runtime.clone();
    let guard = runtime.lock().unwrap();
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "queued once", cx),
        Err(CommandFeedback::Deferred)
    );
    assert_eq!(
        probe.controller.borrow_mut().rename(&id, "New name", cx),
        Err(CommandFeedback::Deferred)
    );
    drop(guard);
    let receipt = probe.controller.borrow().pending_prompt(&id).unwrap();
    runtime.lock().unwrap().send_error = Some(RuntimeCommandError::Backpressure {
        session_id: id.clone(),
        capacity: 1,
    });
    for _ in 0..3 {
        probe
            .controller
            .borrow_mut()
            .tick_startups(Instant::now(), cx);
        assert_eq!(
            probe.controller.borrow().pending_prompt(&id),
            Some(receipt.clone())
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
        ["get_state", "get_entries", "prompt", "set_session_name"]
    );
    assert!(probe.controller.borrow().pending_prompt(&id).is_none());
    let delivered = probe
        .controller
        .borrow()
        .last_prompt_delivery(&id)
        .cloned()
        .unwrap();
    assert_eq!(delivered.version, receipt.version);
    assert!(delivered.request_id.is_some());
    assert_eq!(resource.read_with(cx, |r, _| r.drafts().prompt.clone()), "");
    assert_eq!(
        resource.read_with(cx, |r, _| r.summary().name.clone()),
        Some("New name".into())
    );
}

#[gpui_kit::test]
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
        let runtime = probe.controller.borrow().runtime.clone();
        let guard = runtime.lock().unwrap();
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .submit_prompt(&id, "unsent text", cx),
            Err(CommandFeedback::Deferred)
        );
        assert_eq!(
            probe.controller.borrow_mut().rename(&id, "Unsent name", cx),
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
        assert!(probe.controller.borrow().pending_prompt(&id).is_none());
        assert!(
            probe.controller.borrow().sessions[&id]
                .host
                .pending_rename
                .is_none()
        );
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
            "unsent text"
        );
        assert_eq!(
            resource.read_with(cx, |r, _| r.summary().name.clone()),
            None
        );
        assert_eq!(diagnostics(&resource, cx).len(), 2);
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
        assert_eq!(diagnostics(&resource, cx).len(), 2);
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
    let runtime = probe.controller.borrow().runtime.clone();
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
    for _ in 0..=super::MAX_INTENT_ATTEMPTS {
        probe
            .controller
            .borrow_mut()
            .tick_startups(Instant::now(), cx);
    }
    assert!(probe.controller.borrow().pending_prompt(&id).is_none());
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
    let runtime = probe.controller.borrow().runtime.clone();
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
    assert_eq!(probe.jobs.lock().unwrap().len(), 1);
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
fn busy_dormant_start_is_bounded_and_cannot_revive_a_closed_tab(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "still unsent".into()
    });
    let runtime = probe.controller.borrow().runtime.clone();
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
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .start_retry
            .is_none()
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "still unsent"
    );
    assert_eq!(
        probe.controller.borrow_mut().ensure_runtime(&id, cx),
        Err(CommandFeedback::Busy)
    );
    assert_eq!(
        probe.controller.borrow_mut().end(&id, Instant::now(), cx),
        Some(CloseRequest::ReleaseImmediately)
    );
    open(&probe, cx, "session-1");
    drop(guard);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert!(probe.jobs.lock().unwrap().is_empty());
    assert_eq!(runtime.lock().unwrap().start_calls, 0);
}

#[gpui_kit::test]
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
    let first = probe.controller.borrow().pending_prompt(&id).unwrap();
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
    let latest = probe.controller.borrow().pending_prompt(&id).unwrap();
    assert!(latest.version > first.version);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "latest", cx),
        Err(CommandFeedback::Deferred)
    );
    assert_eq!(
        probe.controller.borrow().pending_prompt(&id),
        Some(latest.clone())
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
    let controller = probe.controller.borrow();
    let receipt = controller.last_prompt_delivery(&id).unwrap();
    assert_eq!(receipt.version, latest.version);
    assert_eq!(receipt.text, "latest");
    assert!(receipt.request_id.is_some());
    assert!(!receipt.queue);
    let runtime = controller.runtime.lock().unwrap();
    assert_eq!(
        runtime.command_types(),
        ["get_state", "get_entries", "prompt"]
    );
    assert_eq!(runtime.last_command()["message"], "latest");
}

#[gpui_kit::test]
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
    let runtime = probe.controller.borrow().runtime.clone();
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
    let request = probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "replacement", cx)
        .unwrap();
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
    assert_eq!(
        probe
            .controller
            .borrow()
            .last_prompt_delivery(&id)
            .unwrap()
            .request_id,
        Some(request)
    );
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .start_retry
            .is_none()
    );
    assert!(probe.jobs.lock().unwrap().is_empty());
    assert_eq!(resource.read_with(cx, |r, _| r.drafts().prompt.clone()), "");
}

#[gpui_kit::test]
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
    let old = probe.controller.borrow().pending_prompt(&id).unwrap();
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
    let latest = probe.controller.borrow().pending_prompt(&id).unwrap();
    assert!(latest.version > old.version);
    assert_eq!(latest.text, "same\n");
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .last_command()["message"],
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
        probe
            .controller
            .borrow()
            .last_prompt_delivery(&id)
            .unwrap()
            .text,
        "submitted"
    );
}
