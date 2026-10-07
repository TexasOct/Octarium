use super::{
    Arc, CommandFeedback, ConversationPhase, Duration, ExtensionMethod, ExtensionRequest, Instant,
    PiEvent, RuntimeState, SessionId, TestAppContext, attach, diagnostics, drain_all, generation,
    json, open, pi_event, probe, push_event, resource_entity, run_jobs,
};

#[gpui_kit::test]
fn settled_runtime_releases_after_grace_but_retains_session_state(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    open(&probe, cx, "idle-release");
    let id = SessionId::new("idle-release");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "kept draft".to_owned();
        resource.scroll_mut().anchor_to("row-1", 4.0);
    });
    let generation = generation(&probe, &id);
    push_event(&probe, pi_event(&id, generation, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    let since = Instant::now();
    probe.controller.borrow_mut().tick_idle(
        since + Duration::from_secs(2),
        Duration::from_secs(1),
        cx,
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert!(probe.controller.borrow().is_open(&id));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "kept draft"
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource
            .scroll()
            .anchor()
            .unwrap()
            .item_id
            .clone()),
        "row-1"
    );
}

#[gpui_kit::test]
fn settled_timer_waits_for_grace_and_new_work_cancels_it(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    open(&probe, cx, "work-cancels");
    let id = SessionId::new("work-cancels");
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    let first = probe.controller.borrow().sessions[&id]
        .host
        .idle_since
        .unwrap();
    probe.controller.borrow_mut().tick_idle(
        first + Duration::from_millis(999),
        Duration::from_secs(1),
        cx,
    );
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_release_generation
            .is_none()
    );

    push_event(&probe, pi_event(&id, live, PiEvent::AgentStart));
    drain_all(&probe, cx);
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_since
            .is_none()
    );
    probe.controller.borrow_mut().tick_idle(
        first + Duration::from_secs(10),
        Duration::from_secs(1),
        cx,
    );
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_release_generation
            .is_none()
    );
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Running
    );

    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    let second = probe.controller.borrow().sessions[&id]
        .host
        .idle_since
        .unwrap();
    assert!(second >= first);
    probe.controller.borrow_mut().tick_idle(
        second + Duration::from_secs(1),
        Duration::from_secs(1),
        cx,
    );
    assert_eq!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_release_generation,
        Some(live)
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
}

#[gpui_kit::test]
fn two_sessions_have_independent_settlement_timers(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let a = SessionId::new("a");
    let b = SessionId::new("b");
    open(&probe, cx, "a");
    attach(&probe, cx, &a);
    open(&probe, cx, "b");
    attach(&probe, cx, &b);
    push_event(
        &probe,
        pi_event(&a, generation(&probe, &a), PiEvent::AgentSettled),
    );
    drain_all(&probe, cx);
    let a_since = probe.controller.borrow().sessions[&a]
        .host
        .idle_since
        .unwrap();
    probe.controller.borrow_mut().tick_idle(
        a_since + Duration::from_secs(1),
        Duration::from_secs(1),
        cx,
    );
    assert_eq!(
        probe.controller.borrow().sessions[&a]
            .host
            .idle_release_generation,
        Some(generation(&probe, &a))
    );
    assert!(
        probe.controller.borrow().sessions[&b]
            .host
            .idle_release_generation
            .is_none()
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource_entity(&probe, &a).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
    assert!(resource_entity(&probe, &b).read_with(cx, |resource, _| resource.has_runtime()));
    push_event(
        &probe,
        pi_event(&b, generation(&probe, &b), PiEvent::AgentSettled),
    );
    drain_all(&probe, cx);
    let b_since = probe.controller.borrow().sessions[&b]
        .host
        .idle_since
        .unwrap();
    probe.controller.borrow_mut().tick_idle(
        b_since + Duration::from_secs(1),
        Duration::from_secs(1),
        cx,
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource_entity(&probe, &b).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
}

#[gpui_kit::test]
fn queue_dialog_and_running_activity_prevent_idle_release(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let queued = SessionId::new("queued");
    let dialog = SessionId::new("dialog");
    let activity = SessionId::new("activity");
    for id in [&queued, &dialog, &activity] {
        open(&probe, cx, &id.0);
        attach(&probe, cx, id);
    }
    let now = Instant::now();
    let queued_generation = generation(&probe, &queued);
    push_event(
        &probe,
        pi_event(&queued, queued_generation, PiEvent::AgentSettled),
    );
    push_event(
        &probe,
        pi_event(
            &queued,
            queued_generation,
            PiEvent::QueueUpdate {
                steering: vec!["next prompt".into()],
                follow_up: vec![],
            },
        ),
    );
    let dialog_generation = generation(&probe, &dialog);
    push_event(
        &probe,
        pi_event(&dialog, dialog_generation, PiEvent::AgentSettled),
    );
    push_event(
        &probe,
        pi_event(
            &dialog,
            dialog_generation,
            PiEvent::ExtensionRequest(ExtensionRequest {
                id: "request".into(),
                method: ExtensionMethod::Confirm,
                title: None,
                message: None,
                options: Vec::new(),
                placeholder: None,
                prefill: None,
                timeout_ms: None,
                raw: json!({}),
            }),
        ),
    );
    let activity_generation = generation(&probe, &activity);
    push_event(
        &probe,
        pi_event(&activity, activity_generation, PiEvent::AgentSettled),
    );
    push_event(
        &probe,
        pi_event(
            &activity,
            activity_generation,
            PiEvent::ToolStart {
                tool_call_id: "tool".into(),
                tool_name: "bash".into(),
                args: json!({}),
            },
        ),
    );
    drain_all(&probe, cx);
    probe.controller.borrow_mut().tick_idle(
        now + Duration::from_secs(30),
        Duration::from_secs(1),
        cx,
    );
    for id in [&queued, &dialog, &activity] {
        assert!(resource_entity(&probe, id).read_with(cx, |resource, _| resource.has_runtime()));
        assert!(
            probe.controller.borrow().sessions[id]
                .host
                .idle_since
                .is_none()
        );
    }
    assert!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .stop_calls
            .is_empty()
    );
}

#[gpui_kit::test]
fn late_active_event_cannot_clear_an_idle_stop_reservation(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("late-active");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    let settled = probe.controller.borrow().sessions[&id]
        .host
        .idle_since
        .unwrap();
    probe.controller.borrow_mut().tick_idle(
        settled + Duration::from_secs(1),
        Duration::from_secs(1),
        cx,
    );
    push_event(&probe, pi_event(&id, live, PiEvent::AgentStart));
    drain_all(&probe, cx);
    assert_eq!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_release_generation,
        Some(live)
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .send(&id, json!({"type":"prompt","message":"no"})),
        Err(CommandFeedback::Stopping)
    );
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert!(probe.controller.borrow().is_open(&id));
    assert!(!resource_entity(&probe, &id).read_with(cx, |resource, _| resource.has_runtime()));
}

#[gpui_kit::test]
fn idle_tick_expires_extension_deadline_without_releasing_live_work(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("expired-dialog");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    let now = Instant::now();
    resource.update(cx, |resource, _| {
        resource.conversation_mut().pending_extension_request = Some(ExtensionRequest {
            id: "expired".into(),
            method: ExtensionMethod::Confirm,
            title: None,
            message: None,
            options: Vec::new(),
            placeholder: None,
            prefill: None,
            timeout_ms: None,
            raw: json!({}),
        });
        resource.conversation_mut().pending_extension_deadline = Some(now);
        resource.conversation_mut().phase = ConversationPhase::WaitingForInput;
        resource.set_runtime_state(RuntimeState::WaitingForInput);
    });
    probe
        .controller
        .borrow_mut()
        .tick_idle(now, Duration::ZERO, cx);
    assert!(resource.read_with(cx, |resource, _| {
        resource.conversation().pending_extension_request.is_none()
    }));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Running
    );
    assert!(
        probe.controller.borrow().sessions[&id]
            .host
            .idle_since
            .is_none()
    );
    assert!(resource.read_with(cx, |resource, _| resource.has_runtime()));
    assert!(
        diagnostics(&resource, cx)
            .iter()
            .any(|message| message.contains("expired"))
    );
}

#[gpui_kit::test]
fn idle_tick_defers_busy_runtime_lock_and_retries_without_losing_timer(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    open(&probe, cx, "busy-idle");
    let id = SessionId::new("busy-idle");
    attach(&probe, cx, &id);
    let generation = generation(&probe, &id);
    push_event(&probe, pi_event(&id, generation, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    let now = Instant::now() + Duration::from_secs(2);
    let runtime = Arc::clone(&probe.controller.borrow().runtime);
    let guard = runtime.lock().expect("runtime lock");
    probe
        .controller
        .borrow_mut()
        .tick_idle(now, Duration::from_secs(1), cx);
    let pending = probe.jobs.lock().unwrap().len();
    drop(guard);
    probe
        .controller
        .borrow_mut()
        .tick_idle(now, Duration::from_secs(1), cx);
    assert_eq!(probe.jobs.lock().unwrap().len(), pending + 1);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
}
