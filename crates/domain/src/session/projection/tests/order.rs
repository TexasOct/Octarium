//! Ordering-authority controls: observation order is not a fabricated TurnId.
use super::{super::*, *};
use crate::session::history::{EntryMeta, HistoryBatch, SessionEntry, SessionEntryKind};

fn message(role: MessageRole, id: &str, text: &str) -> NormalizedMessage {
    let mut message = NormalizedMessage::new(
        role,
        vec![ContentBlock::Text(text.into())],
        json!({"opaque-source": id}),
    );
    message.producer_message_id = Some(id.into());
    message
}

fn entry(id: &str, parent: Option<&str>, mut message: NormalizedMessage) -> SessionEntry {
    message.source_entry_id = Some(id.into());
    SessionEntry {
        meta: EntryMeta::new(Some(id.into()), parent.map(Into::into), None, json!({})),
        kind: SessionEntryKind::Message(message),
    }
}

fn batch(entries: Vec<SessionEntry>) -> HistoryBatch {
    HistoryBatch {
        leaf_id: entries.last().and_then(|entry| entry.meta.id.clone()),
        entries,
        usage: None,
        hooks: vec![],
        hook_retention: None,
    }
}

fn ids(state: &ConversationState) -> Vec<&str> {
    state
        .timeline
        .iter()
        .filter_map(|item| match item {
            TimelineItem::Message(message) | TimelineItem::HistoryMessage(message) => {
                message.producer_message_id.as_deref()
            }
            _ => None,
        })
        .collect()
}

#[test]
fn suffix_without_correspondence_does_not_invent_a_user_reply_relationship() {
    let mut state = ConversationState::default();
    let before = message(MessageRole::Assistant, "before", "same text");
    let after = message(MessageRole::Assistant, "after", "same text");
    let user = message(MessageRole::User, "user", "same text");
    for message in [before.clone(), after.clone()] {
        state.apply(SessionEvent::MessageEnd { message });
    }
    let original_sequences = state.timeline_sequences.clone();
    state.apply_history_batch(
        batch(vec![entry("u", None, user.clone())]),
        HistoryApplyMode::Incremental,
    );
    // This receipt supplies no successor identity/turn association. Equal text,
    // a User role and a later receipt do not authorize moving either live row.
    assert_eq!(ids(&state), ["before", "after", "user"]);
    assert_eq!(&state.timeline_sequences[..2], original_sequences);
    state.apply_history_batch(
        batch(vec![entry("u", None, user.clone())]),
        HistoryApplyMode::Incremental,
    );
    assert_eq!(ids(&state), ["before", "after", "user"]);
    let mut adopted = ConversationState::default();
    adopted.replace_observation((&state).into());
    // Only this ordered history supplies the missing relation. Both unmatched
    // live sides survive; exact raw/source correspondence prevents duplicates.
    adopted.apply_history_batch(
        batch(vec![
            entry("b", None, before),
            entry("u", Some("b"), user),
            entry("a", Some("u"), after),
        ]),
        HistoryApplyMode::Full,
    );
    assert_eq!(ids(&adopted), ["before", "user", "after"]);
    assert_eq!(adopted.timeline.len(), 3);
}

#[test]
fn cold_history_keeps_append_order_without_fabricating_local_sequences() {
    let entries = vec![
        entry("a", None, message(MessageRole::Assistant, "a", "identical")),
        entry("b", Some("a"), message(MessageRole::User, "b", "identical")),
        entry(
            "c",
            Some("b"),
            message(MessageRole::Assistant, "c", "identical"),
        ),
    ];
    for mode in [HistoryApplyMode::Full, HistoryApplyMode::Incremental] {
        let mut state = ConversationState::default();
        state.apply_history_batch(batch(entries.clone()), mode);
        assert_eq!(ids(&state), ["a", "b", "c"]);
        assert_eq!(state.timeline_sequences, [None, None, None]);
        state.apply_history_batch(batch(entries.clone()), HistoryApplyMode::Incremental);
        assert_eq!(ids(&state), ["a", "b", "c"]);
    }
}
