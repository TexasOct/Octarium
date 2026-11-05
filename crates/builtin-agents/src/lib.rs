//! The one production composition of the built-in agent implementations.
//!
//! Agent registrations are chosen once per process. Keeping the choice here
//! means the desktop and the backend daemon resolve the same agents for the
//! same session instead of drifting as two copies of the same list.
use minipi_agent_protocol::{AgentKey, AgentRegistry};
use minipi_backend::app::RuntimeDependencies;
/// Builds the registry every host process shares.
pub fn registry() -> AgentRegistry {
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
    registry
}
/// Builds the runtime that executes the shared registry. Sessions open with
/// Pi unless the caller selects another registered agent.
pub fn dependencies() -> RuntimeDependencies {
    RuntimeDependencies::from_registry(registry(), AgentKey::new(minipi_pi::agent::KEY))
        .expect("built-in agents have catalogs")
}
#[cfg(test)]
mod tests;
