use super::{
    ActivityState, CommandFeedback, Duration, Instant, PathBuf, PiEvent, RuntimeCommandError,
    RuntimeState, SessionId, TestAppContext, TimelineItem, Value, attach, diagnostics, drain_all,
    generation, history, json, open, pi_event, probe, push_event, resource_entity, response_event,
    run_jobs,
};

fn settle_startup_history(
    probe: &super::Probe,
    id: &SessionId,
    cx: &mut gpui_kit::VisualTestContext,
) {
    let receipt = probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .request_id_for("get_entries");
    let event = response_event(
        id,
        generation(probe, id),
        Some(&receipt),
        "get_entries",
        true,
        Some(json!({"entries":[],"leafId":null})),
        None,
    );
    probe.controller.borrow_mut().route_event(event, cx);
}

#[gpui_kit::test]
fn correlated_state_names_clear_explicit_title_and_keep_first_prompt(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&p, cx, "session-1");
    attach(&p, cx, &id);
    let r = resource_entity(&p, &id);
    let runtime_generation = generation(&p, &id);
    p.controller.borrow_mut().route_event(
        pi_event(
            &id,
            runtime_generation,
            PiEvent::MessageEnd {
                message: crate::pi::protocol::normalize_message(
                    json!({"role":"user","content":"first prompt"}),
                ),
            },
        ),
        cx,
    );
    for value in [
        Some(json!("Saved")),
        Some(json!(null)),
        Some(json!("\u{feff}")),
        None,
        Some(json!(12)),
    ] {
        r.update(cx, |r, _| r.set_name(Some("Previous".into())));
        let request = p
            .controller
            .borrow_mut()
            .send(&id, json!({"type":"get_state"}))
            .unwrap();
        let mut data = json!({"sessionId":id.0});
        if let Some(value) = value.clone() {
            data["sessionName"] = value;
        }
        p.controller.borrow_mut().route_event(
            response_event(
                &id,
                runtime_generation,
                Some(&request),
                "get_state",
                true,
                Some(data),
                None,
            ),
            cx,
        );
        let expected = match value {
            Some(serde_json::Value::String(ref s)) if s == "Saved" => "Saved",
            Some(serde_json::Value::Number(_)) => "Previous",
            _ => "first prompt",
        };
        assert_eq!(
            r.read_with(cx, |r, _| r
                .summary()
                .display_name_or("Untitled session")
                .to_owned()),
            expected
        );
    }
}

#[gpui_kit::test]
fn metadata_titles_update_inactive_owner_and_reject_quarantined_generation(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&p, cx, "session-1");
    open(&p, cx, "session-2");
    attach(&p, cx, &id);
    let r = resource_entity(&p, &id);
    let generation = generation(&p, &id);
    let initial = r.read_with(cx, |r, _| {
        (
            r.transcript_revision().sources,
            r.transcript_revision().stream,
            r.conversation().timeline.len(),
        )
    });
    p.controller.borrow_mut().route_event(
        pi_event(
            &id,
            generation,
            PiEvent::SessionInfoChanged {
                name: Some("Saved".into()),
            },
        ),
        cx,
    );
    assert_eq!(
        r.read_with(cx, |r, _| r
            .summary()
            .display_name_or("Untitled session")
            .to_owned()),
        "Saved"
    );
    p.controller.borrow_mut().route_event(
        pi_event(&id, generation, PiEvent::SessionInfoChanged { name: None }),
        cx,
    );
    assert!(r.read_with(cx, |r, _| r.summary().name.is_none()));
    p.controller
        .borrow_mut()
        .sessions
        .get_mut(&id)
        .unwrap()
        .host
        .quarantine(generation);
    p.controller.borrow_mut().route_event(
        pi_event(
            &id,
            generation,
            PiEvent::SessionInfoChanged {
                name: Some("Rejected".into()),
            },
        ),
        cx,
    );
    assert!(r.read_with(cx, |r, _| r.summary().name.is_none()));
    assert_eq!(
        r.read_with(cx, |r, _| (
            r.transcript_revision().sources,
            r.transcript_revision().stream,
            r.conversation().timeline.len()
        )),
        initial
    );
}

#[gpui_kit::test]
fn recorded_name_updates_title_without_touching_draft(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&p, cx, "session-1");
    attach(&p, cx, &id);
    let resource = resource_entity(&p, &id);
    resource.update(cx, |r, _| {
        r.drafts_mut().prompt = "keep draft".into();
    });
    let receipt = p
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .request_id_for("get_entries");
    let runtime_generation = generation(&p, &id);
    p.controller.borrow_mut().route_event(
        response_event(
            &id,
            runtime_generation,
            Some(&receipt),
            "get_entries",
            true,
            Some(history(
                json!([{"type":"session_info","id":"name","name":"User saved title"}]),
                "name",
            )),
            None,
        ),
        cx,
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.summary().name.clone()),
        Some("User saved title".into())
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "keep draft"
    );
    assert!(
        p.controller
            .borrow()
            .sessions
            .get(&id)
            .unwrap()
            .pending_rename
            .is_none()
    );
}

#[gpui_kit::test]
fn events_for_one_session_never_mutate_another(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let first = SessionId::new("session-a");
    let second = SessionId::new("session-b");
    open(&probe, cx, "session-a");
    open(&probe, cx, "session-b");
    attach(&probe, cx, &first);
    attach(&probe, cx, &second);
    let first_resource = resource_entity(&probe, &first);
    let second_resource = resource_entity(&probe, &second);

    push_event(
        &probe,
        pi_event(&first, generation(&probe, &first), PiEvent::AgentStart),
    );
    let result = drain_all(&probe, cx);
    assert_eq!(result.processed, 1);
    assert_eq!(
        first_resource.read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Running
    );
    assert_eq!(
        second_resource.read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Starting
    );

    // Focus changes presentation only; both retained resources survive.
    assert!(probe.controller.borrow_mut().focus(&second, cx));
    assert_eq!(probe.controller.borrow().focused(), Some(&second));
    assert!(second_resource.read_with(cx, |resource, _| resource.is_active()));
    assert!(!first_resource.read_with(cx, |resource, _| resource.is_active()));
    assert_eq!(
        first_resource.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(generation(&probe, &first))
    );
    assert_eq!(probe.controller.borrow().open_count(), 2);
}

#[gpui_kit::test]
fn get_entries_projects_full_then_incremental_history_and_applies_the_session_name(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let runtime_generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);

    let full = probe
        .controller
        .borrow()
        .runtime
        .lock()
        .expect("fake runtime")
        .request_id_for("get_entries");
    push_event(
        &probe,
        response_event(
            &id,
            runtime_generation,
            Some(&full),
            "get_entries",
            true,
            Some(history(
                json!([
                    {"type":"session_info","id":"e1","name":"Named by Pi"},
                    {"type":"model_change","id":"model-1","provider":"openai","modelId":"gpt-4o"},
                    {"type":"thinking_level_change","id":"thinking-1","thinkingLevel":"high"},
                    {"type":"message","id":"e2","message":{"role":"assistant","content":"hello"}}
                ]),
                "e2",
            )),
            None,
        ),
    );
    let result = drain_all(&probe, cx);
    assert_eq!(result.processed, 1);
    assert_eq!(
        resource.read_with(cx, |r, _| r.summary().name.clone()),
        Some("Named by Pi".to_owned())
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().last_entry_id.clone()),
        Some("e2".to_owned())
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().current_model.clone()),
        Some("gpt-4o".into())
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().current_thinking_level.clone()),
        Some("high".into())
    );
    let before = resource.read_with(cx, |r, _| r.conversation().timeline.len());
    assert!(before > 0);

    // An incremental replay goes through the same reducer.
    let incremental = probe
        .controller
        .borrow_mut()
        .send(&id, json!({"type":"get_entries","since":"e2"}))
        .expect("sent");
    push_event(
        &probe,
        response_event(
            &id,
            runtime_generation,
            Some(&incremental),
            "get_entries",
            true,
            Some(history(
                json!([{"type":"message","id":"e3","message":{"role":"user","content":"next"}}]),
                "e3",
            )),
            None,
        ),
    );
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().last_entry_id.clone()),
        Some("e3".to_owned())
    );
    assert!(resource.read_with(cx, |r, _| r.conversation().timeline.len()) > before);
}

#[gpui_kit::test]
fn a_rejected_cursor_request_recovers_through_exactly_one_full_replay(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let runtime_generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);

    // Seed one history-derived row and a cursor.
    let seed = probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .request_id_for("get_entries");
    push_event(
        &probe,
        response_event(
            &id,
            runtime_generation,
            Some(&seed),
            "get_entries",
            true,
            Some(history(
                json!([{"type":"message","id":"e1","message":{"role":"assistant","content":"seeded"}}]),
                "e1",
            )),
            None,
        ),
    );
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().timeline.len()),
        1
    );
    let delivered = probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .commands
        .len();

    // A rejected cursor resets the projection and asks for a full replay.
    let cursor = probe
        .controller
        .borrow_mut()
        .send(&id, json!({"type":"get_entries","since":"e1"}))
        .expect("sent");
    push_event(
        &probe,
        response_event(
            &id,
            runtime_generation,
            Some(&cursor),
            "get_entries",
            false,
            None,
            Some("unknown cursor"),
        ),
    );
    drain_all(&probe, cx);

    {
        let controller = probe.controller.borrow();
        let runtime = controller.runtime.lock().expect("fake runtime");
        assert_eq!(
            runtime.commands.len(),
            delivered + 2,
            "the request plus exactly one full replay"
        );
        let replay = runtime.last_command();
        assert_eq!(
            replay.get("type").and_then(Value::as_str),
            Some("get_entries")
        );
        assert!(
            replay.get("since").is_none(),
            "the fallback drops the rejected cursor"
        );
    }
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().timeline.len()),
        0
    );
    assert!(resource.read_with(cx, |r, _| r.conversation().last_entry_id.is_none()));
}

#[gpui_kit::test]
fn non_cursor_get_entries_failure_keeps_history_without_replay(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    settle_startup_history(&probe, &id, cx);
    let generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.conversation_mut().last_entry_id = Some("e1".into());
    });
    let request = probe
        .controller
        .borrow_mut()
        .send(&id, json!({"type":"get_entries"}))
        .unwrap();
    push_event(
        &probe,
        response_event(
            &id,
            generation,
            Some(&request),
            "get_entries",
            false,
            None,
            Some("temporary failure"),
        ),
    );
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().last_entry_id.clone()),
        Some("e1".into())
    );
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .filter(|cmd| cmd.get("type").and_then(Value::as_str) == Some("get_entries"))
            .count(),
        2,
        "startup plus the failing full request, without a recovery send"
    );
}

#[gpui_kit::test]
fn refused_full_history_retry_preserves_projection_and_drafts(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    settle_startup_history(&probe, &id, cx);
    let generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.conversation_mut().last_entry_id = Some("e1".into());
        resource.drafts_mut().prompt = "keep draft".into();
    });
    let cursor = probe
        .controller
        .borrow_mut()
        .send(&id, json!({"type":"get_entries","since":"e1"}))
        .unwrap();
    probe.controller.borrow().runtime.lock().unwrap().send_error =
        Some(RuntimeCommandError::Backpressure {
            session_id: id.clone(),
            capacity: 1,
        });
    push_event(
        &probe,
        response_event(
            &id,
            generation,
            Some(&cursor),
            "get_entries",
            false,
            None,
            Some("invalid cursor"),
        ),
    );
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().last_entry_id.clone()),
        Some("e1".into())
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "keep draft"
    );
    assert!(
        diagnostics(&resource, cx)
            .iter()
            .any(|message| message.contains("Could not recover Pi entries"))
    );
}

#[gpui_kit::test]
fn busy_or_disconnected_full_retry_preserves_cursor(cx: &mut TestAppContext) {
    for disconnected in [false, true] {
        let (probe, cx) = probe(cx);
        let id = SessionId::new("session-1");
        open(&probe, cx, "session-1");
        attach(&probe, cx, &id);
        settle_startup_history(&probe, &id, cx);
        let generation = generation(&probe, &id);
        let resource = resource_entity(&probe, &id);
        resource.update(cx, |resource, _| {
            resource.conversation_mut().last_entry_id = Some("e1".into());
            resource.drafts_mut().steer = "keep".into();
        });
        let cursor = probe
            .controller
            .borrow_mut()
            .send(&id, json!({"type":"get_entries","since":"e1"}))
            .unwrap();
        let runtime = probe.controller.borrow().runtime.clone();
        if disconnected {
            runtime.lock().unwrap().send_error = Some(RuntimeCommandError::Disconnected {
                session_id: id.clone(),
            });
        }
        push_event(
            &probe,
            response_event(
                &id,
                generation,
                Some(&cursor),
                "get_entries",
                false,
                None,
                Some("invalid cursor"),
            ),
        );
        if disconnected {
            drain_all(&probe, cx);
        } else {
            let guard = runtime.lock().unwrap();
            // Leave a queued event so the drain does not schedule another
            // worker poll against the held runtime mutex.
            push_event(
                &probe,
                pi_event(&id, generation, PiEvent::Diagnostic("tail".into())),
            );
            probe
                .controller
                .borrow_mut()
                .drain_with_budget(Duration::ZERO, Instant::now, cx);
            drop(guard);
        }
        assert_eq!(
            resource.read_with(cx, |r, _| r.conversation().last_entry_id.clone()),
            Some("e1".into())
        );
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().steer.clone()),
            "keep"
        );
        assert!(
            diagnostics(&resource, cx)
                .iter()
                .any(|message| message.contains("Could not recover Pi entries"))
        );
    }
}

#[gpui_kit::test]
fn a_history_fallback_cannot_loop_when_the_full_replay_also_fails(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let runtime_generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);

    let seed = probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .request_id_for("get_entries");
    push_event(
        &probe,
        response_event(
            &id,
            runtime_generation,
            Some(&seed),
            "get_entries",
            true,
            Some(history(
                json!([{"type":"message","id":"e1","message":{"role":"assistant","content":"seeded"}}]),
                "e1",
            )),
            None,
        ),
    );
    drain_all(&probe, cx);

    let cursor = probe
        .controller
        .borrow_mut()
        .send(&id, json!({"type":"get_entries","since":"e1"}))
        .expect("sent");
    push_event(
        &probe,
        response_event(
            &id,
            runtime_generation,
            Some(&cursor),
            "get_entries",
            false,
            None,
            Some("unknown cursor"),
        ),
    );
    drain_all(&probe, cx);
    let replay = probe
        .controller
        .borrow()
        .runtime
        .lock()
        .expect("fake runtime")
        .request_id_for("get_entries");
    let delivered = probe
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .commands
        .len();

    // The full replay also fails. That must be a diagnostic, not a retry.
    push_event(
        &probe,
        response_event(
            &id,
            runtime_generation,
            Some(&replay),
            "get_entries",
            false,
            None,
            Some("still broken"),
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
            .commands
            .len(),
        delivered,
        "no second replay is attempted"
    );
    assert!(
        diagnostics(&resource, cx)
            .iter()
            .any(|message| message.contains("Pi command get_entries failed: still broken"))
    );
}

#[gpui_kit::test]
fn a_response_id_is_correlated_with_the_command_that_was_actually_sent(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let runtime_generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.conversation_mut().last_entry_id = Some("e1".into());
    });
    let request = probe
        .controller
        .borrow_mut()
        .send(&id, json!({"type":"get_state"}))
        .expect("sent");
    // The payload claims `get_entries`, but this id belongs to `get_state`.
    push_event(
        &probe,
        response_event(
            &id,
            runtime_generation,
            Some(&request),
            "get_entries",
            false,
            None,
            Some("nope"),
        ),
    );
    drain_all(&probe, cx);

    assert!(
        diagnostics(&resource, cx)
            .iter()
            .any(|message| message.contains("Pi command get_state failed: nope"))
    );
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
            .filter(|kind| kind.as_str() == "get_entries")
            .count(),
        1,
        "a mismatched verb must not trigger history recovery"
    );
}

#[gpui_kit::test]
fn idless_claimed_responses_cannot_mutate_session_state(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.conversation_mut().last_entry_id = Some("e1".into());
        resource.drafts_mut().steer = "keep this draft".into();
    });
    for (command, data) in [
        ("get_entries", Some(history(json!([]), "fake"))),
        (
            "get_state",
            Some(json!({"sessionId":"someone-else","sessionName":"Wrong"})),
        ),
        ("clear_queue", Some(json!({"steering":["wrong"]}))),
        ("bash", Some(json!({"output":"wrong"}))),
    ] {
        push_event(
            &probe,
            response_event(&id, generation, None, command, true, data, None),
        );
    }
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().last_entry_id.clone()),
        Some("e1".into())
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.summary().name.clone()),
        None
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().steer.clone()),
        "keep this draft"
    );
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
        0
    );
}

#[gpui_kit::test]
fn get_state_updates_the_session_name_and_file(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let runtime_generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    let request = probe
        .controller
        .borrow()
        .runtime
        .lock()
        .expect("fake runtime")
        .request_id_for("get_state");
    push_event(
        &probe,
        response_event(
            &id,
            runtime_generation,
            Some(&request),
            "get_state",
            true,
            Some(json!({
                "sessionId":"session-1",
                "sessionName":"Renamed from Pi",
                "sessionFile":"/sessions/session-1.jsonl"
            })),
            None,
        ),
    );
    drain_all(&probe, cx);

    assert_eq!(
        resource.read_with(cx, |r, _| r.summary().name.clone()),
        Some("Renamed from Pi".to_owned())
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.summary().session_file.clone()),
        Some(PathBuf::from("/sessions/session-1.jsonl"))
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Starting
    );
}

#[gpui_kit::test]
fn a_mismatched_get_state_identity_quarantines_and_stops_the_generation(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let runtime_generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    let request = probe
        .controller
        .borrow()
        .runtime
        .lock()
        .expect("fake runtime")
        .request_id_for("get_state");

    push_event(
        &probe,
        response_event(
            &id,
            runtime_generation,
            Some(&request),
            "get_state",
            true,
            Some(json!({"sessionId":"someone-else"})),
            None,
        ),
    );
    drain_all(&probe, cx);

    assert!(matches!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Crashed { .. }
    ));
    assert!(
        diagnostics(&resource, cx)
            .iter()
            .any(|message| message.contains("different session identity"))
    );
    // Quarantined: no new prompt may attach while teardown runs.
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "should not start", cx)
            .expect_err("the generation is quarantined"),
        CommandFeedback::Stopping
    );
    // The bounded stop runs on a worker, not in this frame.
    assert!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .expect("fake runtime")
            .stop_calls
            .is_empty()
    );
    run_jobs(&probe);
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .expect("fake runtime")
            .stop_calls,
        vec![(id.clone(), runtime_generation)]
    );
    drain_all(&probe, cx);
    assert_eq!(resource.read_with(cx, |r, _| r.runtime_generation()), None);
    assert!(matches!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Crashed { .. }
    ));
}

#[gpui_kit::test]
fn identity_mismatch_ignores_already_queued_history_response(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.conversation_mut().last_entry_id = Some("previous".into());
    });
    let (state, entries) = {
        let controller = probe.controller.borrow();
        let runtime = controller.runtime.lock().unwrap();
        (
            runtime.request_id_for("get_state"),
            runtime.request_id_for("get_entries"),
        )
    };
    push_event(
        &probe,
        response_event(
            &id,
            generation,
            Some(&state),
            "get_state",
            true,
            Some(json!({"sessionId":"other-session"})),
            None,
        ),
    );
    push_event(
        &probe,
        response_event(
            &id,
            generation,
            Some(&entries),
            "get_entries",
            true,
            Some(history(
                json!([{"type":"message","id":"bad","message":{"role":"user","content":"wrong"}}]),
                "bad",
            )),
            None,
        ),
    );
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().last_entry_id.clone()),
        Some("previous".into())
    );
    let timeline = resource.read_with(cx, |r, _| r.conversation().timeline.clone());
    assert!(
        timeline
            .iter()
            .all(|item| !matches!(item, TimelineItem::HistoryMessage(_)))
    );
    assert!(timeline.iter().any(|item| matches!(item, TimelineItem::Diagnostic(message) if message.contains("different session identity"))));
}

#[gpui_kit::test]
fn information_stream_and_activity_events_reach_the_domain_reducer(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let runtime_generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);

    push_event(
        &probe,
        pi_event(
            &id,
            runtime_generation,
            PiEvent::ToolStart {
                tool_call_id: "call-1".into(),
                tool_name: "bash".into(),
                args: json!({"command":"ls"}),
            },
        ),
    );
    push_event(
        &probe,
        pi_event(
            &id,
            runtime_generation,
            PiEvent::ExtensionStatus {
                key: "mode".into(),
                text: Some("plan".into()),
                raw: json!({}),
            },
        ),
    );
    push_event(
        &probe,
        pi_event(
            &id,
            runtime_generation,
            PiEvent::ExtensionWidget {
                key: "todo".into(),
                lines: Some(vec!["one".into()]),
                placement: None,
                raw: json!({}),
            },
        ),
    );
    let result = drain_all(&probe, cx);

    assert_eq!(result.processed, 3);
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().activities["call-1"].state),
        ActivityState::Running
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r
            .conversation()
            .extension_statuses
            .get("mode")
            .cloned()),
        Some("plan".to_owned())
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r
            .conversation()
            .extension_widgets
            .get("todo")
            .map(|widget| widget.lines.clone())),
        Some(vec!["one".to_owned()])
    );
}

#[gpui_kit::test]
fn a_direct_bash_result_updates_its_activity(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let runtime_generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);

    let request = probe
        .controller
        .borrow_mut()
        .send(&id, json!({"type":"bash","command":"ls"}))
        .expect("sent");
    // Pi announces the direct command before the response.
    push_event(
        &probe,
        pi_event(
            &id,
            runtime_generation,
            PiEvent::BashUpdate {
                raw: json!({"id": request.clone()}),
            },
        ),
    );
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().activities[&request].state),
        ActivityState::Running
    );

    push_event(
        &probe,
        response_event(
            &id,
            runtime_generation,
            Some(&request),
            "bash",
            true,
            Some(json!({"output":"done"})),
            None,
        ),
    );
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().activities[&request].state),
        ActivityState::Succeeded
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().activities[&request]
            .latest
            .clone()),
        Some(json!({"output":"done"}))
    );
}

#[gpui_kit::test]
fn a_failed_command_produces_a_resource_diagnostic(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let runtime_generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    let request = probe
        .controller
        .borrow()
        .runtime
        .lock()
        .expect("fake runtime")
        .request_id_for("get_state");

    push_event(
        &probe,
        response_event(
            &id,
            runtime_generation,
            Some(&request),
            "get_state",
            false,
            None,
            Some("boom"),
        ),
    );
    drain_all(&probe, cx);

    assert!(
        diagnostics(&resource, cx)
            .iter()
            .any(|message| message.contains("Pi command get_state failed: boom"))
    );
}
