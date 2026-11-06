//! Imported source authority is finite and never expands to new history.
use octarium_domain::session::{
    history::{EntryMeta, SessionEntry, SessionEntryKind},
    message::{ContentBlock, NormalizedMessage},
};

use super::*;

fn entry(id: &str, text: &str) -> SessionEntry {
    let mut message = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Text(text.into())],
        serde_json::Value::Null,
    );
    message.source_entry_id = Some(id.into());
    message.producer_message_id = Some(id.into());
    SessionEntry {
        meta: EntryMeta::new(Some(id.into()), None, None, serde_json::Value::Null),
        kind: SessionEntryKind::Message(message),
    }
}

#[test]
fn loaded_continuation_authority_closes_on_first_read_or_accepted_input() {
    for closing in [
        SessionIntent::ReadHistory {
            anchor: HistoryAnchor::Head,
        },
        prompt("accepted now", PromptDelivery::Now),
        prompt("accepted queued", PromptDelivery::FollowUp),
    ] {
        let (mut host, session, _directory) = host("complete");
        let seed = entry("seed", "loaded");
        let run = host.run.as_mut().unwrap();
        run.history = crate::storage::Store::default();
        run.history.put_entry(&seed).unwrap();
        run.history_leaf = seed.meta.id.clone();
        run.bootstrap_history = Some(["seed".to_owned()].into_iter().collect());
        run.queue.clear();

        let changed = entry("seed", "loaded continuation");
        run.retain_history_entry(changed.clone(), true);
        assert!(matches!(&run.queue.pop_front().unwrap().kind,
            AgentEvent::HistoryBootstrapEntryUpdated(update) if **update == changed));
        run.retain_history_entry(changed, true);
        assert!(
            run.queue.is_empty(),
            "identical snapshots are not new facts"
        );
        let ordinary = entry("seed", "ordinary source edit");
        run.retain_history_entry(ordinary.clone(), false);
        assert!(matches!(&run.queue.pop_front().unwrap().kind,
            AgentEvent::HistoryEntryUpdated(update) if **update == ordinary));
        let late = entry("late", "not part of load");
        run.retain_history_entry(late.clone(), true);
        assert!(matches!(&run.queue.pop_front().unwrap().kind,
            AgentEvent::Session(SessionEvent::EntryAppended { entry }) if entry == &late));
        let late = entry("late", "later imported evidence");
        run.retain_history_entry(late.clone(), true);
        assert!(matches!(&run.queue.pop_front().unwrap().kind,
            AgentEvent::HistoryEntryUpdated(update) if **update == late));

        assert!(
            host.send(
                &session,
                SessionIntent::ReadHistory {
                    anchor: HistoryAnchor::After("missing".into()),
                }
            )
            .is_err()
        );
        for delivery in [PromptDelivery::Now, PromptDelivery::FollowUp] {
            assert!(host.send(&session, prompt(" ", delivery)).is_err());
        }
        let run = host.run.as_mut().unwrap();
        assert_eq!(run.bootstrap_history.as_ref().unwrap().len(), 1);
        let before_close = entry("seed", "still owns loaded continuation");
        run.retain_history_entry(before_close.clone(), true);
        assert!(matches!(&run.queue.pop_front().unwrap().kind,
            AgentEvent::HistoryBootstrapEntryUpdated(update) if **update == before_close));

        let queued = matches!(
            closing,
            SessionIntent::Prompt {
                delivery: PromptDelivery::FollowUp,
                ..
            }
        );
        let read = matches!(closing, SessionIntent::ReadHistory { .. });
        let receipt = host.send(&session, closing).unwrap();
        let run = host.run.as_mut().unwrap();
        assert!(run.bootstrap_history.is_none());
        let responses: Vec<_> = run
            .queue
            .iter()
            .filter_map(|event| match &event.kind {
                AgentEvent::Response(response)
                    if response.id.as_deref() == Some(receipt.0.as_str()) =>
                {
                    Some(response)
                }
                _ => None,
            })
            .collect();
        assert_eq!(responses.len(), 1);
        assert!(responses[0].success);
        if read {
            assert!(matches!(&responses[0].payload,
                ResponsePayload::History(Some(batch)) if batch.entries == run.history.entries(None).unwrap().unwrap()));
        } else {
            assert!(
                matches!(responses[0].payload, ResponsePayload::Prompt { queued: actual } if actual == queued)
            );
        }
        if queued {
            assert!(!run.inputs.is_empty());
            assert!(
                run.active.is_none(),
                "queue acceptance closes authority before dispatch"
            );
        }
        run.queue.clear();
        for text in ["after close", "second change after close"] {
            let changed = entry("seed", text);
            run.retain_history_entry(changed.clone(), true);
            assert!(matches!(&run.queue.pop_front().unwrap().kind,
                AgentEvent::HistoryEntryUpdated(update) if **update == changed));
            run.retain_history_entry(changed, true);
            assert!(run.queue.is_empty());
            assert!(
                run.bootstrap_history.is_none(),
                "authority can never reopen"
            );
        }
        host.stop(&session, Duration::from_secs(3));
    }
}
