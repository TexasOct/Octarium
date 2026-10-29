//! What the product asks an agent to do.
//!
//! This replaces sending a wire command as untyped JSON. Every intent names the
//! capability it needs, so the caller can refuse before transport and the
//! implementation can refuse with [`crate::AgentCommandError::Unsupported`]
//! instead of silently ignoring unknown fields.

use minipi_domain::session::PromptImage;

use crate::{
    Capability,
    model::{ModelIdentity, ThinkingLevel},
};

/// How a prompt enters the agent's turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PromptDelivery {
    /// Deliver as the next turn (default).
    #[default]
    Now,
    /// Steer at the next agent boundary. Requires [`Capability::QueueSteering`].
    Steer,
    /// Append behind the current turn. Requires [`Capability::QueueFollowUp`].
    FollowUp,
}

/// Where a history read starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryAnchor {
    /// Latest tail of the transcript.
    Head,
    /// Everything after the entry with this id, exclusive.
    After(String),
}

/// Answer to an extension dialog, in product shape.
///
/// Mirrors `minipi_domain::session::message::ExtensionRequest`: one of a chosen
/// value, a confirmation, or a cancellation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionReply {
    pub id: String,
    pub answer: ExtensionAnswer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtensionAnswer {
    Value(String),
    Confirmed(bool),
    Cancelled,
}

/// Opaque correlation handle for one accepted intent.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Receipt(pub String);

impl Receipt {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One product-level request against a live session.
#[derive(Clone, Debug, PartialEq)]
pub enum SessionIntent {
    Prompt {
        text: String,
        images: Vec<PromptImage>,
        delivery: PromptDelivery,
    },
    SetModel {
        model: ModelIdentity,
    },
    SetThinking {
        level: ThinkingLevel,
    },
    RenameSession {
        name: Option<String>,
    },
    Compact {
        instructions: Option<String>,
    },
    ClearQueue,
    Abort,
    /// Read committed transcript entries. The answer arrives as
    /// [`crate::AgentEvent::Response`] carrying the same receipt.
    ReadHistory {
        anchor: HistoryAnchor,
    },
    /// Ask for the current confirmed selection/state.
    ReadSelection,
    ReadModels,
    ReadThinkingLevels,
    /// Discover installed session commands (extension control seam).
    DiscoverCommands,
    RunBash {
        command: String,
    },
}

impl SessionIntent {
    /// Capability this intent requires, or `None` when it is universally
    /// supported (`Abort`, `ReadHistory`, `ReadSelection`).
    pub fn required_capability(&self) -> Option<Capability> {
        match self {
            Self::Prompt { delivery, .. } => match delivery {
                PromptDelivery::Now => None,
                PromptDelivery::Steer => Some(Capability::QueueSteering),
                PromptDelivery::FollowUp => Some(Capability::QueueFollowUp),
            },
            Self::SetModel { .. } => Some(Capability::ModelSwitch),
            Self::SetThinking { .. } => Some(Capability::ThinkingLevels),
            Self::RenameSession { .. } => Some(Capability::SessionRename),
            Self::Compact { .. } => Some(Capability::Compaction),
            Self::ClearQueue => Some(Capability::QueueControl),
            Self::Abort
            | Self::ReadHistory { .. }
            | Self::ReadSelection
            | Self::ReadModels
            | Self::ReadThinkingLevels
            | Self::DiscoverCommands => None,
            Self::RunBash { .. } => Some(Capability::Bash),
        }
    }

    /// Short stable name for logs and diagnostics. Not a wire command.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Prompt { .. } => "prompt",
            Self::SetModel { .. } => "set_model",
            Self::SetThinking { .. } => "set_thinking_level",
            Self::RenameSession { .. } => "set_session_name",
            Self::Compact { .. } => "compact",
            Self::ClearQueue => "clear_queue",
            Self::Abort => "abort",
            Self::ReadHistory { .. } => "get_entries",
            Self::ReadSelection => "get_state",
            Self::ReadModels => "get_available_models",
            Self::ReadThinkingLevels => "get_available_thinking_levels",
            Self::DiscoverCommands => "get_commands",
            Self::RunBash { .. } => "bash",
        }
    }
}
