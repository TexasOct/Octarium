use std::time::Instant;

use octarium_domain::session::{
    conversation::{HistoryApplyMode, TimelineItem},
    projection::*,
};
use octarium_pi::{
    history::entry::decode_history_batch,
    protocol::{PiEvent, normalize_message},
};
use serde_json::json;

#[test]
fn measured_work_boundaries_survive_full_incremental_and_repeated_history_replay() {
    use std::time::Duration;
    let mut state = ConversationState::default();
    let start = Instant::now();
    let first = json!({"role":"assistant","content":"first response","timestamp":1});
    let second = json!({"role":"assistant","content":"second response","timestamp":2});
    state.start_work(start);
    state.apply(PiEvent::MessageEnd {
        message: normalize_message(first.clone()),
    });
    state.finish_work(start + Duration::from_secs(1742));
    state.start_work(start + Duration::from_secs(1800));
    state.apply(PiEvent::MessageEnd {
        message: normalize_message(second.clone()),
    });
    state.finish_work(start + Duration::from_secs(1805));
    for mode in [
        HistoryApplyMode::Full,
        HistoryApplyMode::Incremental,
        HistoryApplyMode::Full,
    ] {
        state.apply_history_batch(
            decode_history_batch(json!({"leafId":"two", "entries":[
                {"type":"message","id":"one","message":first},
                {"type":"message","id":"two","message":second}
            ]})),
            mode,
        );
        assert_eq!(state.timeline.len(), 4);
        assert!(matches!(state.timeline[0], TimelineItem::HistoryMessage(_)));
        assert_eq!(
            state.timeline[1],
            TimelineItem::WorkDuration(Duration::from_secs(1742))
        );
        assert!(matches!(state.timeline[2], TimelineItem::HistoryMessage(_)));
        assert_eq!(
            state.timeline[3],
            TimelineItem::WorkDuration(Duration::from_secs(5))
        );
    }
}

#[test]
fn saved_history_does_not_fabricate_work_time_or_restart_an_active_clock() {
    let mut state = ConversationState::default();
    let start = Instant::now();
    state.start_work(start);
    state.apply_history_batch(decode_history_batch(json!({"entries":[
        {"type":"message","id":"one","timestamp":"2025-01-01T00:00:00Z","message":{"role":"assistant","content":"old response"}}
    ]})), HistoryApplyMode::Full);
    assert_eq!(state.work_started_at, Some(start));
    assert_eq!(state.timeline.len(), 1);
    assert!(matches!(state.timeline[0], TimelineItem::HistoryMessage(_)));
}

#[test]
fn idle_state_requires_no_active_or_queued_work() {
    let mut state = ConversationState::default();
    assert!(state.is_idle());

    state.apply(PiEvent::ToolStart {
        tool_call_id: "call-1".into(),
        tool_name: "bash".into(),
        args: json!({"command":"pwd"}),
    });
    assert!(!state.is_idle());

    state.apply(PiEvent::ToolEnd {
        tool_call_id: "call-1".into(),
        tool_name: "bash".into(),
        result: json!({"content":"done"}),
        is_error: false,
        execution_duration: None,
    });
    assert!(state.is_idle());

    state.apply(PiEvent::QueueUpdate {
        steering: vec!["next".into()],
        follow_up: Vec::new(),
    });
    assert!(!state.is_idle());
}

#[test]
fn queued_messages_block_archive_even_when_runtime_state_is_idle() {
    let mut state = ConversationState::default();
    state.apply(PiEvent::QueueUpdate {
        steering: vec!["queued".into()],
        follow_up: Vec::new(),
    });
    assert!(state.blocks_archive());
}
