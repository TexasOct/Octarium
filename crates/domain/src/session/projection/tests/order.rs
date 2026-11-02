use super::{super::*, json};
use crate::session::message::MessageDelta;

fn message(id: &str, text: &str) -> NormalizedMessage {
    let mut message = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Thinking(text.into())],
        json!({"producer":id}),
    );
    message.producer_message_id = Some(id.into());
    message
}

#[test]
fn suspended_completion_keeps_other_active_preview_and_original_positions() {
    let mut state = ConversationState::default();
    state.apply(SessionEvent::MessageStart {
        message: message("a", "first"),
    });
    let a = state
        .streaming
        .as_ref()
        .unwrap()
        .message
        .as_ref()
        .unwrap()
        .block_sequences[&0];
    state.apply(SessionEvent::ToolStart {
        tool_call_id: "tool".into(),
        tool_name: "read".into(),
        args: json!({}),
    });
    let tool = state.activities["tool"].start_sequence.unwrap();
    state.apply(SessionEvent::MessageStart {
        message: message("b", "second"),
    });
    let b = state
        .streaming
        .as_ref()
        .unwrap()
        .message
        .as_ref()
        .unwrap()
        .block_sequences[&0];
    assert!(a < tool && tool < b);
    assert_eq!(state.suspended_streams.len(), 1);
    state.apply(SessionEvent::MessageEnd {
        message: message("a", "final first"),
    });
    assert_eq!(
        state
            .streaming
            .as_ref()
            .unwrap()
            .message
            .as_ref()
            .unwrap()
            .producer_message_id
            .as_deref(),
        Some("b")
    );
    assert!(state.suspended_streams.is_empty());
    let TimelineItem::Message(final_a) = &state.timeline[0] else {
        panic!("message")
    };
    assert_eq!(final_a.block_sequences[&0], a);
    assert_eq!(state.timeline_sequences.len(), state.timeline.len());
    state.apply(SessionEvent::MessageEnd {
        message: message("b", "final second"),
    });
    assert!(state.streaming.is_none());
    let mut observer = ConversationState::default();
    observer.replace_observation(ConversationSnapshot::from(&state));
    observer.apply(SessionEvent::ToolStart {
        tool_call_id: "later".into(),
        tool_name: "read".into(),
        args: json!({}),
    });
    assert!(observer.activities["later"].start_sequence.unwrap() > b);
}

#[test]
fn metadata_only_resume_preserves_sparse_source_but_retirement_prevents_reuse() {
    let mut state = ConversationState::default();
    let mut a = message("a", "");
    a.blocks.clear();
    state.apply(SessionEvent::MessageStart { message: a.clone() });
    state.apply(SessionEvent::MessageUpdate {
        delta: MessageDelta::Thinking {
            index: 7,
            delta: "partial".into(),
        },
    });
    let position = state
        .streaming
        .as_ref()
        .unwrap()
        .message
        .as_ref()
        .unwrap()
        .block_sequences[&7];
    state.apply(SessionEvent::MessageStart {
        message: message("b", "other"),
    });
    state.apply(SessionEvent::MessageStart { message: a.clone() });
    let draft = state.streaming.as_ref().unwrap();
    assert!(matches!(&draft.blocks[&7], ContentBlock::Thinking(text) if text == "partial"));
    assert_eq!(
        draft.message.as_ref().unwrap().block_sequences[&7],
        position
    );
    state.retire_previews();
    assert!(state.streaming.as_ref().unwrap().closed);
    assert_eq!(
        state.streaming.as_ref().unwrap().state,
        Some(ActivityState::Interrupted)
    );
    state.apply(SessionEvent::MessageStart { message: a });
    let current = state.streaming.as_ref().unwrap();
    assert!(!current.closed);
    assert!(current.blocks.is_empty());
    assert!(
        current
            .message
            .as_ref()
            .unwrap()
            .observation_sequence
            .unwrap()
            > position
    );
    assert!(state.suspended_streams.iter().all(|draft| draft.closed));
    assert!(state.suspended_streams.iter().any(|draft| matches!(draft.blocks.get(&7), Some(ContentBlock::Thinking(text)) if text == "partial")));
}

#[test]
fn cold_history_does_not_claim_an_observed_order_but_keeps_live_identity() {
    use super::super::super::history::{EntryMeta, HistoryBatch, SessionEntry, SessionEntryKind};
    let entry = |id: &str| SessionEntry {
        meta: EntryMeta::new(Some(id.into()), None, None, json!({})),
        kind: SessionEntryKind::Message(message(id, id)),
    };
    let batch = |entries| HistoryBatch {
        entries,
        leaf_id: None,
        usage: None,
        hooks: vec![],
        hook_retention: None,
    };
    let mut state = ConversationState::default();
    state.apply_history_batch(batch(vec![entry("saved")]), HistoryApplyMode::Full);
    assert_eq!(state.timeline_sequences, vec![None]);
    state.apply(SessionEvent::MessageStart {
        message: message("live", "live"),
    });
    state.apply(SessionEvent::MessageEnd {
        message: message("live", "live"),
    });
    let TimelineItem::Message(live) = &state.timeline[1] else {
        panic!("live")
    };
    let sequence = live.block_sequences[&0];
    state.apply_history_batch(
        batch(vec![entry("saved"), entry("live")]),
        HistoryApplyMode::Full,
    );
    assert_eq!(state.timeline.len(), 2);
    assert_eq!(state.timeline_sequences.len(), 2);
    let TimelineItem::HistoryMessage(live) = &state.timeline[1] else {
        panic!("saved live")
    };
    assert_eq!(live.block_sequences[&0], sequence);
}
