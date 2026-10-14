use super::{
    Probe, SessionId, TestAppContext, VisualTestContext, attach, exited, generation, open,
    pi_event, probe, resource_entity, response_event,
};
use crate::domain::ConversationPhase;
use crate::pi::protocol::{PiEvent, ThinkingLevel, decode_model};
use crate::sessions::{SettingsFailureKind, SettingsIntent, SettingsStage};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

fn model(id: &str) -> Value {
    json!({"provider":"p","id":id,"name":id,"reasoning":true})
}
fn state(id: &SessionId, model_id: &str, level: &str) -> Value {
    json!({"sessionId":id.0,"model":model(model_id),"thinkingLevel":level})
}
fn request(p: &Probe, kind: &str) -> String {
    p.controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .request_id_for(kind)
}
fn route(p: &Probe, event: crate::pi::runtime::RuntimeEvent, cx: &mut VisualTestContext) {
    p.controller.borrow_mut().route_event(event, cx);
}
fn reply(p: &Probe, id: &SessionId, kind: &str, data: Option<Value>, cx: &mut VisualTestContext) {
    let request = request(p, kind);
    let event = response_event(
        id,
        generation(p, id),
        Some(&request),
        "untrusted-verb",
        true,
        data,
        None,
    );
    p.controller.borrow_mut().route_event(event, cx);
}
fn seed(p: &Probe, id: &SessionId, cx: &mut VisualTestContext) {
    reply(p, id, "get_state", Some(state(id, "a", "high")), cx);
    reply(
        p,
        id,
        "get_available_thinking_levels",
        Some(json!({"levels":["off","high","max"]})),
        cx,
    );
    reply(
        p,
        id,
        "get_entries",
        Some(json!({"entries":[],"leafId":null})),
        cx,
    );
    resource_entity(p, id).update(cx, |r, cx| {
        r.settings.models = vec![
            decode_model(model("a")).unwrap(),
            decode_model(model("b")).unwrap(),
        ];
        cx.notify();
    });
}

#[gpui_kit::test]
fn provider_error_allows_model_choice_only_after_runtime_settlement(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("failed-settings");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    seed(&p, &id, cx);
    let live = generation(&p, &id);
    route(&p, pi_event(&id, live, PiEvent::AgentStart), cx);
    route(
        &p,
        pi_event(
            &id,
            live,
            PiEvent::MessageEnd {
                message: crate::pi::protocol::normalize_message(
                    json!({"role":"assistant","content":[],
            "stopReason":"error","errorMessage":"stream failed"}),
                ),
            },
        ),
        cx,
    );
    let choice = SettingsIntent::Model(decode_model(model("b")).unwrap().identity());
    let count = p.controller.borrow().runtime.lock().unwrap().commands.len();
    p.controller
        .borrow_mut()
        .settings_intent(&id, choice.clone(), cx);
    assert_eq!(
        p.controller.borrow().runtime.lock().unwrap().commands.len(),
        count
    );

    route(&p, pi_event(&id, live, PiEvent::AgentSettled), cx);
    p.controller.borrow_mut().settings_intent(&id, choice, cx);
    assert_eq!(
        resource_entity(&p, &id).read_with(cx, |r, _| r.conversation().phase.clone()),
        ConversationPhase::Failed
    );
    let controller = p.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
    let command = runtime
        .commands
        .iter()
        .find(|command| command["type"] == "set_model")
        .expect("model choice after failure must reach Pi");
    assert_eq!(command["modelId"], "b");
    assert_eq!(runtime.start_calls, 1);
    assert!(runtime.stop_calls.is_empty());
}

#[gpui_kit::test]
fn settings_timeout_preserves_history_receipt_for_late_reply_and_retry(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    open(&p, cx, "s");
    let id = SessionId::new("s");
    attach(&p, cx, &id);
    let history_request = request(&p, "get_entries");
    let r = resource_entity(&p, &id);
    let now = Instant::now();
    let context = r.update(cx, |r, _| {
        r.settings.begin(SettingsStage::Synchronizing, now)
    });
    p.controller
        .borrow_mut()
        .sessions
        .get_mut(&id)
        .unwrap()
        .host
        .settings_context = context;
    p.controller
        .borrow_mut()
        .tick_settings(now + Duration::from_secs(31), cx);
    assert!(
        p.controller.borrow().sessions[&id]
            .host
            .pending
            .contains_key(&history_request)
    );
    assert_eq!(
        r.read_with(cx, |r, _| r.settings.failure.as_ref().unwrap().kind.clone()),
        SettingsFailureKind::Sync
    );
    p.controller
        .borrow_mut()
        .settings_intent(&id, SettingsIntent::Refresh, cx);
    reply(&p, &id, "get_state", Some(state(&id, "a", "high")), cx);
    assert!(p.controller.borrow().sessions[&id].host.history_refresh);
    assert_eq!(request(&p, "get_entries"), history_request);
    reply(
        &p,
        &id,
        "get_entries",
        Some(json!({"entries":[],"leafId":null})),
        cx,
    );
    assert_ne!(request(&p, "get_entries"), history_request);
    reply(
        &p,
        &id,
        "get_available_thinking_levels",
        Some(json!({"levels":["off","high"]})),
        cx,
    );
    reply(
        &p,
        &id,
        "get_entries",
        Some(json!({"entries":[],"leafId":null})),
        cx,
    );
    assert!(r.read_with(cx, |r, _| r.settings.operation.is_none()
        && r.settings.failure.is_none()));
}

#[gpui_kit::test]
fn ack_then_confirm_noop_clamp_and_read_only_retry(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    open(&p, cx, "s");
    let id = SessionId::new("s");
    attach(&p, cx, &id);
    seed(&p, &id, cx);
    let r = resource_entity(&p, &id);
    p.controller.borrow_mut().settings_intent(
        &id,
        SettingsIntent::Thinking(ThinkingLevel::Max),
        cx,
    );
    r.update(cx, |r, _| {
        r.apply_pi_event(PiEvent::ThinkingLevelChanged {
            level: ThinkingLevel::Minimal,
        })
    });
    assert_eq!(
        r.read_with(cx, |r, _| r
            .settings
            .confirmed
            .as_ref()
            .unwrap()
            .thinking_level
            .clone()),
        Some(ThinkingLevel::High)
    );
    let before = p.controller.borrow().runtime.lock().unwrap().commands.len();
    p.controller.borrow_mut().settings_intent(
        &id,
        SettingsIntent::Thinking(ThinkingLevel::High),
        cx,
    );
    assert_eq!(
        r.read_with(cx, |r, _| r.settings.operation.as_ref().unwrap().stage),
        SettingsStage::Setting
    );
    assert_eq!(
        before,
        p.controller.borrow().runtime.lock().unwrap().commands.len()
    );
    assert_eq!(
        p.controller.borrow().runtime.lock().unwrap().last_command()["type"],
        "set_thinking_level"
    );
    reply(&p, &id, "set_thinking_level", None, cx);
    assert_eq!(
        p.controller.borrow().runtime.lock().unwrap().last_command()["type"],
        "get_state"
    );
    reply(&p, &id, "get_state", Some(state(&id, "a", "high")), cx); // clamped/no-op effective result
    let levels = request(&p, "get_available_thinking_levels");
    route(
        &p,
        response_event(
            &id,
            generation(&p, &id),
            Some(&levels),
            "levels",
            false,
            None,
            Some("read failed"),
        ),
        cx,
    );
    assert_eq!(
        r.read_with(cx, |r, _| r.settings.failure.as_ref().unwrap().kind.clone()),
        SettingsFailureKind::Sync
    );
    let setters = p
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .command_types()
        .iter()
        .filter(|k| k.as_str() == "set_thinking_level")
        .count();
    p.controller
        .borrow_mut()
        .settings_intent(&id, SettingsIntent::Retry, cx);
    reply(&p, &id, "get_state", Some(state(&id, "a", "high")), cx);
    reply(
        &p,
        &id,
        "get_available_thinking_levels",
        Some(json!({"levels":["off","high","max"]})),
        cx,
    );
    reply(
        &p,
        &id,
        "get_entries",
        Some(json!({"entries":[],"leafId":null})),
        cx,
    );
    // Coalesced retry must wait for the second incremental history read.
    if r.read_with(cx, |r, _| r.settings.operation.is_some()) {
        reply(
            &p,
            &id,
            "get_entries",
            Some(json!({"entries":[],"leafId":null})),
            cx,
        );
    }
    assert!(r.read_with(cx, |r, _| r.settings.operation.is_none()));
    assert_eq!(
        setters,
        p.controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .iter()
            .filter(|k| k.as_str() == "set_thinking_level")
            .count()
    );
    assert_eq!(
        r.read_with(cx, |r, _| r
            .settings
            .confirmed
            .as_ref()
            .unwrap()
            .thinking_level
            .clone()),
        Some(ThinkingLevel::High)
    );
}

#[gpui_kit::test]
fn late_startup_state_and_old_levels_cannot_replace_model_default(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    open(&p, cx, "a");
    open(&p, cx, "b");
    let a = SessionId::new("a");
    let b = SessionId::new("b");
    attach(&p, cx, &a);
    let old_state = request(&p, "get_state");
    let r = resource_entity(&p, &a);
    r.update(cx, |r, cx| {
        r.settings.models = vec![decode_model(model("b")).unwrap()];
        cx.notify();
    });
    p.controller.borrow_mut().settings_intent(
        &a,
        SettingsIntent::Model(decode_model(model("b")).unwrap().identity()),
        cx,
    );
    reply(&p, &a, "set_model", Some(model("b")), cx);
    reply(&p, &a, "get_state", Some(state(&a, "b", "minimal")), cx);
    let old_levels = request(&p, "get_available_thinking_levels");
    route(
        &p,
        pi_event(
            &a,
            generation(&p, &a),
            PiEvent::ThinkingLevelChanged {
                level: ThinkingLevel::Low,
            },
        ),
        cx,
    );
    reply(&p, &a, "get_state", Some(state(&a, "b", "low")), cx);
    route(
        &p,
        response_event(
            &a,
            generation(&p, &a),
            Some(&old_state),
            "get_state",
            true,
            Some(state(&a, "a", "high")),
            None,
        ),
        cx,
    );
    route(
        &p,
        response_event(
            &a,
            generation(&p, &a),
            Some(&old_levels),
            "get_available_thinking_levels",
            true,
            Some(json!({"levels":["max"]})),
            None,
        ),
        cx,
    );
    assert!(r.read_with(cx, |r, _| r.settings.levels.is_empty()));
    reply(
        &p,
        &a,
        "get_available_thinking_levels",
        Some(json!({"levels":["off","low"]})),
        cx,
    );
    reply(
        &p,
        &a,
        "get_entries",
        Some(
            json!({"entries":[{"id":"history","type":"model_change","provider":"p","modelId":"a"}],"leafId":"history"}),
        ),
        cx,
    );
    reply(
        &p,
        &a,
        "get_entries",
        Some(json!({"entries":[],"leafId":"history"})),
        cx,
    );
    assert_eq!(
        r.read_with(cx, |r, _| r
            .settings
            .confirmed
            .as_ref()
            .unwrap()
            .model
            .as_ref()
            .unwrap()
            .id
            .clone()),
        "b"
    );
    assert_eq!(
        r.read_with(cx, |r, _| r
            .settings
            .confirmed
            .as_ref()
            .unwrap()
            .thinking_level
            .clone()),
        Some(ThinkingLevel::Low)
    );
    assert!(resource_entity(&p, &b).read_with(cx, |r, _| r.settings.confirmed.is_none()));
    assert!(
        p.controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .command_sessions
            .iter()
            .all(|owner| owner == &a)
    );
}

#[gpui_kit::test]
fn unsent_startup_busy_delivery_timeout_exit_and_idle_protection(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    open(&p, cx, "s");
    let id = SessionId::new("s");
    let r = resource_entity(&p, &id);
    attach(&p, cx, &id);
    p.controller
        .borrow_mut()
        .settings_intent(&id, SettingsIntent::Refresh, cx);
    assert!(
        p.controller.borrow().sessions[&id]
            .host
            .pending_settings
            .is_none()
    );
    assert!(r.read_with(cx, |r, _| {
        r.settings.catalog_loading
            && r.settings
                .operation
                .as_ref()
                .is_some_and(|op| op.stage == SettingsStage::Loading)
    }));
    super::run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    assert!(
        p.controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .contains(&"get_available_models".into())
    );
    reply(
        &p,
        &id,
        "get_available_models",
        Some(json!({"models":[model("a"),model("b")]})),
        cx,
    );
    reply(&p, &id, "get_state", Some(state(&id, "a", "high")), cx);
    reply(
        &p,
        &id,
        "get_available_thinking_levels",
        Some(json!({"levels":["off","high"]})),
        cx,
    );
    reply(
        &p,
        &id,
        "get_entries",
        Some(json!({"entries":[],"leafId":null})),
        cx,
    );
    r.update(cx, |r, cx| {
        r.conversation_mut().phase = ConversationPhase::Streaming;
        cx.notify();
    });
    let count = p.controller.borrow().runtime.lock().unwrap().commands.len();
    p.controller.borrow_mut().settings_intent(
        &id,
        SettingsIntent::Model(decode_model(model("b")).unwrap().identity()),
        cx,
    );
    assert_eq!(
        count,
        p.controller.borrow().runtime.lock().unwrap().commands.len()
    );
    r.update(cx, |r, cx| {
        r.conversation_mut().phase = ConversationPhase::Settled;
        cx.notify();
    });
    p.controller.borrow_mut().runtime.lock().unwrap().send_error =
        Some(crate::pi::runtime::RuntimeCommandError::Disconnected {
            session_id: id.clone(),
        });
    p.controller.borrow_mut().settings_intent(
        &id,
        SettingsIntent::Thinking(ThinkingLevel::High),
        cx,
    );
    assert_eq!(
        r.read_with(cx, |r, _| r.settings.failure.as_ref().unwrap().kind.clone()),
        SettingsFailureKind::Rejected
    );
    p.controller.borrow_mut().runtime.lock().unwrap().send_error = None;
    p.controller.borrow_mut().settings_intent(
        &id,
        SettingsIntent::Thinking(ThinkingLevel::High),
        cx,
    );
    let now = Instant::now();
    p.controller
        .borrow_mut()
        .sessions
        .get_mut(&id)
        .unwrap()
        .host
        .idle_since = Some(now - Duration::from_secs(120));
    p.controller.borrow_mut().tick_idle(now, Duration::ZERO, cx);
    assert!(
        p.controller.borrow().sessions[&id]
            .host
            .idle_release_generation
            .is_none()
    );
    p.controller
        .borrow_mut()
        .tick_settings(now + Duration::from_secs(31), cx);
    assert_eq!(
        r.read_with(cx, |r, _| r.settings.failure.as_ref().unwrap().kind.clone()),
        SettingsFailureKind::UnknownOutcome
    );
    route(&p, exited(&id, generation(&p, &id)), cx);
    assert!(r.read_with(cx, |r, _| r.settings.operation.is_none()));
    assert!(!r.read_with(cx, |r, _| r.has_runtime()));
}

#[gpui_kit::test]
fn dormant_model_choice_does_not_mutate_a_detached_runtime_confirmation(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    open(&p, cx, "s");
    let id = SessionId::new("s");
    let r = resource_entity(&p, &id);
    r.update(cx, |r, _| {
        r.settings.confirmed =
            Some(crate::pi::protocol::decode_selection(state(&id, "a", "high")).unwrap());
        r.settings.models = vec![decode_model(model("a")).unwrap()];
        r.settings.local_capabilities = vec![crate::pi::offline::ModelCapabilities {
            model: decode_model(model("a")).unwrap().identity(),
            levels: vec![ThinkingLevel::Off, ThinkingLevel::High],
            default_thinking: ThinkingLevel::High,
            continuation_thinking: ThinkingLevel::Low,
            is_virtual: false,
        }];
    });
    p.controller.borrow_mut().settings_intent(
        &id,
        SettingsIntent::Model(decode_model(model("a")).unwrap().identity()),
        cx,
    );
    assert!(r.read_with(cx, |r, _| r.settings.operation.is_none()
        && r.settings.local_explicit
        && !r.settings.runtime_confirmed));
    super::run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    assert_eq!(p.controller.borrow().runtime.lock().unwrap().start_calls, 0);
    assert!(
        p.controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .commands
            .is_empty()
    );
}

#[gpui_kit::test]
fn settings_history_is_serialized_recovers_once_and_preserves_leaf(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    open(&p, cx, "s");
    let id = SessionId::new("s");
    attach(&p, cx, &id);
    seed(&p, &id, cx);
    let r = resource_entity(&p, &id);
    r.update(cx, |r, cx| {
        r.conversation_mut().last_entry_id = Some("invalid".into());
        cx.notify();
    });
    p.controller.borrow_mut().settings_intent(
        &id,
        SettingsIntent::Thinking(ThinkingLevel::Max),
        cx,
    );
    reply(&p, &id, "set_thinking_level", None, cx);
    reply(&p, &id, "get_state", Some(state(&id, "a", "max")), cx);
    reply(
        &p,
        &id,
        "get_available_thinking_levels",
        Some(json!({"levels":["off","max"]})),
        cx,
    );
    let incremental = request(&p, "get_entries");
    route(
        &p,
        response_event(
            &id,
            generation(&p, &id),
            Some(&incremental),
            "get_entries",
            false,
            None,
            Some("Entry not found"),
        ),
        cx,
    );
    assert!(
        p.controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .last_command()
            .get("since")
            .is_none()
    );
    let full = request(&p, "get_entries");
    let batch = json!({"entries":[{"id":"m","type":"model_change","provider":"p","modelId":"a"},{"id":"t","parentId":"m","type":"thinking_level_change","thinkingLevel":"max"}],"leafId":"t"});
    reply(&p, &id, "get_entries", Some(batch.clone()), cx);
    assert!(r.read_with(cx, |r, _| r.settings.operation.is_none()));
    assert_eq!(
        r.read_with(cx, |r, _| r.conversation().last_entry_id.clone()),
        Some("t".into())
    );
    assert_eq!(
        r.read_with(cx, |r, _| r.conversation().leaf_id.clone()),
        Some("t".into())
    );
    assert_eq!(r.read_with(cx, |r, _| r.conversation().timeline.len()), 2);
    route(
        &p,
        response_event(
            &id,
            generation(&p, &id),
            Some(&full),
            "get_entries",
            true,
            Some(json!({"entries":[],"leafId":"m"})),
            None,
        ),
        cx,
    );
    assert_eq!(
        r.read_with(cx, |r, _| r.conversation().leaf_id.clone()),
        Some("t".into())
    );
    p.controller
        .borrow_mut()
        .send(&id, json!({"type":"get_entries","since":"t"}))
        .unwrap();
    reply(&p, &id, "get_entries", Some(batch), cx);
    assert_eq!(r.read_with(cx, |r, _| r.conversation().timeline.len()), 2);
}

#[gpui_kit::test]
fn thinking_level_changes_mid_stream_while_model_waits_for_settled(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    open(&p, cx, "s");
    let id = SessionId::new("s");
    attach(&p, cx, &id);
    seed(&p, &id, cx);
    let r = resource_entity(&p, &id);
    r.update(cx, |r, cx| {
        r.conversation_mut().phase = ConversationPhase::Streaming;
        cx.notify();
    });
    // A model change still waits for the turn to settle.
    let before = p.controller.borrow().runtime.lock().unwrap().commands.len();
    p.controller.borrow_mut().settings_intent(
        &id,
        SettingsIntent::Model(decode_model(model("b")).unwrap().identity()),
        cx,
    );
    assert_eq!(
        before,
        p.controller.borrow().runtime.lock().unwrap().commands.len()
    );
    // A thinking-level change is delivered while the session is streaming.
    p.controller.borrow_mut().settings_intent(
        &id,
        SettingsIntent::Thinking(ThinkingLevel::Max),
        cx,
    );
    assert_eq!(
        p.controller.borrow().runtime.lock().unwrap().last_command()["type"],
        "set_thinking_level"
    );
    assert_eq!(
        p.controller.borrow().runtime.lock().unwrap().last_command()["level"],
        "max"
    );
    assert_eq!(
        r.read_with(cx, |r, _| r.settings.operation.as_ref().unwrap().stage),
        SettingsStage::Setting
    );
}
