use serde_json::json;

use super::context_tokens_from_usage;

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
fn context_tokens_prefer_the_prompt_over_total() {
    // `input + cacheRead + cacheWrite` is the context the provider read.
    assert_eq!(
        context_tokens_from_usage(&json!({
            "usage": {"input": 256, "cacheRead": 46976, "cacheWrite": 0, "totalTokens": 47598}
        })),
        Some(47232)
    );
    // Without the split fields, the reported total is the only signal.
    assert_eq!(
        context_tokens_from_usage(&json!({"usage": {"totalTokens": 900}})),
        Some(900)
    );
    assert_eq!(context_tokens_from_usage(&json!({"role": "user"})), None);
}

mod sharing;
mod tool_timing;
