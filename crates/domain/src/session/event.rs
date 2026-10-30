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
    ToolEnd {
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
        success: bool,
        raw: Value,
    },
    CompactionStart {
        raw: Value,
    },
    CompactionEnd {
        result: Option<NormalizedMessage>,
        aborted: bool,
        will_retry: bool,
        error_message: Option<String>,
        raw: Value,
    },
    ExtensionRequest(ExtensionRequest),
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
