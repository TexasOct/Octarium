use super::parse_command_inventory;
#[test]
fn discovered_commands_are_validated_sorted_and_deduplicated() {
    assert_eq!(
        parse_command_inventory(
            &serde_json::json!({"commands":[{"name":"help"},{"name":"agent"},{"name":"help"}]})
        )
        .unwrap(),
        vec!["agent", "help"]
    );
    assert!(
        parse_command_inventory(&serde_json::json!({"commands":[{"name":"bad command"}]})).is_err()
    );
    assert!(parse_command_inventory(&serde_json::json!({})).is_err());
    assert!(
        parse_command_inventory(&serde_json::json!({"commands":[]}))
            .unwrap()
            .is_empty()
    );
}
