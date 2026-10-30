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
    // Unknown native response evidence must still be lossless; its diagnostic
    // category is not a new universally supported operation.
    let unknown = SessionOperation::Other("future-native-verb".into());
    assert_eq!(unknown.as_str(), "future-native-verb");
    assert_eq!(unknown.name(), "other");
}
