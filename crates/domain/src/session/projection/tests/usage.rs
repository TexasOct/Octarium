use super::*;
use crate::{
    ActivityState, HistoryApplyMode, TimelineItem,
    session::{
        history::{EntryMeta, HistoryBatch, SessionEntry, SessionEntryKind},
        usage::{TokenUsage, UsageObservation, UsageSnapshot},
    },
};

fn usage(sequence: u64, tokens: u64) -> UsageSnapshot {
    UsageSnapshot {
        observation: Some(UsageObservation::new("owned-source".into(), sequence)),
        context_tokens: Some(tokens),
        last: TokenUsage {
            total: tokens,
            ..Default::default()
        },
        total: TokenUsage {
            total: 1000 + tokens,
            ..Default::default()
        },
        raw: json!({"opaque":{"native":"unchanged"}}),
        ..Default::default()
    }
}

#[test]
fn absolute_usage_survives_snapshot_and_rejects_older_history_without_reading_raw() {
    let mut state = ConversationState::default();
    state.apply(SessionEvent::UsageUpdated(usage(2, 28)));
    state.apply(SessionEvent::UsageUpdated(usage(2, 28)));
    assert_eq!(state.usage.as_ref().unwrap().total.total, 1028);
    assert!(state.timeline.is_empty());
    state.apply_history_batch(
        HistoryBatch {
            entries: vec![],
            leaf_id: None,
            usage: None,
            hooks: vec![],
            hook_retention: None,
        },
        HistoryApplyMode::Full,
    );
    assert_eq!(
        state.context_tokens,
        Some(28),
        "absence of a captured usage observation cannot erase newer live usage"
    );
    assert_eq!(state.usage.as_ref().unwrap().total.total, 1028);
    state.apply_history_batch(
        HistoryBatch {
            entries: vec![],
            leaf_id: None,
            usage: Some(usage(1, 9)),
            hooks: vec![],
            hook_retention: None,
        },
        HistoryApplyMode::Full,
    );
    assert_eq!(
        state.context_tokens,
        Some(28),
        "older captured history cannot roll back live observation"
    );
    state.apply(SessionEvent::UsageUpdated(usage(1, 9)));
    assert_eq!(state.context_tokens, Some(28));
    state.apply_history_batch(
        HistoryBatch {
            entries: vec![],
            leaf_id: None,
            usage: Some(usage(3, 4)),
            hooks: vec![],
            hook_retention: None,
        },
        HistoryApplyMode::Incremental,
    );
    assert_eq!(
        state.context_tokens,
        Some(4),
        "newer absolute occupancy may decrease after compaction"
    );
    let mut client = ConversationState::default();
    client.drafts.prompt = "local draft".into();
    client.replace_observation((&state).into());
    assert_eq!(client.usage, state.usage);
    assert_eq!(client.drafts.prompt, "local draft");
    client.reset_history_projection();
    assert!(client.usage.is_none());
    assert!(client.context_tokens.is_none());
}

#[test]
fn canonical_compaction_reconciles_exact_activity_even_without_live_completion() {
    let mut state = ConversationState::default();
    state.apply(SessionEvent::CompactionObserved {
        source_id: "exact".into(),
        state: ActivityState::Running,
        raw: json!({"start":true}),
    });
    state.apply_history_batch(
        HistoryBatch {
            entries: vec![SessionEntry {
                meta: EntryMeta::new(Some("exact".into()), None, None, json!({"completed":true})),
                kind: SessionEntryKind::CompactionMarker,
            }],
            leaf_id: Some("exact".into()),
            usage: None,
            hooks: vec![],
            hook_retention: None,
        },
        HistoryApplyMode::Full,
    );
    assert_eq!(
        state.activities["compaction:exact"].state,
        ActivityState::Succeeded
    );
    assert!(state.activities["compaction:exact"].history_derived);
    assert_eq!(
        state
            .timeline
            .iter()
            .filter(|row| matches!(row, TimelineItem::Compaction(_)))
            .count(),
        1
    );
    state.apply(SessionEvent::CompactionObserved {
        source_id: "exact".into(),
        state: ActivityState::Running,
        raw: json!({"late":true}),
    });
    assert_eq!(
        state.activities["compaction:exact"].state,
        ActivityState::Succeeded
    );
}
