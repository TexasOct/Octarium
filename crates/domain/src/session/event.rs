use serde_json::Value;

use super::message::{
    ExtensionNotificationLevel, ExtensionRequest, MessageDelta, NormalizedMessage,
};

/// Adapter-normalized retry scheduling facts. Unknown or malformed source
/// values stay absent; the retained raw event remains inspection evidence only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RetryInfo {
    pub attempt: Option<u64>,
    pub max_attempts: Option<u64>,
    pub delay_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SessionEvent {
    SessionInfoChanged {
        name: Option<String>,
    },
    ThinkingLevelChanged {
        level: String,
    },
    AgentStart,
    AgentEnd {
        will_retry: bool,
    },
    AgentSettled,
    PlanUpdated(super::plan::SessionPlan),
    /// Absolute counters; replay and duplicate events never add usage.
    UsageUpdated(super::usage::UsageSnapshot),
    /// Exact source operation observation, independent of an optional summary.
    CompactionObserved {
        source_id: String,
        state: super::activity::ActivityState,
        raw: Value,
    },
    TurnStart,
    TurnEnd {
        raw: Value,
    },
    MessageStart {
        message: NormalizedMessage,
    },
    MessageUpdate {
        delta: MessageDelta,
    },
    MessageEnd {
        message: NormalizedMessage,
    },
    /// Committed source entry observed outside an authoritative history response.
    EntryAppended {
        entry: super::history::SessionEntry,
    },
    ToolPresentationUpdated {
        tool_call_id: String,
        tool_name: String,
        presentation: super::tool::ToolPresentation,
    },
    ToolOutputUpdated {
        tool_call_id: String,
        tool_name: String,
        blocks: Vec<super::message::ContentBlock>,
        /// Output observed at an actual tool-end boundary, not a history receipt.
        final_output: bool,
    },
    ToolStart {
        tool_call_id: String,
        tool_name: String,
        args: Value,
    },
    ToolUpdate {
        tool_call_id: String,
        tool_name: String,
        partial_result: Value,
    },
    /// A source observation without a completion receipt (for example a turn
    /// ending while a tool remains incomplete). Does not create a result.
    ToolStateUpdated {
        tool_call_id: String,
        tool_name: String,
        state: super::activity::ActivityState,
    },
    /// The producer still owns (or has settled) a returned command process.
    ToolProcessExitPending {
        tool_call_id: String,
        tool_name: String,
        pending: bool,
    },
    HookObserved(super::hook::HookObservation),
    HookRetentionUpdated(super::hook::HookRetention),
    ToolEnd {
        state: super::activity::ActivityState,
        tool_call_id: String,
        tool_name: String,
        result: Value,
        is_error: bool,
        execution_duration: Option<std::time::Duration>,
        projection: Option<super::activity::ToolActivityProjection>,
    },
    QueueUpdate {
        steering: Vec<String>,
        follow_up: Vec<String>,
    },
    RetryStart {
        retry: RetryInfo,
        raw: Value,
    },
    RetryEnd {
        state: super::activity::ActivityState,
        success: bool,
        raw: Value,
    },
    CompactionStart {
        raw: Value,
    },
    CompactionEnd {
        state: super::activity::ActivityState,
        result: Option<NormalizedMessage>,
        aborted: bool,
        will_retry: bool,
        error_message: Option<String>,
        raw: Value,
    },
    ExtensionRequest(ExtensionRequest),
    /// The producer cleared this exact blocking request without a host answer.
    /// This does not end the turn or resolve a replacement request.
    ExtensionRequestResolved {
        id: String,
    },
    Subagents(super::subagents::SubagentEvent),
    SessionLiveness(super::subagents::SessionLiveness),
    ExtensionNotification {
        message: String,
        level: ExtensionNotificationLevel,
        raw: Value,
    },
    ExtensionStatus {
        key: String,
        text: Option<String>,
        raw: Value,
    },
    ExtensionWidget {
        key: String,
        lines: Option<Vec<String>>,
        placement: Option<String>,
        raw: Value,
    },
    ExtensionTitle {
        title: String,
        raw: Value,
    },
    ExtensionEditorText {
        text: String,
        raw: Value,
    },
    ExtensionError {
        message: String,
        event_type: Option<String>,
        raw: Value,
    },
    BashUpdate {
        activity_id: String,
        raw: Value,
    },
    Diagnostic {
        message: String,
        origin: super::conversation::DiagnosticOrigin,
    },
    Unknown {
        event_type: Option<String>,
        raw: Value,
    },
}
