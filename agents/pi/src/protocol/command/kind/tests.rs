use serde_json::json;

use super::CommandKind;

#[test]
fn known_command_kinds_roundtrip_with_exact_wire_names() {
    let cases = [
        (CommandKind::Prompt, "prompt"),
        (CommandKind::Bash, "bash"),
        (CommandKind::GetState, "get_state"),
        (CommandKind::GetCommands, "get_commands"),
        (CommandKind::GetEntries, "get_entries"),
        (CommandKind::GetAvailableModels, "get_available_models"),
        (CommandKind::SetModel, "set_model"),
        (
            CommandKind::GetAvailableThinkingLevels,
            "get_available_thinking_levels",
        ),
        (CommandKind::SetThinkingLevel, "set_thinking_level"),
        (CommandKind::SetSessionName, "set_session_name"),
        (CommandKind::Compact, "compact"),
        (CommandKind::ClearQueue, "clear_queue"),
        (CommandKind::Abort, "abort"),
        (CommandKind::ExtensionUiResponse, "extension_ui_response"),
    ];
    for (kind, name) in cases {
        assert_eq!(kind.as_str(), name);
        assert_eq!(CommandKind::from(name), kind);
        assert_eq!(CommandKind::from(name.to_owned()), kind);
        assert_eq!(serde_json::to_value(&kind).unwrap(), json!(name));
        assert_eq!(
            serde_json::from_value::<CommandKind>(json!(name)).unwrap(),
            kind
        );
    }
}

#[test]
fn unknown_command_kinds_preserve_arbitrary_names() {
    for name in [
        "future_command",
        "",
        "Prompt",
        " get_state ",
        "未来\ncommand",
    ] {
        let kind = serde_json::from_value::<CommandKind>(json!(name)).unwrap();
        assert_eq!(kind, CommandKind::Unknown(name.to_owned()));
        assert_eq!(kind.as_str(), name);
        assert_eq!(serde_json::to_value(&kind).unwrap(), json!(name));
        assert_eq!(String::from(kind), name);
    }
}

#[test]
fn command_kind_requires_a_string_without_coercion() {
    for value in [json!(null), json!(true), json!(42), json!([]), json!({})] {
        assert!(serde_json::from_value::<CommandKind>(value).is_err());
    }
}
