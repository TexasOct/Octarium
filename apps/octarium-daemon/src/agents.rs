//! The daemon's one production composition of built-in agents.
//!
//! Agent registrations are chosen once in the process that executes sessions.
//! A client never composes this list: it learns the served agents from the
//! backend and may choose only among them.
mod fixture;
mod products;

use octarium_agent_protocol::{AgentKey, AgentRegistry};
use octarium_host::RuntimeDependencies;

/// Builds the registry the daemon executes.
pub fn registry() -> AgentRegistry {
    let mut registry = AgentRegistry::new();
    if fixture::requested() {
        registry
            .register(fixture::registration())
            .expect("unique fixture agent");
        return registry;
    }
    registry
        .register(products::pi::registration())
        .expect("unique built-in agent");
    registry
        .register(products::codex::registration(
            octarium_codex::CodexConfig::default(),
        ))
        .expect("unique built-in agent");
    registry
        .register(products::acp::registration())
        .expect("unique built-in agent");
    registry
}

/// Builds the runtime that executes the daemon registry. Sessions open with Pi
/// unless the caller selects another registered agent.
pub fn dependencies() -> RuntimeDependencies {
    let legacy = if fixture::requested() {
        AgentKey::new(fixture::KEY)
    } else {
        AgentKey::new(octarium_pi::agent::KEY)
    };
    RuntimeDependencies::from_registry(registry(), legacy).expect("built-in agents have catalogs")
}

#[cfg(test)]
pub(crate) fn fixture_dependencies() -> RuntimeDependencies {
    RuntimeDependencies::from_registration(fixture::registration()).expect("fixture has a catalog")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_daemon_registers_every_built_in_agent() {
        let registry = registry();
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
    fn the_daemon_runtime_builds_from_its_registry() {
        let _dependencies = dependencies();
    }
}
