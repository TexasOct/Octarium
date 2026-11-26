use super::*;
use octarium_domain::session::tool::ToolCategory;

#[test]
fn built_in_tools_resolve_to_presentation_categories() {
    let profile = profile();
    assert_eq!(profile.resolve("Read"), ToolCategory::Read);
    assert_eq!(profile.resolve("MultiEdit"), ToolCategory::Edit);
    assert_eq!(profile.resolve("Grep"), ToolCategory::Search);
    assert_eq!(profile.resolve("Bash"), ToolCategory::Execute);
    assert_eq!(profile.resolve("WebFetch"), ToolCategory::Network);
    assert_eq!(profile.resolve("Task"), ToolCategory::Delegate);
    assert_eq!(profile.resolve("ExitPlanMode"), ToolCategory::Plan);
    assert_eq!(profile.resolve("mcp__server__tool"), ToolCategory::Generic);
    assert_eq!(profile.resolve("Unknown"), ToolCategory::Generic);
}

#[test]
fn presentations_carry_validated_targets_and_commands() {
    let bash = presentation(
        "Bash",
        &serde_json::json!({"command": "ls -la", "description": "List"}),
    );
    assert_eq!(bash.command.as_deref(), Some("ls -la"));
    assert_eq!(bash.preview, "ls -la");
    assert_eq!(bash.execution_sources, vec!["ls -la"]);
    assert_eq!(bash.target.as_deref(), Some("List"));

    let edit = presentation("Edit", &serde_json::json!({"file_path": "/tmp/a.rs"}));
    assert_eq!(edit.target.as_deref(), Some("/tmp/a.rs"));
    assert_eq!(edit.category, ToolCategory::Edit);

    let mcp = presentation("mcp__server__search", &serde_json::json!({"query": "x"}));
    assert_eq!(mcp.category, ToolCategory::Generic);
    assert_eq!(mcp.preview, "x");
}

#[test]
fn image_admission_bounds_are_shared_with_prompt_sending() {
    assert!(valid_image("image/png", 1024));
    assert!(!valid_image("image/svg+xml", 16));
    assert!(!valid_image("image/png", 3 * 1024 * 1024));
}
