use octarium_domain::session::{
    history::{EntryMeta, SessionEntry, SessionEntryKind},
    message::{ContentBlock, NormalizedMessage},
};

use super::*;

#[test]
fn one_broken_history_store_reports_once_and_preserves_prompt_terminal_evidence() {
    let (mut host, session, _directory) = host("complete");
    let receipt = host
        .send(
            &session,
            prompt("single original prompt", PromptDelivery::Now),
        )
        .unwrap();
    let run = host.run.as_mut().unwrap();
    let mut accepted: Vec<_> = run.queue.drain(..).collect();
    run.history
        .put("history", "broken", &serde_json::json!({"invalid":"entry"}))
        .unwrap();
    for _ in 0..8 {
        let mut message = NormalizedMessage::new(
            MessageRole::Assistant,
            vec![ContentBlock::Text("changed".into())],
            serde_json::Value::Null,
        );
        message.source_entry_id = Some("broken".into());
        let entry = SessionEntry {
            meta: EntryMeta::new(Some("broken".into()), None, None, serde_json::Value::Null),
            kind: SessionEntryKind::Message(message),
        };
        run.retain_history_entry(entry, false);
    }
    assert!(run.history_failed);
    assert_eq!(run.queue.iter().filter(|envelope| matches!(&envelope.kind,
        AgentEvent::Diagnostic(AgentDiagnostic::Advisory { code, .. }) if code == "acp_history_storage")).count(), 1);
    let events = until(&mut host, |host, events| {
        host.run
            .as_ref()
            .is_some_and(|run| run.stream.producers_joined())
            && events.iter().any(|envelope| {
                matches!(
                    &envelope.kind,
                    AgentEvent::Session(SessionEvent::AgentSettled)
                )
            })
    });
    accepted.extend(events);
    let events = accepted;
    assert_eq!(events.iter().filter(|envelope| matches!(&envelope.kind,
        AgentEvent::Diagnostic(AgentDiagnostic::Advisory { code, .. }) if code == "acp_history_storage")).count(), 1);
    assert_eq!(
        events
            .iter()
            .filter(|envelope| matches!(&envelope.kind,
        AgentEvent::Response(response) if response.id.as_deref() == Some(receipt.as_str())))
            .count(),
        1
    );
    assert!(events.iter().any(|envelope| matches!(
        &envelope.kind,
        AgentEvent::Session(SessionEvent::AgentSettled)
    )));
    // Even if the underlying records become readable again, the lost interval
    // cannot be presented as an authoritative, successful partial history.
    let mut repaired = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Text("readable again".into())],
        serde_json::Value::Null,
    );
    repaired.source_entry_id = Some("broken".into());
    host.run
        .as_mut()
        .unwrap()
        .history
        .put_entry(&SessionEntry {
            meta: EntryMeta::new(Some("broken".into()), None, None, serde_json::Value::Null),
            kind: SessionEntryKind::Message(repaired),
        })
        .unwrap();
    assert!(
        host.run
            .as_ref()
            .unwrap()
            .history
            .entries(None)
            .unwrap()
            .is_some()
    );
    for anchor in [HistoryAnchor::Head, HistoryAnchor::After("broken".into())] {
        assert!(matches!(
            host.send(&session, SessionIntent::ReadHistory { anchor }),
            Err(AgentCommandError::Stopping { .. })
        ));
    }
    host.stop(&session, Duration::from_secs(3));
}
