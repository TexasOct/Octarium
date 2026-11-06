use octarium_agent_protocol::AgentKey;

#[test]
fn the_shared_registry_registers_every_built_in_agent() {
    let registry = super::registry();
    assert_eq!(registry.len(), 3);
    for key in [
        octarium_pi::agent::KEY,
        octarium_codex::KEY,
        octarium_acp::agent::KEY,
    ] {
        let key = AgentKey::new(key);
        assert!(registry.contains(&key), "{} is registered", key.as_str());
        assert!(
            registry.registration(&key).is_ok(),
            "{} has a profile, factory and catalog",
            key.as_str()
        );
    }
}

#[test]
fn the_shared_runtime_builds_from_the_shared_registry() {
    // `from_registry` refuses a registration without a catalog, so a successful
    // build is the assertion that every built-in agent can be resolved.
    let _dependencies = super::dependencies();
}
