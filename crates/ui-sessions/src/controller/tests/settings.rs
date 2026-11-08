use std::time::{Duration, Instant};

use octarium_api::{
    commands::{ModelChoice, SettingsIntent, ThinkingChoice},
    snapshots::SettingsStage,
};
use serde_json::{Value, json};

use super::{
    Probe, SessionId, TestAppContext, VisualTestContext, WorkerCell, attach, exited, generation,
    open, pi_event, probe, resource_entity, response_event,
};
use crate::{domain::ConversationPhase, pi::protocol::PiEvent};

fn model(id: &str) -> Value {
    json!({"provider":"p","id":id,"name":id,"reasoning":true})
}
fn state(id: &SessionId, model_id: &str, level: &str) -> Value {
    json!({"sessionId":id.0,"model":model(model_id),"thinkingLevel":level})
}
fn choice(id: &str) -> ModelChoice {
    ModelChoice {
        provider: "p".into(),
        id: id.into(),
    }
}
fn request(p: &Probe, kind: &str) -> String {
    super::pump_backend(p);
    p.owner.runtime.lock().unwrap().request_id_for(kind)
}
fn route(p: &Probe, event: crate::pi::process::RuntimeEvent, cx: &mut VisualTestContext) {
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

#[gpui_kit::test]
fn provider_error_allows_model_choice_before_runtime_settlement(cx: &mut TestAppContext) {
    let (p, cx) = super::probe_with_reader(
        cx,
        std::sync::Arc::new(|_| {
            serde_json::from_value(json!({
            "models":[model("a"),model("b")],
            "capabilities":[
                {"model":{"provider":"p","modelId":"a"},"levels":["off","high","max"],"defaultThinking":"high","continuationThinking":"high","isVirtual":false},
                {"model":{"provider":"p","modelId":"b"},"levels":["off","high","max"],"defaultThinking":"high","continuationThinking":"high","isVirtual":false}
            ],
            "default":{"model":{"provider":"p","modelId":"a"},"thinking":"high"}
        })).map_err(|error| error.to_string())
        }),
    );
    let id = SessionId::new("failed-settings");
    open(&p, cx, &id.0);
    super::settle_opening(&p, &id, cx);
    attach(&p, cx, &id);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !p.owner.runtime.lock().unwrap().running.contains_key(&id) {
        super::pump_backend(&p);
        p.controller.borrow_mut().drain(cx);
        assert!(
            Instant::now() < deadline,
            "actual registered start completion"
        );
        std::thread::yield_now();
    }
    for (kind, data) in [
        ("get_state", state(&id, "a", "high")),
        (
            "get_available_thinking_levels",
            json!({"levels":["off","high","max"]}),
        ),
        ("get_entries", json!({"entries":[],"leafId":null})),
    ] {
        let accepted = request(&p, kind);
        route(
            &p,
            response_event(
                &id,
                generation(&p, &id),
                Some(&accepted),
                "untrusted-verb",
                true,
                Some(data),
                None,
            ),
            cx,
        );
    }
    let live = generation(&p, &id);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        p.owner.worker.borrow_mut().run_once();
        super::drain_all(&p, cx);
        if resource_entity(&p, &id).read_with(cx, |r, _| {
            r.settings()
                .is_some_and(|settings| settings.models.len() == 2 && !settings.catalog_loading)
        }) {
            break;
        }
        assert!(Instant::now() < deadline, "canonical a/b catalog adoption");
        std::thread::yield_now();
    }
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
    let choice =
        octarium_api::commands::SettingsIntent::Model(octarium_api::commands::ModelChoice {
            provider: "p".into(),
            id: "b".into(),
        });
    let count = p.owner.runtime.lock().unwrap().commands.len();
    p.controller.borrow_mut().settings_intent(&id, choice, cx);
    p.owner.worker.borrow_mut().run_once();
    super::drain_all(&p, cx);
    assert_eq!(p.owner.runtime.lock().unwrap().commands.len(), count + 1);

    route(&p, pi_event(&id, live, PiEvent::AgentSettled), cx);
    p.owner.worker.borrow_mut().run_once();
    super::drain_all(&p, cx);
    assert_eq!(
        resource_entity(&p, &id).read_with(cx, |r, _| r.conversation().unwrap().phase.clone()),
        ConversationPhase::Failed
    );
    let _controller = p.controller.borrow();
    let runtime = p.owner.runtime.lock().unwrap();
    let command = runtime
        .commands
        .iter()
        .find(|command| command["type"] == "set_model")
        .expect("model choice after failure must reach Pi");
    assert_eq!(command["modelId"], "b");
    assert_eq!(runtime.start_calls, 1);
    assert!(runtime.stop_calls.is_empty());
}

/// The retained settings observation is a Backend projection: a sync refresh
/// reads state, levels and history through the attached runtime, and a rejected
/// setter is reported by its typed failure code.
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
        p.controller.borrow().feedback(&id).is_none(),
        "the refresh intent is admitted as one Backend request"
    );
    super::run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    assert!(r.read_with(cx, |r, _| {
        r.settings().is_some_and(|settings| {
            settings
                .operation
                .as_ref()
                .is_some_and(|op| op.stage == SettingsStage::Synchronizing)
        })
    }));
    assert!(
        p.owner
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .contains(&"get_state".into())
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
    route(
        &p,
        pi_event(&id, generation(&p, &id), PiEvent::AgentStart),
        cx,
    );
    let count = p.owner.runtime.lock().unwrap().commands.len();
    p.controller
        .borrow_mut()
        .settings_intent(&id, SettingsIntent::Model(choice("b")), cx);
    super::drain_all(&p, cx);
    assert_eq!(
        count + 1,
        p.owner.runtime.lock().unwrap().commands.len(),
        "an active turn permits the model setter"
    );
    p.controller.borrow_mut().settings_intent(
        &id,
        SettingsIntent::Thinking(ThinkingChoice("high".into())),
        cx,
    );
    super::drain_all(&p, cx);
    assert_eq!(p.owner.runtime.lock().unwrap().commands.len(), count + 1);
    assert_eq!(
        p.controller.borrow().feedback(&id),
        Some(&crate::controller::CommandFeedback::Busy),
        "overlapping settings operations remain refused"
    );
    let live = generation(&p, &id);
    let setter = request(&p, "set_model");
    route(
        &p,
        response_event(
            &id,
            live,
            Some(&setter),
            "set_model",
            false,
            None,
            Some("model unavailable"),
        ),
        cx,
    );
    route(&p, pi_event(&id, live, PiEvent::AgentSettled), cx);
    p.owner.runtime.lock().unwrap().send_error =
        Some(crate::pi::process::RuntimeCommandError::Disconnected {
            session_id: id.clone(),
        });
    p.controller.borrow_mut().settings_intent(
        &id,
        SettingsIntent::Thinking(ThinkingChoice("high".into())),
        cx,
    );
    super::drain_all(&p, cx);
    assert_eq!(
        r.read_with(cx, |r, _| {
            r.settings()
                .and_then(|settings| settings.failure.as_ref())
                .map(|failure| failure.code)
        }),
        Some(octarium_api::ErrorCode::Rejected)
    );
    p.owner.runtime.lock().unwrap().send_error = None;
    p.controller.borrow_mut().settings_intent(
        &id,
        SettingsIntent::Thinking(ThinkingChoice("high".into())),
        cx,
    );
    super::drain_all(&p, cx);
    assert!(
        p.owner
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .contains(&"set_thinking_level".into()),
        "the retried thinking setter reaches Pi"
    );
    route(&p, exited(&id, generation(&p, &id)), cx);
    assert!(
        r.read_with(cx, |r, _| r
            .settings()
            .is_some_and(|s| s.operation.is_none())),
        "an exit settles the retained settings operation"
    );
    assert!(!r.read_with(cx, |r, _| r.has_runtime()));
}
