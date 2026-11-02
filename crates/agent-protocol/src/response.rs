//! Correlated results, decoded by implementations before orchestration.
use minipi_domain::session::history::HistoryBatch;
use serde_json::Value;

use crate::{AvailableModel, SessionSelection, ThinkingLevel};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClearedQueue {
    pub steering: Vec<String>,
    pub follow_up: Vec<String>,
}

/// The accepted receipt owns the operation; the optional reported operation is
/// only a correlation constraint. It must never select another projection.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentResponse {
    pub id: Option<String>,
    pub command: Option<SessionOperation>,
    pub success: bool,
    pub error: Option<String>,
    pub payload: ResponsePayload,
    pub selection_metadata: Option<SelectionMetadata>,
    /// Opaque bash/unknown-operation evidence. Known operation results,
    /// including command discovery/capabilities, must use `payload`.
    pub output: Option<Value>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum ResponsePayload {
    Ack,
    Commands(Result<CommandInventory, String>),
    Compaction(Option<minipi_domain::session::message::NormalizedMessage>),
    Bash {
        blocks: Vec<minipi_domain::session::message::ContentBlock>,
    },
    Selection(Result<SessionSelection, String>),
    Model(Result<AvailableModel, String>),
    Models(Result<Vec<AvailableModel>, String>),
    ThinkingLevels(Result<Vec<ThinkingLevel>, String>),
    History(Option<HistoryBatch>),
    ClearedQueue(ClearedQueue),
    Prompt {
        queued: bool,
    },
    Other,
}
impl AgentResponse {
    pub fn queued(&self) -> bool {
        matches!(self.payload, ResponsePayload::Prompt { queued: true })
    }
    pub fn cleared(&self) -> ClearedQueue {
        if let ResponsePayload::ClearedQueue(value) = &self.payload {
            value.clone()
        } else {
            ClearedQueue::default()
        }
    }
}

/// Bounded inventory normalized by the implementation. Raw source is evidence
/// only; capability checks consume these facts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandInventory {
    pub commands: Vec<AgentCommand>,
    pub subagents: crate::SubagentCapabilities,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentCommand {
    pub name: String,
    pub description: Option<String>,
    pub source: String,
}

/// Independently validated metadata: a malformed effective model must not hide
/// a foreign session identity, even on a stale settings context.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SelectionMetadata {
    pub session_id: Option<String>,
    pub name: Option<Option<String>>,
    pub file: Option<std::path::PathBuf>,
}

/// Operation identity, independent of a peer's wire tag. The labels are stable
/// receipt/log compatibility names; adapters map their native verbs explicitly.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SessionOperation {
    Prompt,
    RunBash,
    ReadSelection,
    ReadHistory,
    ReadModels,
    SetModel,
    ReadThinkingLevels,
    SetThinking,
    RenameSession,
    Compact,
    ClearQueue,
    Abort,
    DiscoverCommands,
    Other(String),
}
impl SessionOperation {
    /// Compatibility label for diagnostics, never an adapter's wire encoder.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Prompt => "prompt",
            Self::RunBash => "bash",
            Self::ReadSelection => "get_state",
            Self::ReadHistory => "get_entries",
            Self::ReadModels => "get_available_models",
            Self::SetModel => "set_model",
            Self::ReadThinkingLevels => "get_available_thinking_levels",
            Self::SetThinking => "set_thinking_level",
            Self::RenameSession => "set_session_name",
            Self::Compact => "compact",
            Self::ClearQueue => "clear_queue",
            Self::Abort => "abort",
            Self::DiscoverCommands => "get_commands",
            Self::Other(_) => "other",
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Other(value) => value,
            _ => self.name(),
        }
    }
}
impl std::ops::Deref for SessionOperation {
    type Target = str;
    fn deref(&self) -> &str {
        self.as_str()
    }
}
