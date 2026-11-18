//! Additive bounded raw Pi poll: examined quota, conservative empty proof and
//! completion ownership. Channel-backed controls only; no subprocess/provider.

use octarium_agent_protocol::QueueCustody as _;

use super::*;

fn event(session: &SessionId, generation: u64, label: &str) -> RuntimeEvent {
    RuntimeEvent {
        observation: octarium_agent_protocol::AgentObservation::synthetic(),
        session_id: session.clone(),
        generation,
        kind: RuntimeEventKind::Stderr(label.to_owned()),
    }
}

fn exit_event(session: &SessionId, generation: u64, code: i32) -> RuntimeEvent {
    RuntimeEvent {
        observation: octarium_agent_protocol::AgentObservation::synthetic(),
        session_id: session.clone(),
        generation,
        kind: RuntimeEventKind::Exited { code: Some(code) },
    }
}

fn response_event(session: &SessionId, generation: u64, request: &str) -> RuntimeEvent {
    RuntimeEvent {
        observation: octarium_agent_protocol::AgentObservation::synthetic(),
        session_id: session.clone(),
        generation,
        kind: response_record(request),
    }
}

#[test]
fn bounded_poll_delivers_deferred_prefix_then_receiver_fifo_without_loss() {
    let (mut supervisor, session, _commands) = supervisor_with_runtime(1, 2);
    let deferred = [
        event(&session, 1, "deferred-0"),
        event(&session, 1, "deferred-1"),
    ];
    let receiver = [
        event(&session, 1, "receiver-0"),
        event(&session, 1, "receiver-1"),
        event(&session, 1, "receiver-2"),
    ];
    for event in &receiver {
        supervisor.event_tx.try_send(event.clone()).unwrap();
    }
    for event in &deferred {
        supervisor.deferred_events.push_back(event.clone());
    }

    assert!(supervisor.poll_bounded(0).is_empty());
    assert_eq!(supervisor.deferred_events.len(), 2);
    assert_eq!(supervisor.poll_bounded(2), deferred.to_vec());
    assert_eq!(supervisor.poll_bounded(2), receiver[..2].to_vec());
    assert_eq!(
        supervisor.poll_bounded(2),
        vec![receiver[2].clone()],
        "the final event is not duplicated or lost"
    );
    assert!(supervisor.poll_bounded(2).is_empty());
}

#[test]
fn zero_budget_preserves_pending_deferred_queue_completions_and_custody() {
    let (mut supervisor, session, _commands) = supervisor_with_runtime(1, 2);
    let deferred = event(&session, 1, "deferred");
    let receiver = event(&session, 1, "receiver");
    let completion = exit_event(&session, 1, 7);
    supervisor
        .pending
        .insert((session.clone(), "held".into()), "prompt".into());
    supervisor
        .completions
        .insert(session.clone(), vec![completion.clone()]);
    supervisor
        .queue_response_custody
        .insert((session.clone(), 1), false);
    supervisor.deferred_events.push_back(deferred.clone());
    supervisor.event_tx.try_send(receiver.clone()).unwrap();

    let pending_before = supervisor.pending.clone();
    let completions_before = supervisor.completions.clone();
    let custody_before = supervisor.queue_response_custody.clone();
    assert!(supervisor.poll_bounded(0).is_empty());
    assert_eq!(supervisor.deferred_events.len(), 1);
    assert_eq!(supervisor.pending, pending_before);
    assert_eq!(supervisor.completions, completions_before);
    assert_eq!(supervisor.queue_response_custody, custody_before);

    assert_eq!(supervisor.poll_bounded(1), vec![deferred]);
    assert_eq!(
        supervisor.completions, completions_before,
        "an exact-quota call is not an empty-queue proof"
    );
    assert_eq!(supervisor.queue_response_custody, custody_before);
    assert_eq!(supervisor.poll_bounded(1), vec![receiver]);
    assert_eq!(
        supervisor.completions, completions_before,
        "the seeded completion stays owned until an actual empty receive"
    );
    assert_eq!(supervisor.poll_bounded(1), vec![completion]);
    assert!(supervisor.completions.is_empty());
}

#[test]
fn stale_records_consume_quota_and_never_probe_past_the_limit() {
    let (mut supervisor, session, commands) = supervisor_with_runtime(1, 2);
    let request = supervisor
        .send_command(&session, json!({"type":"prompt","message":"tail"}))
        .unwrap();
    commands.recv_timeout(Duration::from_secs(1)).unwrap();
    let valid = response_event(&session, 1, &request);
    supervisor
        .event_tx
        .try_send(event(&session, 2, "stale-0"))
        .unwrap();
    supervisor
        .event_tx
        .try_send(event(&session, 2, "stale-1"))
        .unwrap();
    supervisor.event_tx.try_send(valid.clone()).unwrap();

    assert!(
        supervisor.poll_bounded(2).is_empty(),
        "two stale records exhaust the examined budget before the valid tail"
    );
    assert_eq!(
        supervisor.pending_command(&session, &request),
        Some("prompt")
    );

    assert_eq!(supervisor.poll_bounded(1), vec![valid]);
    assert_eq!(supervisor.pending_command(&session, &request), None);
    assert!(supervisor.poll_bounded(1).is_empty());
}

#[test]
fn bounded_completion_suffix_requires_a_full_drain_before_custody_proof() {
    let mut supervisor = RuntimeSupervisor::new("pi");
    let session = SessionId::new("completion-suffix");
    let diagnostic = event(&session, 3, "truncation diagnostic");
    let exit = exit_event(&session, 3, 0);
    supervisor
        .completions
        .insert(session.clone(), vec![diagnostic.clone(), exit.clone()]);
    supervisor
        .queue_response_custody
        .insert((session.clone(), 3), false);

    assert!(supervisor.poll_bounded(0).is_empty());
    assert_eq!(supervisor.completions[&session].len(), 2);
    assert_eq!(supervisor.poll_bounded(1), vec![diagnostic]);
    assert_eq!(supervisor.completions[&session], vec![exit.clone()]);
    assert!(
        !supervisor.drained(&session, 3),
        "a partial completion prefix is not an exhaustion proof"
    );
    assert!(supervisor.poll_bounded(0).is_empty());
    assert_eq!(supervisor.completions[&session].len(), 1);
    assert_eq!(supervisor.poll_bounded(1), vec![exit]);
    assert!(supervisor.completions.is_empty());
    assert!(supervisor.drained(&session, 3));
    assert!(supervisor.poll_bounded(1).is_empty());
}

#[test]
fn bounded_completions_deliver_each_original_once_in_per_session_order() {
    let mut supervisor = RuntimeSupervisor::new("pi");
    let first = SessionId::new("first");
    let second = SessionId::new("second");
    let first_originals = vec![
        event(&first, 1, "first-diagnostic"),
        exit_event(&first, 1, 0),
    ];
    let second_originals = vec![
        event(&second, 1, "second-diagnostic"),
        exit_event(&second, 1, 9),
        event(&second, 1, "second-after"),
    ];
    supervisor
        .completions
        .insert(first.clone(), first_originals.clone());
    supervisor
        .completions
        .insert(second.clone(), second_originals.clone());

    let mut delivered = Vec::new();
    for _ in 0..8 {
        let batch = supervisor.poll_bounded(1);
        assert!(batch.len() <= 1);
        if batch.is_empty() {
            break;
        }
        delivered.extend(batch);
    }
    assert!(supervisor.completions.is_empty());
    assert_eq!(delivered.len(), 5, "no completion is duplicated or lost");

    let first_delivered: Vec<_> = delivered
        .iter()
        .filter(|event| event.session_id == first)
        .cloned()
        .collect();
    let second_delivered: Vec<_> = delivered
        .iter()
        .filter(|event| event.session_id == second)
        .cloned()
        .collect();
    assert_eq!(first_delivered, first_originals);
    assert_eq!(second_delivered, second_originals);
    for original in first_originals.iter().chain(second_originals.iter()) {
        assert_eq!(
            delivered.iter().filter(|event| *event == original).count(),
            1,
            "every original appears exactly once"
        );
    }
}

#[test]
fn exact_quota_before_empty_receive_does_not_advance_custody_proof() {
    let (mut supervisor, session, commands) = supervisor_with_runtime(1, 4);
    assert!(supervisor.reserve(&session, 1));
    let mut requests = Vec::new();
    for index in 0..3 {
        let request = supervisor
            .send_command(
                &session,
                json!({"type":"prompt","message":format!("old-{index}")}),
            )
            .unwrap();
        commands.recv_timeout(Duration::from_secs(1)).unwrap();
        requests.push(request);
    }
    let removed = supervisor.runtimes.remove(&session).unwrap();
    drop(removed);
    assert!(!supervisor.drained(&session, 1));

    let stale = event(&session, 2, "unprotected-old-generation");
    let responses: Vec<_> = requests
        .iter()
        .map(|request| response_event(&session, 1, request))
        .collect();
    supervisor.event_tx.try_send(stale).unwrap();
    for response in &responses {
        supervisor.event_tx.try_send(response.clone()).unwrap();
    }

    assert!(
        supervisor.poll_bounded(1).is_empty(),
        "an unprotected old-generation record stays rejected"
    );
    assert!(!supervisor.drained(&session, 1));
    for (index, response) in responses.iter().enumerate() {
        assert_eq!(supervisor.poll_bounded(1), vec![response.clone()]);
        assert!(
            !supervisor.drained(&session, 1),
            "exact quota exhaustion at response {index} is not an empty proof"
        );
    }
    for request in &requests {
        assert_eq!(supervisor.pending_command(&session, request), None);
    }
    assert!(supervisor.poll_bounded(1).is_empty());
    assert!(
        supervisor.drained(&session, 1),
        "the next call observes the actually empty queue"
    );

    octarium_agent_protocol::QueueCustody::release(&mut supervisor, &session, 1);
    assert!(!supervisor.drained(&session, 1));
}

#[test]
fn input_quota_exhaustion_retains_live_records_and_pending_completions() {
    let (mut supervisor, session, _commands) = supervisor_with_runtime(1, 2);
    let first = event(&session, 1, "queued-0");
    let second = event(&session, 1, "queued-1");
    let completion = exit_event(&session, 1, 3);
    supervisor.event_tx.try_send(first.clone()).unwrap();
    supervisor.event_tx.try_send(second.clone()).unwrap();
    supervisor
        .completions
        .insert(session.clone(), vec![completion.clone()]);
    let runtime = supervisor.runtimes.get_mut(&session).unwrap();
    runtime
        .worker
        .reaped
        .store(true, std::sync::atomic::Ordering::Release);
    assert!(runtime.worker.finished_without_consuming());
    assert!(runtime.worker.io_finished());

    assert_eq!(supervisor.poll_bounded(1), vec![first]);
    assert!(
        supervisor.runtimes.contains_key(&session),
        "a finished live runtime must not retire before the queue is proven empty"
    );
    assert_eq!(supervisor.completions[&session], vec![completion.clone()]);

    assert_eq!(
        supervisor.poll_bounded(1),
        vec![second],
        "the unexamined live record keeps its generation and is not made stale"
    );
    assert!(supervisor.runtimes.contains_key(&session));
    assert_eq!(supervisor.completions[&session], vec![completion.clone()]);

    assert_eq!(supervisor.poll_bounded(1), vec![completion]);
    assert!(!supervisor.runtimes.contains_key(&session));
    assert!(supervisor.completions.is_empty());
}

#[test]
fn unlimited_poll_keeps_legacy_receive_then_completion_order() {
    let (mut supervisor, session, _commands) = supervisor_with_runtime(1, 2);
    let live = event(&session, 1, "live");
    let diagnostic = event(&session, 1, "completion-diagnostic");
    let exit = exit_event(&session, 1, 0);
    supervisor.event_tx.try_send(live.clone()).unwrap();
    supervisor
        .completions
        .insert(session, vec![diagnostic.clone(), exit.clone()]);
    assert_eq!(supervisor.poll(), vec![live, diagnostic, exit]);
}

#[test]
fn status_reports_stale_only_and_exact_quota_batches_as_not_drained() {
    let (mut supervisor, session, commands) = supervisor_with_runtime(1, 2);
    let request = supervisor
        .send_command(&session, json!({"type":"prompt","message":"status"}))
        .unwrap();
    commands.recv_timeout(Duration::from_secs(1)).unwrap();
    let valid = response_event(&session, 1, &request);
    supervisor
        .event_tx
        .try_send(event(&session, 2, "stale"))
        .unwrap();
    supervisor.event_tx.try_send(valid.clone()).unwrap();

    let (empty, drained) = supervisor.poll_bounded_with_status(1);
    assert!(empty.is_empty());
    assert!(!drained, "a stale-only allowance is not exhaustion proof");
    let (delivered, drained) = supervisor.poll_bounded_with_status(1);
    assert_eq!(delivered, vec![valid.clone()]);
    assert!(
        !drained,
        "an exact-quota call that ends at the queue tail is not proof"
    );
    let (empty, drained) = supervisor.poll_bounded_with_status(1);
    assert!(empty.is_empty());
    assert!(drained, "the next call observes the actually empty queue");
}

#[test]
fn status_zero_is_strict_and_completion_suffix_requires_full_exhaustion() {
    let mut supervisor = RuntimeSupervisor::new("pi");
    let session = SessionId::new("status-completions");
    let diagnostic = event(&session, 3, "diagnostic");
    let exit = exit_event(&session, 3, 0);
    supervisor
        .completions
        .insert(session.clone(), vec![diagnostic.clone(), exit.clone()]);

    let (empty, drained) = supervisor.poll_bounded_with_status(0);
    assert!(empty.is_empty());
    assert!(!drained);
    assert_eq!(supervisor.completions[&session].len(), 2);

    let (prefix, drained) = supervisor.poll_bounded_with_status(1);
    assert_eq!(prefix, vec![diagnostic]);
    assert!(
        !drained,
        "a completion suffix remains even though the receiver was empty"
    );
    let (completion, drained) = supervisor.poll_bounded_with_status(1);
    assert_eq!(completion, vec![exit]);
    assert!(drained, "the full retained completion output was drained");
}

#[test]
fn status_rejects_proof_when_the_final_reap_joins_a_generation() {
    let mut supervisor = RuntimeSupervisor::new("pi");
    let session = SessionId::new("joined-at-final-reap");
    let (mut handle, _commands) = channel_runtime(7, 1);
    handle
        .worker
        .reaped
        .store(true, std::sync::atomic::Ordering::Release);
    handle.worker.report = Some(ExitReport::Exited { code: Some(0) });
    supervisor.runtimes.insert(session.clone(), handle);

    let (events, drained) = supervisor.poll_bounded_with_status(1);
    assert_eq!(
        events.len(),
        1,
        "the newly joined generation's exit delivered"
    );
    assert!(matches!(events[0].kind, RuntimeEventKind::Exited { .. }));
    assert!(
        !drained,
        "a generation joined by the final reap may have queued a record late"
    );
    assert!(supervisor.stopping.is_empty());

    let (events, drained) = supervisor.poll_bounded_with_status(1);
    assert!(events.is_empty());
    assert!(drained, "only a later empty call observes exhaustion");
}
