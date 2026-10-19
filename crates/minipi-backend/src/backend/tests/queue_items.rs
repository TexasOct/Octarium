use super::*;
use minipi_api::commands::{PromptMode, QueueItemAction, QueueItemDisposition, QueueItemReceipt};
use minipi_api::identity::{QueueItemId, RuntimeLease, SessionKey};
use std::time::Instant;

fn queued(h: &mut Harness) -> (SessionKey, RuntimeLease, Vec<QueueItemId>) {
    let key = open_and_attach(h, "typed-items");
    h.settle_attached_settings(&key);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let first = h.issued("prompt");
    h.reply(&key, lease.generation, &first, true, None);
    let api = h.backend.handle();
    for mode in [
        PromptMode::Steer,
        PromptMode::FollowUp,
        PromptMode::FollowUp,
    ] {
        let send = api
            .command(Command::PromptWithImages {
                session: key.clone(),
                text: " \nsame\n\t".into(),
                images: vec![image_a_payload("YWJj")],
                mode,
            })
            .unwrap();
        h.worker.inner.run_once();
        h.drain_runtime();
        assert!(matches!(
            send.try_poll().unwrap(),
            RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(_)))
        ));
        let request = h.issued("prompt");
        h.reply(
            &key,
            lease.generation,
            &request,
            true,
            Some(serde_json::json!({"disposition":"queued"})),
        );
    }
    update(
        h,
        &key,
        lease.generation,
        serde_json::json!({"type":"queue_update","steering":["same"],"followUp":["same","same"]}),
    );
    let snapshot = snapshot(h, &key);
    assert_eq!(snapshot.queue.len(), 3);
    assert_ne!(snapshot.queue[1].item, snapshot.queue[2].item);
    assert!(
        snapshot
            .queue
            .iter()
            .all(|p| p.mutable && p.text == " \nsame\n\t" && p.image_count == 1)
    );
    let bootstrap = api.snapshot_subscribe(vec![], None).unwrap();
    assert_eq!(
        bootstrap
            .snapshot
            .sessions
            .iter()
            .find(|s| s.key == key)
            .unwrap()
            .queue
            .len(),
        3
    );
    (
        key,
        lease,
        snapshot.queue.into_iter().map(|p| p.item).collect(),
    )
}

fn update(h: &mut Harness, key: &SessionKey, generation: u64, raw: serde_json::Value) {
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        session_id: key.session.clone(),
        generation,
        kind: crate::pi::runtime::RuntimeEventKind::Record(crate::pi::protocol::decode_record(raw)),
    });
    h.drain_runtime();
}
fn snapshot(h: &mut Harness, key: &SessionKey) -> minipi_api::snapshots::SessionSnapshot {
    let query = h
        .backend
        .handle()
        .query(Query::Session {
            session: key.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let RequestPoll::Ready(Ok(QueryResult::Session(s))) = query.try_poll().unwrap() else {
        panic!("session query");
    };
    *s
}
fn receipt(handle: &minipi_api::RequestHandle<minipi_api::CommandResult>) -> QueueItemReceipt {
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::QueueItemChanged(r))) =
        handle.try_poll().unwrap()
    else {
        panic!("item receipt");
    };
    r
}
fn begin(
    h: &mut Harness,
    lease: &RuntimeLease,
    item: &QueueItemId,
    action: QueueItemAction,
) -> minipi_api::RequestHandle<minipi_api::CommandResult> {
    let command = h
        .backend
        .handle()
        .command(Command::ChangeQueueItem {
            lease: lease.clone(),
            item: item.clone(),
            action,
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(command.try_poll().unwrap(), RequestPoll::Pending));
    command
}
fn clear(h: &mut Harness, key: &SessionKey, lease: &RuntimeLease) {
    let request = h.issued("clear_queue");
    h.reply(
        key,
        lease.generation,
        &request,
        true,
        Some(serde_json::json!({"steering":["same"],"followUp":["same","same"]})),
    );
}

#[test]
fn typed_item_public_actions_preserve_exact_duplicates_images_order_and_retained_outcomes() {
    for action in [
        QueueItemAction::Edit,
        QueueItemAction::Delete,
        QueueItemAction::Priority,
    ] {
        let mut h = harness();
        let (key, lease, ids) = queued(&mut h);
        let subscription = h.backend.handle().snapshot_subscribe(vec![], None).unwrap();
        let before = h.command_count("prompt");
        let command = begin(&mut h, &lease, &ids[2], action);
        assert!(snapshot(&mut h, &key).queue.iter().all(|p| !p.mutable));
        clear(&mut h, &key, &lease);
        let count = if action == QueueItemAction::Priority {
            3
        } else {
            2
        };
        for i in 0..count {
            assert_eq!(h.command_count("prompt"), before + i + 1);
            let request = h.issued("prompt");
            let wire = h
                .trace
                .lock()
                .unwrap()
                .commands
                .iter()
                .find(|(_, id, _)| id == &request)
                .unwrap()
                .2
                .clone();
            assert_eq!(wire["message"], "same");
            assert_eq!(wire["images"][0], image_a_payload("YWJj").wire_value());
            assert_eq!(
                wire["streamingBehavior"],
                if i == 0 || (action == QueueItemAction::Priority && i == 1) {
                    "steer"
                } else {
                    "followUp"
                }
            );
            h.reply(
                &key,
                lease.generation,
                &request,
                true,
                Some(serde_json::json!({"disposition":"queued"})),
            );
        }
        let result = receipt(&command);
        assert_eq!(result.action, action);
        assert_eq!(result.item, ids[2]);
        assert_eq!(result.operation, *command.id());
        assert_eq!(result.disposition, QueueItemDisposition::Applied);
        assert!(result.error.is_none());
        assert_eq!(
            result.recovery.len(),
            usize::from(action == QueueItemAction::Edit)
        );
        if action == QueueItemAction::Edit {
            assert_eq!(result.recovery[0].text, " \nsame\n\t");
            assert_eq!(result.recovery[0].images, vec![image_a_payload("YWJj")]);
        }
        assert_eq!(h.command_count("abort"), 0);
        assert_eq!(snapshot(&mut h, &key).queue.len(), count);
        for _ in 0..2 {
            let query = h
                .backend
                .handle()
                .query(Query::RequestOutcome {
                    request: command.id().clone(),
                })
                .unwrap();
            h.worker.inner.run_once();
            let RequestPoll::Ready(Ok(QueryResult::RequestOutcome(
                minipi_api::requests::RetainedOutcome::Command(Ok(terminal)),
            ))) = query.try_poll().unwrap()
            else {
                panic!("retained terminal item outcome");
            };
            let minipi_api::CommandResult::QueueItemChanged(retained) = *terminal else {
                panic!("retained item receipt");
            };
            assert_eq!(retained.operation, result.operation);
            assert_eq!(retained.recovery, result.recovery);
            assert_eq!(retained.item, result.item);
            assert_eq!(retained.disposition, result.disposition);
        }
        let mut observed = false;
        while let minipi_api::SubscriptionPoll::Event(e) =
            subscription.subscription.try_poll().unwrap()
        {
            if let minipi_api::events::BackendEvent::SessionChanged(s) = e.value {
                observed |= s.queue.iter().any(|p| !p.mutable);
            }
        }
        assert!(observed);
        if action == QueueItemAction::Edit {
            let recovered = &result.recovery[0];
            let send = h
                .backend
                .handle()
                .command(Command::PromptWithImages {
                    session: key.clone(),
                    text: recovered.text.clone(),
                    images: recovered.images.clone(),
                    mode: recovered.mode,
                })
                .unwrap();
            h.worker.inner.run_once();
            h.drain_runtime();
            assert!(matches!(
                send.try_poll().unwrap(),
                RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(_)))
            ));
            let request = h.issued("prompt");
            h.reply(
                &key,
                lease.generation,
                &request,
                true,
                Some(serde_json::json!({"disposition":"queued"})),
            );
            let after = snapshot(&mut h, &key);
            assert_eq!(after.queue.len(), count + 1);
            assert_eq!(after.queue.last().unwrap().text, recovered.text);
            assert_eq!(
                after.queue.last().unwrap().image_count,
                recovered.images.len()
            );
            assert_ne!(after.queue.last().unwrap().item, ids[2]);
        }
    }
}

#[test]
fn typed_item_rejection_wrong_duplicate_timeout_and_late_receipts_never_replay_unknown() {
    for phase in [0, 1, 2] {
        let mut h = harness();
        let (key, lease, ids) = queued(&mut h);
        let before = h.command_count("prompt");
        let command = begin(&mut h, &lease, &ids[2], QueueItemAction::Delete);
        let request = h.issued("clear_queue");
        update(
            &mut h,
            &key,
            lease.generation,
            serde_json::json!({"type":"response","id":request,"command":"abort","success":true}),
        );
        assert!(matches!(command.try_poll().unwrap(), RequestPoll::Pending));
        if phase == 0 {
            h.reply(&key, lease.generation, &request, false, None);
        } else {
            if phase == 2 {
                clear(&mut h, &key, &lease);
            }
            let deadline = h.worker.state.queue_controls[&key.session].deadline;
            h.worker
                .inner
                .advance_queue_controls(deadline + Duration::from_millis(1));
        }
        let result = receipt(&command);
        assert!(result.error.is_some());
        assert_eq!(result.disposition, QueueItemDisposition::Recovered);
        let sent = h.command_count("prompt");
        h.reply(
            &key,
            lease.generation,
            &request,
            true,
            Some(serde_json::json!({"steering":["same"],"followUp":["same","same"]})),
        );
        if phase == 2 {
            let replay = h.issued("prompt");
            h.reply(
                &key,
                lease.generation,
                &replay,
                true,
                Some(serde_json::json!({"disposition":"queued"})),
            );
        }
        assert_eq!(h.command_count("prompt"), sent);
        assert_eq!(sent, before + usize::from(phase == 2));
        assert_eq!(receipt(&command).recovery, result.recovery);
    }
}

#[test]
fn typed_item_stop_takes_pending_clear_once_and_returns_exact_whitespace_and_images() {
    let mut h = harness();
    let (key, lease, ids) = queued(&mut h);
    let command = begin(&mut h, &lease, &ids[2], QueueItemAction::Delete);
    let stop = h
        .backend
        .handle()
        .command(Command::StopWork {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert_eq!(h.command_count("clear_queue"), 1);
    clear(&mut h, &key, &lease);
    let abort = h.issued("abort");
    h.reply(&key, lease.generation, &abort, true, None);
    let returned = queue_receipt(&stop);
    let exact = returned.clear.unwrap();
    assert_eq!(exact.steering, vec![" \nsame\n\t"]);
    assert_eq!(exact.follow_up, vec![" \nsame\n\t", " \nsame\n\t"]);
    assert_eq!(exact.follow_up_images.len(), 2);
    let item = receipt(&command);
    assert_eq!(item.disposition, QueueItemDisposition::Stopped);
    assert_eq!(item.operation, returned.operation);
    assert_eq!(item.recovery[1].text, " \nsame\n\t\n\n \nsame\n\t");
}

#[test]
fn typed_item_foreign_inventory_consumed_target_and_stale_lease_are_refused() {
    let mut h = harness();
    let (key, lease, ids) = queued(&mut h);
    update(
        &mut h,
        &key,
        lease.generation,
        serde_json::json!({"type":"queue_update","steering":["foreign"],"followUp":["same","same"]}),
    );
    let api = h.backend.handle();
    for stale in [false, true] {
        let mut lease = lease.clone();
        if stale {
            lease.generation += 1;
        }
        let command = api
            .command(Command::ChangeQueueItem {
                lease,
                item: ids[2].clone(),
                action: QueueItemAction::Edit,
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(matches!(
            command.try_poll().unwrap(),
            RequestPoll::Ready(Err(_))
        ));
    }
    assert_eq!(h.command_count("clear_queue"), 0);
    // Consume the exact duplicate target through a routed user event. Equal
    // surviving captions must not make the old identity actionable again.
    for _ in 0..2 {
        update(
            &mut h,
            &key,
            lease.generation,
            serde_json::json!({"type":"message_start", "message":{"role":"user","content":[{"type":"text","text":"same"},{"type":"image","mimeType":"image/png","data":"YWJj"}]}}),
        );
    }
    assert!(
        !snapshot(&mut h, &key)
            .queue
            .iter()
            .any(|p| p.item == ids[1])
    );
    update(
        &mut h,
        &key,
        lease.generation,
        serde_json::json!({"type":"queue_update","steering":[],"followUp":["same"]}),
    );
    let command = api
        .command(Command::ChangeQueueItem {
            lease: lease.clone(),
            item: ids[1].clone(),
            action: QueueItemAction::Delete,
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        command.try_poll().unwrap(),
        RequestPoll::Ready(Err(_))
    ));
    assert_eq!(h.command_count("clear_queue"), 0);
}

#[test]
fn typed_item_rebuild_rejection_recovers_only_refused_and_unsent_originals_once() {
    let mut h = harness();
    let (key, lease, ids) = queued(&mut h);
    let command = begin(&mut h, &lease, &ids[2], QueueItemAction::Edit);
    clear(&mut h, &key, &lease);
    let replay = h.issued("prompt");
    let sent = h.command_count("prompt");
    update(
        &mut h,
        &key,
        lease.generation,
        serde_json::json!({"type":"response","id":replay,"command":"clear_queue","success":true}),
    );
    assert!(matches!(command.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(h.command_count("prompt"), sent);
    h.reply(&key, lease.generation, &replay, false, None);
    let result = receipt(&command);
    assert_eq!(result.disposition, QueueItemDisposition::Recovered);
    assert_eq!(result.recovery.len(), 3);
    assert!(
        result
            .recovery
            .iter()
            .all(|p| p.text == " \nsame\n\t" && p.images.len() == 1)
    );
    assert_eq!(result.error.unwrap().code, ErrorCode::Rejected);
    let count = h.command_count("prompt");
    h.reply(&key, lease.generation, &replay, false, None);
    assert_eq!(h.command_count("prompt"), count);
    assert_eq!(receipt(&command).recovery.len(), 3);
    assert!(
        h.worker.state.sessions[&key.session]
            .drafts()
            .steer
            .is_empty()
    );
}

#[test]
fn typed_item_foreign_clear_never_rebuilds_and_conservatively_recovers_exact_owners() {
    let mut h = harness();
    let (key, lease, ids) = queued(&mut h);
    let before = h.command_count("prompt");
    let command = begin(&mut h, &lease, &ids[2], QueueItemAction::Delete);
    let clear = h.issued("clear_queue");
    h.reply(
        &key,
        lease.generation,
        &clear,
        true,
        Some(serde_json::json!({"steering":["same","foreign","foreign"],"followUp":["same"]})),
    );
    let result = receipt(&command);
    assert_eq!(result.disposition, QueueItemDisposition::Recovered);
    assert_eq!(h.command_count("prompt"), before);
    assert_eq!(result.recovery[0].text, " \nsame\n\t\n\nforeign\n\nforeign");
    assert_eq!(result.recovery[1].text, " \nsame\n\t\n\n \nsame\n\t");
    assert_eq!(result.recovery[1].images.len(), 2);
}

#[test]
fn typed_item_stop_during_rebuild_waits_for_known_receipt_then_clears_new_queue_without_replay() {
    let mut h = harness();
    let (key, lease, ids) = queued(&mut h);
    let before = h.command_count("prompt");
    let command = begin(&mut h, &lease, &ids[2], QueueItemAction::Edit);
    clear(&mut h, &key, &lease);
    let replay = h.issued("prompt");
    let stop = h
        .backend
        .handle()
        .command(Command::StopWork {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    assert_eq!(h.command_count("clear_queue"), 1);
    assert_eq!(h.command_count("abort"), 0);
    h.reply(
        &key,
        lease.generation,
        &replay,
        true,
        Some(serde_json::json!({"disposition":"queued"})),
    );
    assert_eq!(h.command_count("prompt"), before + 1);
    assert_eq!(h.command_count("clear_queue"), 2);
    let clear = h.issued("clear_queue");
    h.reply(
        &key,
        lease.generation,
        &clear,
        true,
        Some(serde_json::json!({"steering":["same"],"followUp":[]})),
    );
    let abort = h.issued("abort");
    h.reply(&key, lease.generation, &abort, true, None);
    let result = receipt(&command);
    assert_eq!(result.disposition, QueueItemDisposition::Stopped);
    assert_eq!(
        result
            .recovery
            .iter()
            .map(|p| p.images.len())
            .sum::<usize>(),
        3
    );
    assert_eq!(
        queue_receipt(&stop).clear.unwrap().follow_up_images.len(),
        2
    );
}

#[test]
fn typed_item_exit_keeps_unsent_recovery_and_never_replays_accepted_unknown_flight() {
    let mut h = harness();
    let (key, lease, ids) = queued(&mut h);
    let before = h.command_count("prompt");
    let command = begin(&mut h, &lease, &ids[2], QueueItemAction::Edit);
    clear(&mut h, &key, &lease);
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        session_id: key.session.clone(),
        generation: lease.generation,
        kind: crate::pi::runtime::RuntimeEventKind::Exited { code: Some(1) },
    });
    h.drain_runtime();
    let result = receipt(&command);
    assert_eq!(result.disposition, QueueItemDisposition::Recovered);
    assert_eq!(result.recovery.len(), 2); // selected edit + never-sent sibling
    assert_eq!(h.command_count("prompt"), before + 1);
    assert!(result.error.is_some());
}

#[test]
fn typed_item_pending_original_prompt_blocks_mutation_until_its_genuine_receipt_settles() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "pending-original");
    h.settle_attached_settings(&key);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let original = h.issued("prompt");
    let api = h.backend.handle();
    let send = api
        .command(Command::PromptWithImages {
            session: key.clone(),
            text: " \nheld\t".into(),
            images: vec![image_a_payload("YWJj")],
            mode: PromptMode::FollowUp,
        })
        .unwrap();
    h.worker.inner.run_once();
    h.drain_runtime();
    assert!(matches!(
        send.try_poll().unwrap(),
        RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(_)))
    ));
    let queued = h.issued("prompt");
    h.reply(
        &key,
        lease.generation,
        &queued,
        true,
        Some(serde_json::json!({"disposition":"queued"})),
    );
    update(
        &mut h,
        &key,
        lease.generation,
        serde_json::json!({"type":"queue_update","steering":[],"followUp":["held"]}),
    );
    let s = snapshot(&mut h, &key);
    assert_eq!(s.queue.len(), 1);
    assert!(!s.queue[0].mutable);
    assert_eq!(s.queue[0].text, " \nheld\t");
    assert_eq!(s.queue[0].image_count, 1);
    let item = s.queue[0].item.clone();
    let command = api
        .command(Command::ChangeQueueItem {
            lease: lease.clone(),
            item: item.clone(),
            action: QueueItemAction::Edit,
        })
        .unwrap();
    h.worker.inner.run_once();
    assert!(matches!(
        command.try_poll().unwrap(),
        RequestPoll::Ready(Err(_))
    ));
    assert_eq!(h.command_count("clear_queue"), 0);
    h.reply(&key, lease.generation, &original, true, None);
    let s = snapshot(&mut h, &key);
    assert!(s.queue[0].mutable);
    assert_eq!(s.queue[0].item, item);
    let command = begin(&mut h, &lease, &item, QueueItemAction::Edit);
    let clear = h.issued("clear_queue");
    h.reply(
        &key,
        lease.generation,
        &clear,
        true,
        Some(serde_json::json!({"steering":[],"followUp":["held"]})),
    );
    assert_eq!(receipt(&command).recovery[0].text, " \nheld\t");
}

#[test]
fn typed_item_stop_unknown_replay_timeout_recovers_unsent_once_without_clearing_again() {
    let mut h = harness();
    let (key, lease, ids) = queued(&mut h);
    let command = begin(&mut h, &lease, &ids[2], QueueItemAction::Edit);
    clear(&mut h, &key, &lease);
    let flight = h.issued("prompt");
    let stop = h
        .backend
        .handle()
        .command(Command::StopWork {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    let deadline = h.worker.state.queue_controls[&key.session].deadline;
    h.worker
        .inner
        .advance_queue_controls(deadline + Duration::from_millis(1));
    let item = receipt(&command);
    assert_eq!(
        item.recovery.iter().map(|p| p.images.len()).sum::<usize>(),
        2
    );
    assert!(queue_receipt(&stop).clear.is_err());
    h.reply(
        &key,
        lease.generation,
        &flight,
        true,
        Some(serde_json::json!({"disposition":"queued"})),
    );
    assert_eq!(receipt(&command).recovery, item.recovery);
    assert_eq!(h.command_count("clear_queue"), 1);
    assert_eq!(h.command_count("abort"), 0);
}

#[test]
fn typed_item_held_runtime_observation_preserves_unknown_clear_and_replay_ownership() {
    for replay in [false, true] {
        let mut h = harness();
        let (key, lease, ids) = queued(&mut h);
        let command = begin(&mut h, &lease, &ids[2], QueueItemAction::Edit);
        if replay {
            clear(&mut h, &key, &lease);
        }
        let deadline = h.worker.state.queue_controls[&key.session].deadline;
        let runtime = h.worker.state.runtime.test_runtime();
        let held = runtime.lock().unwrap();
        for _ in 0..3 {
            h.worker.inner.advance_queue_controls(Instant::now());
            assert!(matches!(command.try_poll().unwrap(), RequestPoll::Pending));
            assert_eq!(
                h.worker.state.queue_controls[&key.session].deadline,
                deadline
            );
        }
        let stop = h
            .backend
            .handle()
            .command(Command::StopWork {
                lease: lease.clone(),
            })
            .unwrap();
        h.worker.inner.run_once();
        assert!(matches!(stop.try_poll().unwrap(), RequestPoll::Pending));
        assert_eq!(h.command_count("clear_queue"), 1);
        assert_eq!(h.command_count("abort"), 0);
        drop(held);
        if replay {
            let flight = h.issued("prompt");
            h.reply(
                &key,
                lease.generation,
                &flight,
                true,
                Some(serde_json::json!({"disposition":"queued"})),
            );
            assert_eq!(h.command_count("clear_queue"), 2);
            let request = h.issued("clear_queue");
            h.reply(
                &key,
                lease.generation,
                &request,
                true,
                Some(serde_json::json!({"steering":["same"],"followUp":[]})),
            );
        } else {
            clear(&mut h, &key, &lease);
        }
        let abort = h.issued("abort");
        h.reply(&key, lease.generation, &abort, true, None);
        let result = receipt(&command);
        assert_eq!(result.operation, queue_receipt(&stop).operation);
        assert_eq!(result.disposition, QueueItemDisposition::Stopped);
        assert_eq!(
            result
                .recovery
                .iter()
                .map(|p| p.images.len())
                .sum::<usize>(),
            3
        );
        assert_eq!(h.command_count("abort"), 1);
    }
}

#[test]
fn typed_item_held_observation_still_expires_at_the_original_deadline() {
    let mut h = harness();
    let (key, lease, ids) = queued(&mut h);
    let command = begin(&mut h, &lease, &ids[2], QueueItemAction::Edit);
    let deadline = h.worker.state.queue_controls[&key.session].deadline;
    let runtime = h.worker.state.runtime.test_runtime();
    let held = runtime.lock().unwrap();
    h.worker
        .inner
        .advance_queue_controls(deadline + Duration::from_millis(1));
    let original = receipt(&command);
    assert_eq!(
        original.error.as_ref().unwrap().code,
        ErrorCode::DeadlineExceeded
    );
    assert!(original.recovery.is_empty());
    drop(held);
    clear(&mut h, &key, &lease);
    assert_eq!(
        receipt(&command).error.as_ref().unwrap().code,
        ErrorCode::DeadlineExceeded
    );
    assert_eq!(h.command_count("clear_queue"), 1);
    assert_eq!(h.command_count("abort"), 0);
}

#[test]
fn typed_item_stop_abort_failure_is_retained_with_exact_recovery() {
    let mut h = harness();
    let (key, lease, ids) = queued(&mut h);
    let command = begin(&mut h, &lease, &ids[2], QueueItemAction::Priority);
    let stop = h
        .backend
        .handle()
        .command(Command::StopWork {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.inner.run_once();
    clear(&mut h, &key, &lease);
    let abort = h.issued("abort");
    h.reply(&key, lease.generation, &abort, false, None);
    let result = receipt(&command);
    assert_eq!(result.disposition, QueueItemDisposition::Stopped);
    assert_eq!(result.error.as_ref().unwrap().code, ErrorCode::Rejected);
    assert_eq!(
        result
            .recovery
            .iter()
            .map(|p| p.images.len())
            .sum::<usize>(),
        3
    );
    assert_eq!(
        queue_receipt(&stop).abort.unwrap().unwrap_err().code,
        ErrorCode::Rejected
    );
    h.reply(&key, lease.generation, &abort, true, None);
    assert_eq!(receipt(&command).recovery, result.recovery);
    assert_eq!(
        receipt(&command).error.as_ref().unwrap().code,
        ErrorCode::Rejected
    );
}
