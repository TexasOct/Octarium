//! Complete authority cases from the former controller, driven by its real owner.
use super::{Backend, Command, Harness, RequestPoll, RuntimeEvent, SessionId, harness};
use crate::pi::protocol::{DecodedRecord, PiEvent, RpcResponse, ThinkingLevel, decode_model};
use crate::pi::runtime::RuntimeEventKind;
use crate::sessions::{SettingsFailureKind, SettingsStage};
use minipi_api::SessionKey;
use minipi_api::commands::{ModelChoice, SettingsIntent, ThinkingChoice};
use serde_json::{Value, json};

fn model(id: &str) -> Value {
    json!({"provider":"p","id":id,"name":id,"reasoning":true})
}

fn state(id: &SessionId, model_id: &str, level: &str) -> Value {
    json!({"sessionId":id.0,"model":model(model_id),"thinkingLevel":level})
}

fn started(id: &str) -> (Harness, SessionKey) {
    let mut h = harness();
    let key = h.session_key(id);
    h.worker.open_session(key.clone()).unwrap();
    h.worker
        .state
        .runtime
        .ensure_runtime(&key.session, Default::default())
        .expect("the start request is accepted");
    h.run_jobs();
    h.worker.pump();
    assert!(
        h.worker.state.sessions[&key.session].has_runtime(),
        "the start worker attached a generation"
    );
    (h, key)
}

fn generation(h: &Harness, key: &SessionKey) -> u64 {
    h.worker
        .state
        .runtime
        .test_runtime()
        .lock()
        .unwrap()
        .running
        .get(&key.session)
        .copied()
        .expect("the original adapter start completed")
}

fn route(h: &mut Harness, event: RuntimeEvent) {
    h.trace.lock().unwrap().events.push(event);
    h.drain_runtime();
}

fn response_event(
    h: &Harness,
    key: &SessionKey,
    request: &str,
    command: &str,
    success: bool,
    data: Option<Value>,
    error: Option<&str>,
) -> RuntimeEvent {
    RuntimeEvent {
        session_id: key.session.clone(),
        generation: generation(h, key),
        kind: RuntimeEventKind::Record(DecodedRecord::Response(RpcResponse {
            id: Some(request.to_owned()),
            command: Some(command.to_owned()),
            success,
            data,
            error: error.map(str::to_owned),
            raw: json!({"type": "response"}),
        })),
    }
}

fn reply(h: &mut Harness, key: &SessionKey, kind: &str, data: Option<Value>) {
    let request = h.issued(kind);
    let event = response_event(h, key, &request, "untrusted-verb", true, data, None);
    route(h, event);
}

fn seed(h: &mut Harness, key: &SessionKey) {
    reply(h, key, "get_state", Some(state(&key.session, "a", "high")));
    reply(
        h,
        key,
        "get_available_thinking_levels",
        Some(json!({"levels":["off","high","max"]})),
    );
    reply(
        h,
        key,
        "get_entries",
        Some(json!({"entries":[],"leafId":null})),
    );
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .settings
        .models = vec![
        decode_model(model("a")).unwrap(),
        decode_model(model("b")).unwrap(),
    ];
}

fn intent(h: &mut Harness, key: &SessionKey, intent: SettingsIntent) {
    let request = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent,
        })
        .unwrap();
    h.worker.run_once();
    match request.try_poll().unwrap() {
        RequestPoll::Ready(_) => {}
        RequestPoll::Pending => panic!("the originating settings request must settle"),
    }
}

fn thinking(level: ThinkingLevel) -> SettingsIntent {
    SettingsIntent::Thinking(ThinkingChoice(level.as_str().to_owned()))
}

#[test]
fn unopened_settings_requests_complete_not_open_without_disturbing_bootstrap() {
    let (mut h, opened) = started("opened");
    let request = h.issued("get_state");
    let context = h.worker.state.sessions[&opened.session].settings.context;
    let receipt = h
        .worker
        .state
        .runtime
        .test_pending_command(&opened.session, &request)
        .unwrap()
        .clone();
    let marker = h.worker.state.sessions[&opened.session]
        .settings
        .bootstrap_read
        .clone();
    let commands = h.trace.lock().unwrap().commands.clone();
    let sessions = h.worker.state.sessions.len();
    let missing = h.session_key("not-open");
    for intent in [
        SettingsIntent::Refresh,
        SettingsIntent::Retry,
        SettingsIntent::Model(ModelChoice {
            provider: "p".into(),
            id: "b".into(),
        }),
        thinking(ThinkingLevel::Max),
    ] {
        let handle = h
            .backend
            .command(Command::Settings {
                session: missing.clone(),
                intent,
            })
            .unwrap();
        h.worker.run_once();
        let RequestPoll::Ready(Err(error)) = handle.try_poll().unwrap() else {
            panic!("unopened settings request must complete with its structured error");
        };
        assert_eq!(error.code, minipi_api::ErrorCode::NotOpen);
        assert_eq!(error.detail, "session is not open");
        assert!(!h.worker.state.sessions.contains_key(&missing.session));
        assert_eq!(h.worker.state.sessions.len(), sessions);
        assert_eq!(h.trace.lock().unwrap().commands, commands);
        assert_eq!(
            h.worker.state.sessions[&opened.session].settings.context,
            context
        );
        assert_eq!(
            h.worker.state.sessions[&opened.session]
                .settings
                .bootstrap_read,
            marker
        );
        assert_eq!(
            h.worker
                .state
                .runtime
                .test_pending_command(&opened.session, &request),
            Some(&receipt)
        );
        let adapter = h.worker.state.runtime.test_runtime();
        let runtime = adapter.lock().unwrap();
        assert_eq!(runtime.start_calls, 1);
        assert!(!runtime.running.contains_key(&missing.session));
        assert!(!h.worker.state.runtime.is_starting(&missing.session));
        assert!(runtime.stop_calls.is_empty());
    }
    let mut foreign = missing;
    foreign.workspace = h.session_key("scope").workspace;
    foreign.workspace.workspace =
        crate::domain::workspace::WorkspaceId::parse("other-workspace").unwrap();
    let handle = h
        .backend
        .command(Command::Settings {
            session: foreign,
            intent: SettingsIntent::Refresh,
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::WrongBackend)
    );
    assert_eq!(h.trace.lock().unwrap().commands, commands);
}

#[test]
fn replaced_bootstrap_context_and_retired_generation_refuse_stale_reads() {
    let (mut h, key) = started("stale-bootstrap");
    let old = h.worker.state.sessions[&key.session]
        .settings
        .bootstrap_read
        .clone()
        .unwrap();
    h.worker.refresh_attached_settings(&key).unwrap();
    let context = h.worker.state.sessions[&key.session].settings.context;
    let request = h.issued("get_state");
    assert_ne!(context, old.1);
    assert!(
        h.worker.state.sessions[&key.session]
            .settings
            .bootstrap_read
            .is_none()
    );
    let command = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: SettingsIntent::Model(ModelChoice {
                provider: "p".into(),
                id: "b".into(),
            }),
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(command.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::Busy)
    );
    assert_eq!(h.command_count("set_model"), 0);
    assert!(
        h.worker
            .state
            .runtime
            .has_settings_read(&key.session, &request, context)
    );
    let exit = RuntimeEvent {
        session_id: key.session.clone(),
        generation: old.0,
        kind: RuntimeEventKind::Exited { code: Some(1) },
    };
    route(&mut h, exit);
    assert!(
        h.worker.state.sessions[&key.session]
            .settings
            .bootstrap_read
            .is_none()
    );
    let event = RuntimeEvent {
        session_id: key.session.clone(),
        generation: old.0,
        kind: RuntimeEventKind::Record(DecodedRecord::Response(RpcResponse {
            id: Some(old.2),
            command: Some("get_state".into()),
            success: true,
            data: Some(state(&key.session, "b", "max")),
            error: None,
            raw: json!({"type":"response"}),
        })),
    };
    route(&mut h, event);
    assert!(
        h.worker.state.sessions[&key.session]
            .settings
            .confirmed
            .is_none()
    );
    assert_eq!(h.command_count("set_model"), 0);
}

#[test]
fn explicit_refresh_and_accepted_setter_remain_single_flight() {
    let (mut h, key) = started("single-flight");
    seed(&mut h, &key);
    intent(&mut h, &key, SettingsIntent::Refresh);
    let request = h.issued("get_state");
    let context = h.worker.state.sessions[&key.session].settings.context;
    let before = h.command_count("set_model");
    let command = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: SettingsIntent::Model(ModelChoice {
                provider: "p".into(),
                id: "b".into(),
            }),
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(command.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::Busy)
    );
    assert_eq!(h.command_count("set_model"), before);
    assert_eq!(
        h.worker.state.sessions[&key.session].settings.context,
        context
    );
    assert!(
        h.worker
            .state
            .runtime
            .has_settings_read(&key.session, &request, context)
    );
    reply(
        &mut h,
        &key,
        "get_state",
        Some(state(&key.session, "a", "high")),
    );
    reply(
        &mut h,
        &key,
        "get_available_thinking_levels",
        Some(json!({"levels":["off","high"]})),
    );
    reply(
        &mut h,
        &key,
        "get_entries",
        Some(json!({"entries":[],"leafId":null})),
    );
    intent(&mut h, &key, thinking(ThinkingLevel::Max));
    let setter = h.issued("set_thinking_level");
    let context = h.worker.state.sessions[&key.session].settings.context;
    let count = h.trace.lock().unwrap().commands.len();
    let command = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: SettingsIntent::Model(ModelChoice {
                provider: "p".into(),
                id: "b".into(),
            }),
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(command.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::Busy)
    );
    assert_eq!(h.trace.lock().unwrap().commands.len(), count);
    assert_eq!(
        h.worker.state.sessions[&key.session].settings.context,
        context
    );
    assert!(
        h.worker
            .state
            .runtime
            .test_pending_command(&key.session, &setter)
            .is_some()
    );
}

#[test]
fn settings_timeout_preserves_history_receipt_for_late_reply_and_retry() {
    let (mut h, key) = started("s");
    h.worker
        .state
        .runtime
        .send_command(&key.session, json!({"type":"get_entries"}))
        .unwrap();
    assert!(
        h.worker.state.sessions[&key.session]
            .settings
            .confirmed
            .is_none()
    );
    let history_request = h.issued("get_entries");
    let now = std::time::Instant::now();
    let context = h
        .worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .settings
        .begin(SettingsStage::Synchronizing, now);
    h.worker
        .state
        .runtime
        .set_settings_context(&key.session, context);
    h.worker
        .tick_settings(now + std::time::Duration::from_secs(31), &mut Vec::new());
    assert!(
        h.worker
            .state
            .runtime
            .test_pending_command(&key.session, &history_request)
            .is_some()
    );
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .settings
            .failure
            .as_ref()
            .unwrap()
            .kind,
        SettingsFailureKind::Sync
    );
    intent(&mut h, &key, SettingsIntent::Refresh);
    reply(
        &mut h,
        &key,
        "get_state",
        Some(state(&key.session, "a", "high")),
    );
    assert!(h.worker.state.history_refresh.contains(&key.session));
    assert_eq!(h.issued("get_entries"), history_request);
    reply(
        &mut h,
        &key,
        "get_entries",
        Some(json!({"entries":[],"leafId":null})),
    );
    assert_ne!(h.issued("get_entries"), history_request);
    reply(
        &mut h,
        &key,
        "get_available_thinking_levels",
        Some(json!({"levels":["off","high"]})),
    );
    reply(
        &mut h,
        &key,
        "get_entries",
        Some(json!({"entries":[],"leafId":null})),
    );
    let settings = &h.worker.state.sessions[&key.session].settings;
    assert!(settings.operation.is_none() && settings.failure.is_none());
}

#[test]
fn dormant_model_choice_does_not_mutate_a_detached_runtime_confirmation() {
    let mut h = harness();
    let key = h.session_key("s");
    h.worker.open_session(key.clone()).unwrap();
    {
        let resource = h.worker.state.sessions.get_mut(&key.session).unwrap();
        resource.settings.confirmed =
            Some(crate::pi::protocol::decode_selection(state(&key.session, "a", "high")).unwrap());
        resource.settings.models = vec![decode_model(model("a")).unwrap()];
        resource.settings.local_capabilities = vec![crate::pi::offline::ModelCapabilities {
            model: decode_model(model("a")).unwrap().identity(),
            levels: vec![ThinkingLevel::Off, ThinkingLevel::High],
            default_thinking: ThinkingLevel::High,
            continuation_thinking: ThinkingLevel::Low,
            is_virtual: false,
        }];
    }
    intent(
        &mut h,
        &key,
        SettingsIntent::Model(ModelChoice {
            provider: "p".into(),
            id: "a".into(),
        }),
    );
    let settings = &h.worker.state.sessions[&key.session].settings;
    assert!(settings.operation.is_none() && settings.local_explicit && !settings.runtime_confirmed);
    h.run_jobs();
    h.worker.pump();
    assert_eq!(
        h.worker
            .state
            .runtime
            .test_runtime()
            .lock()
            .unwrap()
            .start_calls,
        0
    );
    assert!(h.trace.lock().unwrap().commands.is_empty());
}

#[test]
fn late_startup_state_and_old_levels_cannot_replace_model_default() {
    let mut h = harness();
    let a = h.session_key("a");
    let b = h.session_key("b");
    h.worker.open_session(a.clone()).unwrap();
    h.worker.open_session(b.clone()).unwrap();
    h.worker
        .state
        .runtime
        .ensure_runtime(&a.session, Default::default())
        .expect("the start request is accepted");
    h.run_jobs();
    h.worker.pump();
    assert!(
        h.worker.state.sessions[&a.session].has_runtime(),
        "the start worker attached a generation"
    );
    let old_state = h.issued("get_state");
    h.worker
        .state
        .sessions
        .get_mut(&a.session)
        .unwrap()
        .settings
        .models = vec![decode_model(model("b")).unwrap()];
    intent(
        &mut h,
        &a,
        SettingsIntent::Model(ModelChoice {
            provider: "p".into(),
            id: "b".into(),
        }),
    );
    reply(&mut h, &a, "set_model", Some(model("b")));
    reply(
        &mut h,
        &a,
        "get_state",
        Some(state(&a.session, "b", "minimal")),
    );
    let old_levels = h.issued("get_available_thinking_levels");
    let event = RuntimeEvent {
        session_id: a.session.clone(),
        generation: generation(&h, &a),
        kind: RuntimeEventKind::Record(DecodedRecord::Event(Box::new(
            PiEvent::ThinkingLevelChanged {
                level: ThinkingLevel::Low,
            },
        ))),
    };
    route(&mut h, event);
    reply(&mut h, &a, "get_state", Some(state(&a.session, "b", "low")));
    let event = response_event(
        &h,
        &a,
        &old_state,
        "get_state",
        true,
        Some(state(&a.session, "a", "high")),
        None,
    );
    route(&mut h, event);
    let event = response_event(
        &h,
        &a,
        &old_levels,
        "get_available_thinking_levels",
        true,
        Some(json!({"levels":["max"]})),
        None,
    );
    route(&mut h, event);
    assert!(
        h.worker.state.sessions[&a.session]
            .settings
            .levels
            .is_empty()
    );
    reply(
        &mut h,
        &a,
        "get_available_thinking_levels",
        Some(json!({"levels":["off","low"]})),
    );
    reply(
        &mut h,
        &a,
        "get_entries",
        Some(
            json!({"entries":[{"id":"history","type":"model_change","provider":"p","modelId":"a"}],"leafId":"history"}),
        ),
    );
    reply(
        &mut h,
        &a,
        "get_entries",
        Some(json!({"entries":[],"leafId":"history"})),
    );
    let confirmed = h.worker.state.sessions[&a.session]
        .settings
        .confirmed
        .as_ref()
        .unwrap();
    assert_eq!(confirmed.model.as_ref().unwrap().id.clone(), "b");
    assert_eq!(confirmed.thinking_level.clone(), Some(ThinkingLevel::Low));
    assert!(
        h.worker.state.sessions[&b.session]
            .settings
            .confirmed
            .is_none()
    );
    assert!(
        h.trace
            .lock()
            .unwrap()
            .commands
            .iter()
            .all(|(owner, _, _)| owner == &a.session)
    );
}

#[test]
fn ack_then_confirm_noop_clamp_and_read_only_retry() {
    let (mut h, key) = started("s");
    seed(&mut h, &key);
    intent(&mut h, &key, thinking(ThinkingLevel::Max));
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .apply_pi_event(PiEvent::ThinkingLevelChanged {
            level: ThinkingLevel::Minimal,
        });
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .settings
            .confirmed
            .as_ref()
            .unwrap()
            .thinking_level
            .clone(),
        Some(ThinkingLevel::High)
    );
    let before = h.trace.lock().unwrap().commands.len();
    intent(&mut h, &key, thinking(ThinkingLevel::High));
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .settings
            .operation
            .as_ref()
            .unwrap()
            .stage,
        SettingsStage::Setting
    );
    assert_eq!(before, h.trace.lock().unwrap().commands.len());
    assert_eq!(
        h.trace.lock().unwrap().commands.last().unwrap().2["type"],
        "set_thinking_level"
    );
    reply(&mut h, &key, "set_thinking_level", None);
    assert_eq!(
        h.trace.lock().unwrap().commands.last().unwrap().2["type"],
        "get_state"
    );
    reply(
        &mut h,
        &key,
        "get_state",
        Some(state(&key.session, "a", "high")),
    ); // clamped/no-op effective result
    let levels = h.issued("get_available_thinking_levels");
    let event = response_event(
        &h,
        &key,
        &levels,
        "levels",
        false,
        None,
        Some("read failed"),
    );
    route(&mut h, event);
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .settings
            .failure
            .as_ref()
            .unwrap()
            .kind
            .clone(),
        SettingsFailureKind::Sync
    );
    let setters = h.command_count("set_thinking_level");
    intent(&mut h, &key, SettingsIntent::Retry);
    reply(
        &mut h,
        &key,
        "get_state",
        Some(state(&key.session, "a", "high")),
    );
    reply(
        &mut h,
        &key,
        "get_available_thinking_levels",
        Some(json!({"levels":["off","high","max"]})),
    );
    reply(
        &mut h,
        &key,
        "get_entries",
        Some(json!({"entries":[],"leafId":null})),
    );
    // Coalesced retry must wait for the second incremental history read.
    if h.worker.state.sessions[&key.session]
        .settings
        .operation
        .is_some()
    {
        reply(
            &mut h,
            &key,
            "get_entries",
            Some(json!({"entries":[],"leafId":null})),
        );
    }
    assert!(
        h.worker.state.sessions[&key.session]
            .settings
            .operation
            .is_none()
    );
    assert_eq!(setters, h.command_count("set_thinking_level"));
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .settings
            .confirmed
            .as_ref()
            .unwrap()
            .thinking_level
            .clone(),
        Some(ThinkingLevel::High)
    );
}

#[test]
fn settings_history_is_serialized_recovers_once_and_preserves_leaf() {
    let (mut h, key) = started("s");
    seed(&mut h, &key);
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .conversation_mut()
        .last_entry_id = Some("invalid".into());
    intent(&mut h, &key, thinking(ThinkingLevel::Max));
    reply(&mut h, &key, "set_thinking_level", None);
    reply(
        &mut h,
        &key,
        "get_state",
        Some(state(&key.session, "a", "max")),
    );
    reply(
        &mut h,
        &key,
        "get_available_thinking_levels",
        Some(json!({"levels":["off","max"]})),
    );
    let incremental = h.issued("get_entries");
    let event = response_event(
        &h,
        &key,
        &incremental,
        "get_entries",
        false,
        None,
        Some("Entry not found"),
    );
    route(&mut h, event);
    assert!(
        h.trace
            .lock()
            .unwrap()
            .commands
            .last()
            .unwrap()
            .2
            .get("since")
            .is_none()
    );
    let full = h.issued("get_entries");
    let batch = json!({"entries":[{"id":"m","type":"model_change","provider":"p","modelId":"a"},{"id":"t","parentId":"m","type":"thinking_level_change","thinkingLevel":"max"}],"leafId":"t"});
    reply(&mut h, &key, "get_entries", Some(batch.clone()));
    assert!(
        h.worker.state.sessions[&key.session]
            .settings
            .operation
            .is_none()
    );
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .last_entry_id
            .clone(),
        Some("t".into())
    );
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .leaf_id
            .clone(),
        Some("t".into())
    );
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .timeline
            .len(),
        2
    );
    let event = response_event(
        &h,
        &key,
        &full,
        "get_entries",
        true,
        Some(json!({"entries":[],"leafId":"m"})),
        None,
    );
    route(&mut h, event);
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .leaf_id
            .clone(),
        Some("t".into())
    );
    h.worker
        .state
        .runtime
        .send_command(&key.session, json!({"type":"get_entries","since":"t"}))
        .unwrap();
    reply(&mut h, &key, "get_entries", Some(batch));
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .timeline
            .len(),
        2
    );
}

#[test]
fn thinking_level_changes_mid_stream_while_model_waits_for_settled() {
    let (mut h, key) = started("s");
    seed(&mut h, &key);
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .conversation_mut()
        .phase = crate::domain::ConversationPhase::Streaming;
    // A model change still waits for the turn to settle.
    let before = h.trace.lock().unwrap().commands.len();
    let identity = decode_model(model("b")).unwrap().identity();
    intent(
        &mut h,
        &key,
        SettingsIntent::Model(ModelChoice {
            provider: identity.provider,
            id: identity.id,
        }),
    );
    assert_eq!(before, h.trace.lock().unwrap().commands.len());
    // A thinking-level change is delivered while the session is streaming.
    intent(&mut h, &key, thinking(ThinkingLevel::Max));
    assert_eq!(
        h.trace.lock().unwrap().commands.last().unwrap().2["type"],
        "set_thinking_level"
    );
    assert_eq!(
        h.trace.lock().unwrap().commands.last().unwrap().2["level"],
        "max"
    );
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .settings
            .operation
            .as_ref()
            .unwrap()
            .stage,
        SettingsStage::Setting
    );
}

/// Supplemental owned-runtime control, not a replacement for the retained
/// controller provider-error original or its final UI read-borrow obligation.
#[test]
fn registered_provider_failure_keeps_model_refused_until_agent_settled() {
    let (mut h, key) = started("failed-settings");
    seed(&mut h, &key);
    let live = generation(&h, &key);
    route(
        &mut h,
        RuntimeEvent {
            session_id: key.session.clone(),
            generation: live,
            kind: RuntimeEventKind::Record(DecodedRecord::Event(Box::new(PiEvent::AgentStart))),
        },
    );
    route(
        &mut h,
        RuntimeEvent {
            session_id: key.session.clone(),
            generation: live,
            kind: RuntimeEventKind::Record(DecodedRecord::Event(Box::new(PiEvent::MessageEnd {
                message: crate::pi::protocol::normalize_message(
                    json!({"role":"assistant","content":[],
                    "stopReason":"error","errorMessage":"stream failed"}),
                ),
            }))),
        },
    );
    let choice = SettingsIntent::Model(ModelChoice {
        provider: "p".into(),
        id: "b".into(),
    });
    let count = h.trace.lock().unwrap().commands.len();
    intent(&mut h, &key, choice.clone());
    assert_eq!(h.trace.lock().unwrap().commands.len(), count);
    route(
        &mut h,
        RuntimeEvent {
            session_id: key.session.clone(),
            generation: live,
            kind: RuntimeEventKind::Record(DecodedRecord::Event(Box::new(PiEvent::AgentSettled))),
        },
    );
    intent(&mut h, &key, choice);
    assert_eq!(
        h.worker.state.sessions[&key.session].conversation().phase,
        crate::domain::ConversationPhase::Failed
    );
    let trace = h.trace.lock().unwrap();
    let command = &trace
        .commands
        .iter()
        .find(|(_, _, command)| command["type"] == "set_model")
        .expect("model choice after failure must reach Pi")
        .2;
    assert_eq!(command["modelId"], "b");
    let adapter = h.worker.state.runtime.test_runtime();
    let runtime = adapter.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert!(runtime.stop_calls.is_empty());
}
