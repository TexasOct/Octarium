use super::super::{QueueAction, QueueTarget};
use super::{
    ComposerMode, Instant, Probe, RuntimeCommandError, SessionId, TestAppContext, Value,
    VisualTestContext, attach, drain_all, generation, json, open, pi_event, probe, push_event,
    resource_entity, response_event, run_jobs,
};
use minipi_api::identity::{QueueItemId, RuntimeLease};
use minipi_domain::session::PromptImage;

fn image(data: &str) -> PromptImage {
    PromptImage {
        mime_type: "image/png".into(),
        data: data.into(),
        display_name: Some("kept.png".into()),
    }
}

/// Answers the attached runtime's outstanding settings read so the retained
/// observation reports no settings operation in flight.
fn settle_startup(p: &Probe, id: &SessionId, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        let pending = resource_entity(p, id).read_with(cx, |resource, _| {
            resource
                .settings()
                .is_some_and(|settings| settings.operation.is_some())
        });
        if !pending {
            return;
        }
        let Some(live) = probe_generation(p, id) else {
            return;
        };
        let (kind, request) = {
            let runtime = p.owner.runtime.lock().expect("fake runtime");
            let command = runtime
                .commands
                .iter()
                .rev()
                .find(|command| {
                    matches!(
                        command["type"].as_str(),
                        Some("get_state" | "get_available_thinking_levels" | "get_entries")
                    )
                })
                .expect("a settings read was delivered");
            (
                command["type"].as_str().unwrap().to_owned(),
                command["id"].as_str().unwrap().to_owned(),
            )
        };
        let data: Value = match kind.as_str() {
            "get_state" => json!({
                "sessionId": id.0,
                "model": {"provider":"p","id":"a","name":"A","reasoning":false},
                "thinkingLevel": "off"
            }),
            "get_available_thinking_levels" => json!({"levels":["off"]}),
            _ => json!({"entries":[],"leafId":null}),
        };
        push_event(
            p,
            response_event(id, live, Some(&request), &kind, true, Some(data), None),
        );
        drain_all(p, cx);
    }
}

fn probe_generation(p: &Probe, id: &SessionId) -> Option<u64> {
    let runtime = p.owner.runtime.lock().ok()?;
    runtime
        .running
        .get(id)
        .or_else(|| runtime.reserved.get(id))
        .copied()
}

/// The runtime is live, settled and free of settings work before a queued
/// delivery can own a queue slot.
fn live_turn(p: &Probe, id: &SessionId, cx: &mut VisualTestContext) {
    settle_startup(p, id, cx);
    p.controller.borrow_mut().route_event(
        pi_event(id, generation(p, id), super::PiEvent::AgentStart),
        cx,
    );
}

fn queued(
    p: &Probe,
    cx: &mut VisualTestContext,
    id: &SessionId,
    text: &str,
    images: Vec<PromptImage>,
    mode: ComposerMode,
) -> QueueTarget {
    live_turn(p, id, cx);
    resource_entity(p, id).update(cx, |r, _| r.set_composer_mode(mode));
    p.controller
        .borrow_mut()
        .submit_prompt_with_images(id, text, images, cx)
        .expect_err("the Backend admits the prompt as a deferred delivery");
    run_jobs(p);
    drain_all(p, cx);
    let request = p.owner.runtime.lock().unwrap().request_id_for("prompt");
    push_event(
        p,
        response_event(
            id,
            generation(p, id),
            Some(&request),
            "prompt",
            true,
            Some(json!({"disposition":"queued"})),
            None,
        ),
    );
    drain_all(p, cx);
    let item = resource_entity(p, id)
        .read_with(cx, |r, _| {
            r.snapshot()
                .and_then(|snapshot| snapshot.queue.last().map(|item| item.item.clone()))
        })
        .expect("the Backend projects the queued item");
    QueueTarget {
        item: Some(item),
        generation: generation(p, id),
        request,
    }
}

fn item_with_lease(target: &QueueTarget, lease: RuntimeLease) -> QueueTarget {
    QueueTarget {
        item: Some(QueueItemId::new(
            lease,
            target
                .item
                .as_ref()
                .map(|item| item.sequence())
                .unwrap_or(std::num::NonZeroU64::new(1).unwrap()),
        )),
        generation: target.generation,
        request: target.request.clone(),
    }
}

fn clear_reply(
    p: &Probe,
    cx: &mut VisualTestContext,
    id: &SessionId,
    steering: &[&str],
    follow: &[&str],
) -> String {
    let request = p
        .owner
        .runtime
        .lock()
        .unwrap()
        .request_id_for("clear_queue");
    push_event(
        p,
        response_event(
            id,
            generation(p, id),
            Some(&request),
            "clear_queue",
            true,
            Some(json!({"steering":steering,"followUp":follow})),
            None,
        ),
    );
    drain_all(p, cx);
    request
}

fn ack_latest(p: &Probe, cx: &mut VisualTestContext, id: &SessionId, success: bool) -> String {
    let request = p.owner.runtime.lock().unwrap().request_id_for("prompt");
    push_event(
        p,
        response_event(
            id,
            generation(p, id),
            Some(&request),
            "prompt",
            success,
            Some(json!({"disposition":"queued"})),
            (!success).then_some("refused"),
        ),
    );
    drain_all(p, cx);
    request
}

/// Retained queue inventory the Backend projects for this session.
fn queue_len(p: &Probe, id: &SessionId, cx: &mut VisualTestContext) -> usize {
    resource_entity(p, id).read_with(cx, |r, _| {
        r.snapshot().map_or(0, |snapshot| snapshot.queue.len())
    })
}

fn any_abort(p: &Probe) -> bool {
    p.owner
        .runtime
        .lock()
        .unwrap()
        .command_types()
        .iter()
        .any(|kind| kind == "abort")
}

#[gpui_kit::test]
fn delete_duplicate_targets_only_request_and_rebuilds_other_attachment(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("queue-duplicate");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let a = queued(
        &p,
        cx,
        &id,
        " same \n",
        vec![image("YWJj")],
        ComposerMode::FollowUp,
    );
    let b = queued(
        &p,
        cx,
        &id,
        " same \n",
        vec![image("ZGVm")],
        ComposerMode::FollowUp,
    );
    p.controller
        .borrow_mut()
        .queue_action(&id, a.clone(), QueueAction::Delete, cx)
        .unwrap();
    assert!(
        p.controller
            .borrow_mut()
            .queue_action(&id, a.clone(), QueueAction::Delete, cx)
            .is_err()
    );
    assert!(
        p.controller
            .borrow_mut()
            .submit_prompt(&id, "new unsent", cx)
            .is_err()
    );
    assert!(p.controller.borrow_mut().stop_work(&id).is_err());
    let clear = clear_reply(&p, cx, &id, &[], &["same", "same"]);
    {
        let runtime = p.owner.runtime.lock().unwrap();
        assert_eq!(runtime.last_command()["images"][0]["data"], "ZGVm");
        assert_eq!(runtime.last_command()["streamingBehavior"], "followUp");
        assert!(!runtime.command_types().iter().any(|c| c == "abort"));
    }
    ack_latest(&p, cx, &id, true);
    assert_eq!(
        queue_len(&p, &id, cx),
        1,
        "only the surviving attachment is retained"
    );
    let retained =
        resource_entity(&p, &id).read_with(cx, |r, _| r.snapshot().unwrap().queue[0].clone());
    assert_ne!(retained.item, b.item.clone().unwrap());
    assert_eq!(retained.image_count, 1);
    // A duplicate consumed clear cannot replay the surviving item again.
    let before = p.owner.runtime.lock().unwrap().commands.len();
    push_event(
        &p,
        response_event(
            &id,
            generation(&p, &id),
            Some(&clear),
            "clear_queue",
            true,
            Some(json!({"followUp":["same","same"]})),
            None,
        ),
    );
    drain_all(&p, cx);
    assert_eq!(p.owner.runtime.lock().unwrap().commands.len(), before);
}

#[gpui_kit::test]
fn edit_merges_exact_payload_into_new_unsent_draft(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("queue-edit");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let resource = resource_entity(&p, &id);
    let target = queued(
        &p,
        cx,
        &id,
        " original \n\t",
        vec![image("YWJj")],
        ComposerMode::FollowUp,
    );
    resource.update(cx, |r, _| r.set_composer_mode(ComposerMode::Steer));
    p.controller
        .borrow_mut()
        .queue_action(&id, target, QueueAction::Edit, cx)
        .unwrap();
    resource.update(cx, |r, _| {
        r.drafts_mut().steer = "new unsent".into();
    });
    clear_reply(&p, cx, &id, &[], &["original"]);
    resource.read_with(cx, |r, _| {
        assert_eq!(r.drafts().steer, "new unsent\n\n original \n\t");
        assert_eq!(r.drafts().steer_images, vec![image("YWJj")]);
    });
    assert!(
        p.controller.borrow().feedback(&id).is_none(),
        "the edit receipt completed without refusal"
    );
    assert_eq!(
        p.owner
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .iter()
            .filter(|s| *s == "prompt")
            .count(),
        1
    );
    let (text, images) = resource.read_with(cx, |r, _| {
        (r.drafts().steer.clone(), r.drafts().steer_images.clone())
    });
    p.controller
        .borrow_mut()
        .submit_prompt_with_images(&id, &text, images.clone(), cx)
        .expect_err("the Backend admits the restored draft");
    run_jobs(&p);
    drain_all(&p, cx);
    {
        let runtime = p.owner.runtime.lock().unwrap();
        assert_eq!(runtime.last_command()["message"], text.trim());
        assert_eq!(
            runtime.last_command()["images"][0]["data"],
            &*images[0].data
        );
    }
    let request = ack_latest(&p, cx, &id, true);
    let retained =
        resource_entity(&p, &id).read_with(cx, |r, _| r.snapshot().unwrap().queue[0].clone());
    assert_eq!(retained.text.trim(), text.trim());
    assert_eq!(retained.image_count, images.len());
    assert_eq!(
        retained.item.lease().generation,
        generation(&p, &id),
        "the retained queue item belongs to the live generation"
    );
    assert!(!request.is_empty());
}

#[gpui_kit::test]
fn priority_replays_selected_first_as_steering_without_abort(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("queue-priority");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    queued(&p, cx, &id, "waiting steer", vec![], ComposerMode::Steer);
    let target = queued(
        &p,
        cx,
        &id,
        "selected",
        vec![image("YWJj")],
        ComposerMode::FollowUp,
    );
    queued(
        &p,
        cx,
        &id,
        "waiting follow",
        vec![],
        ComposerMode::FollowUp,
    );
    p.controller
        .borrow_mut()
        .queue_action(&id, target, QueueAction::Priority, cx)
        .unwrap();
    clear_reply(
        &p,
        cx,
        &id,
        &["waiting steer"],
        &["selected", "waiting follow"],
    );
    assert_eq!(
        p.owner.runtime.lock().unwrap().last_command()["message"],
        "selected"
    );
    assert_eq!(
        p.owner.runtime.lock().unwrap().last_command()["streamingBehavior"],
        "steer"
    );
    ack_latest(&p, cx, &id, true);
    assert_eq!(
        p.owner.runtime.lock().unwrap().last_command()["message"],
        "waiting steer"
    );
    ack_latest(&p, cx, &id, true);
    assert_eq!(
        p.owner.runtime.lock().unwrap().last_command()["message"],
        "waiting follow"
    );
    ack_latest(&p, cx, &id, true);
    assert!(!any_abort(&p));
}

#[gpui_kit::test]
#[ignore = "B5: queue-edit deadline (expire_queue_edits) moved to minipi_backend::backend::queue_control; needs authority-owner port"]
fn unknown_rebuild_ack_never_replays_accepted_prefix_and_restores_unsent_tail(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("queue-unknown");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let target = queued(&p, cx, &id, "delete", vec![], ComposerMode::Steer);
    queued(
        &p,
        cx,
        &id,
        "accepted prefix",
        vec![image("YWJj")],
        ComposerMode::FollowUp,
    );
    queued(
        &p,
        cx,
        &id,
        "unsent tail",
        vec![image("ZGVm")],
        ComposerMode::FollowUp,
    );
    p.controller
        .borrow_mut()
        .queue_action(&id, target, QueueAction::Delete, cx)
        .unwrap();
    clear_reply(
        &p,
        cx,
        &id,
        &["delete"],
        &["accepted prefix", "unsent tail"],
    );
    let before = p.owner.runtime.lock().unwrap().commands.len();
    resource_entity(&p, &id).read_with(cx, |r, _| {
        assert_eq!(r.drafts().follow_up, "unsent tail");
        assert_eq!(r.drafts().follow_up_images, vec![image("ZGVm")]);
    });
    assert_eq!(queue_len(&p, &id, cx), 1);
    ack_latest(&p, cx, &id, true);
    assert_eq!(p.owner.runtime.lock().unwrap().commands.len(), before);
}

#[gpui_kit::test]
fn refused_rebuild_restores_only_unsent_remainder_and_rejected_flight(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("queue-refused");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let target = queued(&p, cx, &id, "remove", vec![], ComposerMode::Steer);
    queued(
        &p,
        cx,
        &id,
        "first",
        vec![image("YWJj")],
        ComposerMode::FollowUp,
    );
    queued(
        &p,
        cx,
        &id,
        "second",
        vec![image("ZGVm")],
        ComposerMode::FollowUp,
    );
    p.controller
        .borrow_mut()
        .queue_action(&id, target, QueueAction::Delete, cx)
        .unwrap();
    clear_reply(&p, cx, &id, &["remove"], &["first", "second"]);
    ack_latest(&p, cx, &id, false);
    resource_entity(&p, &id).read_with(cx, |r, _| {
        assert_eq!(r.drafts().follow_up, "first\n\nsecond");
        assert_eq!(
            r.drafts().follow_up_images,
            vec![image("YWJj"), image("ZGVm")]
        );
    });
    assert_eq!(queue_len(&p, &id, cx), 0);
    assert!(
        p.controller.borrow().feedback(&id).is_some(),
        "the refused rebuild is reported as a retained command failure"
    );
}

#[gpui_kit::test]
fn wrong_clear_command_preserves_receipt_and_send_refusal_preserves_payload(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("queue-wrong-clear");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let target = queued(&p, cx, &id, "remove", vec![], ComposerMode::Steer);
    queued(
        &p,
        cx,
        &id,
        "keep",
        vec![image("YWJj")],
        ComposerMode::FollowUp,
    );
    p.controller
        .borrow_mut()
        .queue_action(&id, target, QueueAction::Delete, cx)
        .unwrap();
    let clear = p
        .owner
        .runtime
        .lock()
        .unwrap()
        .request_id_for("clear_queue");
    push_event(
        &p,
        response_event(
            &id,
            generation(&p, &id),
            Some(&clear),
            "abort",
            true,
            None,
            None,
        ),
    );
    drain_all(&p, cx);
    // The mismatched verb cannot consume the clear receipt: the real reply
    // still restores the returned payload.
    assert_eq!(queue_len(&p, &id, cx), 2);
    p.owner.runtime.lock().unwrap().send_error = Some(RuntimeCommandError::Backpressure {
        session_id: id.clone(),
        capacity: 1,
    });
    clear_reply(&p, cx, &id, &["remove"], &["keep"]);
    resource_entity(&p, &id).read_with(cx, |r, _| {
        assert_eq!(r.drafts().follow_up, "keep");
        assert_eq!(r.drafts().follow_up_images, vec![image("YWJj")]);
    });
}

#[gpui_kit::test]
fn consumed_equal_caption_cannot_transfer_delete_to_the_next_request(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("queue-consumed");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let target = queued(&p, cx, &id, "same", vec![], ComposerMode::FollowUp);
    queued(&p, cx, &id, "same", vec![], ComposerMode::FollowUp);
    p.controller
        .borrow_mut()
        .queue_action(&id, target, QueueAction::Delete, cx)
        .unwrap();
    push_event(
        &p,
        pi_event(
            &id,
            generation(&p, &id),
            super::PiEvent::MessageStart {
                message: crate::pi::protocol::normalize_message(
                    json!({"role":"user","content":[{"type":"text","text":"same"}]}),
                ),
            },
        ),
    );
    drain_all(&p, cx);
    clear_reply(&p, cx, &id, &[], &["same"]);
    assert_eq!(
        p.owner.runtime.lock().unwrap().last_command()["message"],
        "same"
    );
    ack_latest(&p, cx, &id, true);
    assert_eq!(queue_len(&p, &id, cx), 1);
    assert!(
        p.controller.borrow().feedback(&id).is_some(),
        "the consumed caption cannot authorize a second delete"
    );
}

#[gpui_kit::test]
#[ignore = "B5: queue-control deadline moved to minipi_backend::backend::queue_control; needs authority-owner port"]
fn legacy_stop_preserves_unknown_replay_and_original_deadline(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("legacy-held-stop");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let target = queued(&p, cx, &id, "selected", vec![], ComposerMode::Steer);
    queued(
        &p,
        cx,
        &id,
        "flight",
        vec![image("YWJj")],
        ComposerMode::Steer,
    );
    queued(
        &p,
        cx,
        &id,
        "waiting",
        vec![image("ZGVm")],
        ComposerMode::Steer,
    );
    p.controller
        .borrow_mut()
        .queue_action(&id, target, QueueAction::Delete, cx)
        .unwrap();
    clear_reply(&p, cx, &id, &["selected", "flight", "waiting"], &[]);
    let before = p.owner.runtime.lock().unwrap().commands.len();
    p.controller.borrow_mut().stop_queue_work(&id, cx).unwrap();
    drain_all(&p, cx);
    assert_eq!(
        p.owner.runtime.lock().unwrap().commands.len(),
        before,
        "unknown accepted replay cannot authorize a new clear or abort"
    );
    ack_latest(&p, cx, &id, true);
    assert_eq!(
        p.owner.runtime.lock().unwrap().last_command()["type"],
        "clear_queue"
    );
    clear_reply(&p, cx, &id, &["flight"], &[]);
    assert_eq!(
        p.owner.runtime.lock().unwrap().last_command()["type"],
        "abort"
    );
    resource_entity(&p, &id).read_with(cx, |r, _| {
        assert!(r.drafts().steer.contains("waiting"));
    });
}

#[gpui_kit::test]
#[ignore = "B5: queue-edit deadline (expire_queue_edits) moved to minipi_backend::backend::queue_control; needs authority-owner port"]
fn timed_out_clear_stays_fenced_and_late_reply_recovers_without_replay(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("queue-clear-timeout");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let target = queued(
        &p,
        cx,
        &id,
        " exact \n",
        vec![image("YWJj")],
        ComposerMode::Steer,
    );
    p.controller
        .borrow_mut()
        .queue_action(&id, target, QueueAction::Delete, cx)
        .unwrap();
    let before = p.owner.runtime.lock().unwrap().commands.len();
    assert!(
        p.controller
            .borrow_mut()
            .submit_prompt(&id, "unsent", cx)
            .is_err()
    );
    clear_reply(&p, cx, &id, &["exact"], &[]);
    assert_eq!(p.owner.runtime.lock().unwrap().commands.len(), before);
    resource_entity(&p, &id).read_with(cx, |r, _| {
        assert_eq!(r.drafts().steer, " exact \n");
        assert_eq!(r.drafts().steer_images, vec![image("YWJj")]);
    });
}

#[gpui_kit::test]
fn explicit_stop_takes_over_clear_without_replaying_or_sending_second_clear(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("queue-stop-takeover");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let target = queued(
        &p,
        cx,
        &id,
        "kept by Stop",
        vec![image("YWJj")],
        ComposerMode::Steer,
    );
    p.controller
        .borrow_mut()
        .queue_action(&id, target, QueueAction::Delete, cx)
        .unwrap();
    // A queue takeover still holds the close preparation: the tab stays open
    // with a retained refusal instead of closing.
    p.controller
        .borrow_mut()
        .request_close(&id, Instant::now(), cx);
    drain_all(&p, cx);
    assert!(p.controller.borrow().is_open(&id));
    assert!(p.controller.borrow().feedback(&id).is_some());
    p.controller.borrow_mut().stop_queue_work(&id, cx).unwrap();
    drain_all(&p, cx);
    clear_reply(&p, cx, &id, &["kept by Stop"], &[]);
    let runtime = p.owner.runtime.lock().unwrap();
    assert_eq!(
        runtime
            .command_types()
            .iter()
            .filter(|s| *s == "clear_queue")
            .count(),
        1
    );
    assert_eq!(
        runtime
            .command_types()
            .iter()
            .filter(|s| *s == "abort")
            .count(),
        1
    );
    drop(runtime);
    resource_entity(&p, &id).read_with(cx, |r, _| {
        assert_eq!(r.drafts().steer, "kept by Stop");
        assert_eq!(r.drafts().steer_images, vec![image("YWJj")]);
    });
}

#[gpui_kit::test]
fn edit_equal_unsent_caption_preserves_distinct_image_multiplicity(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("queue-edit-equal");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let target = queued(
        &p,
        cx,
        &id,
        "same",
        vec![image("YWJj")],
        ComposerMode::Steer,
    );
    p.controller
        .borrow_mut()
        .queue_action(&id, target, QueueAction::Edit, cx)
        .unwrap();
    p.controller.borrow_mut().route_event(
        pi_event(&id, generation(&p, &id), super::PiEvent::AgentSettled),
        cx,
    );
    resource_entity(&p, &id).update(cx, |r, _| {
        r.drafts_mut().prompt = "same".into();
        r.drafts_mut().prompt_images = vec![image("YWJj")];
    });
    clear_reply(&p, cx, &id, &["same"], &[]);
    resource_entity(&p, &id).read_with(cx, |r, _| {
        assert_eq!(r.drafts().prompt, "same\n\nsame");
        assert_eq!(r.drafts().prompt_images, vec![image("YWJj"), image("YWJj")]);
    });
}

#[gpui_kit::test]
fn stale_generation_and_foreign_inventory_refuse_before_clear(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("queue-foreign");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let target = queued(&p, cx, &id, "owned", vec![], ComposerMode::Steer);
    let mut lease = target.item.as_ref().unwrap().lease().clone();
    lease.generation += 1;
    let stale = item_with_lease(&target, lease);
    assert!(
        p.controller
            .borrow_mut()
            .queue_action(&id, stale, QueueAction::Delete, cx)
            .is_ok()
    );
    drain_all(&p, cx);
    assert!(
        p.controller.borrow().feedback(&id).is_some(),
        "a superseded generation is refused by the Backend"
    );
    let mut foreign = target.item.as_ref().unwrap().lease().clone();
    foreign.generation = generation(&p, &id);
    let foreign = QueueTarget {
        item: Some(QueueItemId::new(
            foreign,
            std::num::NonZeroU64::new(9_999).unwrap(),
        )),
        generation: target.generation,
        request: target.request.clone(),
    };
    assert!(
        p.controller
            .borrow_mut()
            .queue_action(&id, foreign, QueueAction::Delete, cx)
            .is_ok()
    );
    drain_all(&p, cx);
    assert!(
        !p.owner
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .iter()
            .any(|c| c == "clear_queue")
    );
}

#[gpui_kit::test]
fn foreign_duplicate_clear_text_recovers_each_occurrence_without_replay(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("queue-foreign-clear");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let target = queued(
        &p,
        cx,
        &id,
        "owned",
        vec![image("YWJj")],
        ComposerMode::Steer,
    );
    p.controller
        .borrow_mut()
        .queue_action(&id, target, QueueAction::Delete, cx)
        .unwrap();
    let before = p.owner.runtime.lock().unwrap().commands.len();
    clear_reply(&p, cx, &id, &["owned", "foreign", "foreign"], &[]);
    resource_entity(&p, &id).read_with(cx, |r, _| {
        assert_eq!(r.drafts().steer, "owned\n\nforeign\n\nforeign");
        assert_eq!(r.drafts().steer_images, vec![image("YWJj")]);
    });
    assert_eq!(p.owner.runtime.lock().unwrap().commands.len(), before);
    assert!(
        p.controller.borrow().feedback(&id).is_none(),
        "the consumed clear completed without refusal"
    );
}

#[gpui_kit::test]
fn explicit_stop_takeover_restores_exact_whitespace_and_image_payload(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("queue-stop-source");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let source = " \nkept by Stop\n\t";
    let target = queued(
        &p,
        cx,
        &id,
        source,
        vec![image("YWJj")],
        ComposerMode::Steer,
    );
    queued(
        &p,
        cx,
        &id,
        source,
        vec![image("YWJj")],
        ComposerMode::Steer,
    );
    p.controller
        .borrow_mut()
        .queue_action(&id, target, QueueAction::Delete, cx)
        .unwrap();
    p.controller.borrow_mut().stop_queue_work(&id, cx).unwrap();
    drain_all(&p, cx);
    clear_reply(&p, cx, &id, &["kept by Stop", "kept by Stop"], &[]);
    resource_entity(&p, &id).read_with(cx, |r, _| {
        assert_eq!(r.drafts().steer, format!("{source}\n\n{source}"));
        assert_eq!(r.drafts().steer_images, vec![image("YWJj"), image("YWJj")]);
    });
    let runtime = p.owner.runtime.lock().unwrap();
    assert_eq!(
        runtime
            .command_types()
            .iter()
            .filter(|c| *c == "clear_queue")
            .count(),
        1
    );
    assert_eq!(
        runtime
            .command_types()
            .iter()
            .filter(|c| *c == "abort")
            .count(),
        1
    );
}
