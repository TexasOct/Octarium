//! The only production choice of concrete agent implementation.
use minipi_agent_protocol::{AgentKey, AgentRegistry};
use minipi_backend::app::RuntimeDependencies;

pub fn dependencies() -> RuntimeDependencies {
    let mut registry = AgentRegistry::new();
    registry
        .register(minipi_pi::agent::registration())
        .expect("unique built-in agent");
    registry
        .register(minipi_codex::registration(
            minipi_codex::CodexConfig::default(),
        ))
        .expect("unique built-in agent");
    registry
        .register(minipi_acp::agent::registration(minipi_acp::codex_config()))
        .expect("unique built-in agent");
    RuntimeDependencies::from_registry(registry, AgentKey::new(minipi_pi::agent::KEY))
        .expect("built-in agents have catalogs")
}

#[cfg(test)]
mod tests;
