//! Per-panel localization and presentation-only mapping of semantic states.
use crate::domain::settings::locale::SupportedLocale;
use crate::domain::{ActivityState, ConversationPhase, RuntimeState};
use crate::i18n::{
    I18n,
    message::{MessageId, UiText, UiValue},
};
use minipi_domain::session::message::{ExtensionMethod, MessageRole};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone)]
pub(in crate::panel) struct SessionLocale(Rc<RefCell<I18n>>);

impl SessionLocale {
    pub(in crate::panel) fn new(locale: SupportedLocale) -> Self {
        Self(Rc::new(RefCell::new(I18n::new(locale))))
    }

    pub(in crate::panel) fn set_locale(&self, locale: SupportedLocale) {
        self.0.borrow_mut().set_locale(locale);
    }

    pub(in crate::panel) fn text(&self, id: MessageId) -> String {
        self.tr(id, &[])
    }

    pub(in crate::panel) fn tr(&self, id: MessageId, args: &[(&'static str, UiValue)]) -> String {
        self.0.borrow_mut().tr(id, args)
    }

    pub(in crate::panel) fn render(&self, text: &UiText) -> String {
        self.0.borrow_mut().render(text)
    }
}

pub(crate) fn runtime(state: &RuntimeState) -> MessageId {
    match state {
        RuntimeState::Dormant => MessageId::SessionRuntimeIdle,
        RuntimeState::Starting => MessageId::SessionRuntimeStarting,
        RuntimeState::Idle => MessageId::SessionRuntimeReady,
        RuntimeState::Running => MessageId::SessionRuntimeRunning,
        RuntimeState::WaitingForInput => MessageId::SessionRuntimeWaiting,
        RuntimeState::Retrying => MessageId::SessionRuntimeRetrying,
        RuntimeState::Compacting => MessageId::SessionRuntimeCompacting,
        RuntimeState::Stopping => MessageId::SessionRuntimeStopping,
        RuntimeState::Crashed { .. } => MessageId::SessionRuntimeCrashed,
    }
}

pub(in crate::panel) fn phase(phase: &ConversationPhase) -> Option<MessageId> {
    Some(match phase {
        ConversationPhase::Settled => return None,
        ConversationPhase::Queued => MessageId::SessionPhaseQueued,
        ConversationPhase::Streaming => MessageId::SessionPhaseStreaming,
        ConversationPhase::Retrying => MessageId::SessionPhaseRetrying,
        ConversationPhase::Compacting => MessageId::SessionPhaseCompacting,
        ConversationPhase::WaitingForInput => MessageId::SessionPhaseWaiting,
        ConversationPhase::Failed => MessageId::SessionPhaseFailed,
        ConversationPhase::Aborted => MessageId::SessionPhaseAborted,
    })
}

pub(in crate::panel) fn activity_state(state: ActivityState) -> MessageId {
    match state {
        ActivityState::Queued => MessageId::SessionActivityQueued,
        ActivityState::Running => MessageId::SessionActivityRunning,
        ActivityState::WaitingForInput => MessageId::SessionActivityWaiting,
        ActivityState::Succeeded => MessageId::SessionActivityDone,
        ActivityState::Failed => MessageId::SessionActivityFailed,
        ActivityState::Cancelled => MessageId::SessionActivityCancelled,
        ActivityState::Interrupted => MessageId::SessionActivityInterrupted,
    }
}

pub(in crate::panel) fn role(role: &MessageRole) -> Option<MessageId> {
    Some(match role {
        MessageRole::System => MessageId::SessionMessageRoleSystem,
        MessageRole::User => MessageId::SessionMessageRoleUser,
        MessageRole::Assistant => MessageId::SessionMessageRoleAssistant,
        MessageRole::ToolResult => MessageId::SessionMessageRoleToolResult,
        MessageRole::BashExecution => MessageId::SessionMessageRoleBash,
        MessageRole::BranchSummary => MessageId::SessionMessageRoleBranchSummary,
        MessageRole::CompactionSummary => MessageId::SessionMessageRoleCompactionSummary,
        MessageRole::Custom(_) | MessageRole::Unknown(_) => return None,
    })
}

pub(in crate::panel) fn extension_method(method: &ExtensionMethod) -> MessageId {
    match method {
        ExtensionMethod::Select => MessageId::SessionExtensionSelect,
        ExtensionMethod::Confirm => MessageId::SessionExtensionConfirm,
        ExtensionMethod::Input => MessageId::SessionExtensionInput,
        ExtensionMethod::Editor => MessageId::SessionExtensionEditor,
    }
}
