use super::{
    CommandFeedback, Instant, Probe, RuntimeCommandError, SessionId, TestAppContext, Value,
    VisualTestContext, attach, diagnostics, probe, resource_entity, run_jobs, run_next_job,
};

fn open(probe: &Probe, cx: &mut VisualTestContext, id: &str) {
    super::open(probe, cx, id);
    super::settle_opening(probe, &SessionId::new(id), cx);
}

fn original_prompt(
    probe: &Probe,
    id: &SessionId,
) -> minipi_api::RequestHandle<minipi_api::CommandResult> {
    probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .latest_prompt_handle(id)
}

fn finish_original_prompt(
    probe: &Probe,
    cx: &mut VisualTestContext,
    id: &SessionId,
    request: &minipi_api::RequestHandle<minipi_api::CommandResult>,
) -> minipi_api::commands::DeliveryReceipt {
    for _ in 0..32 {
        super::settle_backend(probe, cx);
        super::answer_settings(probe, id, cx);
        match request.try_poll().unwrap() {
            minipi_api::RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(receipt))) => {
                assert_eq!(&receipt.request, request.id());
                assert_eq!(receipt.lease.session.session, *id);
                return receipt;
            }
            minipi_api::RequestPoll::Pending => {}
            other => panic!("original prompt did not deliver: {other:?}"),
        }
    }
    panic!("original prompt remained pending");
}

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
        "a dormant close releases the tab without a decision: {:?}",
        probe
            .controller
            .borrow()
            .backend_close_key(id)
            .and_then(|key| probe.controller.borrow().backend_close_status(&key))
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
    super::settle_backend(&probe, cx);
    assert_eq!(
        probe.owner.runtime.lock().unwrap().command_types(),
        ["get_state", "prompt"]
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
    super::settle_backend(&probe, cx);
    let controller = probe.controller.borrow();
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.command_types(), ["get_state", "prompt"]);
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
    probe.controller.borrow_mut().tick();
    probe.controller.borrow_mut().adopt(cx);
    assert_eq!(
        probe.owner.jobs.lock().unwrap().len(),
        2,
        "one poll and one original start"
    );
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
    super::settle_backend(&probe, cx);
    let controller = probe.controller.borrow();
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert_eq!(
        runtime.command_types(),
        ["get_state", "prompt"],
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
        2,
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

    let mut observers = Vec::new();
    for _ in 0..2 {
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .submit_prompt(&id, "slow hello", cx),
            Err(CommandFeedback::Deferred),
            "identical Enter retains another observer of one unsent payload"
        );
        observers.push(original_prompt(&probe, &id));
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

    let first = finish_original_prompt(&probe, cx, &id, &observers[0]);
    let same = finish_original_prompt(&probe, cx, &id, &observers[1]);
    assert_ne!(first.request, same.request);
    assert_eq!(first.prompt_version, same.prompt_version);
    assert!(first.prompt_version.is_some_and(|version| version > 0));
    let controller = probe.controller.borrow();
    let runtime = probe.owner.runtime.lock().unwrap();
    let mut types = runtime.command_types();
    types.sort();
    assert_eq!(
        types,
        [
            "get_available_thinking_levels",
            "get_entries",
            "get_state",
            "prompt"
        ]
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
fn rename_during_startup_is_refused_without_renaming_after_delivery(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "first prompt", cx)
        .unwrap_err();
    let original = original_prompt(&probe, &id);
    probe.controller.borrow_mut().tick();
    probe.controller.borrow_mut().adopt(cx);
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);

    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .rename(&id, "  Fresh name  ", cx),
        Ok(())
    );
    probe.controller.borrow_mut().tick();
    probe.controller.borrow_mut().adopt(cx);
    assert_eq!(
        probe.controller.borrow().feedback(&id),
        Some(&CommandFeedback::Busy)
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.summary().name.clone()),
        None,
        "no optimistic rename before Pi accepted it"
    );

    finish_original_prompt(&probe, cx, &id, &original);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.summary().name.clone()),
        None
    );
    assert_eq!(
        probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .filter(|c| c["type"] == "set_session_name")
            .count(),
        0
    );
}

#[gpui_kit::test]
fn prompt_backpressure_and_live_rename_refuse_until_explicit_prompt_retry(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    super::settle_settings(&probe, &id, cx);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "queued once".into()
    });
    let runtime = probe.owner.runtime.clone();
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "queued once", cx),
        Err(CommandFeedback::Deferred)
    );
    let original = original_prompt(&probe, &id);
    // Admission is a typed Backend request; the live generation refuses the
    // title later instead of deferring it to a controller-side queue.
    assert_eq!(
        probe.controller.borrow_mut().rename(&id, "New name", cx),
        Ok(())
    );
    runtime.lock().unwrap().send_error = Some(RuntimeCommandError::Backpressure {
        session_id: id.clone(),
        capacity: 1,
    });
    for _ in 0..3 {
        super::settle_backend(&probe, cx);
        assert!(
            !runtime
                .lock()
                .unwrap()
                .command_types()
                .iter()
                .any(|kind| kind == "prompt"),
            "terminal backpressure never delivers the unsent prompt"
        );
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
            "queued once"
        );
    }
    assert_eq!(
        runtime.lock().unwrap().command_types(),
        ["get_state", "get_available_thinking_levels", "get_entries"]
    );
    assert_eq!(diagnostics(&resource, cx).len(), 1);
    assert!(
        matches!(original.try_poll().unwrap(), minipi_api::RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::Backpressure)
    );
    runtime.lock().unwrap().send_error = None;
    for _ in 0..3 {
        super::settle_backend(&probe, cx);
    }
    assert_eq!(
        runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .filter(|c| c["type"] == "prompt")
            .count(),
        0
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "queued once", cx),
        Err(CommandFeedback::Deferred)
    );
    let retry = original_prompt(&probe, &id);
    assert_ne!(original.id(), retry.id());
    finish_original_prompt(&probe, cx, &id, &retry);
    assert_eq!(
        runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .filter(|c| c["type"] == "prompt")
            .count(),
        1
    );
    assert!(
        runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .all(|c| c["type"] != "set_session_name")
    );
    assert_eq!(resource.read_with(cx, |r, _| r.drafts().prompt.clone()), "");
    assert_eq!(
        resource.read_with(cx, |r, _| r.summary().name.clone()),
        None,
        "a live generation refuses a dormant-only title update"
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
        super::settle_settings(&probe, &id, cx);
        let resource = resource_entity(&probe, &id);
        resource.update(cx, |resource, _| {
            resource.drafts_mut().prompt = "unsent text".into()
        });
        let runtime = probe.owner.runtime.clone();
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .submit_prompt(&id, "unsent text", cx),
            Err(CommandFeedback::Deferred)
        );
        let original = original_prompt(&probe, &id);
        runtime.lock().unwrap().send_error = Some(match feedback {
            CommandFeedback::Disconnected => RuntimeCommandError::Disconnected {
                session_id: id.clone(),
            },
            _ => RuntimeCommandError::Stopping {
                session_id: id.clone(),
            },
        });
        super::settle_backend(&probe, cx);
        assert!(matches!(
            original.try_poll().unwrap(),
            minipi_api::RequestPoll::Ready(Err(_))
        ));
        let public_feedback = match feedback {
            CommandFeedback::Disconnected => CommandFeedback::NotRunning,
            ref other => other.clone(),
        };
        assert_eq!(
            probe.controller.borrow().feedback(&id),
            Some(&public_feedback)
        );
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
            super::settle_backend(&probe, cx);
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
    super::settle_settings(&probe, &id, cx);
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
    super::settle_backend(&probe, cx);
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
        ["get_state", "get_available_thinking_levels", "get_entries"]
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "keep on exhaustion", cx),
        Err(CommandFeedback::Deferred)
    );
    super::settle_backend(&probe, cx);
    assert_eq!(
        runtime
            .lock()
            .unwrap()
            .command_types()
            .iter()
            .filter(|kind| kind.as_str() == "prompt")
            .count(),
        1
    );
}

#[gpui_kit::test]
fn dormant_pending_prompt_preserves_later_edit_without_a_second_submission(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    let resource = resource_entity(&probe, &id);
    let runtime = probe.owner.runtime.clone();
    let guard = runtime.lock().unwrap();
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
    let original = original_prompt(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "latest".into()
    });
    assert_eq!(original_prompt(&probe, &id).id(), original.id());
    drop(guard);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    finish_original_prompt(&probe, cx, &id, &original);
    assert_eq!(runtime.lock().unwrap().start_calls, 1);
    let mut types = runtime.lock().unwrap().command_types();
    types.sort();
    assert_eq!(types, ["get_state", "prompt"]);
    assert_eq!(
        runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .find(|c| c["type"] == "prompt")
            .unwrap()["message"],
        "first"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "latest"
    );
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
    let first = original_prompt(&probe, &id);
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
    let latest = original_prompt(&probe, &id);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "latest", cx),
        Err(CommandFeedback::Deferred),
        "an identical resubmission is not a second delivery"
    );
    let same = original_prompt(&probe, &id);
    let latest_receipt = finish_original_prompt(&probe, cx, &id, &latest);
    let same_receipt = finish_original_prompt(&probe, cx, &id, &same);
    assert_eq!(latest_receipt.prompt_version, same_receipt.prompt_version);
    assert_ne!(latest_receipt.request, same_receipt.request);
    assert!(
        matches!(first.try_poll().unwrap(), minipi_api::RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::Cancelled)
    );
    assert_eq!(resource.read_with(cx, |r, _| r.drafts().prompt.clone()), "");
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(
        runtime
            .commands
            .iter()
            .filter(|c| c["type"] == "prompt")
            .count(),
        1
    );
    assert_eq!(
        runtime
            .commands
            .iter()
            .find(|c| c["type"] == "prompt")
            .unwrap()["message"],
        "latest"
    );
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
    let runtime = probe.owner.runtime.clone();
    let admission = probe.owner.runtime_admission.clone();
    let guard = admission.lock().unwrap();
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "old unsent", cx),
        Err(CommandFeedback::Deferred)
    );
    let first = original_prompt(&probe, &id);
    probe.controller.borrow_mut().tick();
    assert_eq!(runtime.lock().unwrap().start_calls, 0);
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
    let replacement = original_prompt(&probe, &id);
    finish_original_prompt(&probe, cx, &id, &replacement);
    assert!(
        matches!(first.try_poll().unwrap(), minipi_api::RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::Cancelled)
    );
    assert_eq!(runtime.lock().unwrap().start_calls, 1);
    assert_eq!(
        runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .filter(|c| c["type"] == "prompt")
            .count(),
        1
    );
    assert_eq!(
        runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .find(|c| c["type"] == "prompt")
            .unwrap()["message"],
        "replacement"
    );
    assert!(probe.owner.jobs.lock().unwrap().is_empty());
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
    let first = original_prompt(&probe, &id);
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
    let replacement = original_prompt(&probe, &id);
    assert_ne!(first.id(), replacement.id());
    finish_original_prompt(&probe, cx, &id, &replacement);
    assert!(
        matches!(first.try_poll().unwrap(), minipi_api::RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::Cancelled)
    );
    assert_eq!(
        probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .filter(|c| c["type"] == "prompt")
            .count(),
        1
    );
    assert_eq!(
        probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .find(|c| c["type"] == "prompt")
            .unwrap()["message"],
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
    super::settle_backend(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "submitted\n"
    );
    assert_eq!(
        probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .find(|c| c["type"] == "prompt")
            .unwrap()["message"],
        "submitted",
        "the accepted delivery carried the submitted text"
    );
}

#[gpui_kit::test]
fn real_image_replacement_and_identical_image_dedup_preserve_a_later_draft_version(
    cx: &mut TestAppContext,
) {
    use crate::domain::session::{DraftMode, PromptImage};
    let (probe, cx) = probe(cx);
    let id = SessionId::new("image-intent-versions");
    open(&probe, cx, &id.0);
    let resource = resource_entity(&probe, &id);
    let first_image = PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("first.png".into()),
    };
    let mut latest_image = first_image.clone();
    latest_image.data = "ZGVm".into();
    let mut observers = Vec::new();
    for (text, image) in [
        ("same", &first_image),
        ("same", &latest_image),
        ("same\n", &latest_image),
        ("same\n", &latest_image),
    ] {
        resource.update(cx, |r, _| {
            r.set_draft(DraftMode::Prompt, text.into());
            r.set_draft_images(DraftMode::Prompt, vec![image.clone()]);
        });
        assert_eq!(
            probe.controller.borrow_mut().submit_prompt_with_images(
                &id,
                text,
                vec![image.clone()],
                cx
            ),
            Err(CommandFeedback::Deferred)
        );
        observers.push(original_prompt(&probe, &id));
    }
    let later_image = latest_image.clone();
    resource.update(cx, |r, _| {
        r.set_draft(DraftMode::Prompt, "same\n\n".into());
        r.set_draft_images(DraftMode::Prompt, vec![later_image.clone()]);
    });
    let latest = finish_original_prompt(&probe, cx, &id, &observers[2]);
    let identical = finish_original_prompt(&probe, cx, &id, &observers[3]);
    assert_eq!(latest.prompt_version, identical.prompt_version);
    assert!(latest.prompt_version.is_some_and(|version| version > 0));
    assert_ne!(latest.request, identical.request);
    for old in &observers[..2] {
        assert!(
            matches!(old.try_poll().unwrap(), minipi_api::RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::Cancelled)
        );
    }
    resource.read_with(cx, |r, _| {
        assert_eq!(r.drafts().prompt, "same\n\n");
        assert_eq!(
            r.draft_images(DraftMode::Prompt),
            std::slice::from_ref(&later_image)
        );
    });
    let runtime = probe.owner.runtime.lock().unwrap();
    let prompts: Vec<_> = runtime
        .commands
        .iter()
        .filter(|command| command["type"] == "prompt")
        .collect();
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0]["message"], "same");
    assert_eq!(prompts[0]["images"][0], latest_image.wire_value());
}

#[gpui_kit::test]
fn actual_close_reopen_rejects_late_original_prompt_callback_for_the_new_owner(
    cx: &mut TestAppContext,
) {
    use crate::domain::session::{DraftMode, PromptImage};
    let (probe, cx) = probe(cx);
    let id = SessionId::new("late-real-original");
    open(&probe, cx, &id.0);
    let old_resource = resource_entity(&probe, &id);
    let admission = probe.owner.runtime_admission.clone();
    let held = admission.lock().unwrap();
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "old unsent", cx),
        Err(CommandFeedback::Deferred)
    );
    let original = original_prompt(&probe, &id);
    probe.owner.worker.lock().unwrap().run_once();
    assert!(matches!(
        original.try_poll().unwrap(),
        minipi_api::RequestPoll::Pending
    ));
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
    probe
        .controller
        .borrow_mut()
        .typed_client
        .as_mut()
        .unwrap()
        .hold_request_poll(original.id().clone(), true);
    // Startup intent changes the actual opening incarnation even while its
    // transport is contended. Close must capture that published current owner.
    probe.owner.worker.lock().unwrap().pump();
    probe.controller.borrow_mut().adopt(cx);
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
    drop(held);
    // Execute the actual queued preparation before a pump advances startup.
    // The ordinary pump intentionally retries prompts before draining commands.
    probe
        .controller
        .borrow_mut()
        .request_close(&id, Instant::now(), cx);
    for _ in 0..8 {
        probe.owner.worker.lock().unwrap().run_once();
        probe.controller.borrow_mut().adopt(cx);
        if !probe.controller.borrow().is_open(&id) {
            break;
        }
    }
    assert!(!probe.controller.borrow().is_open(&id));
    assert!(
        matches!(original.try_poll().unwrap(), minipi_api::RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::Rejected)
    );
    open(&probe, cx, &id.0);
    let fresh = resource_entity(&probe, &id);
    assert_ne!(old_resource.entity_id(), fresh.entity_id());
    let image = PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("fresh.png".into()),
    };
    fresh.update(cx, |r, _| {
        r.set_draft(DraftMode::Prompt, "old unsent".into());
        r.set_draft_images(DraftMode::Prompt, vec![image.clone()]);
    });
    probe
        .controller
        .borrow_mut()
        .typed_client
        .as_mut()
        .unwrap()
        .hold_request_poll(original.id().clone(), false);
    super::settle_backend(&probe, cx);
    fresh.read_with(cx, |r, _| {
        assert_eq!(r.drafts().prompt, "old unsent");
        assert_eq!(
            r.draft_images(DraftMode::Prompt),
            std::slice::from_ref(&image)
        );
    });
    assert_eq!(probe.controller.borrow().feedback(&id), None);
    assert!(diagnostics(&fresh, cx).iter().all(
        |text| !text.contains("unsent prompt") && !text.contains("session release is prepared")
    ));
}

#[gpui_kit::test]
fn pending_prompt_replacement_preserves_unrelated_edits_and_latest_delivery(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    for (index, replacement) in ["latest", "same\n"].into_iter().enumerate() {
        let id = SessionId::new(format!("pending-replacement-{index}"));
        open(&probe, cx, &id.0);
        let resource = resource_entity(&probe, &id);
        resource.update(cx, |r, _| {
            r.drafts_mut().prompt = "same".into();
            r.drafts_mut().steer = "unrelated steer".into();
        });
        assert_eq!(
            probe.controller.borrow_mut().submit_prompt(&id, "same", cx),
            Err(CommandFeedback::Deferred)
        );
        let original = original_prompt(&probe, &id);
        resource.update(cx, |r, _| r.drafts_mut().prompt = replacement.into());
        assert_eq!(
            probe
                .controller
                .borrow_mut()
                .submit_prompt(&id, replacement, cx),
            Err(CommandFeedback::Deferred)
        );
        let latest = original_prompt(&probe, &id);
        assert_ne!(latest.id(), original.id());
        let start_count = probe.owner.runtime.lock().unwrap().start_calls;
        let command_count = probe.owner.runtime.lock().unwrap().commands.len();
        finish_original_prompt(&probe, cx, &id, &latest);
        assert!(
            matches!(original.try_poll().unwrap(), minipi_api::RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::Cancelled)
        );
        let runtime = probe.owner.runtime.lock().unwrap();
        assert_eq!(runtime.start_calls, start_count + 1);
        let prompts: Vec<_> = runtime.commands[command_count..]
            .iter()
            .filter(|c| c["type"] == "prompt")
            .collect();
        assert_eq!(prompts.len(), 1);
        assert_eq!(prompts[0]["message"], replacement.trim());
        drop(runtime);
        assert_eq!(resource.read_with(cx, |r, _| r.drafts().prompt.clone()), "");
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().steer.clone()),
            "unrelated steer"
        );
        assert_eq!(probe.controller.borrow().feedback(&id), None);
    }
}
