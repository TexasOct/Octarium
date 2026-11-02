//! Native-shaped raw data never supplies missing normalized projection facts.
use serde_json::json;

use crate::session::{
    conversation::{HistoryApplyMode, TimelineItem},
    event::SessionEvent,
    history::{EntryMeta, HistoryBatch, SessionEntry, SessionEntryKind},
    message::{ContentBlock, HistoryReconciliation, MessageDelta, MessageRole, NormalizedMessage},
    projection::ConversationState,
};

#[test]
fn reconciliation_permission_is_explicit_and_not_a_native_tag_or_role_guess() {
    let live = NormalizedMessage::new(
        MessageRole::Custom("notice".into()),
        vec![ContentBlock::Text("same body".into())],
        json!({"native":"live"}),
    );
    let mut history = NormalizedMessage::new(
        live.role.clone(),
        live.blocks.clone(),
        json!({"type":"custom_message","native":"saved"}),
    );
    let projected = TimelineItem::Message(live.clone());
    assert!(!TimelineItem::HistoryMessage(history.clone()).replaces_live_projection(&projected));
    history.history_reconciliation = HistoryReconciliation::NormalizedContent;
    assert!(TimelineItem::HistoryMessage(history.clone()).replaces_live_projection(&projected));
    history.error_message = Some("different failure".into());
    assert!(!TimelineItem::HistoryMessage(history.clone()).replaces_live_projection(&projected));
    history.error_message = None;
    // The permission remains semantic even if the opaque source uses a wholly
    // unrelated schema. Raw equality itself remains an allowed exact proof.
    history.raw = json!({"envelope":"foreign persisted shape"});
    assert!(TimelineItem::HistoryMessage(history.clone()).replaces_live_projection(&projected));
    history.history_reconciliation = HistoryReconciliation::ExactSource;
    history.raw = live.raw.clone();
    assert!(TimelineItem::HistoryMessage(history).replaces_live_projection(&projected));
}

#[test]
fn generic_history_reconciles_only_adapter_authorized_saved_wrappers() {
    for semantic in [false, true] {
        let mut state = ConversationState::default();
        let live = NormalizedMessage::new(
            MessageRole::Custom("notice".into()),
            vec![ContentBlock::Text("body".into())],
            json!({"live":true}),
        );
        state.apply(SessionEvent::MessageEnd {
            message: live.clone(),
        });
        let mut saved = NormalizedMessage::new(
            live.role.clone(),
            live.blocks.clone(),
            json!({"type":"custom_message","saved":true}),
        );
        if semantic {
            saved.history_reconciliation = HistoryReconciliation::NormalizedContent;
        }
        state.apply_history_batch(
            HistoryBatch {
                entries: vec![SessionEntry {
                    meta: EntryMeta::new(
                        Some("committed".into()),
                        None,
                        None,
                        json!({"opaque":"record"}),
                    ),
                    kind: SessionEntryKind::CustomMessage(saved),
                }],
                leaf_id: Some("committed".into()),
                usage: None,
                hooks: vec![],
                hook_retention: None,
            },
            HistoryApplyMode::Incremental,
        );
        assert_eq!(
            state
                .timeline
                .iter()
                .filter(|row| matches!(row, TimelineItem::Message(_)))
                .count(),
            usize::from(!semantic)
        );
        assert_eq!(
            state
                .timeline
                .iter()
                .filter(|row| matches!(row, TimelineItem::HistoryMessage(_)))
                .count(),
            1
        );
    }
}

#[test]
fn unknown_delta_uses_normalized_slot_and_retains_state_dependent_fallback() {
    let mut state = ConversationState::default();
    let raw = json!({"contentIndex":99,"opaque":"source"});
    state.apply(SessionEvent::MessageUpdate {
        delta: MessageDelta::Unknown {
            index: Some(4),
            raw: raw.clone(),
        },
    });
    assert_eq!(
        state.streaming.as_ref().unwrap().blocks.get(&4),
        Some(&ContentBlock::Unknown(raw.clone()))
    );
    assert!(!state.streaming.as_ref().unwrap().blocks.contains_key(&99));
    state.apply(SessionEvent::MessageUpdate {
        delta: MessageDelta::Unknown {
            index: None,
            raw: raw.clone(),
        },
    });
    assert!(state.streaming.as_ref().unwrap().blocks.contains_key(&5));
    let mut empty = ConversationState::default();
    empty.apply(SessionEvent::MessageUpdate {
        delta: MessageDelta::Unknown { index: None, raw },
    });
    assert!(empty.streaming.as_ref().unwrap().blocks.contains_key(&1));
}

#[test]
fn unknown_delta_slot_exhaustion_retains_both_original_payloads() {
    let mut state = ConversationState::default();
    let first = json!({"first":"retained"});
    let later = json!({"later":"retained"});
    state.apply(SessionEvent::MessageUpdate {
        delta: MessageDelta::Unknown {
            index: Some(usize::MAX),
            raw: first.clone(),
        },
    });
    state.apply(SessionEvent::MessageUpdate {
        delta: MessageDelta::Unknown {
            index: None,
            raw: later.clone(),
        },
    });
    let blocks = &state.streaming.as_ref().unwrap().blocks;
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[&usize::MAX], ContentBlock::Unknown(first));
    assert!(matches!(&state.timeline[0], TimelineItem::Unknown(item) if item.raw == later));
}

#[test]
fn unknown_labels_and_direct_command_identity_come_only_from_adapter_facts() {
    let mut state = ConversationState::default();
    let raw = json!({"type":"misleading-native-tag","id":"wrong-command"});
    state.apply(SessionEvent::Unknown {
        event_type: Some("foreign-kind".into()),
        raw: raw.clone(),
    });
    assert!(
        matches!(&state.timeline[0], TimelineItem::Unknown(item) if item.label == "Unknown event: foreign-kind" && item.raw == raw)
    );
    state.apply(SessionEvent::ExtensionError {
        message: "extension failed".into(),
        event_type: None,
        raw: raw.clone(),
    });
    assert!(
        matches!(&state.timeline[2], TimelineItem::Unknown(item) if item.label == "Unknown event" && item.raw == raw)
    );
    state.apply(SessionEvent::BashUpdate {
        activity_id: "actual-command".into(),
        raw: raw.clone(),
    });
    assert!(state.activities.contains_key("actual-command"));
    assert!(!state.activities.contains_key("wrong-command"));
    assert_eq!(state.activities["actual-command"].latest, Some(raw));
}
