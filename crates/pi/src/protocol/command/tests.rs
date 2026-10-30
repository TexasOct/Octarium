use serde_json::json;

use super::{PiCommand, PiRequest, StreamingBehavior};
use crate::protocol::ThinkingLevel;

#[test]
fn commands_match_existing_wire_shapes() {
    let cases = [
        (PiCommand::GetState, json!({"type":"get_state"})),
        (PiCommand::GetCommands, json!({"type":"get_commands"})),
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
                images: Vec::new(),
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
        (
            PiCommand::Compact {
                custom_instructions: None,
            },
            json!({"type":"compact"}),
        ),
        (
            PiCommand::Compact {
                custom_instructions: Some("Keep API 🦀".into()),
            },
            json!({"type":"compact","customInstructions":"Keep API 🦀"}),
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
                images: Vec::new(),
                streaming_behavior: Some(behavior),
            },
        };
        assert_eq!(
            serde_json::to_value(request).unwrap(),
            json!({"type":"prompt","message":"hello","streamingBehavior":spelling,"id":"supplied"})
        );
    }
}
