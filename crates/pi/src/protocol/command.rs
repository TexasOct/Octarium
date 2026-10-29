use minipi_domain::session::command::CommandKind;
use serde::Serialize;

use super::ThinkingLevel;

/// Commands sent to Pi's JSONL RPC entrance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PiCommand {
    GetState,
    GetEntries {
        #[serde(skip_serializing_if = "Option::is_none")]
        since: Option<String>,
    },
    GetAvailableModels,
    SetModel {
        provider: String,
        #[serde(rename = "modelId")]
        model_id: String,
    },
    GetAvailableThinkingLevels,
    SetThinkingLevel {
        level: ThinkingLevel,
    },
    Prompt {
        message: String,
        #[serde(rename = "streamingBehavior", skip_serializing_if = "Option::is_none")]
        streaming_behavior: Option<StreamingBehavior>,
    },
    SetSessionName {
        name: String,
    },
    /// Pi RPC manual compaction. This is distinct from the TUI-only `/compact`
    /// slash command, which is never sent through `prompt` by MiniPi.
    Compact {
        #[serde(rename = "customInstructions", skip_serializing_if = "Option::is_none")]
        custom_instructions: Option<String>,
    },
    ClearQueue,
    Abort,
    Bash {
        command: String,
    },
}

impl PiCommand {
    pub fn kind(&self) -> CommandKind {
        match self {
            Self::GetState => CommandKind::GetState,
            Self::GetEntries { .. } => CommandKind::GetEntries,
            Self::GetAvailableModels => CommandKind::GetAvailableModels,
            Self::SetModel { .. } => CommandKind::SetModel,
            Self::GetAvailableThinkingLevels => CommandKind::GetAvailableThinkingLevels,
            Self::SetThinkingLevel { .. } => CommandKind::SetThinkingLevel,
            Self::Prompt { .. } => CommandKind::Prompt,
            Self::SetSessionName { .. } => CommandKind::SetSessionName,
            Self::Compact { .. } => CommandKind::Compact,
            Self::ClearQueue => CommandKind::ClearQueue,
            Self::Abort => CommandKind::Abort,
            Self::Bash { .. } => CommandKind::Bash,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum StreamingBehavior {
    #[serde(rename = "steer")]
    Steer,
    #[serde(rename = "followUp")]
    FollowUp,
}

/// An absent ID lets the supervisor allocate its usual request ID.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PiRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(flatten)]
    pub command: PiCommand,
}

impl From<PiCommand> for PiRequest {
    fn from(command: PiCommand) -> Self {
        Self { id: None, command }
    }
}

#[cfg(test)]
mod tests;
