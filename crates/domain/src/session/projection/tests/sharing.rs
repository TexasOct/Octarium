use serde_json::json;

use super::super::*;

#[test]
fn snapshots_share_message_and_entry_payloads_but_mutations_are_isolated() {
    let text = "original output".repeat(8192);
    let message = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Text(text.clone())],
        json!({"role":"assistant", "content":text}),
    );
    let mut state = ConversationState::default();
    state.timeline.push(TimelineItem::Message(message));
    state.history_entries.push(EntryMeta::new(
        Some("entry".into()),
        None,
        None,
        json!({"content":text}),
    ));
    state.activities.insert(
        "tool".into(),
        ActivityItem::new(
            "tool".into(),
            "read".into(),
            ActivityKind::Tool,
            ActivityState::Running,
            Some(json!({"content":text})),
        ),
    );
    let first = ConversationSnapshot::from(&state);
    let second = ConversationSnapshot::from(&state);
    let TimelineItem::Message(original) = &first.timeline[0] else {
        panic!("message")
    };
    let TimelineItem::Message(other) = &second.timeline[0] else {
        panic!("message")
    };
    assert!(std::ptr::eq(&**original, &**other));
    assert!(std::ptr::eq(
        &*first.history_entries[0],
        &*second.history_entries[0]
    ));
    assert!(std::ptr::eq(
        &*first.activities["tool"],
        &*second.activities["tool"]
    ));
    state.activities.get_mut("tool").unwrap().latest = Some(json!("new output"));
    assert_eq!(
        first.activities["tool"].latest.as_ref().unwrap()["content"],
        text
    );
    let TimelineItem::Message(current) = &mut state.timeline[0] else {
        panic!("message")
    };
    current.raw["content"] = json!("new version");
    current.blocks.clear();
    state.history_entries[0].raw["content"] = json!("new entry");
    assert_eq!(original.raw["content"], text);
    assert_eq!(original.blocks, vec![ContentBlock::Text(text.clone())]);
    assert_eq!(first.history_entries[0].raw["content"], text);
    assert_eq!(first.timeline, second.timeline);
    assert_eq!(first.history_entries, second.history_entries);
}
