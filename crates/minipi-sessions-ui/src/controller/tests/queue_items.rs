use super::super::{QueueAction, QueueTarget};
use super::{
    ComposerMode, Instant, Probe, RuntimeCommandError, SessionId, TestAppContext,
    VisualTestContext, attach, generation, json, open, pi_event, probe, push_event,
    resource_entity, response_event, run_jobs, settle_backend as drain_all,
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

#[gpui_kit::test]
fn d_expired_clear_late_recovery_requires_a_fresh_close_gesture(cx: &mut TestAppContext) {
    use super::super::CloseDecisionStatus;
    let (p, cx) = probe(cx);
    let id = SessionId::new("late-clear-fresh-close");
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
    p.controller
        .borrow_mut()
        .request_close(&id, Instant::now(), cx);
    drain_all(&p, cx);
    let key = p.controller.borrow().backend_close_key(&id).unwrap();
    assert!(
        matches!(p.controller.borrow().backend_close_status(&key), Some(CloseDecisionStatus::Refused(error)) if error.code == minipi_api::ErrorCode::Busy)
    );
    // Real Backend expiry under the original30s clock, with the clear held.
    std::thread::sleep(std::time::Duration::from_secs(30));
    drain_all(&p, cx);
    assert!(p.owner.runtime.lock().unwrap().stop_calls.is_empty());
    clear_reply(&p, cx, &id, &["exact"], &[]);
    drain_all(&p, cx);
    resource_entity(&p, &id).read_with(cx, |r, _| {
        assert_eq!(r.drafts().steer, " exact \n");
        assert_eq!(r.drafts().steer_images, vec![image("YWJj")]);
    });
    assert!(matches!(
        p.controller.borrow().backend_close_status(&key),
        Some(CloseDecisionStatus::Refused(_))
    ));
    assert!(
        p.owner.runtime.lock().unwrap().stop_calls.is_empty(),
        "late clear never replays the refused close"
    );
    assert_eq!(
        p.owner
            .runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .filter(|c| c["type"] == "clear_queue")
            .count(),
        1
    );
    assert!(!any_abort(&p));
    // Dismiss the refused old gesture, then issue a genuinely new close with
    // its own lifetime. No old admission deadline is renewed by late proof.
    assert!(p.controller.borrow_mut().cancel_close_intent(&key, cx));
    drain_all(&p, cx);
    p.controller
        .borrow_mut()
        .request_close(&id, Instant::now(), cx);
    drain_all(&p, cx);
    let fresh_key = p.controller.borrow().backend_close_key(&id).unwrap();
    assert_ne!(fresh_key, key);
    let Some(CloseDecisionStatus::Prepared { token, lease }) =
        p.controller.borrow().backend_close_status(&fresh_key)
    else {
        panic!("fresh close preparation");
    };
    assert_eq!(lease.as_ref().unwrap().generation, generation(&p, &id));
    p.controller
        .borrow_mut()
        .commit_prepared_close(&fresh_key, &token, &lease, Instant::now(), cx)
        .unwrap();
    drain_all(&p, cx);
    assert!(!p.controller.borrow().sessions.contains_key(&id));
    assert_eq!(p.owner.runtime.lock().unwrap().stop_calls.len(), 1);
    assert!(!any_abort(&p));
}

/// Answers the attached runtime's outstanding settings read so the retained
/// observation reports no settings operation in flight.
fn settle_startup(p: &Probe, id: &SessionId, cx: &mut VisualTestContext) {
    super::settle_settings(p, id, cx);
}

/// The runtime is live, settled and free of settings work before a queued
/// delivery can own a queue slot.
fn live_turn(p: &Probe, id: &SessionId, cx: &mut VisualTestContext) {
    settle_startup(p, id, cx);
    p.controller.borrow_mut().route_event(
        pi_event(id, generation(p, id), super::PiEvent::AgentStart),
        cx,
    );
    super::expect_runtime_state(p, cx, id, super::RuntimeState::Running);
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
    let prior_items = resource_entity(p, id).read_with(cx, |r, _| {
        r.snapshot()
            .unwrap()
            .queue
            .iter()
            .map(|item| item.item.clone())
            .collect::<Vec<_>>()
    });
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
    let mut item = None;
    for _ in 0..16 {
        drain_all(p, cx);
        item = resource_entity(p, id).read_with(cx, |r, _| {
            let snapshot = r.snapshot().unwrap();
            let added = snapshot
                .queue
                .iter()
                .filter(|item| !prior_items.contains(&item.item))
                .collect::<Vec<_>>();
            assert!(
                added.len() <= 1,
                "one correlated delivery adds one queue identity"
            );
            added.first().map(|item| item.item.clone())
        });
        if item.is_some() {
            break;
        }
    }
    let item = item.expect("the Backend projects the queued item");
    let (steering, follow_up) = resource_entity(p, id).read_with(cx, |r, _| {
        let snapshot = r.snapshot().unwrap();
        let texts = |mode| {
            snapshot
                .queue
                .iter()
                .filter(|item| item.mode == mode)
                .map(|item| item.text.trim().to_owned())
                .collect::<Vec<_>>()
        };
        (
            texts(minipi_api::commands::PromptMode::Steer),
            texts(minipi_api::commands::PromptMode::FollowUp),
        )
    });
    push_event(
        p,
        pi_event(
            id,
            generation(p, id),
            super::PiEvent::QueueUpdate {
                steering,
                follow_up,
            },
        ),
    );
    drain_all(p, cx);
    assert!(
        resource_entity(p, id).read_with(cx, |r, _| {
            r.snapshot().unwrap().queue.iter().all(|item| item.mutable)
        }),
        "the runtime confirmed the complete queue inventory"
    );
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
    drain_all(p, cx);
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
    drain_all(p, cx);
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

fn acknowledge_abort(p: &Probe, cx: &mut VisualTestContext, id: &SessionId) {
    let request = p.owner.runtime.lock().unwrap().request_id_for("abort");
    push_event(
        p,
        response_event(
            id,
            generation(p, id),
            Some(&request),
            "abort",
            true,
            None,
            None,
        ),
    );
    drain_all(p, cx);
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
fn d_stop_waits_for_replay_ack_then_clear_abort_and_restores_exact_slots(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("d-stop-flight");
    open(&p, cx, &id.0);
    attach(&p, cx, &id);
    let target = queued(&p, cx, &id, "selected", vec![], ComposerMode::Steer);
    queued(
        &p,
        cx,
        &id,
        " flight \n",
        vec![image("YWJj")],
        ComposerMode::Steer,
    );
    queued(
        &p,
        cx,
        &id,
        " waiting \n",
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
    assert_eq!(p.owner.runtime.lock().unwrap().commands.len(), before);
    assert!(!any_abort(&p));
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
    acknowledge_abort(&p, cx, &id);
    resource_entity(&p, &id).read_with(cx, |r, _| {
        assert_eq!(r.drafts().steer, " flight \n\n\n waiting \n");
        assert_eq!(r.drafts().steer_images, vec![image("YWJj"), image("ZGVm")]);
    });
    let terminal = p.owner.runtime.lock().unwrap().commands.len();
    drain_all(&p, cx);
    assert_eq!(p.owner.runtime.lock().unwrap().commands.len(), terminal);
    resource_entity(&p, &id).read_with(cx, |r, _| {
        assert_eq!(r.drafts().steer, " flight \n\n\n waiting \n");
        assert_eq!(r.drafts().steer_images, vec![image("YWJj"), image("ZGVm")]);
        assert!(r.drafts().follow_up.is_empty());
        assert!(r.drafts().follow_up_images.is_empty());
    });
}

/// The current contract cannot recover a timed-out unknown clear. A known
/// clear owned by explicit Stop returns exact payload through the same consumer.
#[gpui_kit::test]
fn d_pending_clear_fences_prompt_and_known_stop_restores_exact_whitespace_image(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("d-clear-recovery");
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
    assert_eq!(p.owner.runtime.lock().unwrap().commands.len(), before);
    p.controller.borrow_mut().stop_queue_work(&id, cx).unwrap();
    drain_all(&p, cx);
    assert_eq!(p.owner.runtime.lock().unwrap().commands.len(), before);
    clear_reply(&p, cx, &id, &["exact"], &[]);
    acknowledge_abort(&p, cx, &id);
    let resource = resource_entity(&p, &id);
    resource.read_with(cx, |r, _| {
        // The refused independent Prompt remains owned alongside returned work.
        assert_eq!(r.drafts().steer, "unsent\n\n exact \n");
        assert_eq!(r.drafts().steer_images, vec![image("YWJj")]);
    });
    resource.update(cx, |r, _| {
        r.set_draft(
            crate::domain::session::DraftMode::Steer,
            "later edit".into(),
        )
    });
    drain_all(&p, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().steer.clone()),
        "later edit"
    );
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
    p.controller
        .borrow_mut()
        .queue_action(&id, a.clone(), QueueAction::Delete, cx)
        .expect("the duplicate is admitted for Backend validation");
    assert!(
        p.controller
            .borrow_mut()
            .submit_prompt(&id, "new unsent", cx)
            .is_err()
    );
    assert!(
        !any_abort(&p),
        "a duplicate item action does not take over as Stop"
    );
    let clear = clear_reply(&p, cx, &id, &[], &["same", "same"]);
    {
        let runtime = p.owner.runtime.lock().unwrap();
        assert_eq!(
            runtime
                .command_types()
                .iter()
                .filter(|kind| kind.as_str() == "clear_queue")
                .count(),
            1,
            "the duplicate never executes a second clear"
        );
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
    acknowledge_abort(&p, cx, &id);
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
        p.controller.borrow().feedback(&id).is_some(),
        "an unproven inventory refuses replay while recovering every occurrence"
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
    acknowledge_abort(&p, cx, &id);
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
