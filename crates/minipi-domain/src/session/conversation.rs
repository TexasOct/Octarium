use super::activity::ActivityState;
use super::message::{ExtensionNotificationLevel, NormalizedMessage};
use serde_json::Value;

/// Where a stream diagnostic came from.
///
/// Retryability is a property of this origin, never of the message text or of a
/// translated label: a row can only offer an action its origin actually
/// supports. A new retryable failure adds a variant here and tags its emission
/// site; existing text keeps rendering unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticOrigin {
    /// Model catalog discovery failed: the offline SDK read or a runtime
    /// `get_available_models` request. The panel can re-run it with
    /// `SettingsIntent::Refresh`.
    ModelDiscovery,
    /// Malformed Pi records, stderr lines, command delivery failures, session
    /// transitions, extension errors, and other diagnostics with no retry path.
    Unspecified,
}

impl DiagnosticOrigin {
    /// Whether the panel has a command path that re-runs the failed work.
    pub const fn is_retryable(self) -> bool {
        matches!(self, Self::ModelDiscovery)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TimelineItem {
    Message(NormalizedMessage),
    HistoryMessage(NormalizedMessage),
    Marker(TimelineMarker),
    Notification {
        message: String,
        level: ExtensionNotificationLevel,
    },
    Diagnostic {
        message: String,
        origin: DiagnosticOrigin,
    },
    Unknown(UnknownTimelineItem),
}

impl TimelineItem {
    pub(super) fn is_history_derived(&self) -> bool {
        match self {
            Self::HistoryMessage(_) => true,
            Self::Marker(marker) => marker.source == TimelineSource::History,
            Self::Unknown(item) => item.source == TimelineSource::History,
            Self::Message(_) | Self::Notification { .. } | Self::Diagnostic { .. } => false,
        }
    }

    pub(super) fn replaces_live_projection(&self, candidate: &Self) -> bool {
        match (self, candidate) {
            (Self::HistoryMessage(history), Self::Message(live)) => {
                if history.raw == live.raw {
                    return true;
                }
                if !matches!(
                    history.raw.get("type").and_then(Value::as_str),
                    Some("custom_message" | "branch_summary" | "compaction")
                ) {
                    return false;
                }

                history.role == live.role
                    && history.visibility == live.visibility
                    && history.blocks == live.blocks
                    && history.tool_call_id == live.tool_call_id
                    && history.tool_name == live.tool_name
                    && history.is_error == live.is_error
                    && history.stop_reason == live.stop_reason
                    && history.custom_type == live.custom_type
                    && history.details == live.details
            }
            (Self::Marker(history), Self::Marker(live)) => {
                history.source == TimelineSource::History
                    && live.source == TimelineSource::Live
                    && history.kind == live.kind
                    && history.title == live.title
                    && history.detail == live.detail
                    && history.state == live.state
                    && history.raw == live.raw
            }
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineSource {
    History,
    Live,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerKind {
    ModelChange,
    ThinkingLevelChange,
    BackgroundTask,
    Subagent,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TimelineMarker {
    pub id: String,
    pub kind: MarkerKind,
    pub title: String,
    pub detail: Option<String>,
    pub state: Option<ActivityState>,
    pub raw: Option<Value>,
    pub source: TimelineSource,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UnknownTimelineItem {
    pub label: String,
    pub raw: Value,
    pub source: TimelineSource,
}

impl UnknownTimelineItem {
    pub(super) fn history(entry_type: Option<String>, raw: Value) -> Self {
        let label = entry_type
            .map(|entry_type| format!("Unknown Pi entry: {entry_type}"))
            .unwrap_or_else(|| "Unknown Pi entry".into());
        Self {
            label,
            raw,
            source: TimelineSource::History,
        }
    }

    pub(super) fn live(raw: Value) -> Self {
        let label = raw
            .get("type")
            .and_then(Value::as_str)
            .map(|event_type| format!("Unknown Pi event: {event_type}"))
            .unwrap_or_else(|| "Unknown Pi event".into());
        Self {
            label,
            raw,
            source: TimelineSource::Live,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum ConversationPhase {
    #[default]
    Settled,
    Queued,
    Streaming,
    Retrying,
    Compacting,
    WaitingForInput,
    Failed,
    Aborted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryApplyMode {
    Full,
    Incremental,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryEffect {
    SessionName(Option<String>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConversationDrafts {
    pub prompt: String,
    pub steer: String,
    pub follow_up: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionWidgetState {
    pub lines: Vec<String>,
    pub placement: Option<String>,
}
