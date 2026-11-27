use super::*;
use octarium_domain::session::message::{ContentBlock, MessageRole};
use serde_json::Value;

const USER: &str = r#"{"type":"user","uuid":"u1","parentUuid":null,"cwd":"/tmp/ws","sessionId":"s-1","timestamp":"2026-01-01T00:00:00Z","message":{"role":"user","content":[{"type":"text","text":"hello there"}]}}"#;
const ASSISTANT: &str = r#"{"type":"assistant","uuid":"a1","parentUuid":"u1","cwd":"/tmp/ws","sessionId":"s-1","timestamp":"2026-01-01T00:00:01Z","message":{"id":"m1","role":"assistant","model":"claude-sonnet-4-5","content":[{"type":"text","text":"hi"},{"type":"tool_use","id":"call_1","name":"Bash","input":{"command":"ls"}}],"stop_reason":"tool_use","usage":{"input_tokens":10,"cache_read_input_tokens":4,"output_tokens":2}}}"#;
const RESULT: &str = r#"{"type":"user","uuid":"u2","parentUuid":"a1","cwd":"/tmp/ws","sessionId":"s-1","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"call_1","is_error":true,"content":"failed"}]}}"#;
const SUMMARY: &str = r#"{"type":"summary","summary":"earlier work","leafUuid":"a1"}"#;
const SIDECHAIN: &str = r#"{"type":"assistant","uuid":"side1","parentUuid":"a1","isSidechain":true,"cwd":"/tmp/ws","sessionId":"s-1","message":{"role":"assistant","content":[{"type":"text","text":"subagent"}]}}"#;
const NOISE: &str = r#"{"type":"queue-operation","operation":"enqueue","sessionId":"s-1","timestamp":"2026-01-01T00:00:02Z"}"#;

fn transcript() -> String {
    [USER, ASSISTANT, RESULT, SUMMARY, SIDECHAIN, NOISE].join("\n") + "\n"
}

#[test]
fn one_source_record_becomes_one_normalized_entry() {
    let batch = decode(transcript().as_bytes(), None).expect("decoded history");
    let kinds: Vec<_> = batch
        .entries
        .iter()
        .map(|entry| match &entry.kind {
            SessionEntryKind::Message(message) => message.role.clone(),
            SessionEntryKind::Compaction(_) => MessageRole::CompactionSummary,
            other => MessageRole::Unknown(format!("{other:?}")),
        })
        .collect();
    assert_eq!(
        kinds,
        vec![
            MessageRole::User,
            MessageRole::Assistant,
            MessageRole::ToolResult,
            MessageRole::CompactionSummary,
            MessageRole::Assistant,
        ]
    );
    // The sidechain record is retained for evidence but never becomes the leaf.
    assert_eq!(batch.leaf_id.as_deref(), Some("u2"));
    let assistant = &batch.entries[1];
    assert_eq!(assistant.meta.parent_id.as_deref(), Some("u1"));
    assert!(matches!(
        assistant.kind,
        SessionEntryKind::Message(ref message)
            if message.blocks.iter().any(|block| matches!(block, ContentBlock::ToolCall { id, .. } if id == "call_1"))
                && message.tool_presentations.get("call_1").is_some_and(|p| p.command.as_deref() == Some("ls"))
    ));
    let result = &batch.entries[2];
    assert!(matches!(
        result.kind,
        SessionEntryKind::Message(ref message)
            if message.tool_call_id.as_deref() == Some("call_1")
                && message.tool_name.as_deref() == Some("Bash")
                && message.is_error
                && message.result_presentation.as_ref().is_some_and(|p| p.state == Some(ActivityState::Failed))
    ));
    assert_eq!(batch.usage.as_ref().map(|usage| usage.last.input), Some(10));
    assert_eq!(
        recorded_selection(&batch).model.map(|model| model.id),
        Some("claude-sonnet-4-5".to_owned())
    );
}

#[test]
fn records_without_identity_are_not_entries() {
    let noise: Value = serde_json::from_str(NOISE).expect("noise");
    assert!(entry(&noise).is_none());
    let summary: Value = serde_json::from_str(SUMMARY).expect("summary");
    let entry = entry(&summary).expect("summary entry");
    assert_eq!(entry.meta.id.as_deref(), Some("summary:a1"));
    assert!(matches!(entry.kind, SessionEntryKind::Compaction(_)));
}

#[test]
fn source_identity_and_workspace_come_from_the_transcript_itself() {
    let bytes = transcript();
    let identity = source_identity(bytes.as_bytes()).expect("identity");
    assert_eq!(identity.session, "s-1");
    assert_eq!(identity.workspace, std::path::PathBuf::from("/tmp/ws"));
    assert_eq!(
        recorded_workspace(bytes.as_bytes()),
        Some(std::path::PathBuf::from("/tmp/ws"))
    );
    assert!(source_identity(b"not a transcript").is_none());
}

#[test]
fn discovery_facts_stop_at_the_first_real_user_message() {
    let directory = tempfile::tempdir().expect("temp");
    let path = directory.path().join("s-1.jsonl");
    std::fs::write(&path, transcript()).expect("write");
    let discovered = facts(&path, 64 * 1024).expect("facts");
    assert_eq!(discovered.first_message.as_deref(), Some("hello there"));
    assert!(discovered.last_activity > 0);
    let missing = directory.path().join("absent.jsonl");
    assert!(matches!(
        facts(&missing, 1024),
        Err(AgentCatalogError::SourceMissing { .. })
    ));
}

#[test]
fn a_leaf_outside_the_source_is_refused() {
    assert!(matches!(
        decode(transcript().as_bytes(), Some("absent")),
        Err(AgentCatalogError::Corrupt { .. })
    ));
}

#[test]
fn parallel_tool_results_in_one_user_record_keep_distinct_identities_and_tool_names() {
    let calls = r#"{"type":"assistant","uuid":"a1","parentUuid":null,"cwd":"/tmp/ws","sessionId":"s-1","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"c1","name":"Read","input":{"file_path":"a.txt"}},{"type":"tool_use","id":"c2","name":"Bash","input":{"command":"pwd"}}]}}"#;
    let results = r#"{"type":"user","uuid":"u2","parentUuid":"a1","cwd":"/tmp/ws","sessionId":"s-1","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"c1","content":"alpha"},{"type":"tool_result","tool_use_id":"c2","is_error":true,"content":"boom"}]}}"#;
    let batch = decode(format!("{calls}\n{results}\n").as_bytes(), None).expect("decoded");
    assert_eq!(batch.entries.len(), 3);
    assert_eq!(batch.entries[1].meta.id.as_deref(), Some("u2"));
    assert_eq!(
        batch.entries[2].meta.id.as_deref(),
        Some("u2#tool_result:1")
    );
    assert_eq!(batch.entries[2].meta.parent_id.as_deref(), Some("u2"));
    let SessionEntryKind::Message(first) = &batch.entries[1].kind else {
        panic!("expected message");
    };
    let SessionEntryKind::Message(second) = &batch.entries[2].kind else {
        panic!("expected message");
    };
    assert_eq!(first.tool_call_id.as_deref(), Some("c1"));
    assert_eq!(first.tool_name.as_deref(), Some("Read"));
    assert!(!first.is_error);
    assert_eq!(second.tool_call_id.as_deref(), Some("c2"));
    assert_eq!(second.tool_name.as_deref(), Some("Bash"));
    assert!(second.is_error);
}
