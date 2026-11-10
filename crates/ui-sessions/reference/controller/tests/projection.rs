use octarium_api::Backend as _;

use super::{
    CommandFeedback, Duration, Instant, PiEvent, Probe, RuntimeCommandError, RuntimeState,
    SessionId, TestAppContext, TimelineItem, Value, VisualTestContext, attach, diagnostic_event,
    diagnostics, drain_all as drain_once, generation, history, json, open, pi_event, probe,
    push_event, resource_entity, response_event, run_jobs,
};

// Intake, original queued poll, Backend projection, then UI adoption are
// separate stages. Count actual adopted work across the bounded progression.
fn drain_all(probe: &Probe, cx: &mut VisualTestContext) -> super::DrainResult {
    let mut total = drain_once(probe, cx);
    for _ in 0..3 {
        let next = drain_once(probe, cx);
        total.processed += next.processed;
        total.deferred = next.deferred;
        total.needs_frame |= next.needs_frame;
        total.poll_scheduled |= next.poll_scheduled;
        total.next_retry = next.next_retry;
    }
    total
}

/// Retained session title read back from the Backend authority.
fn session_snapshot(probe: &Probe, id: &SessionId) -> octarium_api::snapshots::SessionSnapshot {
    let workspace = probe.owner.workspace.clone();
    let request = probe
        .owner
        .backend
        .query(octarium_api::Query::Session {
            session: octarium_api::identity::SessionKey {
                workspace,
                session: id.clone(),
            },
        })
        .expect("the session query is admitted");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        probe.owner.worker.lock().unwrap().run_once();
        match request.try_poll().expect("retained session query") {
            octarium_api::RequestPoll::Pending => {
                assert!(Instant::now() < deadline, "the session query completed");
                std::thread::yield_now();
            }
            octarium_api::RequestPoll::Ready(Ok(octarium_api::QueryResult::Session(snapshot))) => {
                return *snapshot;
            }
            octarium_api::RequestPoll::Ready(outcome) => {
                panic!("unexpected query outcome: {outcome:?}")
            }
        }
    }
}

fn session_name(probe: &Probe, id: &SessionId) -> Option<String> {
    session_snapshot(probe, id).summary.name
}

fn reply(probe: &Probe, id: &SessionId, kind: &str, data: Value, cx: &mut VisualTestContext) {
    // Each preceding typed response can enqueue the next startup read. Drive
    // those original worker stages before looking up its transport receipt.
    for _ in 0..4 {
        drain_all(probe, cx);
    }
    let request = probe
        .owner
        .runtime
        .lock()
        .expect("fake runtime")
        .request_id_for(kind);
    push_event(
        probe,
        response_event(
            id,
            generation(probe, id),
            Some(&request),
            kind,
            true,
            Some(data),
            None,
        ),
    );
    drain_all(probe, cx);
    for _ in 0..4 {
        drain_all(probe, cx);
    }
}

/// Answers the Backend-owned startup settings and history reads from Pi, so the
/// retained projection holds exactly the observed history.
fn bootstrap(
    probe: &Probe,
    id: &SessionId,
    entries: Value,
    leaf: Value,
    cx: &mut VisualTestContext,
) {
    reply(
        probe,
        id,
        "get_state",
        json!({"sessionId": id.0, "model":{"provider":"p","id":"a","name":"A","reasoning":false},"thinkingLevel":"off"}),
        cx,
    );
    reply(
        probe,
        id,
        "get_available_thinking_levels",
        json!({"levels":["off"]}),
        cx,
    );
    reply(
        probe,
        id,
        "get_entries",
        json!({"entries": entries, "leafId": leaf}),
        cx,
    );
}

/// Re-reads history from the retained cursor through the Backend's own sync.
fn refresh_history(probe: &Probe, id: &SessionId, cx: &mut VisualTestContext) {
    probe.controller.borrow_mut().settings_intent(
        id,
        octarium_api::commands::SettingsIntent::Refresh,
        cx,
    );
    drain_all(probe, cx);
    reply(
        probe,
        id,
        "get_state",
        json!({"sessionId": id.0, "model":{"provider":"p","id":"a","name":"A","reasoning":false},"thinkingLevel":"off"}),
        cx,
    );
    reply(
        probe,
        id,
        "get_available_thinking_levels",
        json!({"levels":["off"]}),
        cx,
    );
}

fn history_reads(probe: &Probe) -> usize {
    probe
        .owner
        .runtime
        .lock()
        .expect("fake runtime")
        .command_types()
        .iter()
        .filter(|kind| kind.as_str() == "get_entries")
        .count()
}

// Existing SDK get_entries fixture's hidden custom-state entry shape; unlike
// leafId alone, this establishes a real entry cursor without a visible row.
fn hidden_cursor(id: &str) -> Value {
    json!({"type":"custom","id":id,"parentId":null,"timestamp":"2025-01-01T00:00:09.000Z","customType":"check-state","data":{"private":true}})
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
    bootstrap(
        &p,
        &id,
        json!([{"type":"session_info","id":"name","name":"User saved title"}]),
        json!("name"),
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
    // The recorded title is the retained authority; no client rename overrode it.
    assert!(p.controller.borrow().feedback(&id).is_none());
    assert_eq!(session_name(&p, &id), Some("User saved title".into()));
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
fn a_rejected_cursor_request_recovers_through_exactly_one_full_replay(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);

    // Seed one history-derived row and a cursor.
    bootstrap(
        &probe,
        &id,
        json!([{"type":"message","id":"e1","message":{"role":"assistant","content":"seeded"}}]),
        json!("e1"),
        cx,
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().unwrap().timeline.len()),
        1
    );
    refresh_history(&probe, &id, cx);
    let before = history_reads(&probe);

    // A rejected cursor asks the Backend for exactly one full replay.
    let cursor = probe
        .owner
        .runtime
        .lock()
        .expect("fake runtime")
        .request_id_for("get_entries");
    push_event(
        &probe,
        response_event(
            &id,
            generation(&probe, &id),
            Some(&cursor),
            "get_entries",
            false,
            None,
            Some("unknown cursor"),
        ),
    );
    drain_all(&probe, cx);

    assert_eq!(
        history_reads(&probe),
        before + 1,
        "the rejected cursor is followed by exactly one full replay"
    );
    {
        let runtime = probe.owner.runtime.lock().expect("fake runtime");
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
    // The retained projection survives until the full replay settles.
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().unwrap().timeline.len()),
        1
    );
    assert!(resource.read_with(
        cx,
        |r, _| r.conversation().unwrap().last_entry_id.as_deref() == Some("e1")
    ));
}

#[gpui_kit::test]
fn refused_full_history_retry_preserves_projection_and_drafts(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    bootstrap(
        &probe,
        &id,
        json!([{"type":"message","id":"e1","message":{"role":"assistant","content":"seeded"}}]),
        json!("e1"),
        cx,
    );
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "keep draft".into();
    });
    refresh_history(&probe, &id, cx);
    probe.owner.runtime.lock().unwrap().send_error = Some(RuntimeCommandError::Backpressure {
        session_id: id.clone(),
        capacity: 1,
    });
    let cursor = probe
        .owner
        .runtime
        .lock()
        .expect("fake runtime")
        .request_id_for("get_entries");
    push_event(
        &probe,
        response_event(
            &id,
            generation(&probe, &id),
            Some(&cursor),
            "get_entries",
            false,
            None,
            Some("invalid cursor"),
        ),
    );
    drain_all(&probe, cx);
    assert!(resource.read_with(
        cx,
        |r, _| r.conversation().unwrap().last_entry_id.as_deref() == Some("e1")
    ));
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "keep draft"
    );
    assert!(
        resource.read_with(cx, |r, _| r
            .settings()
            .is_some_and(|settings| settings.failure.is_some())),
        "the refused history recovery is reported as a settings failure"
    );
}

#[gpui_kit::test]
fn busy_or_disconnected_full_retry_preserves_cursor(cx: &mut TestAppContext) {
    for disconnected in [false, true] {
        let (probe, cx) = probe(cx);
        let id = SessionId::new("session-1");
        open(&probe, cx, "session-1");
        attach(&probe, cx, &id);
        bootstrap(
            &probe,
            &id,
            json!([{"type":"message","id":"e1","message":{"role":"assistant","content":"seeded"}}]),
            json!("e1"),
            cx,
        );
        let resource = resource_entity(&probe, &id);
        resource.update(cx, |resource, _| {
            resource.drafts_mut().steer = "keep".into();
        });
        refresh_history(&probe, &id, cx);
        let runtime = probe.owner.runtime.clone();
        let contender = SessionId::new("history-lock-contender");
        if !disconnected {
            open(&probe, cx, &contender.0);
            for _ in 0..8 {
                drain_all(&probe, cx);
            }
        }
        if disconnected {
            runtime.lock().unwrap().send_error = Some(RuntimeCommandError::Disconnected {
                session_id: id.clone(),
            });
        }
        let before_retry = history_reads(&probe);
        let sent_before_retry = runtime.lock().unwrap().commands.len();
        let cursor = runtime
            .lock()
            .expect("fake runtime")
            .request_id_for("get_entries");
        push_event(
            &probe,
            response_event(
                &id,
                generation(&probe, &id),
                Some(&cursor),
                "get_entries",
                false,
                None,
                Some("invalid cursor"),
            ),
        );
        if disconnected {
            for _ in 0..4 {
                drain_all(&probe, cx);
            }
        } else {
            let live = generation(&probe, &id);
            push_event(&probe, pi_event(&id, live, diagnostic_event("tail")));
            // Complete original intake; retain its response while a second real
            // session's original start owns this SAME service's runtime lock.
            for _ in 0..4 {
                probe.controller.borrow_mut().tick();
                if !probe.owner.jobs.lock().unwrap().is_empty() {
                    break;
                }
            }
            assert!(
                run_jobs(&probe) > 0,
                "original rejected-history intake poll"
            );
            assert!(probe.owner.jobs.lock().unwrap().is_empty());
            let start = std::thread::scope(|scope| {
                let (run, receive) =
                    std::sync::mpsc::sync_channel::<octarium_sessions::service::WorkerJob>(1);
                let (entered, acquired) = std::sync::mpsc::sync_channel(1);
                let (release, resume) = std::sync::mpsc::sync_channel(1);
                struct Release(std::sync::mpsc::SyncSender<()>);
                impl Drop for Release {
                    fn drop(&mut self) {
                        let _ = self.0.try_send(());
                    }
                }
                let _release = Release(release);
                *probe.owner.start_pause.lock().unwrap() = Some((entered, resume));
                *probe.owner.start_dispatch.lock().unwrap() = Some((run, acquired));
                scope.spawn(move || {
                    receive
                        .recv_timeout(Duration::from_secs(2))
                        .expect("original start handoff")();
                });
                let start = probe
                    .owner
                    .backend
                    .command(octarium_api::Command::EnsureSessionRuntime {
                        session: octarium_api::SessionKey {
                            workspace: probe.owner.workspace.clone(),
                            session: contender.clone(),
                        },
                    })
                    .expect("real contender start admitted");
                assert!(
                    probe.owner.worker.lock().unwrap().run_once() > 0,
                    "execute original admitted start before target history projection"
                );
                probe.controller.borrow_mut().tick();
                for _ in 0..4 {
                    probe.controller.borrow_mut().adopt(cx);
                }
                assert!(
                    probe.owner.start_dispatch.lock().unwrap().is_none(),
                    "original queued job handed off"
                );
                assert!(
                    resource.read_with(cx, |r, _| r.settings().is_some_and(|settings| {
                        settings.operation.is_some() && settings.failure.is_none()
                    })),
                    "only unsent internal mutex contention remains pending"
                );
                assert_eq!(runtime.lock().unwrap().commands.len(), sent_before_retry);
                assert!(resource.read_with(cx, |r, _| {
                    r.conversation().unwrap().last_entry_id.as_deref() == Some("e1")
                }));
                assert_eq!(
                    resource.read_with(cx, |r, _| r.drafts().steer.clone()),
                    "keep"
                );
                // Release guard runs even on assertion unwind, before scope
                // joins this same original job; no GUI state crosses threads.
                start
            });
            for _ in 0..8 {
                drain_all(&probe, cx);
            }
            let octarium_api::RequestPoll::Ready(Ok(
                octarium_api::CommandResult::RuntimeAttached { lease },
            )) = start.try_poll().unwrap()
            else {
                panic!("original contender start completes after exact lock handoff");
            };
            assert_eq!(lease.service, probe.owner.backend.identity());
            assert_eq!(lease.session.session, contender);
            assert_eq!(history_reads(&probe), before_retry + 1);
            {
                let runtime = runtime.lock().unwrap();
                let full = runtime
                    .commands
                    .iter()
                    .zip(&runtime.command_sessions)
                    .rfind(|(command, session)| {
                        *session == &id
                            && command.get("type").and_then(Value::as_str) == Some("get_entries")
                    })
                    .map(|(command, _)| command)
                    .unwrap();
                assert!(
                    full.get("since").is_none(),
                    "the one accepted retry reads Head"
                );
            }
            reply(
                &probe,
                &id,
                "get_entries",
                json!({
                    "entries":[{"type":"message","id":"e1","message":{"role":"assistant","content":"seeded"}}],
                    "leafId":"e1"
                }),
                cx,
            );
            assert!(
                resource.read_with(cx, |r, _| r.settings().is_some_and(|settings| {
                    settings.operation.is_none() && settings.failure.is_none()
                }))
            );
            assert_eq!(
                history_reads(&probe),
                before_retry + 1,
                "no duplicate retry after settlement"
            );
        }
        assert!(resource.read_with(
            cx,
            |r, _| r.conversation().unwrap().last_entry_id.as_deref() == Some("e1")
        ));
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().steer.clone()),
            "keep"
        );
        if disconnected {
            assert!(
                resource.read_with(cx, |r, _| r
                    .settings()
                    .is_some_and(|settings| settings.failure.is_some())),
                "the disconnected history read is reported as a settings failure"
            );
        }
    }
}

#[gpui_kit::test]
fn a_history_fallback_cannot_loop_when_the_full_replay_also_fails(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    bootstrap(
        &probe,
        &id,
        json!([{"type":"message","id":"e1","message":{"role":"assistant","content":"seeded"}}]),
        json!("e1"),
        cx,
    );
    refresh_history(&probe, &id, cx);
    let cursor = probe
        .owner
        .runtime
        .lock()
        .expect("fake runtime")
        .request_id_for("get_entries");
    push_event(
        &probe,
        response_event(
            &id,
            generation(&probe, &id),
            Some(&cursor),
            "get_entries",
            false,
            None,
            Some("unknown cursor"),
        ),
    );
    drain_all(&probe, cx);
    for _ in 0..4 {
        drain_all(&probe, cx);
    }
    let replay = probe
        .owner
        .runtime
        .lock()
        .expect("fake runtime")
        .request_id_for("get_entries");
    let delivered = history_reads(&probe);

    // The full replay also fails. That must be a failure, not a retry.
    push_event(
        &probe,
        response_event(
            &id,
            generation(&probe, &id),
            Some(&replay),
            "get_entries",
            false,
            None,
            Some("still broken"),
        ),
    );
    drain_all(&probe, cx);
    for _ in 0..4 {
        drain_all(&probe, cx);
    }
    assert_eq!(
        history_reads(&probe),
        delivered,
        "no second replay is attempted"
    );
    assert!(
        resource_entity(&probe, &id).read_with(cx, |resource, _| {
            resource.settings().is_some_and(|settings| {
                settings
                    .failure
                    .as_ref()
                    .is_some_and(|failure| failure.detail.contains("still broken"))
            })
        }),
        "the terminal history failure is reported"
    );
}

#[gpui_kit::test]
fn idless_claimed_responses_cannot_mutate_session_state(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let anchor = hidden_cursor("e1");
    bootstrap(&probe, &id, json!([anchor.clone()]), json!("e1"), cx);
    let generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    resource.read_with(cx, |r, _| {
        let conversation = r.conversation().unwrap();
        assert_eq!(conversation.last_entry_id.as_deref(), Some("e1"));
        assert_eq!(conversation.hidden_history_entries, vec![anchor]);
        assert!(conversation.timeline.is_empty());
    });
    resource.update(cx, |resource, _| {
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
        resource.read_with(cx, |r, _| r.conversation().unwrap().last_entry_id.clone()),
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
            .owner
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
fn a_mismatched_get_state_identity_quarantines_and_stops_the_generation(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let runtime_generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    let request = probe
        .owner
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
    // Observe quarantine before executing its separately queued physical stop.
    for _ in 0..8 {
        probe.controller.borrow_mut().tick();
        probe.controller.borrow_mut().adopt(cx);
        if resource.read_with(cx, |r, _| {
            matches!(r.runtime_state(), RuntimeState::Crashed { .. })
        }) {
            break;
        }
        assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
        super::run_next_job(&probe);
    }
    let authoritative = session_snapshot(&probe, &id);
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        authoritative.runtime
    );
    assert!(
        matches!(
            resource.read_with(cx, |r, _| r.runtime_state().clone()),
            RuntimeState::Crashed { .. }
        ),
        "original typed Backend snapshot: {:?}; timeline: {:?}",
        authoritative.runtime,
        authoritative.conversation.timeline
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().unwrap().timeline.clone()),
        authoritative.conversation.timeline
    );
    assert!(
        diagnostics(&resource, cx)
            .iter()
            .any(|message| message.contains("different session identity")),
        "canonical runtime {:?}, canonical timeline {:?}",
        authoritative.runtime,
        authoritative.conversation.timeline
    );
    // Quarantined: a new prompt is admitted to the queue but the Backend
    // refuses it against the quarantined generation.
    probe
        .controller
        .borrow_mut()
        .submit_prompt(&id, "should not start", cx)
        .expect_err("the UI retains the admitted Backend request as Deferred");
    probe.controller.borrow_mut().tick();
    probe.controller.borrow_mut().adopt(cx);
    assert_eq!(
        probe.controller.borrow().feedback(&id),
        Some(&CommandFeedback::Stopping),
        "the quarantined generation refuses new work"
    );
    // The bounded stop runs on a worker, not in this frame.
    assert!(
        probe
            .owner
            .runtime
            .lock()
            .expect("fake runtime")
            .stop_calls
            .is_empty()
    );
    run_jobs(&probe);
    assert_eq!(
        probe.owner.runtime.lock().expect("fake runtime").stop_calls,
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
fn fresh_refresh_identity_mismatch_preserves_history_and_rejects_overlapping_refresh(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("session-1");
    open(&probe, cx, "session-1");
    attach(&probe, cx, &id);
    let anchor = hidden_cursor("previous");
    bootstrap(&probe, &id, json!([anchor.clone()]), json!("previous"), cx);
    let generation = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    resource.read_with(cx, |r, _| {
        let conversation = r.conversation().unwrap();
        assert_eq!(conversation.last_entry_id.as_deref(), Some("previous"));
        assert_eq!(conversation.hidden_history_entries, vec![anchor]);
        assert!(conversation.timeline.is_empty());
    });
    // Submit a genuine new state read; a concurrent refresh cannot supersede
    // this single-flight operation. Pending-history quarantine is also tested
    // at the Backend owner where both original receipts can be retained.
    let prior_state = probe
        .owner
        .runtime
        .lock()
        .unwrap()
        .request_id_for("get_state");
    probe.controller.borrow_mut().settings_intent(
        &id,
        octarium_api::commands::SettingsIntent::Refresh,
        cx,
    );
    drain_all(&probe, cx);
    let fresh_state = probe
        .owner
        .backend
        .command(octarium_api::Command::Settings {
            session: octarium_api::SessionKey {
                workspace: probe.owner.workspace.clone(),
                session: id.clone(),
            },
            intent: octarium_api::commands::SettingsIntent::Refresh,
        })
        .unwrap();
    drain_all(&probe, cx);
    assert!(
        matches!(fresh_state.try_poll().unwrap(), octarium_api::RequestPoll::Ready(Err(error)) if error.code == octarium_api::ErrorCode::Busy),
        "canonical single-flight refuses the original second refresh"
    );
    assert_ne!(
        probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .request_id_for("get_state"),
        prior_state,
        "identity mismatch needs an actually pending fresh state receipt, not a replay of completed bootstrap"
    );
    let (state, entries) = {
        let runtime = probe.owner.runtime.lock().unwrap();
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
        resource.read_with(cx, |r, _| r.conversation().unwrap().last_entry_id.clone()),
        Some("previous".into())
    );
    let timeline = resource.read_with(cx, |r, _| r.conversation().unwrap().timeline.clone());
    assert!(
        timeline
            .iter()
            .all(|item| !matches!(item, TimelineItem::HistoryMessage(_)))
    );
    let authoritative = session_snapshot(&probe, &id);
    assert_eq!(
        timeline, authoritative.conversation.timeline,
        "UI adopts exact authoritative timeline"
    );
    assert!(timeline.iter().any(
        |item| matches!(item, TimelineItem::Diagnostic { message, .. } if message.contains("different session identity"))
    ), "original Backend runtime {:?}; authoritative timeline {:?}", authoritative.runtime, authoritative.conversation.timeline);
}
