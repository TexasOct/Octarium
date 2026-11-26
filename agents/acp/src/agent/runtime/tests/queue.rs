use std::time::{Duration, Instant};

use octarium_agent_protocol::*;
use octarium_domain::{
    SessionId,
    session::{event::SessionEvent, message::MessageRole, queue::QueuePauseReason},
};

use super::super::SessionHost;

mod bootstrap;
mod storage_failure;

fn host(mode: &str) -> (SessionHost, SessionId, tempfile::TempDir) {
    let directory = tempfile::tempdir().unwrap();
    let config = crate::protocol::AcpAgentConfig::new("python3").args([
        format!("{}/tests/support/agent.py", env!("CARGO_MANIFEST_DIR")),
        mode.into(),
    ]);
    let mut host = SessionHost::new(crate::agent::TEST_PRODUCT, config);
    let session = SessionId::new("fifo-runtime");
    host.start(AgentLaunchRequest::new(session.clone(), directory.path()))
        .unwrap();
    host.run.as_mut().unwrap().drain();
    (host, session, directory)
}
fn prompt(text: &str, delivery: PromptDelivery) -> SessionIntent {
    SessionIntent::Prompt {
        text: text.into(),
        images: vec![],
        delivery,
    }
}
fn until(
    host: &mut SessionHost,
    mut done: impl FnMut(&SessionHost, &[AgentEnvelope]) -> bool,
) -> Vec<AgentEnvelope> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut all = Vec::new();
    loop {
        all.extend(host.poll());
        if done(host, &all) {
            return all;
        }
        assert!(
            Instant::now() < deadline,
            "queue fixture did not reach expected state"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn users(host: &SessionHost) -> usize {
    host.run
        .as_ref()
        .unwrap()
        .history
        .entries(None)
        .unwrap()
        .unwrap()
        .iter()
        .filter(|entry| {
            matches!(
                &entry.kind, octarium_domain::session::history::SessionEntryKind::Message(message)
                    if message.role == MessageRole::User
            )
        })
        .count()
}
fn response<'a>(events: &'a [AgentEnvelope], receipt: &Receipt) -> &'a AgentResponse {
    let matches: Vec<_> = events
        .iter()
        .filter_map(|event| match &event.kind {
            AgentEvent::Response(response)
                if response.id.as_deref() == Some(receipt.0.as_str()) =>
            {
                Some(response.as_ref())
            }
            _ => None,
        })
        .collect();
    assert_eq!(matches.len(), 1, "one original receipt result");
    matches[0]
}

#[test]
fn queued_ack_does_not_start_history_and_gate_hold_release_only_wakes_exact_fifo() {
    let (mut host, session, _directory) = host("complete");
    let first = host
        .send(&session, prompt("same", PromptDelivery::FollowUp))
        .unwrap();
    let second = host
        .send(&session, prompt("same", PromptDelivery::FollowUp))
        .unwrap();
    assert_ne!(first, second);
    assert_eq!(users(&host), 0);
    let events = host.poll();
    assert!(matches!(
        response(&events, &first).payload,
        ResponsePayload::Prompt { queued: true }
    ));
    assert!(matches!(
        response(&events, &second).payload,
        ResponsePayload::Prompt { queued: true }
    ));
    assert!(
        !events
            .iter()
            .any(|event| matches!(event.kind, AgentEvent::PromptDispatched { .. }))
    );
    assert_eq!(users(&host), 0, "default-denied gate cannot dispatch");
    let gate = host.dispatch_gate(&session, 1).unwrap();
    let revision = host.run.as_ref().unwrap().controls.facts().revision;
    gate.set_authority(Some(revision), true);
    let hold = host.hold_dispatch(&session, 1).unwrap();
    host.poll();
    assert_eq!(users(&host), 0);
    drop(hold);
    assert_eq!(users(&host), 0, "Drop must not dispatch inline");
    let events = until(&mut host, |host, _| {
        host.run.as_ref().unwrap().inputs.is_empty() && host.run.as_ref().unwrap().active.is_none()
    });
    let receipts: Vec<_> = events
        .iter()
        .filter_map(|event| match &event.kind {
            AgentEvent::PromptDispatched { receipt } => Some(receipt.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(receipts, [first, second]);
    assert_eq!(
        users(&host),
        2,
        "identical text remains independent occurrences"
    );
    host.stop(&session, Duration::from_secs(3));
}

#[test]
fn cancelled_turn_pauses_and_only_custodied_explicit_resume_dispatches_known_unsent() {
    let (mut host, session, _directory) = host("cancel");
    host.send(&session, prompt("active", PromptDelivery::Now))
        .unwrap();
    let queued = host
        .send(&session, prompt("waiting", PromptDelivery::FollowUp))
        .unwrap();
    let gate = host.dispatch_gate(&session, 1).unwrap();
    gate.set_authority(
        Some(host.run.as_ref().unwrap().controls.facts().revision),
        true,
    );
    host.send(&session, SessionIntent::Abort).unwrap();
    let events = until(&mut host, |host, _| {
        host.run.as_ref().unwrap().active.is_none()
    });
    assert_eq!(
        host.run.as_ref().unwrap().inputs.pause,
        Some(QueuePauseReason::Cancelled)
    );
    assert!(events.iter().any(|event| matches!(event.kind, AgentEvent::QueueStateChanged(state) if state.pause == Some(QueuePauseReason::Cancelled))));
    assert_eq!(users(&host), 1);
    assert!(matches!(
        host.send(&session, SessionIntent::ResumeQueue),
        Err(AgentCommandError::InvalidCommand)
    ));
    let hold = host.hold_dispatch(&session, 1).unwrap();
    assert!(host.reserve(&session, 1));
    let resume = host.send(&session, SessionIntent::ResumeQueue).unwrap();
    let events = host.poll();
    assert!(matches!(
        response(&events, &resume).payload,
        ResponsePayload::Ack
    ));
    assert_eq!(
        users(&host),
        1,
        "resume Ack alone cannot pass the transaction hold"
    );
    drop(hold);
    let events = until(&mut host, |_, events| {
        events.iter().any(|event| matches!(&event.kind, AgentEvent::PromptDispatched { receipt } if receipt == &queued))
    });
    assert_eq!(users(&host), 2);
    assert!(
        events
            .iter()
            .any(|event| matches!(event.kind, AgentEvent::Session(SessionEvent::AgentStart)))
    );
    host.release(&session, 1);
    host.stop(&session, Duration::from_secs(3));
}

#[test]
fn revision_change_rebuild_preserves_original_provenance_and_rejects_later_owner_replay() {
    let (mut host, session, _directory) = host("complete");
    let original = host
        .send(&session, prompt("keep", PromptDelivery::FollowUp))
        .unwrap();
    let old = host.run.as_ref().unwrap().controls.facts().revision;
    let gate = host.dispatch_gate(&session, 1).unwrap();
    gate.set_authority(Some(old), true);
    host.run.as_mut().unwrap().controls.replace(vec![]);
    host.poll();
    assert_eq!(users(&host), 0);
    assert_eq!(
        host.run.as_ref().unwrap().inputs.pause,
        Some(QueuePauseReason::SettingsChanged)
    );
    let hold = host.hold_dispatch(&session, 1).unwrap();
    assert!(host.reserve(&session, 1));
    let clear = host.send(&session, SessionIntent::ClearQueue).unwrap();
    let events = host.poll();
    assert_eq!(response(&events, &clear).cleared().follow_up, ["keep"]);
    assert!(
        host.replay(
            &session,
            1,
            &original,
            prompt("different", PromptDelivery::FollowUp)
        )
        .is_err()
    );
    let replay = host
        .replay(
            &session,
            1,
            &original,
            prompt("keep", PromptDelivery::FollowUp),
        )
        .unwrap();
    assert_ne!(replay, original);
    assert_eq!(
        host.run.as_ref().unwrap().inputs.head().unwrap().revision,
        old
    );
    let new = host.run.as_ref().unwrap().controls.facts().revision;
    assert!(
        host.send(&session, SessionIntent::ResumeQueue).is_err(),
        "old readiness cannot rebind selection"
    );
    gate.set_authority(Some(new), true);
    host.send(&session, SessionIntent::ResumeQueue).unwrap();
    host.poll();
    assert_eq!(users(&host), 0);
    let final_clear = host.send(&session, SessionIntent::ClearQueue).unwrap();
    assert!(response(&host.poll(), &final_clear).success);
    drop(hold);
    host.release(&session, 1);
    let later_hold = host.hold_dispatch(&session, 1).unwrap();
    assert!(host.reserve(&session, 1));
    assert!(
        host.replay(
            &session,
            1,
            &replay,
            prompt("keep", PromptDelivery::FollowUp)
        )
        .is_err(),
        "settled clear provenance cannot resurrect under a later owner"
    );
    assert_eq!(users(&host), 0);
    drop(later_hold);
    host.release(&session, 1);
    host.stop(&session, Duration::from_secs(3));
}

#[test]
fn output_pressure_drain_dispatches_an_authorized_head_without_an_unrelated_wake() {
    let (mut host, session, _directory) = host("complete");
    let queued = host
        .send(&session, prompt("after pressure", PromptDelivery::FollowUp))
        .unwrap();
    let revision = host.run.as_ref().unwrap().controls.facts().revision;
    host.dispatch_gate(&session, 1)
        .unwrap()
        .set_authority(Some(revision), true);
    let run = host.run.as_mut().unwrap();
    while run.queue.len() < super::super::CAPACITY {
        run.emit(AgentEvent::ForeignSession);
    }
    for _ in 0..32 {
        assert!(matches!(
            host.send(&session, SessionIntent::ReadSelection),
            Err(AgentCommandError::Backpressure { .. })
        ));
        assert_eq!(
            host.run.as_ref().unwrap().queue.len(),
            super::super::CAPACITY
        );
    }
    let events = host.poll();
    assert!(events.iter().any(|event| matches!(&event.kind, AgentEvent::PromptDispatched { receipt } if receipt == &queued)));
    assert_eq!(
        users(&host),
        1,
        "the pressure-draining poll must progress without a new peer event"
    );
    host.stop(&session, Duration::from_secs(3));
}

#[test]
fn notification_and_turn_completion_share_a_batch_without_rebinding_queued_settings() {
    for (mode, changes) in [
        ("fifo-same-settings", false),
        ("fifo-changed-settings", true),
    ] {
        let (mut host, session, _directory) = host(mode);
        host.send(&session, prompt("active", PromptDelivery::Now))
            .unwrap();
        let queued = host
            .send(&session, prompt("follow up", PromptDelivery::FollowUp))
            .unwrap();
        let revision = host.run.as_ref().unwrap().controls.facts().revision;
        host.dispatch_gate(&session, 1)
            .unwrap()
            .set_authority(Some(revision), true);
        let setter = host
            .send(
                &session,
                SessionIntent::SetModel {
                    model: ModelIdentity::new(crate::agent::KEY, "model-a"),
                },
            )
            .unwrap();
        // Import no source events while ordinary output is saturated. Repeated
        // refused reads cannot accumulate an unbounded second output queue.
        let run = host.run.as_mut().unwrap();
        while run.queue.len() < super::super::CAPACITY {
            run.emit(AgentEvent::ForeignSession);
        }
        for _ in 0..8 {
            assert!(host.send(&session, SessionIntent::ReadSelection).is_err());
            assert_eq!(
                host.run.as_ref().unwrap().queue.len(),
                super::super::CAPACITY
            );
        }
        let events = until(&mut host, |host, events| {
            let run = host.run.as_ref().unwrap();
            events.iter().any(|event| matches!(&event.kind, AgentEvent::Response(reply) if reply.id.as_deref() == Some(&setter.0)))
                && run.active.is_none() && (changes || run.inputs.is_empty())
        });
        assert_eq!(
            host.run.as_ref().unwrap().controls.facts().revision != revision,
            changes
        );
        assert!(response(&events, &setter).success);
        let dispatched = events.iter().any(|event| matches!(&event.kind, AgentEvent::PromptDispatched { receipt } if receipt == &queued));
        assert_eq!(dispatched, !changes);
        assert_eq!(users(&host), if changes { 1 } else { 2 });
        if changes {
            assert_eq!(
                host.run.as_ref().unwrap().inputs.pause,
                Some(QueuePauseReason::SettingsChanged)
            );
            assert_eq!(
                host.run.as_ref().unwrap().inputs.head().unwrap().revision,
                revision
            );
        }
        host.stop(&session, Duration::from_secs(3));
    }
}

#[test]
fn capacity_refuses_new_payload_and_joined_custody_waits_for_semantic_poll_boundary() {
    let (mut host, session, _directory) = host("complete");
    for index in 0..super::super::super::queue::INPUTS {
        host.send(
            &session,
            prompt(&format!("queued-{index}"), PromptDelivery::FollowUp),
        )
        .unwrap();
    }
    assert!(matches!(
        host.send(&session, prompt("not accepted", PromptDelivery::FollowUp)),
        Err(AgentCommandError::Backpressure { .. })
    ));
    assert_eq!(host.run.as_ref().unwrap().inputs.captions().len(), 16);
    assert_eq!(users(&host), 0);
    assert!(host.reserve(&session, 1));
    assert!(!host.drained(&session, 1));
    host.stop(&session, Duration::from_secs(3));
    assert!(
        !host.drained(&session, 1),
        "join without terminal semantic drain is not proof"
    );
    until(&mut host, |host, _| {
        host.run.as_ref().unwrap().drained_after_join
    });
    assert!(host.drained(&session, 1));
    assert!(!host.drained(&session, 2));
    host.release(&session, 1);
    assert!(!host.drained(&session, 1));
}
