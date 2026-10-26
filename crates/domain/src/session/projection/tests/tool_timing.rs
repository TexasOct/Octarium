use super::{super::*, json};
use crate::session::activity::{ActivityTiming, ObservedToolTiming};

fn history(name: Option<&str>) -> HistoryBatch {
    let mut message = NormalizedMessage::new(MessageRole::ToolResult, vec![], json!({}));
    message.tool_call_id = Some("call".into());
    message.tool_name = name.map(str::to_owned);
    HistoryBatch {
        entries: vec![SessionEntry {
            meta: EntryMeta {
                id: Some("result".into()),
                parent_id: None,
                timestamp: None,
                raw: json!({}),
            },
            kind: SessionEntryKind::Message(message),
        }],
        leaf_id: Some("result".into()),
    }
}

#[test]
fn tool_timing_full_and_incremental_history_keep_local_completed_observation() {
    for mode in [HistoryApplyMode::Full, HistoryApplyMode::Incremental] {
        let mut conversation = ConversationState::default();
        let observed = ObservedToolTiming {
            tool_name: "bash".into(),
            timing: ActivityTiming::Completed {
                elapsed: Duration::from_secs(7),
            },
        };
        conversation
            .tool_timings
            .insert("call".into(), observed.clone());
        conversation.apply_history_batch(history(Some("bash")), mode);
        conversation.apply_history_batch(history(Some("bash")), HistoryApplyMode::Full);
        assert_eq!(conversation.tool_timings["call"], observed);
        assert_eq!(
            ConversationSnapshot::from(&conversation).tool_timings["call"],
            observed
        );
    }
}

#[test]
fn tool_timing_history_alone_is_unknown_and_mismatched_identity_omits_local_value() {
    for name in [Some("other"), None] {
        let mut conversation = ConversationState::default();
        conversation.apply_history_batch(history(Some("bash")), HistoryApplyMode::Full);
        assert!(conversation.tool_timings.is_empty());
        conversation.tool_timings.insert(
            "call".into(),
            ObservedToolTiming {
                tool_name: "bash".into(),
                timing: ActivityTiming::Completed {
                    elapsed: Duration::from_secs(7),
                },
            },
        );
        conversation.apply_history_batch(history(name), HistoryApplyMode::Full);
        assert!(conversation.tool_timings.is_empty());
    }
}

#[test]
fn tool_timing_history_terminal_without_live_end_omits_running_clock() {
    let mut conversation = ConversationState::default();
    conversation.tool_timings.insert(
        "call".into(),
        ObservedToolTiming {
            tool_name: "bash".into(),
            timing: ActivityTiming::Running {
                started_at: Instant::now(),
            },
        },
    );
    conversation.apply_history_batch(history(Some("bash")), HistoryApplyMode::Full);
    assert!(conversation.tool_timings.is_empty());
}
