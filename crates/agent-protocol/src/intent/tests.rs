use super::*;

#[test]
fn reading_reasoning_levels_requires_the_same_optional_capability_as_setting_them() {
    assert_eq!(
        SessionIntent::ReadThinkingLevels.required_capability(),
        Some(Capability::ThinkingLevels)
    );
    assert_eq!(
        SessionIntent::SetThinking {
            level: ThinkingLevel::High
        }
        .required_capability(),
        Some(Capability::ThinkingLevels)
    );
}

#[test]
fn command_target_admission_is_additive_to_delivery_and_rejects_application_routes() {
    use crate::{AgentCapabilities, AgentCommandError};
    let prompt = |text: &str, delivery| SessionIntent::Prompt {
        text: text.into(),
        images: Vec::new(),
        delivery,
    };
    let intent = prompt(" /agent:new args ", PromptDelivery::FollowUp);
    assert!(matches!(
        intent.validate_command_target(AgentCapabilities::none()),
        Err(AgentCommandError::Unsupported {
            capability: Capability::CommandTargets
        })
    ));
    let capabilities = AgentCapabilities::none().with(Capability::CommandTargets);
    assert!(intent.validate_command_target(capabilities).is_ok());
    assert_eq!(
        intent.required_capability(),
        Some(Capability::QueueFollowUp)
    );
    assert!(!capabilities.supports(Capability::QueueFollowUp));
    for text in ["/app:new", "/agent:", "newer text\n\n/agent:new"] {
        assert!(matches!(
            prompt(text, PromptDelivery::Now).validate_command_target(AgentCapabilities::full()),
            Err(AgentCommandError::InvalidCommand)
        ));
    }
    assert!(
        prompt("explain /agent:new", PromptDelivery::Now)
            .validate_command_target(AgentCapabilities::none())
            .is_ok()
    );
}

#[test]
fn intents_share_operation_identity_and_keep_compatibility_labels() {
    let cases = [
        (
            SessionIntent::Prompt {
                text: String::new(),
                images: Vec::new(),
                delivery: PromptDelivery::Now,
            },
            SessionOperation::Prompt,
            "prompt",
        ),
        (
            SessionIntent::SetModel {
                model: ModelIdentity::new("provider", "model"),
            },
            SessionOperation::SetModel,
            "set_model",
        ),
        (
            SessionIntent::SetThinking {
                level: ThinkingLevel::High,
            },
            SessionOperation::SetThinking,
            "set_thinking_level",
        ),
        (
            SessionIntent::SetOption(octarium_domain::session::settings::SessionOptionChange::new(
                "mode", "safe",
            )),
            SessionOperation::SetOption,
            "set_option",
        ),
        (
            SessionIntent::RenameSession { name: None },
            SessionOperation::RenameSession,
            "set_session_name",
        ),
        (
            SessionIntent::Compact { instructions: None },
            SessionOperation::Compact,
            "compact",
        ),
        (
            SessionIntent::ClearQueue,
            SessionOperation::ClearQueue,
            "clear_queue",
        ),
        (SessionIntent::Abort, SessionOperation::Abort, "abort"),
        (
            SessionIntent::ReadHistory {
                anchor: HistoryAnchor::Head,
            },
            SessionOperation::ReadHistory,
            "get_entries",
        ),
        (
            SessionIntent::ReadSelection,
            SessionOperation::ReadSelection,
            "get_state",
        ),
        (
            SessionIntent::ReadModels,
            SessionOperation::ReadModels,
            "get_available_models",
        ),
        (
            SessionIntent::ReadThinkingLevels,
            SessionOperation::ReadThinkingLevels,
            "get_available_thinking_levels",
        ),
        (
            SessionIntent::DiscoverCommands,
            SessionOperation::DiscoverCommands,
            "get_commands",
        ),
        (
            SessionIntent::RunBash {
                command: "echo hi".into(),
            },
            SessionOperation::RunBash,
            "bash",
        ),
    ];
    for (intent, operation, name) in cases {
        assert_eq!(intent.operation(), operation);
        assert_eq!(intent.name(), name);
        assert_eq!(operation.as_str(), name);
    }
    assert_eq!(
        SessionIntent::SetOption(octarium_domain::session::settings::SessionOptionChange::new(
            "mode", "safe"
        ))
        .required_capability(),
        Some(Capability::SessionOptions)
    );
    // Unknown native response evidence must still be lossless; its diagnostic
    // category is not a new universally supported operation.
    let unknown = SessionOperation::Other("future-native-verb".into());
    assert_eq!(unknown.as_str(), "future-native-verb");
    assert_eq!(unknown.name(), "other");
}
