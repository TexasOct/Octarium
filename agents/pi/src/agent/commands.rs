//! Translation between shared session intents/operations and Pi's command
//! vocabulary. No process state, request custody or lifecycle policy lives here.
use octarium_agent_protocol::{
    AgentCommandError, HistoryAnchor, PromptDelivery, SessionIntent, SessionOperation,
};

use crate::protocol::{CommandKind, PiCommand, StreamingBehavior};

pub fn encode_intent(intent: SessionIntent) -> Result<serde_json::Value, AgentCommandError> {
    intent.validate_command_target(octarium_agent_protocol::AgentCapabilities::none())?;
    let command = match intent {
        SessionIntent::Prompt {
            text,
            images,
            delivery,
        } => PiCommand::prompt(
            &text,
            &images,
            match delivery {
                PromptDelivery::Now => None,
                PromptDelivery::Steer => Some(StreamingBehavior::Steer),
                PromptDelivery::FollowUp => Some(StreamingBehavior::FollowUp),
            },
        ),
        SessionIntent::SetModel { model } => PiCommand::SetModel {
            provider: model.provider,
            model_id: model.id,
        },
        SessionIntent::DecidePermission { .. } => {
            return Err(AgentCommandError::Unsupported {
                capability: octarium_agent_protocol::Capability::Approvals,
            });
        }
        SessionIntent::SetOption(_) => {
            return Err(AgentCommandError::Unsupported {
                capability: octarium_agent_protocol::Capability::SessionOptions,
            });
        }
        SessionIntent::SetThinking { level } => PiCommand::SetThinkingLevel {
            level: level.into(),
        },
        SessionIntent::RenameSession { name } => PiCommand::SetSessionName {
            name: name.unwrap_or_default(),
        },
        SessionIntent::Compact { instructions } => PiCommand::Compact {
            custom_instructions: instructions,
        },
        SessionIntent::ResumeQueue => {
            return Err(AgentCommandError::Unsupported {
                capability: octarium_agent_protocol::Capability::QueueResume,
            });
        }
        SessionIntent::ClearQueue => PiCommand::ClearQueue,
        SessionIntent::Abort => PiCommand::Abort,
        SessionIntent::ReadSelection => PiCommand::GetState,
        SessionIntent::ReadModels => PiCommand::GetAvailableModels,
        SessionIntent::ReadThinkingLevels => PiCommand::GetAvailableThinkingLevels,
        SessionIntent::DiscoverCommands => PiCommand::GetCommands,
        SessionIntent::ReadHistory { anchor } => PiCommand::GetEntries {
            since: match anchor {
                HistoryAnchor::Head => None,
                HistoryAnchor::After(since) => Some(since),
            },
        },
        SessionIntent::RunBash { command } => PiCommand::Bash { command },
    };
    serde_json::to_value(command).map_err(|_| AgentCommandError::InvalidCommand)
}

/// Compatibility ingress for wire fixtures and deferred extension controls.
/// Live product orchestration constructs SessionIntent directly.
pub fn intent_from_command(command: serde_json::Value) -> Result<SessionIntent, AgentCommandError> {
    let text = |key: &str| {
        command
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    Ok(match CommandKind::from(text("type")) {
        CommandKind::GetState => SessionIntent::ReadSelection,
        CommandKind::GetEntries => SessionIntent::ReadHistory {
            anchor: command
                .get("since")
                .and_then(serde_json::Value::as_str)
                .map(|v| HistoryAnchor::After(v.into()))
                .unwrap_or(HistoryAnchor::Head),
        },
        CommandKind::GetAvailableModels => SessionIntent::ReadModels,
        CommandKind::GetAvailableThinkingLevels => SessionIntent::ReadThinkingLevels,
        CommandKind::GetCommands => SessionIntent::DiscoverCommands,
        CommandKind::SetModel => SessionIntent::SetModel {
            model: octarium_agent_protocol::ModelIdentity::new(text("provider"), text("modelId")),
        },
        CommandKind::SetThinkingLevel => SessionIntent::SetThinking {
            level: text("level").into(),
        },
        CommandKind::SetSessionName => SessionIntent::RenameSession {
            name: Some(text("name")),
        },
        CommandKind::Compact => SessionIntent::Compact {
            instructions: command
                .get("customInstructions")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned),
        },
        CommandKind::ClearQueue => SessionIntent::ClearQueue,
        CommandKind::Abort => SessionIntent::Abort,
        CommandKind::Bash => SessionIntent::RunBash {
            command: text("command"),
        },
        CommandKind::Prompt => {
            let images = command
                .get("images")
                .and_then(serde_json::Value::as_array)
                .map(|images| {
                    images
                        .iter()
                        .filter_map(|v| {
                            Some(octarium_domain::session::PromptImage {
                                mime_type: v.get("mimeType")?.as_str()?.to_owned(),
                                data: v.get("data")?.as_str()?.into(),
                                display_name: None,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            SessionIntent::Prompt {
                text: text("message"),
                images,
                delivery: match text("streamingBehavior").as_str() {
                    "steer" => PromptDelivery::Steer,
                    "followUp" => PromptDelivery::FollowUp,
                    _ => PromptDelivery::Now,
                },
            }
        }
        _ => return Err(AgentCommandError::InvalidCommand),
    })
}

pub(super) fn operation_from_wire(tag: &str) -> SessionOperation {
    use SessionOperation as O;
    match CommandKind::from(tag) {
        CommandKind::Prompt => O::Prompt,
        CommandKind::Bash => O::RunBash,
        CommandKind::GetState => O::ReadSelection,
        CommandKind::GetEntries => O::ReadHistory,
        CommandKind::GetAvailableModels => O::ReadModels,
        CommandKind::SetModel => O::SetModel,
        CommandKind::GetAvailableThinkingLevels => O::ReadThinkingLevels,
        CommandKind::SetThinkingLevel => O::SetThinking,
        CommandKind::SetSessionName => O::RenameSession,
        CommandKind::Compact => O::Compact,
        CommandKind::ClearQueue => O::ClearQueue,
        CommandKind::Abort => O::Abort,
        CommandKind::GetCommands => O::DiscoverCommands,
        other => O::Other(other.as_str().to_owned()),
    }
}

#[cfg(test)]
mod tests;
