//! Producer resolution is exact dialog cleanup, not turn settlement.
use super::*;
use crate::session::{
    conversation::ConversationPhase,
    message::{ExtensionMethod, ExtensionRequest},
};

#[test]
fn resolution_preserves_replacement_and_clears_only_matching_request() {
    let mut state = ConversationState::default();
    state.apply(SessionEvent::ExtensionRequest(ExtensionRequest {
        id: "replacement".into(),
        method: ExtensionMethod::Confirm,
        title: None,
        message: None,
        options: vec![],
        placeholder: None,
        prefill: None,
        timeout_ms: Some(120000),
        raw: json!({}),
    }));
    let deadline = state.pending_extension_deadline;
    state.apply(SessionEvent::ExtensionRequestResolved { id: "old".into() });
    assert_eq!(
        state.pending_extension_request.as_ref().unwrap().id,
        "replacement"
    );
    assert_eq!(state.pending_extension_deadline, deadline);
    assert_eq!(state.phase, ConversationPhase::WaitingForInput);
    state.apply(SessionEvent::ExtensionRequestResolved {
        id: "replacement".into(),
    });
    assert!(state.pending_extension_request.is_none());
    assert!(state.pending_extension_deadline.is_none());
    assert_eq!(state.phase, ConversationPhase::Streaming);
    state.apply(SessionEvent::ExtensionRequestResolved {
        id: "replacement".into(),
    });
    assert_eq!(state.phase, ConversationPhase::Streaming);
    assert!(state.timeline.is_empty());
}
