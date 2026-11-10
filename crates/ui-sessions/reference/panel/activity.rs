use gpui_kit::{AnyElement, App};

use super::{ConversationPhase, MaterialTokens, RuntimeState, SessionPanel, locale};
use crate::i18n::message::MessageId;

impl SessionPanel {
    pub(super) fn tab_status(&self, cx: &App) -> Option<AnyElement> {
        let resource = self.resource.read(cx);
        let tokens = MaterialTokens::current(cx);
        let (color, pulse, message) = match resource.runtime_state() {
            RuntimeState::Crashed { .. } => (tokens.error, false, MessageId::SessionRuntimeCrashed),
            RuntimeState::Starting => (tokens.tertiary, true, MessageId::SessionRuntimeStarting),
            RuntimeState::Stopping => (tokens.warning, true, MessageId::SessionRuntimeStopping),
            runtime => match &resource.conversation()?.phase {
                ConversationPhase::Failed => (tokens.error, false, MessageId::SessionPhaseFailed),
                ConversationPhase::WaitingForInput => {
                    (tokens.warning, false, MessageId::SessionPhaseWaiting)
                }
                ConversationPhase::Retrying | ConversationPhase::Compacting => (
                    tokens.warning,
                    true,
                    locale::phase(&resource.conversation()?.phase)?,
                ),
                ConversationPhase::Queued | ConversationPhase::Streaming => (
                    tokens.tertiary,
                    true,
                    locale::phase(&resource.conversation()?.phase)?,
                ),
                ConversationPhase::Settled | ConversationPhase::Aborted => match runtime {
                    RuntimeState::Running => (tokens.tertiary, true, locale::runtime(runtime)),
                    RuntimeState::WaitingForInput => {
                        (tokens.warning, false, locale::runtime(runtime))
                    }
                    RuntimeState::Retrying | RuntimeState::Compacting => {
                        (tokens.warning, true, locale::runtime(runtime))
                    }
                    _ => return None,
                },
            },
        };
        Some(octarium_component::activity::dot(
            ("session-tab-status", self.resource.entity_id()),
            self.text(message),
            color,
            pulse,
        ))
    }
}
