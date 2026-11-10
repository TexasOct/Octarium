//! Refresh lifecycle: explicit toolbar refresh, reconnect and reconciliation.
use super::*;

/// Retain real child output, then retract observation without READY. Every
/// lifecycle test below uses the production controller and mounted toolbar.
fn disconnect_refresh_fixture(
    surface: &Entity<SubagentsSurface>,
    source: &mut SessionSource,
    cx: &mut VisualTestContext,
) -> ObservationSnapshot {
    let initial = source.backend.next();
    let Command::InspectSubagentObservation { lease, request } = initial.payload else {
        panic!("initial detail")
    };
    initial
        .completion
        .complete(Ok(CommandResult::ObservationInspectionDispatched {
            lease,
            request: request.clone(),
        }))
        .unwrap();
    source.sessions.drain(cx);
    let mut recovered = source
        .authority
        .conversation()
        .subagent_observation
        .snapshot
        .clone()
        .unwrap();
    recovered.revision += 1;
    let raw = json!({"kind":"octarium.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
        "messages":[],"finalOutput":"retained child output","fields":{"task":"absent","transcript":"absent","output":"available"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false}});
    let reply = ObservationInspection {
        history: None,
        source: raw.to_string(),
        reply: normalized_reply(raw),
    };
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(reply))),
            )));
    });
    draw(cx);
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Snapshot(None),
            )));
    });
    draw(cx);
    let cancel = source.backend.next();
    assert!(matches!(
        cancel.payload,
        Command::CancelSubagentInspection { .. }
    ));
    cancel
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    draw(cx);
    assert!(!surface.read_with(cx, |s, _| s.loading || s.refresh_pending()));
    assert!(source.backend.try_next().is_none());
    recovered
}

fn focus_refresh(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.blur(cx);
        window.render_frame(cx);
        for _ in 0..24 {
            if window.find("sa-refresh").focused() == Some(true) {
                return;
            }
            window.focus_next(cx);
            window.render_frame(cx);
        }
        assert_eq!(
            window.find("sa-refresh").focused(),
            Some(true),
            "Refresh must support keyboard focus"
        );
    });
}

fn assert_retained_copy(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.click("sa-copy", cx);
        assert!(
            cx.read_from_clipboard()
                .unwrap()
                .text()
                .unwrap()
                .contains("retained child output")
        );
    });
}

#[gpui_kit::test]
fn refresh_lifecycle_duplicate_pointer_enter_refusal_and_retry(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    disconnect_refresh_fixture(&surface, &mut source, cx);
    focus_refresh(cx);
    let bounds = cx.update(|window, _| {
        (
            window.find("sa-refresh").bounds(),
            window.find("sa-copy").bounds(),
        )
    });
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    assert!(surface.read_with(cx, |s, _| s.refresh_pending()));
    let original = source.backend.next();
    assert!(matches!(
        original.payload,
        Command::RefreshSubagentObservation { .. }
    ));
    let original_id = surface.read_with(cx, |s, _| {
        s.agent
            .as_ref()
            .unwrap()
            .refresh
            .as_ref()
            .unwrap()
            .receipt
            .request_id()
            .clone()
    });
    cx.update(|window, cx| {
        assert_eq!(window.find("sa-refresh").bounds(), bounds.0);
        assert_eq!(window.find("sa-copy").bounds(), bounds.1);
        window.click("sa-refresh", cx);
        window.press("enter", cx);
        window.press("enter", cx);
    });
    draw(cx);
    assert!(
        source.backend.try_next().is_none(),
        "pending pointer/Enter must consume no discovery slots"
    );
    assert_retained_copy(cx);
    original
        .completion
        .complete(Err(octarium_api::BackendError::new(
            octarium_api::ErrorCode::Unsupported,
            "Refresh refused by extension",
        )))
        .unwrap();
    source.sessions.drain(cx);
    draw(cx);
    assert!(!surface.read_with(cx, |s, _| s.refresh_pending()));
    cx.update(|window, _| {
        assert!(
            window
                .find("agent-error")
                .label()
                .unwrap()
                .contains("Refresh refused by extension")
        )
    });
    assert_retained_copy(cx);
    focus_refresh(cx);
    cx.update(|window, cx| window.press("enter", cx));
    draw(cx);
    let retry = source.backend.next();
    assert!(matches!(
        retry.payload,
        Command::RefreshSubagentObservation { .. }
    ));
    surface.read_with(cx, |s, _| {
        let refresh = s.agent.as_ref().unwrap().refresh.as_ref().unwrap();
        assert!(refresh.pending);
        assert!(refresh.error.is_none());
        assert_ne!(refresh.receipt.request_id(), &original_id);
    });
}

#[gpui_kit::test]
fn refresh_lifecycle_backend_expiry_is_child_visible_and_retry_is_explicit(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, _), cx) = setup(cx);
    disconnect_refresh_fixture(&surface, &mut source, cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let original = source.backend.next();
    cx.executor().advance_clock(Duration::from_secs(10));
    original
        .completion
        .complete(Err(octarium_api::BackendError::new(
            octarium_api::ErrorCode::DeadlineExceeded,
            "Observation refresh deadline exceeded",
        )))
        .unwrap();
    source.sessions.drain(cx);
    draw(cx);
    assert!(!surface.read_with(cx, |s, _| s.refresh_pending()));
    cx.update(|window, _| {
        assert!(
            window
                .find("agent-error")
                .label()
                .unwrap()
                .contains("deadline exceeded")
        )
    });
    assert_retained_copy(cx);
    cx.executor().advance_clock(Duration::from_secs(60));
    draw(cx);
    assert!(
        source.backend.try_next().is_none(),
        "terminal timeout cannot schedule retry"
    );
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    assert!(matches!(
        source.backend.next().payload,
        Command::RefreshSubagentObservation { .. }
    ));
    assert!(surface.read_with(cx, |s, _| s.refresh_pending()));
}

fn successful_refresh_order(cx: &mut TestAppContext, snapshot_first: bool) {
    let ((surface, mut source, _), cx) = setup(cx);
    let recovered = disconnect_refresh_fixture(&surface, &mut source, cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let original = source.backend.next();
    let publish = |source: &mut SessionSource, cx: &mut VisualTestContext| {
        source.update(cx, |r| {
            r.conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Observation(
                    ObservationEvent::Snapshot(Some(Box::new(recovered.clone()))),
                )))
        });
        draw(cx);
    };
    if snapshot_first {
        publish(&mut source, cx);
    }
    original
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    draw(cx);
    if !snapshot_first {
        assert!(
            !surface.read_with(cx, |s, _| s.refresh_pending()),
            "Backend's recovered outcome is authoritative, even before snapshot projection"
        );
        assert!(
            source.backend.try_next().is_none(),
            "detail stays gated before snapshot"
        );
        publish(&mut source, cx);
    }
    assert!(!surface.read_with(cx, |s, _| s.refresh_pending()));
    let detail = source.backend.next();
    let Command::InspectSubagentObservation { lease, request } = detail.payload else {
        panic!("one gated detail after recovery")
    };
    assert_eq!(lease.generation, GENERATION);
    assert_eq!(
        request.target,
        surface.read_with(cx, |s, _| s
            .selected
            .as_ref()
            .unwrap()
            .observation
            .as_ref()
            .unwrap()
            .clone())
    );
    assert!(source.backend.try_next().is_none());
    detail
        .completion
        .complete(Ok(CommandResult::ObservationInspectionDispatched {
            lease,
            request: request.clone(),
        }))
        .unwrap();
    source.sessions.drain(cx);
    let raw = json!({"kind":"octarium.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":2,
        "messages":[],"finalOutput":"reconciled output","fields":{"task":"absent","transcript":"absent","output":"available"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false}});
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(ObservationInspection {
                    history: None,
                    source: raw.to_string(),
                    reply: normalized_reply(raw),
                }))),
            )))
    });
    draw(cx);
    assert!(!surface.read_with(cx, |s, _| s.loading || s.refresh_pending()));
    cx.executor().advance_clock(Duration::from_secs(60));
    draw(cx);
    assert!(
        source.backend.try_next().is_none(),
        "settled success never retries"
    );
}

#[gpui_kit::test]
fn refresh_lifecycle_successful_order_cases(cx: &mut TestAppContext) {
    for (label, snapshot_first) in [
        ("snapshot before ack", true),
        ("ack before snapshot", false),
    ] {
        eprintln!("refresh order case: {label}");
        successful_refresh_order(cx, snapshot_first);
    }
}

#[gpui_kit::test]
fn refresh_lifecycle_has_no_ui_deadline_and_keeps_copy_until_backend_settles(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, _), cx) = setup(cx);
    disconnect_refresh_fixture(&surface, &mut source, cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let original = source.backend.next();
    cx.executor().advance_clock(Duration::from_secs(60));
    draw(cx);
    assert!(surface.read_with(cx, |s, _| s.refresh_pending()));
    assert_retained_copy(cx);
    assert!(
        source.backend.try_next().is_none(),
        "UI cannot invent a deadline or retry"
    );
    original
        .completion
        .complete(Err(octarium_api::BackendError::new(
            octarium_api::ErrorCode::DeadlineExceeded,
            "Observation refresh timed out in Backend",
        )))
        .unwrap();
    source.sessions.drain(cx);
    draw(cx);
    assert!(!surface.read_with(cx, |s, _| s.refresh_pending()));
    cx.update(|window, _| {
        assert!(
            window
                .find("agent-error")
                .label()
                .unwrap()
                .contains("timed out")
        )
    });
    assert_retained_copy(cx);
    assert!(source.backend.try_next().is_none());
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    assert!(matches!(
        source.backend.next().payload,
        Command::RefreshSubagentObservation { .. }
    ));
}

#[gpui_kit::test]
fn refresh_lifecycle_closed_view_ignores_late_receipt(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    let recovered = disconnect_refresh_fixture(&surface, &mut source, cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let original = source.backend.next();
    surface.update(cx, |s, cx| s.retire_presentation(cx));
    original
        .completion
        .complete(Err(octarium_api::BackendError::new(
            octarium_api::ErrorCode::Unsupported,
            "late closed refusal",
        )))
        .unwrap();
    source.sessions.drain(cx);
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Snapshot(Some(Box::new(recovered))),
            )))
    });
    cx.executor().advance_clock(Duration::from_secs(60));
    draw(cx);
    surface.read_with(cx, |s, _| {
        assert!(s.agent.as_ref().unwrap().refresh.is_none());
        assert!(!s.loading);
        assert!(s.failure.is_none());
        assert!(s.observed_reply.is_some());
    });
    assert!(
        source.backend.try_next().is_none(),
        "closed receipt cannot start detail or retry"
    );
}

#[gpui_kit::test]
fn refresh_lifecycle_retired_generation_rejects_late_success(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    disconnect_refresh_fixture(&surface, &mut source, cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let original = source.backend.next();
    let receipt = surface.read_with(cx, |s, _| {
        s.agent
            .as_ref()
            .unwrap()
            .refresh
            .as_ref()
            .unwrap()
            .receipt
            .clone()
    });
    source.publish_generation(GENERATION + 1, cx);
    draw(cx);
    assert!(
        surface.read_with(cx, |s, _| s.refresh_pending()),
        "the original Backend receipt owns retirement completion"
    );
    original
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    draw(cx);
    assert!(
        matches!(receipt.outcome(), Some(Err(error)) if error.code == octarium_api::ErrorCode::StaleGeneration)
    );
    cx.update(|window, _| {
        assert!(
            window
                .find("agent-error")
                .label()
                .unwrap()
                .contains("retired")
        )
    });
    assert_retained_copy(cx);
    assert!(source.backend.try_next().is_none());
}

#[gpui_kit::test]
fn refresh_lifecycle_recovered_new_epoch_does_not_require_old_child_target(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, _), cx) = setup(cx);
    let mut foreign = disconnect_refresh_fixture(&surface, &mut source, cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let original = source.backend.next();
    foreign.epoch = "foreign epoch".into();
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Snapshot(Some(Box::new(foreign))),
            )))
    });
    original
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    draw(cx);
    assert!(
        !surface.read_with(cx, |s, _| s.refresh_pending()),
        "a new epoch is valid recovery; only Backend settles it"
    );
    assert!(
        source.backend.try_next().is_none(),
        "a recovered inventory does not authorize inspection of the old exact target"
    );
    assert_retained_copy(cx);
}

#[gpui_kit::test]
fn refresh_lifecycle_only_backend_terminal_result_allows_new_explicit_retry(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, _), cx) = setup(cx);
    disconnect_refresh_fixture(&surface, &mut source, cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let original = source.backend.next();
    cx.executor().advance_clock(Duration::from_secs(12));
    draw(cx);
    assert!(surface.read_with(cx, |s, _| s.refresh_pending()));
    // Backend owns both the pending slot and deadline; UI clocks cannot admit
    // a second recovery or manufacture terminal failure.
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    assert!(source.backend.try_next().is_none());
    original
        .completion
        .complete(Err(octarium_api::BackendError::new(
            octarium_api::ErrorCode::DeadlineExceeded,
            "Observation refresh deadline exceeded",
        )))
        .unwrap();
    source.sessions.drain(cx);
    draw(cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let retry = source.backend.next();
    assert!(matches!(
        retry.payload,
        Command::RefreshSubagentObservation { .. }
    ));
    source.publish(cx);
    draw(cx);
    assert!(
        surface.read_with(cx, |s, _| s.refresh_pending()),
        "the previous terminal outcome cannot clear the new receipt"
    );
}

#[gpui_kit::test]
fn refreshed_full_batch_retains_all_300_copy_records_with_native_error(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    let initial = source.backend.next();
    let Command::InspectSubagentObservation { lease, request } = initial.payload else {
        panic!("initial")
    };
    initial
        .completion
        .complete(Ok(CommandResult::ObservationInspectionDispatched {
            lease,
            request: request.clone(),
        }))
        .unwrap();
    source.sessions.drain(cx);
    let entries: Vec<_>=(0..300usize).map(|n|json!({"type":"message","id":format!("m{n}"),"parentId":n.checked_sub(1).map(|p|format!("m{p}")),"message":{"role":"user","content":format!("record {n}")}})).collect();
    let batch =
        crate::pi::history::entry::decode_history_batch(json!({"entries":entries,"leafId":"m299"}));
    let make =
        |request: &octarium_domain::session::subagents::observation::ObservationInspectRequest,
         error: Option<&str>| {
            let reply = json!({"kind":"octarium.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,"messages":[],"history":{"version":1,"sessionId":"child","entries":[],"leafId":null,"error":error,"truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}},"fields":{"task":"absent","transcript":"available","output":"absent"},"truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false}});
            ObservationInspection {
                history: Some(batch.clone()),
                source: reply.to_string(),
                reply: normalized_reply(reply),
            }
        };
    let publish = |source: &mut SessionSource, inspection, cx: &mut VisualTestContext| {
        source.update(cx, |r| {
            r.conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Observation(
                    ObservationEvent::Inspection(Some(Box::new(inspection))),
                )))
        });
        draw(cx);
    };
    publish(&mut source, make(&request, None), cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let replacement = source.backend.next();
    let Command::InspectSubagentObservation { request: new, .. } = replacement.payload else {
        panic!("new reader admitted first")
    };
    assert!(matches!(
        source.backend.next().payload,
        Command::CancelSubagentInspection { .. }
    ));
    publish(
        &mut source,
        make(&new, Some("Child history read failed: foreign header")),
        cx,
    );
    let adopted = surface.read_with(cx, |s, _| s.observed_reply.clone().unwrap());
    assert_eq!(adopted.history.as_ref().unwrap().entries.len(), 300);
    // The same production Copy path handles both protocols; the backend fixture
    // independently executes exact admission/cancel/read-failure order for each.
    let legacy = super::super::model::adapt_inspection(&adopted);
    assert_eq!(
        super::super::model::source(&legacy, super::super::model::DetailTab::Transcript)
            .unwrap()
            .lines()
            .count(),
        300
    );
    cx.update(|window, cx| {
        window.click("sa-copy", cx);
        assert_eq!(
            cx.read_from_clipboard()
                .unwrap()
                .text()
                .unwrap()
                .lines()
                .count(),
            300
        );
        assert!(window.find("agent-history-error").visible());
    });
}

#[gpui_kit::test]
fn toolbar_refresh_rediscovers_retracted_observation_without_ready(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    let initial = source.backend.next();
    let Command::InspectSubagentObservation { lease, request } = initial.payload else {
        panic!("initial")
    };
    initial
        .completion
        .complete(Ok(CommandResult::ObservationInspectionDispatched {
            lease,
            request,
        }))
        .unwrap();
    source.sessions.drain(cx);
    let mut recovered = source
        .authority
        .conversation()
        .subagent_observation
        .snapshot
        .clone()
        .unwrap();
    recovered.revision += 1;
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Snapshot(None),
            )))
    });
    draw(cx);
    let cancel = source.backend.next();
    assert!(matches!(
        cancel.payload,
        Command::CancelSubagentInspection { .. }
    ));
    cancel
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    assert!(
        source.backend.try_next().is_none(),
        "disconnect never retries by itself"
    );
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let rediscover = source.backend.next();
    assert!(matches!(
        rediscover.payload,
        Command::RefreshSubagentObservation { .. }
    ));
    rediscover
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    // This is the validated snapshot returned by the explicit observe command;
    // no READY/runtime attachment or disconnected detail admission is involved.
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Snapshot(Some(Box::new(recovered))),
            )))
    });
    draw(cx);
    let detail = source.backend.next();
    let Command::InspectSubagentObservation { request, .. } = detail.payload else {
        panic!("exact detail after rediscovery")
    };
    assert_eq!(
        request.target,
        surface.read_with(cx, |s, _| s
            .selected
            .as_ref()
            .unwrap()
            .observation
            .clone()
            .unwrap())
    );
}
