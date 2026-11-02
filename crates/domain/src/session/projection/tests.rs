use serde_json::json;

use super::{ContentBlock, ConversationState, MessageRole, NormalizedMessage, SessionEvent};

#[test]
fn non_assistant_notifications_preserve_parent_phase() {
    use super::{
        ConversationPhase, ConversationState, MessageRole, NormalizedMessage, SessionEvent,
    };

    for phase in [
        ConversationPhase::Settled,
        ConversationPhase::Retrying,
        ConversationPhase::Compacting,
        ConversationPhase::Streaming,
    ] {
        for role in [
            MessageRole::User,
            MessageRole::System,
            MessageRole::ToolResult,
            MessageRole::Custom("subagent_notification".into()),
        ] {
            let mut state = ConversationState::default();
            state.apply(SessionEvent::AgentStart);
            state.apply(SessionEvent::AgentSettled);
            state.phase = phase.clone();
            let message = NormalizedMessage::new(role.clone(), vec![], json!({}));
            state.apply(SessionEvent::MessageStart {
                message: message.clone(),
            });
            assert_eq!(state.phase, phase, "start of {role:?}");
            state.apply(SessionEvent::MessageEnd { message });
            assert_eq!(state.phase, phase, "end of {role:?}");
            assert!(state.streaming.is_none());
        }
    }

    let mut state = ConversationState::default();
    state.apply(SessionEvent::AgentSettled);
    state.apply(SessionEvent::MessageStart {
        message: NormalizedMessage::new(MessageRole::Assistant, vec![], json!({})),
    });
    assert_eq!(state.phase, ConversationPhase::Streaming);
}

#[test]
fn context_tokens_consume_only_normalized_facts_not_native_usage_keys() {
    let mut state = ConversationState::default();
    let mut message = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Text("reply".into())],
        json!({"foreign":"usage-schema"}),
    );
    message.context_tokens = Some(47232);
    state.apply(SessionEvent::MessageEnd { message });
    assert_eq!(state.context_tokens, Some(47232));
    let message = NormalizedMessage::new(
        MessageRole::Assistant,
        Vec::new(),
        json!({"usage":{"input":1,"totalTokens":2}}),
    );
    state.apply(SessionEvent::MessageEnd { message });
    assert_eq!(
        state.context_tokens,
        Some(47232),
        "opaque evidence cannot overwrite normalized occupancy"
    );
}

mod extension_resolution;
mod hooks;
mod normalized;
mod order;
mod sharing;
mod tool_facts;
mod tool_timing;
mod usage;
