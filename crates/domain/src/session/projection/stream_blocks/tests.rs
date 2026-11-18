use super::*;
use crate::session::{
    message::MessageDelta,
    projection::{ConversationSnapshot, ConversationState, StreamingMessage},
};

#[test]
fn publishing_then_appending_shares_prefix_without_mutating_old_snapshot() {
    let prefix = "前文🙂\n".repeat(4096);
    let suffix = "追加\\\"🙂";
    let mut draft = StreamingMessage::default();
    draft.blocks.insert(3, ContentBlock::Text(prefix.clone()));
    draft
        .blocks
        .insert(9, ContentBlock::Thinking("keep".into()));
    let mut state = ConversationState {
        streaming: Some(draft),
        ..Default::default()
    };
    let published = ConversationSnapshot::from(&state).streaming.unwrap();
    let current = state.streaming.as_mut().unwrap();
    assert!(Arc::ptr_eq(&published.blocks.0, &current.blocks.0));

    current.apply_delta(MessageDelta::ToolArguments {
        index: 3,
        delta: "ignored".into(),
    });
    current.apply_delta(MessageDelta::Text {
        index: 3,
        delta: String::new(),
    });
    assert!(Arc::ptr_eq(&published.blocks.0, &current.blocks.0));

    current.apply_delta(MessageDelta::Text {
        index: 3,
        delta: suffix.into(),
    });
    assert!(Arc::ptr_eq(&published.blocks.0[&9], &current.blocks.0[&9]));
    let StreamingBlock::Text(old) = &published.blocks[&3] else {
        panic!("text slot")
    };
    let StreamingBlock::Text(new) = &current.blocks[&3] else {
        panic!("text slot")
    };
    let (TextStorage::Large(old_rope), TextStorage::Large(new_rope)) = (&old.0, &new.0) else {
        panic!("large text storage")
    };
    assert_eq!(
        old_rope.chunks().next().unwrap().as_ptr(),
        new_rope.chunks().next().unwrap().as_ptr()
    );
    assert!(old.eq(prefix.as_str()));
    assert!(new.eq(format!("{prefix}{suffix}").as_str()));
    assert_eq!(
        current.blocks[&3].payload_bytes(),
        prefix.len() + suffix.len()
    );
}
