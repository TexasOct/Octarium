//! Owned mirrors for conversation, transcript, history and activity payloads.
//!
//! These types define the wire vocabulary independently of the domain. Raw
//! producer JSON stays a [`serde_json::Value`], while clocks are represented as
//! bounded elapsed/remaining milliseconds relative to the encoding instant.

use std::{collections::BTreeMap, time::Instant};

use octarium_domain::session::{
    activity as domain_activity, conversation as domain_conversation, history as domain_history,
    hook as domain_hook, message as domain_message, plan as domain_plan,
    projection::{StreamingBlock, StreamingText},
    tool as domain_tool, usage as domain_usage,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use self::subagents::{WireRetainedObservation, WireSessionLiveness, WireSubagentSnapshot};
use crate::{
    clock::{WireElapsedMs, WireRemainingMs},
    error::WireBackendError,
};

mod history_page;
pub use history_page::*;
mod history_preview;
pub mod subagents;

pub use history_preview::*;

macro_rules! unit_enum_conversions {
    ($wire:ident, $domain:ty, [$($variant:ident),+ $(,)?]) => {
        impl From<&$domain> for $wire {
            fn from(value: &$domain) -> Self {
                match value {
                    $(<$domain>::$variant => Self::$variant,)+
                }
            }
        }
        impl From<$domain> for $wire {
            fn from(value: $domain) -> Self {
                (&value).into()
            }
        }
        impl From<$wire> for $domain {
            fn from(value: $wire) -> Self {
                match value {
                    $($wire::$variant => Self::$variant,)+
                }
            }
        }
    };
}

mod notice;
pub use notice::*;
mod patch;
pub use patch::*;

/// An image attached to a prompt, steer or follow-up draft.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WirePromptImage {
    pub mime_type: String,
    /// Base64 payload exactly as the client supplied it.
    pub data: String,
    pub display_name: Option<String>,
}

impl From<&octarium_domain::session::PromptImage> for WirePromptImage {
    fn from(value: &octarium_domain::session::PromptImage) -> Self {
        Self {
            mime_type: value.mime_type.clone(),
            data: value.data.to_string(),
            display_name: value.display_name.clone(),
        }
    }
}

impl From<WirePromptImage> for octarium_domain::session::PromptImage {
    fn from(value: WirePromptImage) -> Self {
        Self {
            mime_type: value.mime_type,
            data: value.data.into(),
            display_name: value.display_name,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireBlockIdentity {
    Text,
    Thinking,
    Tool(String),
    Image,
    Unknown,
}

impl From<&octarium_domain::session::provenance::BlockIdentity> for WireBlockIdentity {
    fn from(value: &octarium_domain::session::provenance::BlockIdentity) -> Self {
        match value {
            octarium_domain::session::provenance::BlockIdentity::Text => Self::Text,
            octarium_domain::session::provenance::BlockIdentity::Thinking => Self::Thinking,
            octarium_domain::session::provenance::BlockIdentity::Tool(id) => Self::Tool(id.clone()),
            octarium_domain::session::provenance::BlockIdentity::Image => Self::Image,
            octarium_domain::session::provenance::BlockIdentity::Unknown => Self::Unknown,
        }
    }
}

impl From<WireBlockIdentity> for octarium_domain::session::provenance::BlockIdentity {
    fn from(value: WireBlockIdentity) -> Self {
        match value {
            WireBlockIdentity::Text => Self::Text,
            WireBlockIdentity::Thinking => Self::Thinking,
            WireBlockIdentity::Tool(id) => Self::Tool(id),
            WireBlockIdentity::Image => Self::Image,
            WireBlockIdentity::Unknown => Self::Unknown,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireStreamEpoch {
    pub epoch: u64,
    pub generation: Option<u64>,
    pub producer_message_id: Option<String>,
    pub role: WireMessageRole,
    pub tool_call_id: Option<String>,
    pub tool_name: Option<String>,
    pub is_error: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireCompletionHandoff {
    pub stream: WireStreamEpoch,
    pub timeline_index: usize,
    #[serde(with = "crate::numeric_map")]
    pub blocks: BTreeMap<usize, WireBlockIdentity>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireTranscriptSnapshot {
    pub sources: u64,
    pub stream: u64,
    pub active: Option<WireStreamEpoch>,
    pub retained: Option<WireStreamEpoch>,
    pub completed: Vec<WireCompletionHandoff>,
}

impl From<&octarium_domain::session::provenance::TranscriptSnapshot> for WireTranscriptSnapshot {
    fn from(value: &octarium_domain::session::provenance::TranscriptSnapshot) -> Self {
        Self {
            sources: value.sources,
            stream: value.stream,
            active: value.active.as_ref().map(WireStreamEpoch::from),
            retained: value.retained.as_ref().map(WireStreamEpoch::from),
            completed: value
                .completed
                .iter()
                .map(WireCompletionHandoff::from)
                .collect(),
        }
    }
}

impl From<WireTranscriptSnapshot> for octarium_domain::session::provenance::TranscriptSnapshot {
    fn from(value: WireTranscriptSnapshot) -> Self {
        Self {
            sources: value.sources,
            stream: value.stream,
            active: value.active.map(Into::into),
            retained: value.retained.map(Into::into),
            completed: value.completed.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<&octarium_domain::session::provenance::StreamEpoch> for WireStreamEpoch {
    fn from(value: &octarium_domain::session::provenance::StreamEpoch) -> Self {
        Self {
            epoch: value.epoch,
            generation: value.generation,
            producer_message_id: value.producer_message_id.clone(),
            role: WireMessageRole::from(&value.role),
            tool_call_id: value.tool_call_id.clone(),
            tool_name: value.tool_name.clone(),
            is_error: value.is_error,
        }
    }
}

impl From<WireStreamEpoch> for octarium_domain::session::provenance::StreamEpoch {
    fn from(value: WireStreamEpoch) -> Self {
        Self {
            epoch: value.epoch,
            generation: value.generation,
            producer_message_id: value.producer_message_id,
            role: value.role.into(),
            tool_call_id: value.tool_call_id,
            tool_name: value.tool_name,
            is_error: value.is_error,
        }
    }
}

impl From<&octarium_domain::session::provenance::CompletionHandoff> for WireCompletionHandoff {
    fn from(value: &octarium_domain::session::provenance::CompletionHandoff) -> Self {
        Self {
            stream: WireStreamEpoch::from(&value.stream),
            timeline_index: value.timeline_index,
            blocks: value
                .blocks
                .iter()
                .map(|(index, identity)| (*index, WireBlockIdentity::from(identity)))
                .collect(),
        }
    }
}

impl From<WireCompletionHandoff> for octarium_domain::session::provenance::CompletionHandoff {
    fn from(value: WireCompletionHandoff) -> Self {
        Self {
            stream: value.stream.into(),
            timeline_index: value.timeline_index,
            blocks: value
                .blocks
                .into_iter()
                .map(|(index, identity)| (index, identity.into()))
                .collect(),
        }
    }
}

impl WireTranscriptSnapshot {
    pub fn to_domain(&self) -> octarium_domain::session::provenance::TranscriptSnapshot {
        octarium_domain::session::provenance::TranscriptSnapshot {
            sources: self.sources,
            stream: self.stream,
            active: self.active.as_ref().map(|epoch| epoch.clone().into()),
            retained: self.retained.as_ref().map(|epoch| epoch.clone().into()),
            completed: self
                .completed
                .iter()
                .map(|handoff| handoff.clone().into())
                .collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireMessageRole {
    System,
    User,
    Assistant,
    ToolResult,
    BashExecution,
    Custom(String),
    BranchSummary,
    CompactionSummary,
    Unknown(String),
}

impl From<&domain_message::MessageRole> for WireMessageRole {
    fn from(value: &domain_message::MessageRole) -> Self {
        match value {
            domain_message::MessageRole::System => Self::System,
            domain_message::MessageRole::User => Self::User,
            domain_message::MessageRole::Assistant => Self::Assistant,
            domain_message::MessageRole::ToolResult => Self::ToolResult,
            domain_message::MessageRole::BashExecution => Self::BashExecution,
            domain_message::MessageRole::Custom(name) => Self::Custom(name.clone()),
            domain_message::MessageRole::BranchSummary => Self::BranchSummary,
            domain_message::MessageRole::CompactionSummary => Self::CompactionSummary,
            domain_message::MessageRole::Unknown(name) => Self::Unknown(name.clone()),
        }
    }
}

impl From<WireMessageRole> for domain_message::MessageRole {
    fn from(value: WireMessageRole) -> Self {
        match value {
            WireMessageRole::System => Self::System,
            WireMessageRole::User => Self::User,
            WireMessageRole::Assistant => Self::Assistant,
            WireMessageRole::ToolResult => Self::ToolResult,
            WireMessageRole::BashExecution => Self::BashExecution,
            WireMessageRole::Custom(name) => Self::Custom(name),
            WireMessageRole::BranchSummary => Self::BranchSummary,
            WireMessageRole::CompactionSummary => Self::CompactionSummary,
            WireMessageRole::Unknown(name) => Self::Unknown(name),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireMessageVisibility {
    Visible,
    Hidden,
}

unit_enum_conversions!(
    WireMessageVisibility,
    domain_message::MessageVisibility,
    [Visible, Hidden]
);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireHistoryReconciliation {
    #[default]
    ExactSource,
    NormalizedContent,
}

unit_enum_conversions!(
    WireHistoryReconciliation,
    domain_message::HistoryReconciliation,
    [ExactSource, NormalizedContent]
);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireExtensionNotificationLevel {
    Info,
    Warning,
    Error,
    Unknown(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireMessageDuration {
    pub elapsed_ms: WireElapsedMs,
    pub kind: WireMessageDurationKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireMessageDurationKind {
    ToolExecution,
    Response,
}

impl From<&domain_message::MessageDuration> for WireMessageDuration {
    fn from(value: &domain_message::MessageDuration) -> Self {
        match value {
            domain_message::MessageDuration::ToolExecution(elapsed) => Self {
                elapsed_ms: WireElapsedMs::saturating(*elapsed),
                kind: WireMessageDurationKind::ToolExecution,
            },
            domain_message::MessageDuration::Response(elapsed) => Self {
                elapsed_ms: WireElapsedMs::saturating(*elapsed),
                kind: WireMessageDurationKind::Response,
            },
        }
    }
}

impl From<WireMessageDuration> for domain_message::MessageDuration {
    fn from(value: WireMessageDuration) -> Self {
        match value.kind {
            WireMessageDurationKind::ToolExecution => {
                Self::ToolExecution(value.elapsed_ms.duration())
            }
            WireMessageDurationKind::Response => Self::Response(value.elapsed_ms.duration()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireCompactionBoundary {
    pub first_kept_entry_id: String,
    pub tokens_before: u64,
}

impl From<&domain_message::CompactionBoundary> for WireCompactionBoundary {
    fn from(value: &domain_message::CompactionBoundary) -> Self {
        Self {
            first_kept_entry_id: value.first_kept_entry_id.clone(),
            tokens_before: value.tokens_before,
        }
    }
}

impl From<WireCompactionBoundary> for domain_message::CompactionBoundary {
    fn from(value: WireCompactionBoundary) -> Self {
        Self {
            first_kept_entry_id: value.first_kept_entry_id,
            tokens_before: value.tokens_before,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum WireContentBlock<T = String> {
    Text(T),
    Thinking(T),
    ToolCall {
        id: String,
        name: String,
        arguments: Value,
        argument_buffer: T,
    },
    Image {
        mime_type: Option<String>,
        data: Option<String>,
    },
    Unknown(Value),
}

impl<T> WireContentBlock<T> {
    fn map_text<U>(self, map: impl FnOnce(T) -> U) -> WireContentBlock<U> {
        match self {
            Self::Text(text) => WireContentBlock::Text(map(text)),
            Self::Thinking(text) => WireContentBlock::Thinking(map(text)),
            Self::ToolCall {
                id,
                name,
                arguments,
                argument_buffer,
            } => WireContentBlock::ToolCall {
                id,
                name,
                arguments,
                argument_buffer: map(argument_buffer),
            },
            Self::Image { mime_type, data } => WireContentBlock::Image { mime_type, data },
            Self::Unknown(value) => WireContentBlock::Unknown(value),
        }
    }
}

impl<T: Clone> From<&domain_message::MessageBlock<T>> for WireContentBlock<T> {
    fn from(value: &domain_message::MessageBlock<T>) -> Self {
        match value {
            domain_message::MessageBlock::Text(text) => Self::Text(text.clone()),
            domain_message::MessageBlock::Thinking(text) => Self::Thinking(text.clone()),
            domain_message::MessageBlock::ToolCall {
                id,
                name,
                arguments,
                argument_buffer,
            } => Self::ToolCall {
                id: id.clone(),
                name: name.clone(),
                arguments: arguments.clone(),
                argument_buffer: argument_buffer.clone(),
            },
            domain_message::MessageBlock::Image { mime_type, data } => Self::Image {
                mime_type: mime_type.clone(),
                data: data.clone(),
            },
            domain_message::MessageBlock::Unknown(value) => Self::Unknown(value.clone()),
        }
    }
}

impl<T> From<WireContentBlock<T>> for domain_message::MessageBlock<T> {
    fn from(value: WireContentBlock<T>) -> Self {
        match value {
            WireContentBlock::Text(text) => Self::Text(text),
            WireContentBlock::Thinking(text) => Self::Thinking(text),
            WireContentBlock::ToolCall {
                id,
                name,
                arguments,
                argument_buffer,
            } => Self::ToolCall {
                id,
                name,
                arguments,
                argument_buffer,
            },
            WireContentBlock::Image { mime_type, data } => Self::Image { mime_type, data },
            WireContentBlock::Unknown(value) => Self::Unknown(value),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireExtensionMethod {
    Select,
    Confirm,
    Input,
    Editor,
}

unit_enum_conversions!(
    WireExtensionMethod,
    domain_message::ExtensionMethod,
    [Select, Confirm, Input, Editor]
);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireExtensionRequest {
    pub id: String,
    pub method: WireExtensionMethod,
    pub title: Option<String>,
    pub message: Option<String>,
    pub options: Vec<String>,
    pub placeholder: Option<String>,
    pub prefill: Option<String>,
    pub timeout_ms: Option<u64>,
    pub raw: Value,
}

impl From<&domain_message::ExtensionRequest> for WireExtensionRequest {
    fn from(value: &domain_message::ExtensionRequest) -> Self {
        Self {
            id: value.id.clone(),
            method: WireExtensionMethod::from(&value.method),
            title: value.title.clone(),
            message: value.message.clone(),
            options: value.options.clone(),
            placeholder: value.placeholder.clone(),
            prefill: value.prefill.clone(),
            timeout_ms: value.timeout_ms,
            raw: value.raw.clone(),
        }
    }
}

impl From<WireExtensionRequest> for domain_message::ExtensionRequest {
    fn from(value: WireExtensionRequest) -> Self {
        Self {
            id: value.id,
            method: value.method.into(),
            title: value.title,
            message: value.message,
            options: value.options,
            placeholder: value.placeholder,
            prefill: value.prefill,
            timeout_ms: value.timeout_ms,
            raw: value.raw,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WireToolCategory {
    Read,
    Write,
    Edit,
    Search,
    Execute,
    Network,
    Delegate,
    Plan,
    Review,
    #[default]
    Generic,
}

unit_enum_conversions!(
    WireToolCategory,
    domain_tool::ToolCategory,
    [
        Read, Write, Edit, Search, Execute, Network, Delegate, Plan, Review, Generic
    ]
);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireTerminalOrigin {
    Agent,
    UserShell,
    Startup,
    Interaction,
}

unit_enum_conversions!(
    WireTerminalOrigin,
    domain_tool::TerminalOrigin,
    [Agent, UserShell, Startup, Interaction]
);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireTerminalObservation {
    pub process_id: Option<String>,
    pub origin: Option<WireTerminalOrigin>,
    pub last_input: Option<String>,
}

impl From<&domain_tool::TerminalObservation> for WireTerminalObservation {
    fn from(value: &domain_tool::TerminalObservation) -> Self {
        Self {
            process_id: value.process_id.clone(),
            origin: value.origin.map(|origin| origin.into()),
            last_input: value.last_input.clone(),
        }
    }
}

impl From<WireTerminalObservation> for domain_tool::TerminalObservation {
    fn from(value: WireTerminalObservation) -> Self {
        Self {
            process_id: value.process_id,
            origin: value.origin.map(Into::into),
            last_input: value.last_input,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireActivityState {
    Queued,
    Running,
    WaitingForInput,
    Succeeded,
    Failed,
    Cancelled,
    Interrupted,
}

unit_enum_conversions!(
    WireActivityState,
    domain_activity::ActivityState,
    [
        Queued,
        Running,
        WaitingForInput,
        Succeeded,
        Failed,
        Cancelled,
        Interrupted,
    ]
);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireToolPresentation {
    pub category: WireToolCategory,
    pub target: Option<String>,
    pub preview: String,
    pub command: Option<String>,
    pub execution_sources: Vec<String>,
    pub state: Option<WireActivityState>,
    pub terminal: Option<WireTerminalObservation>,
}

impl Default for WireToolPresentation {
    fn default() -> Self {
        Self {
            category: WireToolCategory::Generic,
            target: None,
            preview: String::new(),
            command: None,
            execution_sources: Vec::new(),
            state: None,
            terminal: None,
        }
    }
}

impl From<&domain_tool::ToolPresentation> for WireToolPresentation {
    fn from(value: &domain_tool::ToolPresentation) -> Self {
        Self {
            category: value.category.into(),
            target: value.target.clone(),
            preview: value.preview.clone(),
            command: value.command.clone(),
            execution_sources: value.execution_sources.clone(),
            state: value.state.map(|state| state.into()),
            terminal: value.terminal.as_ref().map(WireTerminalObservation::from),
        }
    }
}

impl From<WireToolPresentation> for domain_tool::ToolPresentation {
    fn from(value: WireToolPresentation) -> Self {
        let mut presentation = domain_tool::ToolPresentation::default();
        presentation.category = value.category.into();
        presentation.target = value.target;
        presentation.preview = value.preview;
        presentation.command = value.command;
        presentation.execution_sources = value.execution_sources;
        presentation.state = value.state.map(Into::into);
        presentation.terminal = value.terminal.map(Into::into);
        presentation
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireDetachedActivityKind {
    BackgroundTask,
    Subagent,
}

unit_enum_conversions!(
    WireDetachedActivityKind,
    domain_activity::DetachedActivityKind,
    [BackgroundTask, Subagent]
);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireDetachedActivityState {
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
    Interrupted,
}

unit_enum_conversions!(
    WireDetachedActivityState,
    domain_activity::DetachedActivityState,
    [Queued, Running, Succeeded, Failed, Cancelled, Interrupted]
);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireDetachedActivitySnapshot {
    pub kind: WireDetachedActivityKind,
    pub external_id: String,
    pub label: String,
    pub state: WireDetachedActivityState,
    pub source_tool_call_id: Option<String>,
    pub output_path: Option<String>,
    pub error: Option<String>,
    pub details: Value,
}

impl From<&domain_activity::DetachedActivitySnapshot> for WireDetachedActivitySnapshot {
    fn from(value: &domain_activity::DetachedActivitySnapshot) -> Self {
        Self {
            kind: value.kind.into(),
            external_id: value.external_id.clone(),
            label: value.label.clone(),
            state: value.state.into(),
            source_tool_call_id: value.source_tool_call_id.clone(),
            output_path: value.output_path.clone(),
            error: value.error.clone(),
            details: value.details.clone(),
        }
    }
}

impl From<WireDetachedActivitySnapshot> for domain_activity::DetachedActivitySnapshot {
    fn from(value: WireDetachedActivitySnapshot) -> Self {
        Self {
            kind: value.kind.into(),
            external_id: value.external_id,
            label: value.label,
            state: value.state.into(),
            source_tool_call_id: value.source_tool_call_id,
            output_path: value.output_path,
            error: value.error,
            details: value.details,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireToolActivityProjection {
    pub snapshots: Vec<WireDetachedActivitySnapshot>,
    pub replaces_tool_activity: bool,
}

impl From<&domain_activity::ToolActivityProjection> for WireToolActivityProjection {
    fn from(value: &domain_activity::ToolActivityProjection) -> Self {
        Self {
            snapshots: value.snapshots.iter().map(Into::into).collect(),
            replaces_tool_activity: value.replaces_tool_activity,
        }
    }
}

impl From<WireToolActivityProjection> for domain_activity::ToolActivityProjection {
    fn from(value: WireToolActivityProjection) -> Self {
        Self {
            snapshots: value.snapshots.into_iter().map(Into::into).collect(),
            replaces_tool_activity: value.replaces_tool_activity,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WirePayloadCoverage {
    pub additional: Vec<Value>,
    pub owns_payload: bool,
}

impl From<&domain_message::PayloadCoverage> for WirePayloadCoverage {
    fn from(value: &domain_message::PayloadCoverage) -> Self {
        Self {
            additional: value.additional().to_vec(),
            owns_payload: value.owns_payload(),
        }
    }
}

impl From<WirePayloadCoverage> for domain_message::PayloadCoverage {
    fn from(value: WirePayloadCoverage) -> Self {
        if value.owns_payload {
            domain_message::PayloadCoverage::source_envelope()
        } else {
            domain_message::PayloadCoverage::normalized(value.additional)
        }
    }
}

/// One immutable normalized message, explicit and owned.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireNormalizedMessage {
    pub source_entry_id: Option<String>,
    pub producer_message_id: Option<String>,
    pub observation_sequence: Option<u64>,
    #[serde(with = "crate::numeric_map")]
    pub block_sequences: BTreeMap<usize, u64>,
    pub model_identity: Option<(String, Option<String>)>,
    /// Producer-reported creation instant, Unix epoch milliseconds.
    pub reported_at_ms: Option<u64>,
    pub reported_duration: Option<WireMessageDuration>,
    pub context_tokens: Option<u64>,
    pub compaction_boundary: Option<WireCompactionBoundary>,
    pub role: WireMessageRole,
    pub state: Option<WireActivityState>,
    pub annotation: bool,
    pub title_eligible: bool,
    pub history_reconciliation: WireHistoryReconciliation,
    pub visibility: WireMessageVisibility,
    pub blocks: Vec<WireContentBlock>,
    pub tool_call_id: Option<String>,
    pub tool_name: Option<String>,
    pub tool_presentations: BTreeMap<String, WireToolPresentation>,
    pub result_presentation: Option<WireToolPresentation>,
    #[serde(with = "crate::numeric_map")]
    pub execution_ranges: BTreeMap<usize, Vec<WireTextRange>>,
    pub is_error: bool,
    pub stop_reason: Option<String>,
    pub error_message: Option<String>,
    pub custom_type: Option<String>,
    /// Optional display evidence; source content remains available without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<WireMessageNotice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supervisor_notice: Option<WireSupervisorNotice>,
    pub details: Option<Value>,
    pub raw: Value,
    pub command: Option<String>,
    pub coverage: WirePayloadCoverage,
    pub detached_tool: Option<WireToolActivityProjection>,
    pub detached_custom: Option<Vec<WireDetachedActivitySnapshot>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireTextRange {
    pub start: usize,
    pub end: usize,
}

impl From<&domain_message::NormalizedMessage> for WireNormalizedMessage {
    fn from(value: &domain_message::NormalizedMessage) -> Self {
        Self {
            source_entry_id: value.source_entry_id.clone(),
            producer_message_id: value.producer_message_id.clone(),
            observation_sequence: value.observation_sequence,
            block_sequences: value.block_sequences.clone(),
            model_identity: value.model_identity.clone(),
            reported_at_ms: value
                .reported_at
                .map(domain_message::MessageTimestamp::as_millis),
            reported_duration: value.reported_duration.as_ref().map(Into::into),
            context_tokens: value.context_tokens,
            compaction_boundary: value.compaction_boundary.as_ref().map(Into::into),
            role: WireMessageRole::from(&value.role),
            state: value.state.map(Into::into),
            annotation: value.annotation,
            title_eligible: value.title_eligible,
            history_reconciliation: value.history_reconciliation.into(),
            visibility: value.visibility.clone().into(),
            blocks: value.blocks.iter().map(Into::into).collect(),
            tool_call_id: value.tool_call_id.clone(),
            tool_name: value.tool_name.clone(),
            tool_presentations: value
                .tool_presentations
                .iter()
                .map(|(key, presentation)| (key.clone(), presentation.into()))
                .collect(),
            result_presentation: value.result_presentation.as_ref().map(Into::into),
            execution_ranges: value
                .execution_ranges
                .iter()
                .map(|(index, ranges)| {
                    (
                        *index,
                        ranges
                            .iter()
                            .map(|range| WireTextRange {
                                start: range.start,
                                end: range.end,
                            })
                            .collect(),
                    )
                })
                .collect(),
            is_error: value.is_error,
            stop_reason: value.stop_reason.clone(),
            error_message: value.error_message.clone(),
            custom_type: value.custom_type.clone(),
            notice: value.notice.as_ref().map(Into::into),
            supervisor_notice: value.supervisor_notice.as_ref().map(Into::into),
            details: value.details.clone(),
            raw: value.raw.clone(),
            command: value.command.clone(),
            coverage: (&value.coverage).into(),
            detached_tool: value.detached_tool.as_ref().map(Into::into),
            detached_custom: value
                .detached_custom
                .as_ref()
                .map(|snapshots| snapshots.iter().map(Into::into).collect()),
        }
    }
}

impl From<WireNormalizedMessage> for domain_message::NormalizedMessage {
    fn from(value: WireNormalizedMessage) -> Self {
        let mut message = domain_message::NormalizedMessage::new(
            value.role.into(),
            value.blocks.into_iter().map(Into::into).collect(),
            value.raw,
        );
        message.source_entry_id = value.source_entry_id;
        message.producer_message_id = value.producer_message_id;
        message.observation_sequence = value.observation_sequence;
        message.block_sequences = value.block_sequences;
        message.model_identity = value.model_identity;
        message.reported_at = value
            .reported_at_ms
            .map(domain_message::MessageTimestamp::from_millis);
        message.reported_duration = value.reported_duration.map(Into::into);
        message.context_tokens = value.context_tokens;
        message.compaction_boundary = value.compaction_boundary.map(Into::into);
        message.state = value.state.map(Into::into);
        message.annotation = value.annotation;
        message.title_eligible = value.title_eligible;
        message.history_reconciliation = value.history_reconciliation.into();
        message.visibility = value.visibility.into();
        message.tool_call_id = value.tool_call_id;
        message.tool_name = value.tool_name;
        message.tool_presentations = value
            .tool_presentations
            .into_iter()
            .map(|(key, presentation)| (key, presentation.into()))
            .collect();
        message.result_presentation = value.result_presentation.map(Into::into);
        message.execution_ranges = value
            .execution_ranges
            .into_iter()
            .map(|(index, ranges)| {
                (
                    index,
                    ranges
                        .into_iter()
                        .map(|range| range.start..range.end)
                        .collect(),
                )
            })
            .collect();
        message.is_error = value.is_error;
        message.stop_reason = value.stop_reason;
        message.error_message = value.error_message;
        message.custom_type = value.custom_type;
        message.notice = value.notice.map(Into::into);
        message.supervisor_notice = value.supervisor_notice.map(Into::into);
        message.details = value.details;
        message.command = value.command;
        message.coverage = value.coverage.into();
        message.detached_tool = value.detached_tool.map(Into::into);
        message.detached_custom = value
            .detached_custom
            .map(|snapshots| snapshots.into_iter().map(Into::into).collect());
        message
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WireStreamingMessage {
    pub message: Option<WireNormalizedMessage>,
    pub closed: bool,
    pub state: Option<WireActivityState>,
    #[serde(with = "crate::numeric_map")]
    pub blocks: BTreeMap<usize, WireContentBlock<WireStreamingText>>,
    pub tool_presentations: BTreeMap<String, WireToolPresentation>,
    pub result_presentation: Option<WireToolPresentation>,
}

/// Shared live text serialized with the same JSON string shape as canonical text.
#[derive(Clone, Debug, PartialEq)]
pub struct WireStreamingText(StreamingText);

impl Serialize for WireStreamingText {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for WireStreamingText {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TextVisitor;

        impl serde::de::Visitor<'_> for TextVisitor {
            type Value = WireStreamingText;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a string")
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                Ok(WireStreamingText(value.into()))
            }

            fn visit_string<E: serde::de::Error>(self, value: String) -> Result<Self::Value, E> {
                Ok(WireStreamingText(value.into()))
            }
        }

        deserializer.deserialize_str(TextVisitor)
    }
}

impl From<&octarium_domain::session::projection::StreamingMessage> for WireStreamingMessage {
    fn from(value: &octarium_domain::session::projection::StreamingMessage) -> Self {
        Self {
            message: value.message.as_ref().map(Into::into),
            closed: value.closed,
            state: value.state.map(Into::into),
            blocks: value
                .blocks
                .iter()
                .map(|(index, block)| {
                    (
                        *index,
                        WireContentBlock::from(block).map_text(WireStreamingText),
                    )
                })
                .collect(),
            tool_presentations: value
                .tool_presentations
                .iter()
                .map(|(key, presentation)| (key.clone(), presentation.into()))
                .collect(),
            result_presentation: value.result_presentation.as_ref().map(Into::into),
        }
    }
}

impl From<WireStreamingMessage> for octarium_domain::session::projection::StreamingMessage {
    fn from(value: WireStreamingMessage) -> Self {
        Self {
            message: value.message.map(Into::into),
            closed: value.closed,
            state: value.state.map(Into::into),
            blocks: value
                .blocks
                .into_iter()
                .map(|(index, block)| (index, StreamingBlock::from(block.map_text(|text| text.0))))
                .collect(),
            tool_presentations: value
                .tool_presentations
                .into_iter()
                .map(|(key, presentation)| (key, presentation.into()))
                .collect(),
            result_presentation: value.result_presentation.map(Into::into),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireTimelineSource {
    History,
    Live,
}

unit_enum_conversions!(
    WireTimelineSource,
    domain_conversation::TimelineSource,
    [History, Live]
);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireMarkerKind {
    ModelChange,
    ThinkingLevelChange,
    BackgroundTask,
    Subagent,
}

unit_enum_conversions!(
    WireMarkerKind,
    domain_conversation::MarkerKind,
    [ModelChange, ThinkingLevelChange, BackgroundTask, Subagent]
);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireDiagnosticOrigin {
    ModelDiscovery,
    Unspecified,
}

unit_enum_conversions!(
    WireDiagnosticOrigin,
    domain_conversation::DiagnosticOrigin,
    [ModelDiscovery, Unspecified]
);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireTimelineMarker {
    pub id: String,
    pub kind: WireMarkerKind,
    pub title: String,
    pub detail: Option<String>,
    pub state: Option<WireActivityState>,
    pub raw: Option<Value>,
    pub source: WireTimelineSource,
}

impl From<&domain_conversation::TimelineMarker> for WireTimelineMarker {
    fn from(value: &domain_conversation::TimelineMarker) -> Self {
        Self {
            id: value.id.clone(),
            kind: value.kind.into(),
            title: value.title.clone(),
            detail: value.detail.clone(),
            state: value.state.map(Into::into),
            raw: value.raw.clone(),
            source: value.source.into(),
        }
    }
}

impl From<WireTimelineMarker> for domain_conversation::TimelineMarker {
    fn from(value: WireTimelineMarker) -> Self {
        Self {
            id: value.id,
            kind: value.kind.into(),
            title: value.title,
            detail: value.detail,
            state: value.state.map(Into::into),
            raw: value.raw,
            source: value.source.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireUnknownTimelineItem {
    pub source_entry_id: Option<String>,
    pub label: String,
    pub raw: Value,
    pub source: WireTimelineSource,
}

impl From<&domain_conversation::UnknownTimelineItem> for WireUnknownTimelineItem {
    fn from(value: &domain_conversation::UnknownTimelineItem) -> Self {
        Self {
            source_entry_id: value.source_entry_id.clone(),
            label: value.label.clone(),
            raw: value.raw.clone(),
            source: value.source.into(),
        }
    }
}

impl From<WireUnknownTimelineItem> for domain_conversation::UnknownTimelineItem {
    fn from(value: WireUnknownTimelineItem) -> Self {
        Self {
            source_entry_id: value.source_entry_id,
            label: value.label,
            raw: value.raw,
            source: value.source.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireCompactionItem {
    pub id: u64,
    pub source_entry_id: Option<String>,
    pub state: WireActivityState,
    pub summary: Option<WireNormalizedMessage>,
    pub error: Option<String>,
    pub source: WireTimelineSource,
}

impl From<&domain_conversation::CompactionItem> for WireCompactionItem {
    fn from(value: &domain_conversation::CompactionItem) -> Self {
        Self {
            id: value.id,
            source_entry_id: value.source_entry_id.clone(),
            state: value.state.into(),
            summary: value.summary.as_ref().map(Into::into),
            error: value.error.clone(),
            source: value.source.into(),
        }
    }
}

impl From<WireCompactionItem> for domain_conversation::CompactionItem {
    fn from(value: WireCompactionItem) -> Self {
        Self::new(
            value.id,
            value.source_entry_id,
            value.state.into(),
            value.summary.map(Into::into),
            value.error,
            value.source.into(),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum WireTimelineItem {
    WorkDuration {
        elapsed_ms: WireElapsedMs,
    },
    Message(WireNormalizedMessage),
    HistoryMessage(WireNormalizedMessage),
    Compaction(WireCompactionItem),
    Hook(WireHookObservation),
    HookRetention(WireHookRetention),
    Marker(WireTimelineMarker),
    Notification {
        message: String,
        level: WireExtensionNotificationLevel,
    },
    Diagnostic {
        message: String,
        origin: WireDiagnosticOrigin,
    },
    Unknown(WireUnknownTimelineItem),
}

impl From<&domain_conversation::TimelineItem> for WireTimelineItem {
    fn from(value: &domain_conversation::TimelineItem) -> Self {
        match value {
            domain_conversation::TimelineItem::WorkDuration(elapsed) => Self::WorkDuration {
                elapsed_ms: WireElapsedMs::saturating(*elapsed),
            },
            domain_conversation::TimelineItem::Message(message) => Self::Message(message.into()),
            domain_conversation::TimelineItem::HistoryMessage(message) => {
                Self::HistoryMessage(message.into())
            }
            domain_conversation::TimelineItem::Compaction(item) => Self::Compaction(item.into()),
            domain_conversation::TimelineItem::Hook(hook) => Self::Hook(hook.into()),
            domain_conversation::TimelineItem::HookRetention(hook) => {
                Self::HookRetention(hook.into())
            }
            domain_conversation::TimelineItem::Marker(marker) => Self::Marker(marker.into()),
            domain_conversation::TimelineItem::Notification { message, level } => {
                Self::Notification {
                    message: message.clone(),
                    level: WireExtensionNotificationLevel::from(level),
                }
            }
            domain_conversation::TimelineItem::Diagnostic { message, origin } => Self::Diagnostic {
                message: message.clone(),
                origin: (*origin).into(),
            },
            domain_conversation::TimelineItem::Unknown(item) => Self::Unknown(item.into()),
        }
    }
}

impl From<WireTimelineItem> for domain_conversation::TimelineItem {
    fn from(value: WireTimelineItem) -> Self {
        match value {
            WireTimelineItem::WorkDuration { elapsed_ms } => {
                Self::WorkDuration(elapsed_ms.duration())
            }
            WireTimelineItem::Message(message) => Self::Message(message.into()),
            WireTimelineItem::HistoryMessage(message) => Self::HistoryMessage(message.into()),
            WireTimelineItem::Compaction(item) => Self::Compaction(item.into()),
            WireTimelineItem::Hook(hook) => Self::Hook(hook.into()),
            WireTimelineItem::HookRetention(hook) => Self::HookRetention(hook.into()),
            WireTimelineItem::Marker(marker) => Self::Marker(marker.into()),
            WireTimelineItem::Notification { message, level } => Self::Notification {
                message,
                level: level.into(),
            },
            WireTimelineItem::Diagnostic { message, origin } => Self::Diagnostic {
                message,
                origin: origin.into(),
            },
            WireTimelineItem::Unknown(item) => Self::Unknown(item.into()),
        }
    }
}

impl From<&domain_message::ExtensionNotificationLevel> for WireExtensionNotificationLevel {
    fn from(value: &domain_message::ExtensionNotificationLevel) -> Self {
        match value {
            domain_message::ExtensionNotificationLevel::Info => Self::Info,
            domain_message::ExtensionNotificationLevel::Warning => Self::Warning,
            domain_message::ExtensionNotificationLevel::Error => Self::Error,
            domain_message::ExtensionNotificationLevel::Unknown(name) => {
                Self::Unknown(name.clone())
            }
        }
    }
}

impl From<WireExtensionNotificationLevel> for domain_message::ExtensionNotificationLevel {
    fn from(value: WireExtensionNotificationLevel) -> Self {
        match value {
            WireExtensionNotificationLevel::Info => Self::Info,
            WireExtensionNotificationLevel::Warning => Self::Warning,
            WireExtensionNotificationLevel::Error => Self::Error,
            WireExtensionNotificationLevel::Unknown(name) => Self::Unknown(name),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireHookEntry {
    pub kind: WireHookEntryKind,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireHookEntryKind {
    Warning,
    Stop,
    Feedback,
    Context,
    Error,
}

unit_enum_conversions!(
    WireHookEntryKind,
    domain_hook::HookEntryKind,
    [Warning, Stop, Feedback, Context, Error]
);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireHookState {
    Running,
    Completed,
    Failed,
    Blocked,
    Stopped,
}

unit_enum_conversions!(
    WireHookState,
    domain_hook::HookState,
    [Running, Completed, Failed, Blocked, Stopped]
);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireHookObservation {
    pub id: String,
    pub event_name: String,
    pub state: WireHookState,
    pub entries: Vec<WireHookEntry>,
    pub status_message: Option<String>,
    pub duration_ms: Option<WireElapsedMs>,
    pub live: bool,
    pub raw: Value,
}

impl From<&domain_hook::HookObservation> for WireHookObservation {
    fn from(value: &domain_hook::HookObservation) -> Self {
        Self {
            id: value.id.clone(),
            event_name: value.event_name.clone(),
            state: value.state.into(),
            entries: value
                .entries
                .iter()
                .map(|entry| WireHookEntry {
                    kind: entry.kind.into(),
                    text: entry.text.clone(),
                })
                .collect(),
            status_message: value.status_message.clone(),
            duration_ms: value.duration.map(WireElapsedMs::saturating),
            live: value.live,
            raw: value.raw.clone(),
        }
    }
}

impl From<WireHookObservation> for domain_hook::HookObservation {
    fn from(value: WireHookObservation) -> Self {
        Self {
            id: value.id,
            event_name: value.event_name,
            state: value.state.into(),
            entries: value
                .entries
                .into_iter()
                .map(|entry| domain_hook::HookEntry {
                    kind: entry.kind.into(),
                    text: entry.text,
                })
                .collect(),
            status_message: value.status_message,
            duration: value.duration_ms.map(WireElapsedMs::duration),
            live: value.live,
            raw: value.raw,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireHookRetention {
    pub source_id: String,
    pub revision: u64,
    pub retained_ids: Vec<String>,
    pub omitted_observations: u64,
    pub live: bool,
}

impl From<&domain_hook::HookRetention> for WireHookRetention {
    fn from(value: &domain_hook::HookRetention) -> Self {
        Self {
            source_id: value.source_id.clone(),
            revision: value.revision,
            retained_ids: value.retained_ids.clone(),
            omitted_observations: value.omitted_observations,
            live: value.live,
        }
    }
}

impl From<WireHookRetention> for domain_hook::HookRetention {
    fn from(value: WireHookRetention) -> Self {
        Self {
            source_id: value.source_id,
            revision: value.revision,
            retained_ids: value.retained_ids,
            omitted_observations: value.omitted_observations,
            live: value.live,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireActivityKind {
    Tool,
    BackgroundTask,
    Subagent,
    Retry,
    Compaction,
    Bash,
}

unit_enum_conversions!(
    WireActivityKind,
    domain_activity::ActivityKind,
    [Tool, BackgroundTask, Subagent, Retry, Compaction, Bash]
);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireActivityTiming {
    Running { elapsed_ms: WireElapsedMs },
    Completed { elapsed_ms: WireElapsedMs },
    Reported { elapsed_ms: WireElapsedMs },
}

impl From<&domain_activity::ActivityTiming> for WireActivityTiming {
    fn from(value: &domain_activity::ActivityTiming) -> Self {
        match value {
            domain_activity::ActivityTiming::Running { started_at } => Self::Running {
                elapsed_ms: WireElapsedMs::elapsed_since(*started_at, Instant::now()),
            },
            domain_activity::ActivityTiming::Completed { elapsed } => Self::Completed {
                elapsed_ms: WireElapsedMs::saturating(*elapsed),
            },
            domain_activity::ActivityTiming::Reported { elapsed } => Self::Reported {
                elapsed_ms: WireElapsedMs::saturating(*elapsed),
            },
        }
    }
}

impl WireActivityTiming {
    pub fn to_domain(
        &self,
        now: Instant,
    ) -> Result<domain_activity::ActivityTiming, WireBackendError> {
        Ok(match self {
            Self::Running { elapsed_ms } => domain_activity::ActivityTiming::Running {
                started_at: elapsed_ms.started_at(now)?,
            },
            Self::Completed { elapsed_ms } => domain_activity::ActivityTiming::Completed {
                elapsed: elapsed_ms.duration(),
            },
            Self::Reported { elapsed_ms } => domain_activity::ActivityTiming::Reported {
                elapsed: elapsed_ms.duration(),
            },
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireObservedToolTiming {
    pub tool_name: String,
    pub timing: WireActivityTiming,
}

impl WireObservedToolTiming {
    pub fn to_domain(
        &self,
        now: Instant,
    ) -> Result<domain_activity::ObservedToolTiming, WireBackendError> {
        Ok(domain_activity::ObservedToolTiming {
            tool_name: self.tool_name.clone(),
            timing: self.timing.to_domain(now)?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireActivityItem {
    pub id: String,
    pub label: String,
    pub kind: WireActivityKind,
    pub state: WireActivityState,
    pub external_id: Option<String>,
    pub source_tool_call_id: Option<String>,
    pub latest: Option<Value>,
    pub invocation_args: Option<Value>,
    pub start_sequence: Option<u64>,
    pub history_derived: bool,
    pub execution_duration_ms: Option<WireElapsedMs>,
    pub presentation: Option<WireToolPresentation>,
    pub output: Option<Vec<WireContentBlock>>,
    pub output_final: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub awaiting_process_exit: bool,
}

impl From<&domain_activity::ActivityItem> for WireActivityItem {
    fn from(value: &domain_activity::ActivityItem) -> Self {
        Self {
            id: value.id.clone(),
            label: value.label.clone(),
            kind: value.kind.into(),
            state: value.state.into(),
            external_id: value.external_id.clone(),
            source_tool_call_id: value.source_tool_call_id.clone(),
            latest: value.latest.clone(),
            invocation_args: value.invocation_args.as_deref().cloned(),
            start_sequence: value.start_sequence,
            history_derived: value.history_derived,
            execution_duration_ms: value.execution_duration.map(WireElapsedMs::saturating),
            presentation: value.presentation.as_ref().map(Into::into),
            output: value
                .output
                .as_ref()
                .map(|blocks| blocks.iter().map(Into::into).collect()),
            output_final: value.output_final,
            awaiting_process_exit: value.awaiting_process_exit,
        }
    }
}

impl From<WireActivityItem> for domain_activity::ActivityItem {
    fn from(value: WireActivityItem) -> Self {
        let mut activity = domain_activity::ActivityItem::new(
            value.id,
            value.label,
            value.kind.into(),
            value.state.into(),
            value.latest,
        );
        activity.external_id = value.external_id;
        activity.source_tool_call_id = value.source_tool_call_id;
        activity.invocation_args = value.invocation_args.map(std::sync::Arc::new);
        activity.start_sequence = value.start_sequence;
        activity.history_derived = value.history_derived;
        activity.execution_duration = value.execution_duration_ms.map(WireElapsedMs::duration);
        activity.presentation = value.presentation.map(Into::into);
        activity.output = value
            .output
            .map(|blocks| blocks.into_iter().map(Into::into).collect());
        activity.output_final = value.output_final;
        activity.awaiting_process_exit = value.awaiting_process_exit;
        activity
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireSessionLivenessSnapshot {
    pub active: bool,
    pub subagents_registered: bool,
}

impl From<&WireSessionLivenessSnapshot> for WireSessionLiveness {
    fn from(value: &WireSessionLivenessSnapshot) -> Self {
        Self {
            active: value.active,
            subagents_registered: value.subagents_registered,
        }
    }
}

impl From<&WireSessionLiveness> for WireSessionLivenessSnapshot {
    fn from(value: &WireSessionLiveness) -> Self {
        Self {
            active: value.active,
            subagents_registered: value.subagents_registered,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WirePlanStepStatus {
    Pending,
    Running,
    Completed,
}

unit_enum_conversions!(
    WirePlanStepStatus,
    domain_plan::PlanStepStatus,
    [Pending, Running, Completed]
);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WirePlanStep {
    pub text: String,
    pub status: WirePlanStepStatus,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireSessionPlan {
    pub turn_id: String,
    pub explanation: Option<String>,
    pub steps: Vec<WirePlanStep>,
    pub raw: Value,
}

impl From<&domain_plan::SessionPlan> for WireSessionPlan {
    fn from(value: &domain_plan::SessionPlan) -> Self {
        Self {
            turn_id: value.turn_id.clone(),
            explanation: value.explanation.clone(),
            steps: value
                .steps
                .iter()
                .map(|step| WirePlanStep {
                    text: step.text.clone(),
                    status: step.status.into(),
                })
                .collect(),
            raw: value.raw.clone(),
        }
    }
}

impl From<WireSessionPlan> for domain_plan::SessionPlan {
    fn from(value: WireSessionPlan) -> Self {
        domain_plan::SessionPlan::new(
            value.turn_id,
            value.explanation,
            value
                .steps
                .into_iter()
                .map(|step| domain_plan::PlanStep::new(step.text, step.status.into()))
                .collect(),
            value.raw,
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireTokenUsage {
    pub input: u64,
    pub cached_input: u64,
    pub cache_write_input: u64,
    pub output: u64,
    pub reasoning_output: u64,
    pub total: u64,
}

impl From<&domain_usage::TokenUsage> for WireTokenUsage {
    fn from(value: &domain_usage::TokenUsage) -> Self {
        Self {
            input: value.input,
            cached_input: value.cached_input,
            cache_write_input: value.cache_write_input,
            output: value.output,
            reasoning_output: value.reasoning_output,
            total: value.total,
        }
    }
}

impl From<WireTokenUsage> for domain_usage::TokenUsage {
    fn from(value: WireTokenUsage) -> Self {
        let mut usage = domain_usage::TokenUsage::default();
        usage.input = value.input;
        usage.cached_input = value.cached_input;
        usage.cache_write_input = value.cache_write_input;
        usage.output = value.output;
        usage.reasoning_output = value.reasoning_output;
        usage.total = value.total;
        usage
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireUsageObservation {
    pub source: String,
    pub sequence: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireUsageSnapshot {
    pub observation: Option<WireUsageObservation>,
    pub counters_available: Option<bool>,
    pub last: WireTokenUsage,
    pub total: WireTokenUsage,
    pub context_tokens: Option<u64>,
    pub context_window: Option<u64>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub raw: Value,
}

impl From<&domain_usage::UsageSnapshot> for WireUsageSnapshot {
    fn from(value: &domain_usage::UsageSnapshot) -> Self {
        Self {
            observation: value
                .observation
                .as_ref()
                .map(|observation| WireUsageObservation {
                    source: observation.source.clone(),
                    sequence: observation.sequence,
                }),
            counters_available: value.counters_available,
            last: (&value.last).into(),
            total: (&value.total).into(),
            context_tokens: value.context_tokens,
            context_window: value.context_window,
            provider: value.provider.clone(),
            model: value.model.clone(),
            raw: value.raw.clone(),
        }
    }
}

impl From<WireUsageSnapshot> for domain_usage::UsageSnapshot {
    fn from(value: WireUsageSnapshot) -> Self {
        let mut snapshot = domain_usage::UsageSnapshot::default();
        snapshot.observation = value.observation.map(|observation| {
            domain_usage::UsageObservation::new(observation.source, observation.sequence)
        });
        snapshot.counters_available = value.counters_available;
        snapshot.last = value.last.into();
        snapshot.total = value.total.into();
        snapshot.context_tokens = value.context_tokens;
        snapshot.context_window = value.context_window;
        snapshot.provider = value.provider;
        snapshot.model = value.model;
        snapshot.raw = value.raw;
        snapshot
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WireConversationPhase {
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

unit_enum_conversions!(
    WireConversationPhase,
    domain_conversation::ConversationPhase,
    [
        Settled,
        Queued,
        Streaming,
        Retrying,
        Compacting,
        WaitingForInput,
        Failed,
        Aborted,
    ]
);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireConversationDrafts {
    pub prompt: String,
    pub steer: String,
    pub follow_up: String,
    pub prompt_images: Vec<WirePromptImage>,
    pub steer_images: Vec<WirePromptImage>,
    pub follow_up_images: Vec<WirePromptImage>,
}

impl From<&domain_conversation::ConversationDrafts> for WireConversationDrafts {
    fn from(value: &domain_conversation::ConversationDrafts) -> Self {
        Self {
            prompt: value.prompt.clone(),
            steer: value.steer.clone(),
            follow_up: value.follow_up.clone(),
            prompt_images: value.prompt_images.iter().map(Into::into).collect(),
            steer_images: value.steer_images.iter().map(Into::into).collect(),
            follow_up_images: value.follow_up_images.iter().map(Into::into).collect(),
        }
    }
}

impl From<WireConversationDrafts> for domain_conversation::ConversationDrafts {
    fn from(value: WireConversationDrafts) -> Self {
        Self {
            prompt: value.prompt,
            steer: value.steer,
            follow_up: value.follow_up,
            prompt_images: value.prompt_images.into_iter().map(Into::into).collect(),
            steer_images: value.steer_images.into_iter().map(Into::into).collect(),
            follow_up_images: value.follow_up_images.into_iter().map(Into::into).collect(),
            // Text-file drafts are client-local. Only frozen prompt text crosses Wire.
            ..Default::default()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireExtensionWidgetState {
    pub lines: Vec<String>,
    pub placement: Option<String>,
}

impl From<&domain_conversation::ExtensionWidgetState> for WireExtensionWidgetState {
    fn from(value: &domain_conversation::ExtensionWidgetState) -> Self {
        Self {
            lines: value.lines.clone(),
            placement: value.placement.clone(),
        }
    }
}

impl From<WireExtensionWidgetState> for domain_conversation::ExtensionWidgetState {
    fn from(value: WireExtensionWidgetState) -> Self {
        Self {
            lines: value.lines,
            placement: value.placement,
        }
    }
}

/// Authoritative conversation projection, excluding unsubmitted drafts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireConversationSnapshot {
    pub work_completion: Option<WireWorkCompletion>,
    pub timeline: Vec<WireTimelineItem>,
    pub timeline_sequences: Vec<Option<u64>>,
    pub suspended_streams: Vec<WireStreamingMessage>,
    pub hook_retention: Option<WireHookRetention>,
    pub plan: Option<WireSessionPlan>,
    pub work_elapsed_ms: Option<WireElapsedMs>,
    pub streaming: Option<WireStreamingMessage>,
    pub streaming_hidden: bool,
    pub steering_queue: Vec<String>,
    pub follow_up_queue: Vec<String>,
    pub activities: BTreeMap<String, WireActivityItem>,
    pub tool_timings: BTreeMap<String, WireObservedToolTiming>,
    pub pending_extension_request: Option<WireExtensionRequest>,
    pub extension_deadline_remaining_ms: Option<WireRemainingMs>,
    pub extension_statuses: BTreeMap<String, String>,
    pub extension_widgets: BTreeMap<String, WireExtensionWidgetState>,
    pub subagents: Option<WireSubagentSnapshot>,
    pub subagent_observation: WireRetainedObservation,
    pub subagent_protocol_error: Option<String>,
    pub session_liveness: Option<WireSessionLiveness>,
    pub subagent_status_uncertain: bool,
    pub extension_title: Option<String>,
    pub phase: WireConversationPhase,
    pub last_entry_id: Option<String>,
    pub leaf_id: Option<String>,
    pub current_provider: Option<String>,
    pub current_model: Option<String>,
    pub current_thinking_level: Option<String>,
    pub context_tokens: Option<u64>,
    pub usage: Option<WireUsageSnapshot>,
    pub history_entries: Vec<WireEntryMetadata>,
    pub hidden_history_entries: Vec<Value>,
    pub hidden_live_messages: Vec<WireNormalizedMessage>,
    pub pending_appended_entries: Vec<WireSessionEntry>,
    pub pending_history_updates: Vec<WireSessionEntry>,
    pub observation_watermark: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireWorkCompletion {
    seconds: u64,
    nanos: u32,
    failed: bool,
}

impl From<octarium_domain::session::projection::WorkCompletion> for WireWorkCompletion {
    fn from(value: octarium_domain::session::projection::WorkCompletion) -> Self {
        Self {
            seconds: value.duration.as_secs(),
            nanos: value.duration.subsec_nanos(),
            failed: value.failed,
        }
    }
}

impl TryFrom<WireWorkCompletion> for octarium_domain::session::projection::WorkCompletion {
    type Error = WireBackendError;

    fn try_from(value: WireWorkCompletion) -> Result<Self, Self::Error> {
        if value.nanos >= 1_000_000_000 {
            return Err(WireBackendError::new(
                crate::error::WireErrorCode::InvalidInput,
                "invalid work completion duration",
            ));
        }
        Ok(Self {
            duration: std::time::Duration::new(value.seconds, value.nanos),
            failed: value.failed,
        })
    }
}

impl TryFrom<&octarium_domain::session::projection::ConversationSnapshot>
    for WireConversationSnapshot
{
    type Error = WireBackendError;

    fn try_from(
        value: &octarium_domain::session::projection::ConversationSnapshot,
    ) -> Result<Self, Self::Error> {
        let now = Instant::now();
        Ok(Self {
            timeline: value.timeline.iter().map(Into::into).collect(),
            work_completion: value.work_completion.map(Into::into),
            timeline_sequences: value.timeline_sequences.clone(),
            suspended_streams: value.suspended_streams.iter().map(Into::into).collect(),
            hook_retention: value.hook_retention.as_ref().map(Into::into),
            plan: value.plan.as_ref().map(Into::into),
            work_elapsed_ms: value
                .work_started_at
                .map(|started_at| WireElapsedMs::elapsed_since(started_at, now)),
            streaming: value.streaming.as_ref().map(Into::into),
            streaming_hidden: value.streaming_hidden,
            steering_queue: value.steering_queue.clone(),
            follow_up_queue: value.follow_up_queue.clone(),
            activities: value
                .activities
                .iter()
                .map(|(key, activity)| (key.clone(), activity.into()))
                .collect(),
            tool_timings: value
                .tool_timings
                .iter()
                .map(|(key, timing)| {
                    (
                        key.clone(),
                        WireObservedToolTiming {
                            tool_name: timing.tool_name.clone(),
                            timing: (&timing.timing).into(),
                        },
                    )
                })
                .collect(),
            pending_extension_request: value.pending_extension_request.as_ref().map(Into::into),
            extension_deadline_remaining_ms: value
                .pending_extension_deadline
                .map(|deadline| WireRemainingMs::until(deadline, now)),
            extension_statuses: value.extension_statuses.clone(),
            extension_widgets: value
                .extension_widgets
                .iter()
                .map(|(key, widget)| (key.clone(), widget.into()))
                .collect(),
            subagents: value.subagents.as_ref().map(Into::into),
            subagent_observation: (&value.subagent_observation).into(),
            subagent_protocol_error: value.subagent_protocol_error.clone(),
            session_liveness: value.session_liveness.as_ref().map(Into::into),
            subagent_status_uncertain: value.subagent_status_uncertain,
            extension_title: value.extension_title.clone(),
            phase: value.phase.clone().into(),
            last_entry_id: value.last_entry_id.clone(),
            leaf_id: value.leaf_id.clone(),
            current_provider: value.current_provider.clone(),
            current_model: value.current_model.clone(),
            current_thinking_level: value.current_thinking_level.clone(),
            context_tokens: value.context_tokens,
            usage: value.usage.as_ref().map(Into::into),
            history_entries: value
                .history_entries
                .iter()
                .map(WireEntryMetadata::from)
                .collect(),
            hidden_history_entries: value
                .hidden_history_entries
                .iter()
                .map(|raw| raw.value().into_owned())
                .collect(),
            hidden_live_messages: value.hidden_live_messages.iter().map(Into::into).collect(),
            pending_appended_entries: value
                .pending_appended_entries
                .iter()
                .map(Into::into)
                .collect(),
            pending_history_updates: value
                .pending_history_updates
                .iter()
                .map(Into::into)
                .collect(),
            observation_watermark: value.observation_watermark,
        })
    }
}

impl TryFrom<WireConversationSnapshot>
    for octarium_domain::session::projection::ConversationSnapshot
{
    type Error = WireBackendError;

    fn try_from(value: WireConversationSnapshot) -> Result<Self, Self::Error> {
        let now = Instant::now();
        Ok(Self {
            timeline: value.timeline.into_iter().map(Into::into).collect(),
            work_completion: value.work_completion.map(TryInto::try_into).transpose()?,
            timeline_sequences: value.timeline_sequences,
            suspended_streams: value
                .suspended_streams
                .into_iter()
                .map(Into::into)
                .collect(),
            hook_retention: value.hook_retention.map(Into::into),
            plan: value.plan.map(Into::into),
            work_started_at: value
                .work_elapsed_ms
                .map(|elapsed| elapsed.started_at(now))
                .transpose()?,
            streaming: value.streaming.map(Into::into),
            streaming_hidden: value.streaming_hidden,
            steering_queue: value.steering_queue,
            follow_up_queue: value.follow_up_queue,
            activities: value
                .activities
                .into_iter()
                .map(|(key, activity)| (key, activity.into()))
                .collect(),
            tool_timings: value
                .tool_timings
                .into_iter()
                .map(|(key, timing)| Ok((key, timing.to_domain(now)?)))
                .collect::<Result<_, WireBackendError>>()?,
            pending_extension_request: value.pending_extension_request.map(Into::into),
            pending_extension_deadline: value
                .extension_deadline_remaining_ms
                .map(|remaining| remaining.deadline(now))
                .transpose()?,
            extension_statuses: value.extension_statuses,
            extension_widgets: value
                .extension_widgets
                .into_iter()
                .map(|(key, widget)| (key, widget.into()))
                .collect(),
            subagents: value.subagents.map(Into::into),
            subagent_observation: (&value.subagent_observation).into(),
            subagent_protocol_error: value.subagent_protocol_error,
            session_liveness: value.session_liveness.as_ref().map(Into::into),
            subagent_status_uncertain: value.subagent_status_uncertain,
            extension_title: value.extension_title,
            phase: value.phase.into(),
            last_entry_id: value.last_entry_id,
            leaf_id: value.leaf_id,
            current_provider: value.current_provider,
            current_model: value.current_model,
            current_thinking_level: value.current_thinking_level,
            context_tokens: value.context_tokens,
            usage: value.usage.map(Into::into),
            history_entries: value.history_entries.into_iter().map(Into::into).collect(),
            hidden_history_entries: value
                .hidden_history_entries
                .into_iter()
                .map(Into::into)
                .collect::<Vec<_>>()
                .into(),
            hidden_live_messages: value
                .hidden_live_messages
                .into_iter()
                .map(Into::into)
                .collect(),
            pending_appended_entries: value
                .pending_appended_entries
                .into_iter()
                .map(Into::into)
                .collect(),
            pending_history_updates: value
                .pending_history_updates
                .into_iter()
                .map(Into::into)
                .collect(),
            observation_watermark: value.observation_watermark,
        })
    }
}

/// Proven transcript classification carried beside the original entry bytes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireCanonicalEntryKind {
    #[default]
    Unknown,
    Message,
    Other,
}

impl From<domain_history::CanonicalEntryKind> for WireCanonicalEntryKind {
    fn from(value: domain_history::CanonicalEntryKind) -> Self {
        match value {
            domain_history::CanonicalEntryKind::Unknown => Self::Unknown,
            domain_history::CanonicalEntryKind::Message => Self::Message,
            domain_history::CanonicalEntryKind::Other => Self::Other,
        }
    }
}

impl From<WireCanonicalEntryKind> for domain_history::CanonicalEntryKind {
    fn from(value: WireCanonicalEntryKind) -> Self {
        match value {
            WireCanonicalEntryKind::Unknown => Self::Unknown,
            WireCanonicalEntryKind::Message => Self::Message,
            WireCanonicalEntryKind::Other => Self::Other,
        }
    }
}

/// Metadata of one original session entry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireEntryMetadata {
    pub id: Option<String>,
    pub parent_id: Option<String>,
    pub timestamp: Option<String>,
    pub raw: Value,
    /// Advisory to API clients; the store/service remain the authority.
    #[serde(default)]
    pub canonical_kind: WireCanonicalEntryKind,
}

impl From<&domain_history::EntryMeta> for WireEntryMetadata {
    fn from(value: &domain_history::EntryMeta) -> Self {
        Self {
            id: value.id.clone(),
            parent_id: value.parent_id.clone(),
            timestamp: value.timestamp.clone(),
            raw: value.raw.value().into_owned(),
            canonical_kind: value.canonical_kind.into(),
        }
    }
}

impl From<WireEntryMetadata> for domain_history::EntryMeta {
    fn from(value: WireEntryMetadata) -> Self {
        let mut meta =
            domain_history::EntryMeta::new(value.id, value.parent_id, value.timestamp, value.raw);
        meta.canonical_kind = value.canonical_kind.into();
        meta
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireSessionEntry {
    pub meta: WireEntryMetadata,
    pub kind: WireSessionEntryKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum WireSessionEntryKind {
    Message(WireNormalizedMessage),
    ModelChange {
        provider: Option<String>,
        model_id: Option<String>,
    },
    ThinkingLevelChange {
        level: Option<String>,
    },
    Usage,
    ContextMetadata,
    CustomState {
        custom_type: Option<String>,
    },
    CustomMessage(WireNormalizedMessage),
    Label,
    SessionInfo {
        name: Option<String>,
    },
    BranchSummary(WireNormalizedMessage),
    Compaction(WireNormalizedMessage),
    CompactionMarker,
    SessionHeader,
    Unknown {
        entry_type: Option<String>,
    },
}

impl From<&domain_history::SessionEntry> for WireSessionEntry {
    fn from(value: &domain_history::SessionEntry) -> Self {
        Self {
            meta: (&value.meta).into(),
            kind: (&value.kind).into(),
        }
    }
}

impl From<WireSessionEntry> for domain_history::SessionEntry {
    fn from(value: WireSessionEntry) -> Self {
        Self {
            meta: value.meta.into(),
            kind: value.kind.into(),
        }
    }
}

impl From<&domain_history::SessionEntryKind> for WireSessionEntryKind {
    fn from(value: &domain_history::SessionEntryKind) -> Self {
        match value {
            domain_history::SessionEntryKind::Message(message) => Self::Message(message.into()),
            domain_history::SessionEntryKind::ModelChange { provider, model_id } => {
                Self::ModelChange {
                    provider: provider.clone(),
                    model_id: model_id.clone(),
                }
            }
            domain_history::SessionEntryKind::ThinkingLevelChange { level } => {
                Self::ThinkingLevelChange {
                    level: level.clone(),
                }
            }
            domain_history::SessionEntryKind::Usage => Self::Usage,
            domain_history::SessionEntryKind::ContextMetadata => Self::ContextMetadata,
            domain_history::SessionEntryKind::CustomState { custom_type } => Self::CustomState {
                custom_type: custom_type.clone(),
            },
            domain_history::SessionEntryKind::CustomMessage(message) => {
                Self::CustomMessage(message.into())
            }
            domain_history::SessionEntryKind::Label => Self::Label,
            domain_history::SessionEntryKind::SessionInfo { name } => {
                Self::SessionInfo { name: name.clone() }
            }
            domain_history::SessionEntryKind::BranchSummary(message) => {
                Self::BranchSummary(message.into())
            }
            domain_history::SessionEntryKind::Compaction(message) => {
                Self::Compaction(message.into())
            }
            domain_history::SessionEntryKind::CompactionMarker => Self::CompactionMarker,
            domain_history::SessionEntryKind::SessionHeader => Self::SessionHeader,
            domain_history::SessionEntryKind::Unknown { entry_type } => Self::Unknown {
                entry_type: entry_type.clone(),
            },
        }
    }
}

impl From<WireSessionEntryKind> for domain_history::SessionEntryKind {
    fn from(value: WireSessionEntryKind) -> Self {
        match value {
            WireSessionEntryKind::Message(message) => Self::Message(message.into()),
            WireSessionEntryKind::ModelChange { provider, model_id } => {
                Self::ModelChange { provider, model_id }
            }
            WireSessionEntryKind::ThinkingLevelChange { level } => {
                Self::ThinkingLevelChange { level }
            }
            WireSessionEntryKind::Usage => Self::Usage,
            WireSessionEntryKind::ContextMetadata => Self::ContextMetadata,
            WireSessionEntryKind::CustomState { custom_type } => Self::CustomState { custom_type },
            WireSessionEntryKind::CustomMessage(message) => Self::CustomMessage(message.into()),
            WireSessionEntryKind::Label => Self::Label,
            WireSessionEntryKind::SessionInfo { name } => Self::SessionInfo { name },
            WireSessionEntryKind::BranchSummary(message) => Self::BranchSummary(message.into()),
            WireSessionEntryKind::Compaction(message) => Self::Compaction(message.into()),
            WireSessionEntryKind::CompactionMarker => Self::CompactionMarker,
            WireSessionEntryKind::SessionHeader => Self::SessionHeader,
            WireSessionEntryKind::Unknown { entry_type } => Self::Unknown { entry_type },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireHistoryBatch {
    pub entries: Vec<WireSessionEntry>,
    pub leaf_id: Option<String>,
    pub usage: Option<WireUsageSnapshot>,
    pub hooks: Vec<WireHookObservation>,
    pub hook_retention: Option<WireHookRetention>,
}

impl From<&domain_history::HistoryBatch> for WireHistoryBatch {
    fn from(value: &domain_history::HistoryBatch) -> Self {
        Self {
            entries: value.entries.iter().map(Into::into).collect(),
            leaf_id: value.leaf_id.clone(),
            usage: value.usage.as_ref().map(Into::into),
            hooks: value.hooks.iter().map(Into::into).collect(),
            hook_retention: value.hook_retention.as_ref().map(Into::into),
        }
    }
}

impl From<WireHistoryBatch> for domain_history::HistoryBatch {
    fn from(value: WireHistoryBatch) -> Self {
        Self {
            entries: value.entries.into_iter().map(Into::into).collect(),
            leaf_id: value.leaf_id,
            usage: value.usage.map(Into::into),
            hooks: value.hooks.into_iter().map(Into::into).collect(),
            hook_retention: value.hook_retention.map(Into::into),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_blocks_keep_schema_19_json_bytes() {
        let payload = "你好🙂\r\n\t\0\"\\".repeat(500);
        let escaped = serde_json::to_string(&payload).unwrap();
        let mut stream = octarium_domain::session::projection::StreamingMessage::default();
        stream.blocks.extend([
            (2, domain_message::ContentBlock::Text(payload.clone())),
            (5, domain_message::ContentBlock::Thinking(payload.clone())),
            (
                12,
                domain_message::ContentBlock::ToolCall {
                    id: "id".into(),
                    name: "tool".into(),
                    arguments: serde_json::json!({"known":true}),
                    argument_buffer: payload,
                },
            ),
            (
                18,
                domain_message::ContentBlock::Image {
                    mime_type: Some("image/png".into()),
                    data: None,
                },
            ),
            (
                25,
                domain_message::ContentBlock::Unknown(serde_json::json!([false, 17])),
            ),
        ]);
        let expected = [
            r#"{"message":null,"closed":false,"state":null,"blocks":{"2":{"Text":"#,
            &escaped, r#"},"5":{"Thinking":"#, &escaped,
            r#"},"12":{"ToolCall":{"id":"id","name":"tool","arguments":{"known":true},"argument_buffer":"#,
            &escaped, r#"}},"18":{"Image":{"mime_type":"image/png","data":null}},"25":{"Unknown":[false,17]}},"tool_presentations":{},"result_presentation":null}"#,
        ].concat();
        let wire = WireStreamingMessage::from(&stream);
        assert_eq!(serde_json::to_vec(&wire).unwrap(), expected.as_bytes());
        let decoded: WireStreamingMessage = serde_json::from_slice(expected.as_bytes()).unwrap();
        assert_eq!(decoded, wire);
        assert_eq!(
            octarium_domain::session::projection::StreamingMessage::from(decoded),
            stream
        );
    }

    #[test]
    fn transcript_roundtrips_through_owned_types() {
        let transcript = octarium_domain::session::provenance::TranscriptSnapshot {
            sources: 2,
            stream: 1,
            active: Some(octarium_domain::session::provenance::StreamEpoch {
                epoch: 4,
                generation: Some(9),
                producer_message_id: Some("message-4".into()),
                role: domain_message::MessageRole::Assistant,
                tool_call_id: None,
                tool_name: Some("read".into()),
                is_error: false,
            }),
            retained: None,
            completed: Vec::new(),
        };
        let wire = WireTranscriptSnapshot::from(&transcript);
        assert_eq!(wire.to_domain().stream, 1);
        assert_eq!(wire.active.as_ref().unwrap().epoch, 4);
    }

    fn snapshot_with_history(history_entries: Vec<WireEntryMetadata>) -> WireConversationSnapshot {
        WireConversationSnapshot {
            timeline: Vec::new(),
            work_completion: None,
            timeline_sequences: Vec::new(),
            suspended_streams: Vec::new(),
            hook_retention: None,
            plan: None,
            work_elapsed_ms: Some(WireElapsedMs::new(1_500).unwrap()),
            streaming: None,
            streaming_hidden: false,
            steering_queue: Vec::new(),
            follow_up_queue: Vec::new(),
            activities: BTreeMap::new(),
            tool_timings: BTreeMap::new(),
            pending_extension_request: None,
            extension_deadline_remaining_ms: Some(WireRemainingMs::new(2_500).unwrap()),
            extension_statuses: BTreeMap::new(),
            extension_widgets: BTreeMap::new(),
            subagents: None,
            subagent_observation: WireRetainedObservation::default(),
            subagent_protocol_error: None,
            session_liveness: None,
            subagent_status_uncertain: false,
            extension_title: None,
            phase: WireConversationPhase::Settled,
            last_entry_id: None,
            leaf_id: None,
            current_provider: None,
            current_model: None,
            current_thinking_level: None,
            context_tokens: None,
            usage: None,
            history_entries,
            hidden_history_entries: Vec::new(),
            hidden_live_messages: Vec::new(),
            pending_appended_entries: Vec::new(),
            pending_history_updates: Vec::new(),
            observation_watermark: 0,
        }
    }

    #[test]
    fn canonical_entry_kind_survives_full_snapshot_roundtrip() {
        let mut meta = octarium_domain::session::history::EntryMeta::new(
            Some("entry".into()),
            None,
            None,
            serde_json::json!({"raw": true}),
        );
        meta.canonical_kind = octarium_domain::session::history::CanonicalEntryKind::Message;
        let snapshot = snapshot_with_history(vec![WireEntryMetadata::from(&meta)]);
        let json = serde_json::to_string(&snapshot).unwrap();
        let decoded: WireConversationSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(
            decoded.history_entries[0].canonical_kind,
            WireCanonicalEntryKind::Message
        );
        let domain: octarium_domain::session::projection::ConversationSnapshot =
            decoded.try_into().unwrap();
        assert_eq!(
            domain.history_entries[0].canonical_kind,
            octarium_domain::session::history::CanonicalEntryKind::Message
        );
    }

    #[test]
    fn legacy_entry_metadata_defaults_to_unknown_classification() {
        let legacy: WireEntryMetadata = serde_json::from_value(serde_json::json!({
            "id": "entry",
            "parent_id": null,
            "timestamp": null,
            "raw": null
        }))
        .unwrap();
        assert_eq!(legacy.canonical_kind, WireCanonicalEntryKind::Unknown);
        let domain: octarium_domain::session::history::EntryMeta = legacy.into();
        assert_eq!(
            domain.canonical_kind,
            octarium_domain::session::history::CanonicalEntryKind::Unknown
        );
        let other = WireEntryMetadata {
            id: Some("other".into()),
            parent_id: None,
            timestamp: None,
            raw: serde_json::Value::Null,
            canonical_kind: WireCanonicalEntryKind::Other,
        };
        assert_eq!(
            serde_json::to_value(other).unwrap()["canonical_kind"],
            "other"
        );
    }

    #[test]
    fn conversation_clock_fields_name_their_reference() {
        let mut value = serde_json::to_value(snapshot_with_history(Vec::new())).unwrap();
        assert_eq!(value["work_elapsed_ms"], 1_500);
        assert_eq!(value["extension_deadline_remaining_ms"], 2_500);
        assert!(value.get("work_started_at").is_none());
        assert!(value.get("pending_extension_deadline").is_none());
        let object = value.as_object_mut().expect("a snapshot object");
        object.remove("work_elapsed_ms");
        object.remove("extension_deadline_remaining_ms");
        let decoded: WireConversationSnapshot =
            serde_json::from_value(value).expect("clock fields remain optional on a mixed payload");
        assert!(decoded.work_elapsed_ms.is_none());
        assert!(decoded.extension_deadline_remaining_ms.is_none());
    }

    #[test]
    fn oversized_clock_values_fail_to_decode() {
        let error = serde_json::from_value::<WireElapsedMs>(serde_json::json!(
            crate::clock::MAX_WIRE_ELAPSED_MS + 1
        ))
        .unwrap_err();
        assert!(error.to_string().contains("wire bound"));
    }

    #[test]
    fn message_roundtrips_with_deep_content() {
        let mut message = domain_message::NormalizedMessage::new(
            domain_message::MessageRole::Assistant,
            vec![domain_message::ContentBlock::Text("hello".into())],
            serde_json::json!({"raw": true}),
        );
        message.reported_duration = Some(domain_message::MessageDuration::Response(
            std::time::Duration::from_millis(1_250),
        ));
        message.reported_at = Some(domain_message::MessageTimestamp::from_millis(
            1_794_644_039_383,
        ));
        message
            .execution_ranges
            .insert(0, std::iter::once(0..2).collect());
        let wire = WireNormalizedMessage::from(&message);
        assert_eq!(
            wire.reported_duration.as_ref().unwrap().elapsed_ms.get(),
            1_250
        );
        assert_eq!(wire.execution_ranges[&0][0].end, 2);
        assert_eq!(wire.reported_at_ms, Some(1_794_644_039_383));
        let restored: domain_message::NormalizedMessage = wire.into();
        assert_eq!(
            restored
                .reported_at
                .map(domain_message::MessageTimestamp::as_millis),
            Some(1_794_644_039_383)
        );
        assert_eq!(restored.role, domain_message::MessageRole::Assistant);
        assert_eq!(restored.blocks.len(), 1);
    }
}
