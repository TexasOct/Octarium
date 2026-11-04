use minipi_domain::session::{
    history::{EntryMeta, SessionEntry, SessionEntryKind},
    message::{ContentBlock, MessageRole, NormalizedMessage},
};

use super::{HISTORY_BYTES, retained_entry_bytes};

mod queue;
mod usage;

#[test]
fn abort_uses_reserved_completion_even_when_the_runtime_output_queue_is_full() {
    use minipi_agent_protocol::*;
    let directory = tempfile::tempdir().unwrap();
    let config = crate::protocol::AcpAgentConfig::new("python3").args([
        format!("{}/tests/support/agent.py", env!("CARGO_MANIFEST_DIR")),
        "cancel".into(),
    ]);
    let mut host = super::SessionHost::new(config);
    let session = minipi_domain::SessionId::new("saturated-runtime");
    host.start(AgentLaunchRequest::new(session.clone(), directory.path()))
        .unwrap();
    host.send(
        &session,
        SessionIntent::Prompt {
            text: "wait for cancellation".into(),
            images: vec![],
            delivery: PromptDelivery::Now,
        },
    )
    .unwrap();
    let run = host.run.as_mut().unwrap();
    while run.queue.len() < super::CAPACITY {
        run.emit(AgentEvent::ForeignSession);
    }
    assert!(matches!(
        host.send(&session, SessionIntent::ReadSelection),
        Err(AgentCommandError::Backpressure { .. })
    ));
    let abort = host.send(&session, SessionIntent::Abort).unwrap();
    let events = host.poll();
    assert_eq!(events.iter().filter(|event| matches!(&event.kind, AgentEvent::Response(response) if response.id.as_deref() == Some(abort.0.as_str()))).count(), 1);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let already_settled = events.iter().any(|event| {
        matches!(
            &event.kind,
            AgentEvent::Session(minipi_domain::session::event::SessionEvent::AgentSettled)
        )
    });
    if !already_settled {
        loop {
            if host.poll().iter().any(|event| {
                matches!(
                    &event.kind,
                    AgentEvent::Session(minipi_domain::session::event::SessionEvent::AgentSettled)
                )
            }) {
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    host.stop(&session, std::time::Duration::from_secs(3));
}

#[test]
fn stopped_leaf_reclaims_heavy_state_only_after_terminal_drain_custody_and_holds() {
    use std::time::{Duration, Instant};

    use minipi_agent_protocol::*;
    let directory = tempfile::tempdir().unwrap();
    let config = crate::protocol::AcpAgentConfig::new("python3").args([
        format!("{}/tests/support/agent.py", env!("CARGO_MANIFEST_DIR")),
        "complete".into(),
    ]);
    let mut host = super::SessionHost::new(config);
    let session = minipi_domain::SessionId::new("retired-leaf");
    host.start(AgentLaunchRequest::new(session.clone(), directory.path()))
        .unwrap();
    let hold = host.hold_dispatch(&session, 1).unwrap();
    assert!(host.reserve(&session, 1));
    let receipt = host.send(&session, SessionIntent::ReadSelection).unwrap();
    assert!(host.stop(&session, Duration::from_secs(3)).is_terminal());
    assert!(host.run.is_some(), "stop is not semantic output drain");
    let mut events = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(3);
    while !host.drained(&session, 1) {
        events.extend(host.poll());
        assert!(Instant::now() < deadline);
    }
    assert!(events.iter().any(|event| matches!(&event.kind,
        AgentEvent::Response(response) if response.id.as_deref() == Some(&receipt.0))));
    assert!(
        host.run.is_some(),
        "response custody retains the joined leaf"
    );
    host.release(&minipi_domain::SessionId::new("foreign"), 1);
    host.release(&session, 2);
    assert!(
        host.run.is_some(),
        "foreign releases cannot retire the leaf"
    );
    host.release(&session, 1);
    assert!(
        host.run.is_some(),
        "the outstanding dispatch hold still owns state"
    );
    drop(hold);
    assert!(host.poll().is_empty());
    assert!(host.run.is_none(), "drained heavy buffers are reclaimed");
    assert!(host.retired.is_some());
    assert!(matches!(host.status(&session), AgentStatus::NotRunning));
    assert!(
        matches!(host.stop(&session, Duration::ZERO), AgentStopOutcome::Forced {
        session_id, generation: 1, ..
    } if session_id == session)
    );
    assert!(!host.reserve(&session, 1));
    assert!(
        !host.drained(&session, 1),
        "a tombstone invents no custody proof"
    );
    assert!(matches!(
        host.start(AgentLaunchRequest::new(session, directory.path())),
        Err(AgentStartError::InvalidResume { .. })
    ));
}

#[test]
fn retained_history_counts_normalized_assistant_content_even_without_raw_body() {
    let entry = |size| SessionEntry {
        meta: EntryMeta::new(None, None, None, serde_json::Value::Null),
        kind: SessionEntryKind::Message(NormalizedMessage::new(
            MessageRole::Assistant,
            vec![ContentBlock::Text("x".repeat(size))],
            serde_json::Value::Null,
        )),
    };
    assert!(retained_entry_bytes(&entry(4096)) >= 4096);
    assert_eq!(
        retained_entry_bytes(&entry(HISTORY_BYTES + 1)),
        HISTORY_BYTES + 1
    );
}
