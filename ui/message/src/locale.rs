//! Per-panel localization and presentation-only mapping of semantic states.
use std::sync::{Arc, Mutex};

use octarium_domain::session::message::{ExtensionMethod, MessageRole};

use crate::{
    domain::{ActivityState, ConversationPhase, RuntimeState, settings::locale::SupportedLocale},
    i18n::{
        I18n,
        message::{MessageId, UiText, UiValue},
    },
};

#[derive(Clone)]
pub struct SessionLocale(Arc<Mutex<I18n>>);

impl SessionLocale {
    pub fn new(locale: SupportedLocale) -> Self {
        Self(Arc::new(Mutex::new(I18n::new(locale))))
    }

    pub fn set_locale(&self, locale: SupportedLocale) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_locale(locale);
    }

    pub fn locale(&self) -> SupportedLocale {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).locale()
    }

    pub fn text(&self, id: MessageId) -> String {
        self.tr(id, &[])
    }

    pub fn tr(&self, id: MessageId, args: &[(&'static str, UiValue)]) -> String {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .tr(id, args)
    }

    pub fn render(&self, text: &UiText) -> String {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .render(text)
    }
}

pub fn runtime(state: &RuntimeState) -> MessageId {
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

pub fn phase(phase: &ConversationPhase) -> Option<MessageId> {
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

pub fn activity_state(state: ActivityState) -> MessageId {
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

pub fn hook_state(state: octarium_domain::session::hook::HookState, live: bool) -> MessageId {
    use octarium_domain::session::hook::HookState;
    match state {
        HookState::Running if !live => MessageId::SessionHookObservedRunning,
        HookState::Running => MessageId::SessionHookRunning,
        HookState::Completed => MessageId::SessionHookCompleted,
        HookState::Failed => MessageId::SessionHookFailed,
        HookState::Blocked => MessageId::SessionHookBlocked,
        HookState::Stopped => MessageId::SessionHookStopped,
    }
}

pub fn role(role: &MessageRole) -> Option<MessageId> {
    Some(match role {
        MessageRole::System => MessageId::SessionRoleSystem,
        MessageRole::User => MessageId::SessionRoleUser,
        MessageRole::Assistant => MessageId::SessionRoleAssistant,
        MessageRole::ToolResult => MessageId::SessionRoleToolResult,
        MessageRole::BashExecution => MessageId::SessionRoleBash,
        MessageRole::BranchSummary => MessageId::SessionRoleBranchSummary,
        MessageRole::CompactionSummary => MessageId::SessionRoleCompactionSummary,
        MessageRole::Custom(_) | MessageRole::Unknown(_) => return None,
    })
}

/// Original information-kind label, independent of native icons or painting.
/// Keep result-only tools distinct from invocations and preserve reported hook
/// and notification semantics instead of substituting generic native titles.
pub fn information(info: &crate::presentation::InformationModel, locale: &SessionLocale) -> String {
    use octarium_domain::session::message::ExtensionNotificationLevel as Level;

    use crate::presentation::{InformationKind as K, SectionKind};
    match &info.kind {
        K::ExecutionCode | K::CodePreview => locale.text(MessageId::SessionPayloadCode),
        K::Tool => locale.text(
            if info
                .sections
                .iter()
                .any(|section| section.kind == SectionKind::Input)
            {
                MessageId::SessionKindTool
            } else {
                MessageId::SessionRoleToolResult
            },
        ),
        K::Terminal => locale.text(MessageId::SessionRoleBash),
        K::Hook { state, live } => format!(
            "{} · {}",
            locale.text(MessageId::SessionHook),
            locale.text(hook_state(*state, *live))
        ),
        K::HookRetention { omitted } => locale.tr(
            MessageId::SessionHookRetention,
            &[("count", UiValue::Text(omitted.to_string()))],
        ),
        K::Compaction => locale.text(if info.state == Some(ActivityState::Running) {
            MessageId::SessionCompactionRunning
        } else {
            MessageId::SessionCompactionTitle
        }),
        K::Thinking => locale.text(MessageId::SessionThinking),
        K::Notice(Level::Info) => locale.text(MessageId::SessionNotificationInfo),
        K::Notice(Level::Warning) => locale.text(MessageId::SessionNotificationWarning),
        K::Notice(Level::Error) => locale.text(MessageId::SessionNotificationError),
        K::Notice(Level::Unknown(level)) => locale.tr(
            MessageId::SessionNotificationUnknown,
            &[("level", UiValue::Text(level.clone()))],
        ),
        K::SupervisorNotice(notice) => {
            use octarium_domain::session::message::SupervisorNoticeReason as R;
            locale.text(match notice.reason {
                R::Decision => MessageId::SessionSupervisorDecision,
                R::Interview => MessageId::SessionSupervisorInterview,
                R::Progress => MessageId::SessionSupervisorProgress,
            })
        }
        K::MessageNotice(notice) => {
            use octarium_domain::session::message::MessageNoticeKind as K;
            locale.text(match notice.kind {
                K::Info => MessageId::SessionNotificationInfo,
                K::Attention => MessageId::SessionNoticeAttention,
                K::LongRunning => MessageId::SessionNoticeLongRunning,
                K::Result => MessageId::SessionNoticeResult,
                K::DeliveryFailed => MessageId::SessionNoticeDeliveryFailed,
                K::DeliveryPartial => MessageId::SessionNoticeDeliveryPartial,
                K::DeliveryRecovered => MessageId::SessionNoticeDeliveryRecovered,
            })
        }
        K::Diagnostic(_) => locale.text(MessageId::SessionDiagnostic),
        K::MessageError => locale.text(MessageId::SessionMessageError),
        K::Marker(_) => info.label.clone().unwrap_or_default(),
        K::Image => locale.text(MessageId::SessionImageUnknownType),
        K::Raw => locale.text(MessageId::SessionRawRecord),
        K::Message(message_role) => role(message_role)
            .map(|id| locale.text(id))
            .unwrap_or_else(|| message_role.label().to_owned()),
    }
}

/// Format only neutral adapter-supplied display facts. Neither producer prose
/// nor raw detail JSON determines available controls or execution state.
pub(super) fn notice_summary(
    notice: &octarium_domain::session::message::MessageNotice,
    locale: &SessionLocale,
) -> String {
    use octarium_domain::session::message::{MessageNoticeFact as F, MessageNoticeOutcome as O};
    let mut facts = notice
        .summary
        .iter()
        .take(3)
        .map(|fact| match fact {
            F::Text(text) => crate::tool_summary::bounded(text),
            F::Duration(elapsed) => crate::work_time::duration_text(*elapsed),
            F::Outcome { subject, outcome } => format!(
                "{} · {}",
                crate::tool_summary::bounded(subject),
                locale.text(match outcome {
                    O::Completed => MessageId::SessionNoticeOutcomeCompleted,
                    O::Failed => MessageId::SessionNoticeOutcomeFailed,
                    O::Paused => MessageId::SessionNoticeOutcomePaused,
                    O::Stopped => MessageId::SessionNoticeOutcomeStopped,
                })
            ),
        })
        .filter(|fact| !fact.is_empty())
        .collect::<Vec<_>>();
    if notice.summary.len() > 3 {
        facts.push(locale.tr(
            MessageId::SessionNoticeMore,
            &[(
                "count",
                UiValue::Unsigned((notice.summary.len() - 3) as u64),
            )],
        ));
    }
    facts.join(" · ")
}

pub fn extension_method(method: &ExtensionMethod) -> MessageId {
    match method {
        ExtensionMethod::Select => MessageId::SessionExtensionSelect,
        ExtensionMethod::Confirm => MessageId::SessionExtensionConfirm,
        ExtensionMethod::Input => MessageId::SessionExtensionInput,
        ExtensionMethod::Editor => MessageId::SessionExtensionEditor,
    }
}
