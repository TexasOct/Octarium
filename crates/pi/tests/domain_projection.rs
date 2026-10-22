use minipi_domain::session::activity::{ActivityKind, ActivityState};
use minipi_domain::session::conversation::{
    ConversationPhase, DiagnosticOrigin, HistoryApplyMode, HistoryEffect, TimelineItem,
    TimelineSource,
};
use minipi_domain::session::message::{ContentBlock, MessageRole, NormalizedMessage};
use minipi_domain::session::message::{ExtensionNotificationLevel, ExtensionRequest};
use minipi_domain::session::projection::*;
use minipi_pi::history::entry::decode_history_batch;
use minipi_pi::protocol::{DecodedRecord, MessageDelta, PiEvent, decode_record, normalize_message};
use serde_json::Value;
use serde_json::json;
use std::time::Instant;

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
fn extension_notifications_project_to_typed_rows_not_diagnostics() {
    let mut state = ConversationState::default();
    let cases = [
        (None, ExtensionNotificationLevel::Info),
        (Some("info"), ExtensionNotificationLevel::Info),
        (Some("warning"), ExtensionNotificationLevel::Warning),
        (Some("error"), ExtensionNotificationLevel::Error),
        (
            Some("NeW-LeVeL"),
            ExtensionNotificationLevel::Unknown("NeW-LeVeL".into()),
        ),
    ];
    for (notify_type, level) in cases {
        let mut raw = json!({
            "type":"extension_ui_request",
            "method":"notify",
            "message":"unchanged text"
        });
        if let Some(value) = notify_type {
            raw["notifyType"] = json!(value);
        }
        let DecodedRecord::Event(event) = decode_record(raw) else {
            panic!("notification did not decode as a Pi event");
        };
        state.apply(*event);
        assert_eq!(
            state.timeline.last(),
            Some(&TimelineItem::Notification {
                message: "unchanged text".into(),
                level,
            })
        );
    }
    assert!(
        state
            .timeline
            .iter()
            .all(|item| matches!(item, TimelineItem::Notification { .. }))
    );
    state.apply(PiEvent::Diagnostic {
        message: "real failure".into(),
        origin: DiagnosticOrigin::Unspecified,
    });
    assert_eq!(
        state.timeline.last(),
        Some(&TimelineItem::Diagnostic {
            message: "real failure".into(),
            origin: DiagnosticOrigin::Unspecified,
        })
    );
}

#[test]
fn reducer_assembles_content_by_index_and_accepts_authoritative_end() {
    let mut state = ConversationState::default();
    state.apply(PiEvent::MessageStart {
        message: NormalizedMessage::new(MessageRole::Assistant, Vec::new(), json!({})),
    });
    state.apply(PiEvent::MessageUpdate {
        delta: MessageDelta::Text {
            index: 0,
            delta: "Hel".into(),
        },
    });
    state.apply(PiEvent::MessageUpdate {
        delta: MessageDelta::Thinking {
            index: 1,
            delta: "plan".into(),
        },
    });
    state.apply(PiEvent::MessageUpdate {
        delta: MessageDelta::Text {
            index: 0,
            delta: "lo".into(),
        },
    });
    assert_eq!(
        state.streaming.as_ref().unwrap().blocks.get(&0),
        Some(&ContentBlock::Text("Hello".into()))
    );

    state.apply(PiEvent::MessageEnd {
        message: NormalizedMessage::new(
            MessageRole::Assistant,
            vec![ContentBlock::Text("Hello!".into())],
            json!({"role":"assistant"}),
        ),
    });
    assert!(state.streaming.is_none());
    assert_eq!(state.timeline.len(), 1);
}

#[test]
fn tool_progress_replaces_cumulative_payload_and_correlates_by_id() {
    let mut state = ConversationState::default();
    state.apply(PiEvent::ToolStart {
        tool_call_id: "call-1".into(),
        tool_name: "bash".into(),
        args: json!({"command":"ls"}),
    });
    state.apply(PiEvent::ToolUpdate {
        tool_call_id: "call-1".into(),
        tool_name: "bash".into(),
        partial_result: json!({"content":"second cumulative value"}),
    });
    assert_eq!(
        state.activities["call-1"].latest,
        Some(json!({"content":"second cumulative value"}))
    );

    let mut result = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text("done".into())],
        json!({"role":"toolResult", "toolCallId":"call-1"}),
    );
    result.tool_call_id = Some("call-1".into());
    state.apply(PiEvent::MessageEnd { message: result });
    assert_eq!(state.activities["call-1"].state, ActivityState::Succeeded);
}

#[test]
fn block_end_replaces_the_assembled_delta() {
    let mut state = ConversationState::default();
    state.apply(PiEvent::MessageUpdate {
        delta: MessageDelta::Text {
            index: 0,
            delta: "partial".into(),
        },
    });
    state.apply(PiEvent::MessageUpdate {
        delta: MessageDelta::TextEnd {
            index: 0,
            content: "authoritative".into(),
        },
    });
    assert_eq!(
        state.streaming.unwrap().blocks.get(&0),
        Some(&ContentBlock::Text("authoritative".into()))
    );
}

#[test]
fn compaction_end_distinguishes_retry_abort_and_success() {
    let mut state = ConversationState::default();
    state.apply(PiEvent::CompactionStart { raw: json!({}) });
    state.apply(PiEvent::CompactionEnd {
        result: None,
        aborted: false,
        will_retry: true,
        error_message: Some("retry".into()),
        raw: json!({}),
    });
    assert_eq!(state.phase, ConversationPhase::Retrying);
    assert_eq!(state.activities["compaction"].state, ActivityState::Queued);

    state.apply(PiEvent::CompactionEnd {
        result: None,
        aborted: true,
        will_retry: false,
        error_message: None,
        raw: json!({}),
    });
    assert_eq!(
        state.activities["compaction"].state,
        ActivityState::Cancelled
    );

    state.apply(PiEvent::CompactionEnd {
        result: Some(json!({"summary":"done"})),
        aborted: false,
        will_retry: false,
        error_message: None,
        raw: json!({}),
    });
    assert_eq!(
        state.activities["compaction"].state,
        ActivityState::Succeeded
    );
}

#[test]
fn fire_and_forget_extension_updates_do_not_wait_or_block_archive() {
    let mut state = ConversationState::default();
    state.apply(PiEvent::ExtensionStatus {
        key: "build".into(),
        text: Some("working".into()),
        raw: json!({}),
    });
    state.apply(PiEvent::ExtensionEditorText {
        text: "draft".into(),
        raw: json!({}),
    });
    assert_eq!(state.phase, ConversationPhase::Settled);
    assert!(state.pending_extension_request.is_none());
    assert!(!state.blocks_archive());
    assert_eq!(state.extension_statuses["build"], "working");
    assert_eq!(state.drafts.prompt, "draft");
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
    });
    assert!(state.is_idle());

    state.apply(PiEvent::QueueUpdate {
        steering: vec!["next".into()],
        follow_up: Vec::new(),
    });
    assert!(!state.is_idle());
}

#[test]
fn dialog_timeout_expires_without_sending_a_late_response() {
    let mut state = ConversationState::default();
    state.apply(PiEvent::ExtensionRequest(ExtensionRequest {
        id: "request-1".into(),
        method: minipi_pi::protocol::ExtensionMethod::Confirm,
        title: Some("Continue?".into()),
        message: None,
        options: Vec::new(),
        placeholder: None,
        prefill: None,
        timeout_ms: Some(0),
        raw: json!({}),
    }));
    assert!(state.blocks_archive());
    assert!(state.expire_extension_request(Instant::now()));
    assert!(state.pending_extension_request.is_none());
    assert!(!state.blocks_archive());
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

#[test]
fn rpc_get_entries_fixture_replays_identically_from_full_or_cursor_batches() {
    let response: Value = serde_json::from_str(include_str!("fixtures/pi_get_entries.json"))
        .expect("valid get_entries response fixture");
    assert_eq!(response["command"], "get_entries");
    assert_eq!(response["success"], true);
    let data = response["data"].clone();
    let entries = data["entries"].as_array().expect("entries array");
    let batch = decode_history_batch(data.clone());
    let mut full = ConversationState::default();
    assert_eq!(
        full.apply_history_batch(batch, HistoryApplyMode::Full),
        vec![HistoryEffect::SessionName(Some("Check session".into()))]
    );

    let mut incremental = ConversationState::default();
    for chunk in entries.chunks(5) {
        let leaf = chunk.last().unwrap()["id"].clone();
        incremental.apply_history_batch(
            decode_history_batch(json!({"entries": chunk, "leafId": leaf})),
            HistoryApplyMode::Incremental,
        );
    }
    // A repeated cursor page must not add messages, markers, or activities.
    incremental.apply_history_batch(
        decode_history_batch(json!({"entries": &entries[15..], "leafId": "user-after"})),
        HistoryApplyMode::Incremental,
    );

    assert_eq!(incremental.timeline, full.timeline);
    assert_eq!(incremental.activities, full.activities);
    assert_eq!(incremental.history_entries, full.history_entries);
    assert_eq!(
        incremental.hidden_history_entries,
        full.hidden_history_entries
    );
    assert_eq!(full.last_entry_id.as_deref(), Some("user-after"));
    assert_eq!(full.leaf_id.as_deref(), Some("user-after"));
    assert_eq!(full.history_entries.len(), entries.len());
    assert_eq!(
        full.history_entries[0].id.as_deref(),
        Some("system-initial")
    );
    assert_eq!(
        full.history_entries[1].parent_id.as_deref(),
        Some("system-initial")
    );
    assert_eq!(
        full.history_entries[1].timestamp.as_deref(),
        Some("2025-01-01T00:00:01.000Z")
    );
    assert_eq!(full.current_provider.as_deref(), Some("anthropic"));
    assert_eq!(full.current_model.as_deref(), Some("claude-sonnet-4-5"));
    assert_eq!(full.current_thinking_level.as_deref(), Some("high"));
    assert_eq!(full.activities.len(), 3);
    assert_eq!(
        full.activities["background-task:task-42"].state,
        ActivityState::Succeeded
    );
    assert_eq!(
        full.activities["subagent:agent-a"].state,
        ActivityState::Succeeded
    );
    assert_eq!(
        full.activities["subagent:agent-b"].state,
        ActivityState::Failed
    );
    assert_eq!(
        full.activities["background-task:task-42"]
            .source_tool_call_id
            .as_deref(),
        Some("call-bg")
    );
    assert_eq!(
        full.activities["subagent:agent-a"]
            .source_tool_call_id
            .as_deref(),
        Some("call-agent")
    );
    assert!(full.timeline.iter().all(|item| match item {
        TimelineItem::HistoryMessage(message) => !message.plain_text().contains("Private"),
        TimelineItem::Unknown(item) => item.label == "Unknown Pi entry: future_entry",
        _ => true,
    }));
    assert_eq!(
        full.timeline
            .iter()
            .filter(|item| matches!(item, TimelineItem::Unknown(_)))
            .count(),
        1
    );
    assert_eq!(
        full.timeline
            .iter()
            .filter(|item| matches!(item, TimelineItem::Marker(_)))
            .count(),
        5
    );
    assert!(matches!(
        full.timeline.last(),
        Some(TimelineItem::HistoryMessage(message)) if message.plain_text() == "Thanks"
    ));
    assert_eq!(
        full.timeline
            .iter()
            .filter_map(|item| match item {
                TimelineItem::HistoryMessage(message) => Some(message.plain_text()),
                _ => None,
            })
            .collect::<Vec<_>>(),
        vec![
            "Run the checks",
            "Starting checks.\nTool: bg_run",
            "Started task",
            "Started agents",
            "One task running",
            "Checks are running",
            "Earlier checks were reviewed.",
            "Checks continue.",
            "Thanks"
        ]
    );
}

#[test]
fn history_projection_applies_visibility_metadata_order_and_unknown_fallback() {
    let batch = decode_history_batch(json!({
        "leafId":"later-1",
        "entries":[
            {"type":"message","id":"system-1","parentId":null,"timestamp":"2025-01-01T00:00:00Z","message":{"role":"system","content":"prompt checkpoint"}},
            {"type":"message","id":"user-1","parentId":"system-1","message":{"role":"user","content":"hello"}},
            {"type":"message","id":"assistant-1","message":{"role":"assistant","content":"hi"}},
            {"type":"model_change","id":"model-1","provider":"openai","modelId":"gpt-4o"},
            {"type":"thinking_level_change","id":"thinking-1","thinkingLevel":"high"},
            {"type":"usage","id":"usage-1","tokens":10},
            {"type":"custom","id":"state-1","customType":"extension-state","data":{"answer":42}},
            {"type":"custom_message","id":"hidden-1","customType":"hidden-context","content":"secret","display":false},
            {"type":"custom_message","id":"visible-1","customType":"notice","content":"visible custom","display":true},
            {"type":"label","id":"label-1","targetId":"user-1","label":"checkpoint"},
            {"type":"session_info","id":"info-1","name":"Named session"},
            {"type":"branch_summary","id":"branch-1","summary":"branch summary"},
            {"type":"compaction","id":"compact-1","summary":"compact summary"},
            {"type":"future_entry","id":"future-1","payload":{"answer":42}},
            {"type":"message","id":"later-1","message":{"role":"user","content":"after unknown"}}
        ]
    }));
    let mut state = ConversationState::default();

    let effects = state.apply_history_batch(batch, HistoryApplyMode::Full);

    assert_eq!(
        effects,
        vec![HistoryEffect::SessionName(Some("Named session".into()))]
    );
    assert_eq!(state.last_entry_id.as_deref(), Some("later-1"));
    assert_eq!(state.leaf_id.as_deref(), Some("later-1"));
    assert_eq!(state.current_provider.as_deref(), Some("openai"));
    assert_eq!(state.current_model.as_deref(), Some("gpt-4o"));
    assert_eq!(state.current_thinking_level.as_deref(), Some("high"));
    assert_eq!(state.history_entries.len(), 15);
    assert_eq!(state.history_entries[0].id.as_deref(), Some("system-1"));
    assert_eq!(state.history_entries[0].parent_id, None);
    assert_eq!(
        state.history_entries[0].timestamp.as_deref(),
        Some("2025-01-01T00:00:00Z")
    );

    let rendered = state
        .timeline
        .iter()
        .map(|item| match item {
            TimelineItem::HistoryMessage(message) => message.plain_text(),
            TimelineItem::Marker(marker) => marker.title.clone(),
            TimelineItem::Unknown(item) => item.label.clone(),
            TimelineItem::Message(_)
            | TimelineItem::WorkDuration(_)
            | TimelineItem::Notification { .. }
            | TimelineItem::Diagnostic { .. } => "live".into(),
        })
        .collect::<Vec<_>>();
    assert_eq!(
        rendered,
        vec![
            "hello",
            "hi",
            "Model changed",
            "Thinking level changed",
            "visible custom",
            "branch summary",
            "compact summary",
            "Unknown Pi entry: future_entry",
            "after unknown",
        ]
    );
    assert!(
        !rendered
            .iter()
            .any(|text| text.contains("prompt checkpoint"))
    );
    assert!(!rendered.iter().any(|text| text.contains("secret")));
    assert_eq!(
        state
            .timeline
            .iter()
            .filter(|item| matches!(item, TimelineItem::Unknown(_)))
            .count(),
        1
    );
}

#[test]
fn full_and_incremental_history_share_cursor_deduplication_and_reset_rules() {
    let mut state = ConversationState::default();
    state.drafts.prompt = "keep draft".into();
    state.apply_history_batch(
        decode_history_batch(json!({
            "leafId":"b",
            "entries":[
                {"type":"message","id":"a","message":{"role":"user","content":"a"}},
                {"type":"message","id":"b","message":{"role":"assistant","content":"b"}}
            ]
        })),
        HistoryApplyMode::Full,
    );
    state.apply_history_batch(
        decode_history_batch(json!({
            "leafId":"d",
            "entries":[
                {"type":"message","id":"b","message":{"role":"assistant","content":"duplicate"}},
                {"type":"usage","id":"c"},
                {"type":"message","id":"d","message":{"role":"user","content":"d"}}
            ]
        })),
        HistoryApplyMode::Incremental,
    );
    state.apply_history_batch(
            decode_history_batch(json!({
                "leafId":"d",
                "entries":[{"type":"message","id":"d","message":{"role":"user","content":"duplicate d"}}]
            })),
            HistoryApplyMode::Incremental,
        );

    state.apply_history_batch(
        decode_history_batch(json!({
            "leafId":"new-leaf",
            "entries":[{"type":"message","id":"a","message":{"role":"user","content":"old page"}}]
        })),
        HistoryApplyMode::Incremental,
    );

    assert_eq!(state.last_entry_id.as_deref(), Some("d"));
    assert_eq!(state.leaf_id.as_deref(), Some("new-leaf"));
    assert_eq!(state.history_entries.len(), 4);
    assert_eq!(
        state
            .timeline
            .iter()
            .filter(|item| matches!(item, TimelineItem::HistoryMessage(_)))
            .count(),
        3
    );

    state.apply(PiEvent::MessageEnd {
        message: normalize_message(json!({"role":"assistant","content":"live"})),
    });
    state.apply_history_batch(
        decode_history_batch(json!({
            "leafId":"fresh",
            "entries":[{"type":"message","id":"fresh","message":{"role":"user","content":"fresh"}}]
        })),
        HistoryApplyMode::Full,
    );

    assert_eq!(state.drafts.prompt, "keep draft");
    assert_eq!(state.last_entry_id.as_deref(), Some("fresh"));
    assert_eq!(state.history_entries.len(), 1);
    assert!(matches!(state.timeline[0], TimelineItem::HistoryMessage(_)));
    assert!(matches!(state.timeline[1], TimelineItem::Message(_)));
}

#[test]
fn history_replay_reconciles_persisted_live_messages_and_markers() {
    let mut state = ConversationState::default();
    state.apply_history_batch(
            decode_history_batch(json!({
                "leafId":"a",
                "entries":[
                    {"type":"message","id":"a","message":{"role":"user","content":"start","timestamp":0}}
                ]
            })),
            HistoryApplyMode::Full,
        );

    state.apply(PiEvent::MessageEnd {
        message: normalize_message(
            json!({"role":"assistant","content":"live answer","timestamp":1}),
        ),
    });
    state.apply(PiEvent::MessageEnd {
        message: normalize_message(json!({
            "role":"custom",
            "customType":"notice",
            "display":true,
            "content":"visible custom",
            "timestamp":2
        })),
    });
    state.apply(PiEvent::MessageEnd {
        message: normalize_message(json!({
            "role":"custom",
            "customType":"background-task-notification",
            "display":true,
            "content":"<background-task>done</background-task>",
            "details":{"id":"task-1","name":"Build","status":"completed"},
            "timestamp":2
        })),
    });

    state.apply_history_batch(
            decode_history_batch(json!({
                "leafId":"c",
                "entries":[
                    {"type":"message","id":"b","message":{"role":"assistant","content":"live answer","timestamp":1}},
                    {"type":"custom_message","id":"visible-custom","customType":"notice","display":true,"content":"visible custom"},
                    {"type":"custom_message","id":"c","customType":"background-task-notification","display":true,"content":"<background-task>done</background-task>","details":{"id":"task-1","name":"Build","status":"completed"}}
                ]
            })),
            HistoryApplyMode::Incremental,
        );

    assert_eq!(
        state
            .timeline
            .iter()
            .filter(|item| matches!(item, TimelineItem::HistoryMessage(_)))
            .count(),
        3
    );
    assert!(
        !state
            .timeline
            .iter()
            .any(|item| matches!(item, TimelineItem::Message(_)))
    );
    assert_eq!(
        state
            .timeline
            .iter()
            .filter(|item| matches!(item, TimelineItem::Marker(_)))
            .count(),
        1
    );
    assert!(state.timeline.iter().any(|item| matches!(
        item,
        TimelineItem::Marker(marker) if marker.source == TimelineSource::History
    )));

    state.apply(PiEvent::MessageEnd {
        message: normalize_message(
            json!({"role":"assistant","content":"second answer","timestamp":3}),
        ),
    });
    state.apply_history_batch(
            decode_history_batch(json!({
                "leafId":"d",
                "entries":[
                    {"type":"message","id":"a","message":{"role":"user","content":"start","timestamp":0}},
                    {"type":"message","id":"b","message":{"role":"assistant","content":"live answer","timestamp":1}},
                    {"type":"custom_message","id":"visible-custom","customType":"notice","display":true,"content":"visible custom"},
                    {"type":"custom_message","id":"c","customType":"background-task-notification","display":true,"content":"<background-task>done</background-task>","details":{"id":"task-1","name":"Build","status":"completed"}},
                    {"type":"message","id":"d","message":{"role":"assistant","content":"second answer","timestamp":3}}
                ]
            })),
            HistoryApplyMode::Full,
        );

    assert_eq!(
        state
            .timeline
            .iter()
            .filter(|item| matches!(item, TimelineItem::HistoryMessage(_)))
            .count(),
        4
    );
    assert!(
        !state
            .timeline
            .iter()
            .any(|item| matches!(item, TimelineItem::Message(_)))
    );
    assert_eq!(
        state
            .timeline
            .iter()
            .filter(|item| matches!(item, TimelineItem::Marker(_)))
            .count(),
        1
    );
}

#[test]
fn incremental_reconciliation_preserves_history_item_order() {
    let mut state = ConversationState::default();
    state.apply_history_batch(
        decode_history_batch(json!({
            "leafId":"start",
            "entries":[
                {"type":"message","id":"start","message":{"role":"user","content":"start"}}
            ]
        })),
        HistoryApplyMode::Full,
    );
    state.apply(PiEvent::MessageEnd {
        message: normalize_message(json!({"role":"assistant","content":"first","timestamp":1})),
    });
    state.apply(PiEvent::MessageEnd {
        message: normalize_message(json!({"role":"assistant","content":"second","timestamp":2})),
    });

    state.apply_history_batch(
            decode_history_batch(json!({
                "leafId":"second",
                "entries":[
                    {"type":"message","id":"first","message":{"role":"assistant","content":"first","timestamp":1}},
                    {"type":"model_change","id":"model","provider":"openai","modelId":"gpt-4o"},
                    {"type":"message","id":"second","message":{"role":"assistant","content":"second","timestamp":2}}
                ]
            })),
            HistoryApplyMode::Incremental,
        );

    let rendered = state
        .timeline
        .iter()
        .map(|item| match item {
            TimelineItem::HistoryMessage(message) | TimelineItem::Message(message) => {
                message.plain_text()
            }
            TimelineItem::Marker(marker) => marker.title.clone(),
            TimelineItem::Notification { message, .. } => message.clone(),
            TimelineItem::Diagnostic { message, .. } => message.clone(),
            TimelineItem::Unknown(item) => item.label.clone(),
            TimelineItem::WorkDuration(elapsed) => format!("worked {}s", elapsed.as_secs()),
        })
        .collect::<Vec<_>>();
    assert_eq!(rendered, vec!["start", "first", "Model changed", "second"]);
}

#[test]
fn ordinary_persisted_custom_messages_require_an_exact_payload_match() {
    let mut state = ConversationState::default();
    state.apply(PiEvent::MessageEnd {
        message: normalize_message(json!({
            "role":"custom",
            "customType":"notice",
            "display":true,
            "content":"same content",
            "timestamp":1
        })),
    });

    state.apply_history_batch(
            decode_history_batch(json!({
                "leafId":"persisted-custom",
                "entries":[
                    {"type":"message","id":"persisted-custom","message":{"role":"custom","customType":"notice","display":true,"content":"same content","timestamp":2}}
                ]
            })),
            HistoryApplyMode::Incremental,
        );

    assert_eq!(
        state
            .timeline
            .iter()
            .filter(|item| matches!(item, TimelineItem::HistoryMessage(_)))
            .count(),
        1
    );
    assert_eq!(
        state
            .timeline
            .iter()
            .filter(|item| matches!(item, TimelineItem::Message(_)))
            .count(),
        1
    );
}

#[test]
fn full_replay_keeps_terminal_history_over_stale_live_activity() {
    let mut state = ConversationState::default();
    state.apply(PiEvent::ToolStart {
        tool_call_id: "call-live".into(),
        tool_name: "bg_run".into(),
        args: json!({}),
    });
    state.apply(PiEvent::ToolEnd {
        tool_call_id: "call-live".into(),
        tool_name: "bg_run".into(),
        result: json!({"details":{"task":{"id":"task-1","name":"Build","status":"running"}}}),
        is_error: false,
    });

    state.apply_history_batch(
            decode_history_batch(json!({
                "leafId":"done",
                "entries":[
                    {"type":"message","id":"launch","message":{"role":"toolResult","toolCallId":"call-history","content":"started","details":{"task":{"id":"task-1","name":"Build","status":"running"}}}},
                    {"type":"custom_message","id":"done","customType":"background-task-notification","display":true,"content":"done","details":{"id":"task-1","name":"Build","status":"completed"}}
                ]
            })),
            HistoryApplyMode::Full,
        );

    let activity = &state.activities["background-task:task-1"];
    assert_eq!(activity.state, ActivityState::Succeeded);
    assert_eq!(
        activity.source_tool_call_id.as_deref(),
        Some("call-history")
    );
    assert!(!activity.history_derived);
}
#[test]
fn historical_background_task_reconstructs_one_terminal_activity_and_marker() {
    let mut state = ConversationState::default();
    state.apply_history_batch(
            decode_history_batch(json!({
                "leafId":"task-done",
                "entries":[
                    {"type":"message","id":"task-launch","message":{"role":"toolResult","toolCallId":"call-launch","content":"started","details":{"task":{"id":"task-1","name":"Build","status":"running","outputPath":"/tmp/task-1.log"}}}},
                    {"type":"custom_message","id":"task-done","customType":"background-task-notification","display":true,"content":"<background-task>done</background-task>","details":{"id":"task-1","name":"Build","status":"completed","outputPath":"/tmp/task-1.log"}}
                ]
            })),
            HistoryApplyMode::Full,
        );

    assert_eq!(state.activities.len(), 1);
    let activity = &state.activities["background-task:task-1"];
    assert_eq!(activity.state, ActivityState::Succeeded);
    assert!(activity.history_derived);
    assert_eq!(
        state
            .timeline
            .iter()
            .filter(|item| matches!(item, TimelineItem::Marker(_)))
            .count(),
        1
    );
    assert!(!state.timeline.iter().any(|item| matches!(
        item,
        TimelineItem::HistoryMessage(message)
            if message.plain_text().contains("<background-task>")
    )));
}

#[test]
fn historical_grouped_subagent_notifications_restore_each_terminal_activity() {
    let mut state = ConversationState::default();
    state.apply_history_batch(
            decode_history_batch(json!({
                "leafId":"group-done",
                "entries":[
                    {"type":"message","id":"agent-launch","message":{"role":"toolResult","toolCallId":"call-agent","content":"started","details":{"status":"background","agentId":"agent-1","description":"Review code"}}},
                    {"type":"custom_message","id":"group-done","customType":"subagent-notification","display":true,"content":"<subagents>done</subagents>","details":{"id":"agent-1","description":"Review code","status":"completed","others":[{"id":"agent-2","description":"Run tests","status":"error","error":"failed"}]}}
                ]
            })),
            HistoryApplyMode::Full,
        );

    assert_eq!(state.activities.len(), 2);
    assert_eq!(
        state.activities["subagent:agent-1"].state,
        ActivityState::Succeeded
    );
    assert_eq!(
        state.activities["subagent:agent-2"].state,
        ActivityState::Failed
    );
    assert_eq!(
        state.activities["subagent:agent-1"]
            .source_tool_call_id
            .as_deref(),
        Some("call-agent")
    );
    assert!(
        state
            .activities
            .values()
            .all(|activity| activity.history_derived)
    );
    assert_eq!(
        state
            .timeline
            .iter()
            .filter(|item| matches!(item, TimelineItem::Marker(_)))
            .count(),
        2
    );
    assert!(!state.timeline.iter().any(|item| matches!(
        item,
        TimelineItem::HistoryMessage(message) if message.plain_text().contains("<subagents>")
    )));
}

#[test]
fn failed_launch_with_structured_details_keeps_generic_tool_failure() {
    let mut state = ConversationState::default();
    state.apply(PiEvent::ToolStart {
        tool_call_id: "failed-launch".into(),
        tool_name: "bg_run".into(),
        args: json!({}),
    });
    state.apply(PiEvent::ToolEnd {
        tool_call_id: "failed-launch".into(),
        tool_name: "bg_run".into(),
        result: json!({"details":{"task":{"id":"task-1","name":"Build","status":"running"}}}),
        is_error: true,
    });
    assert_eq!(
        state.activities["failed-launch"].state,
        ActivityState::Failed
    );
    assert!(!state.activities.contains_key("background-task:task-1"));
}

#[test]
fn older_detached_snapshots_do_not_reopen_terminal_work() {
    let mut state = ConversationState::default();
    state.apply(PiEvent::MessageEnd {
        message: normalize_message(json!({
            "role":"custom", "customType":"background-task-notification", "display":true,
            "content":"<background-task>done</background-task>",
            "details":{"id":"task-1","name":"Build","status":"completed","exitCode":0}
        })),
    });
    state.apply(PiEvent::ToolEnd {
        tool_call_id: "launch".into(),
        tool_name: "bg_run".into(),
        result: json!({"details":{"task":{"id":"task-1","name":"Build","status":"running"}}}),
        is_error: false,
    });
    state.apply(PiEvent::ToolEnd {
        tool_call_id: "status".into(),
        tool_name: "bg_status".into(),
        result: json!({"details":{"tasks":[{"id":"task-1","name":"Build","status":"running"}]}}),
        is_error: false,
    });
    let task = &state.activities["background-task:task-1"];
    assert_eq!(task.state, ActivityState::Succeeded);
    assert_eq!(task.latest.as_ref().unwrap()["exitCode"], 0);
    assert_eq!(task.source_tool_call_id.as_deref(), Some("launch"));

    state.apply(PiEvent::MessageEnd {
        message: normalize_message(json!({
            "role":"custom", "customType":"subagent-notification", "display":true,
            "content":"<subagent>done</subagent>",
            "details":{"id":"agent-1","description":"Review","status":"error","error":"failed"}
        })),
    });
    state.apply(PiEvent::ToolEnd {
            tool_call_id: "agent-launch".into(),
            tool_name: "Agent".into(),
            result: json!({"details":{"status":"background","agentId":"agent-1","description":"Review"}}),
            is_error: false,
        });
    let agent = &state.activities["subagent:agent-1"];
    assert_eq!(agent.state, ActivityState::Failed);
    assert_eq!(agent.latest.as_ref().unwrap()["error"], "failed");
    assert_eq!(agent.source_tool_call_id.as_deref(), Some("agent-launch"));
}

#[test]
fn background_launch_and_status_updates_keep_one_detached_activity_running() {
    let mut state = ConversationState::default();
    state.apply(PiEvent::ToolStart {
        tool_call_id: "call-launch".into(),
        tool_name: "bg_run".into(),
        args: json!({"command":"cargo test"}),
    });
    state.apply(PiEvent::ToolEnd {
        tool_call_id: "call-launch".into(),
        tool_name: "bg_run".into(),
        result: json!({"details":{"task":{"id":"task-1","name":"Tests","status":"running"}}}),
        is_error: false,
    });

    assert!(!state.activities.contains_key("call-launch"));
    assert_eq!(
        state.activities["background-task:task-1"].state,
        ActivityState::Running
    );

    for _ in 0..2 {
        state.apply(PiEvent::ToolStart {
            tool_call_id: "call-status".into(),
            tool_name: "bg_status".into(),
            args: json!({}),
        });
        state.apply(PiEvent::ToolEnd {
                tool_call_id: "call-status".into(),
                tool_name: "bg_status".into(),
                result: json!({"details":{"tasks":[{"id":"task-1","name":"Tests","status":"running"}]}}),
                is_error: false,
            });
    }

    state.apply(PiEvent::ToolStart {
        tool_call_id: "call-inspect".into(),
        tool_name: "bg_logs".into(),
        args: json!({"taskId":"task-1"}),
    });
    state.apply(PiEvent::ToolEnd {
            tool_call_id: "call-inspect".into(),
            tool_name: "bg_logs".into(),
            result: json!({"details":{"task":{"id":"task-1","name":"Tests","status":"running"},"path":"/tmp/task-1.log"}}),
            is_error: false,
        });
    assert_eq!(
        state.activities["background-task:task-1"]
            .source_tool_call_id
            .as_deref(),
        Some("call-launch")
    );
    assert_eq!(
        state
            .activities
            .values()
            .filter(|activity| activity.kind == ActivityKind::BackgroundTask)
            .count(),
        1
    );
    assert_eq!(
        state.activities["call-status"].state,
        ActivityState::Succeeded
    );
}

#[test]
fn individual_and_grouped_subagent_notifications_update_by_agent_id() {
    let mut state = ConversationState::default();
    state.apply(PiEvent::ToolStart {
        tool_call_id: "call-agent".into(),
        tool_name: "Agent".into(),
        args: json!({"description":"Review code"}),
    });
    state.apply(PiEvent::ToolEnd {
            tool_call_id: "call-agent".into(),
            tool_name: "Agent".into(),
            result: json!({"details":{"status":"background","agentId":"agent-1","description":"Review code"}}),
            is_error: false,
        });
    assert_eq!(
        state.activities["subagent:agent-1"].state,
        ActivityState::Running
    );

    state.apply(PiEvent::MessageEnd {
        message: normalize_message(json!({
            "role":"custom","customType":"subagent-notification","display":true,
            "content":"<subagent>done</subagent>",
            "details":{"id":"agent-1","description":"Review code","status":"completed"}
        })),
    });
    state.apply(PiEvent::MessageEnd {
        message: normalize_message(json!({
            "role":"custom","customType":"subagent-notification","display":true,
            "content":"<subagents>done</subagents>",
            "details":{
                "id":"agent-1","description":"Review code","status":"completed",
                "others":[
                    {"id":"agent-2","description":"Run tests","status":"error","error":"failed"},
                    {"id":"agent-3","description":"Inspect logs","status":"stopped"}
                ]
            }
        })),
    });

    assert!(!state.activities.contains_key("call-agent"));
    assert_eq!(
        state.activities["subagent:agent-1"].state,
        ActivityState::Succeeded
    );
    assert_eq!(
        state.activities["subagent:agent-2"].state,
        ActivityState::Failed
    );
    assert_eq!(
        state.activities["subagent:agent-3"].state,
        ActivityState::Cancelled
    );
    assert_eq!(
        state
            .activities
            .values()
            .filter(|activity| activity.kind == ActivityKind::Subagent)
            .count(),
        3
    );
    assert!(!state.timeline.iter().any(|item| matches!(
        item,
        TimelineItem::Message(message)
            if message.plain_text().contains("<subagent")
    )));
}

#[test]
fn history_usage_restores_context_tokens() {
    let mut state = ConversationState::default();
    let batch = decode_history_batch(json!({
        "leafId": "assistant-1",
        "entries": [
            {"type":"message","id":"user-1","message":{"role":"user","content":"hello"}},
            {
                "type":"message",
                "id":"assistant-1",
                "parentId":"user-1",
                "message":{
                    "role":"assistant",
                    "content":[{"type":"text","text":"hi"}],
                    "usage":{"input":100,"cacheRead":200,"cacheWrite":0,"totalTokens":500}
                }
            }
        ]
    }));
    state.apply_history_batch(batch, HistoryApplyMode::Full);
    assert_eq!(state.context_tokens, Some(300));
}

#[test]
fn provider_error_survives_settlement_until_a_new_attempt() {
    let mut state = ConversationState::default();
    let DecodedRecord::Event(event) = decode_record(json!({
        "type":"message_end",
        "message":{"role":"assistant","content":[{"type":"thinking","thinking":""}],
            "stopReason":"error","errorMessage":"Upstream HTTP/2 stream failed"}
    })) else {
        panic!("message end must decode as an event");
    };
    state.apply(*event);
    assert_eq!(state.phase, ConversationPhase::Failed);
    state.apply(PiEvent::AgentSettled);
    assert_eq!(state.phase, ConversationPhase::Failed);
    assert!(!state.blocks_archive());
    assert!(state.is_idle());

    state.apply(PiEvent::RetryStart { raw: json!({}) });
    assert_eq!(state.phase, ConversationPhase::Retrying);
    state.apply(PiEvent::AgentStart);
    state.apply(PiEvent::MessageEnd {
        message: normalize_message(
            json!({"role":"assistant","content":"recovered","stopReason":"stop"}),
        ),
    });
    state.apply(PiEvent::AgentSettled);
    assert_eq!(state.phase, ConversationPhase::Settled);
    assert_eq!(state.timeline.len(), 2);
}

#[test]
fn historical_errors_preserve_text_without_overwriting_current_phase() {
    let mut state = ConversationState::default();
    state.apply(PiEvent::AgentStart);
    state.apply_history_batch(
        decode_history_batch(json!({"leafId":"success","entries":[
            {"type":"message","id":"failure","message":{"role":"assistant","content":[],
                "stopReason":"error","errorMessage":"old failure"}},
            {"type":"message","id":"success","message":{"role":"assistant","content":"done","stopReason":"stop"}}
        ]})),
        HistoryApplyMode::Full,
    );
    assert_eq!(state.phase, ConversationPhase::Streaming);
    let TimelineItem::HistoryMessage(message) = &state.timeline[0] else {
        unreachable!()
    };
    assert_eq!(message.error_message.as_deref(), Some("old failure"));
    state.apply(PiEvent::AgentSettled);
    assert_eq!(state.phase, ConversationPhase::Settled);
}

#[test]
fn terminal_compaction_error_is_visible_but_retry_and_abort_are_not_failures() {
    for (aborted, will_retry) in [(false, false), (false, true), (true, false)] {
        let mut state = ConversationState::default();
        state.apply(PiEvent::CompactionStart { raw: json!({}) });
        state.apply(PiEvent::CompactionEnd {
            result: None,
            aborted,
            will_retry,
            error_message: Some("\tcompaction failed\n".into()),
            raw: json!({}),
        });
        if !aborted && !will_retry {
            assert_eq!(state.phase, ConversationPhase::Failed);
            assert_eq!(
                state.timeline,
                vec![TimelineItem::Diagnostic {
                    message: "\tcompaction failed\n".into(),
                    origin: DiagnosticOrigin::Unspecified,
                }]
            );
            state.apply(PiEvent::AgentSettled);
            assert_eq!(state.phase, ConversationPhase::Failed);
        } else {
            assert!(state.timeline.is_empty());
            assert_ne!(state.phase, ConversationPhase::Failed);
        }
    }
}
