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
mod tests {
    use super::{PiCommand, PiRequest, StreamingBehavior};
    use crate::protocol::ThinkingLevel;
    use serde_json::json;

    #[test]
    fn commands_match_existing_wire_shapes() {
        let cases = [
            (PiCommand::GetState, json!({"type":"get_state"})),
            (
                PiCommand::GetEntries { since: None },
                json!({"type":"get_entries"}),
            ),
            (
                PiCommand::GetEntries {
                    since: Some("e1".into()),
                },
                json!({"type":"get_entries","since":"e1"}),
            ),
            (
                PiCommand::GetAvailableModels,
                json!({"type":"get_available_models"}),
            ),
            (
                PiCommand::SetModel {
                    provider: "p".into(),
                    model_id: "m".into(),
                },
                json!({"type":"set_model","provider":"p","modelId":"m"}),
            ),
            (
                PiCommand::GetAvailableThinkingLevels,
                json!({"type":"get_available_thinking_levels"}),
            ),
            (
                PiCommand::SetThinkingLevel {
                    level: ThinkingLevel::High,
                },
                json!({"type":"set_thinking_level","level":"high"}),
            ),
            (
                PiCommand::Prompt {
                    message: "hello".into(),
                    streaming_behavior: None,
                },
                json!({"type":"prompt","message":"hello"}),
            ),
            (
                PiCommand::SetSessionName {
                    name: "name".into(),
                },
                json!({"type":"set_session_name","name":"name"}),
            ),
            (PiCommand::ClearQueue, json!({"type":"clear_queue"})),
            (PiCommand::Abort, json!({"type":"abort"})),
            (
                PiCommand::Bash {
                    command: "ls".into(),
                },
                json!({"type":"bash","command":"ls"}),
            ),
        ];
        for (command, expected) in cases {
            assert_eq!(command.kind().as_str(), expected["type"].as_str().unwrap());
            assert_eq!(serde_json::to_value(&command).unwrap(), expected);
            assert_eq!(
                serde_json::to_value(PiRequest::from(command)).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn prompt_behavior_and_supplied_id_have_exact_spellings() {
        for (behavior, spelling) in [
            (StreamingBehavior::Steer, "steer"),
            (StreamingBehavior::FollowUp, "followUp"),
        ] {
            let request = PiRequest {
                id: Some("supplied".into()),
                command: PiCommand::Prompt {
                    message: "hello".into(),
                    streaming_behavior: Some(behavior),
                },
            };
            assert_eq!(
                serde_json::to_value(request).unwrap(),
                json!({"type":"prompt","message":"hello","streamingBehavior":spelling,"id":"supplied"})
            );
        }
    }
}
