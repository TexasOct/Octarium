//! The only production choice of concrete agent implementation.
use minipi_agent::{AgentKey, AgentRegistry};
use minipi_backend::app::RuntimeDependencies;

pub fn dependencies() -> RuntimeDependencies {
    let mut registry = AgentRegistry::new();
    registry
        .register(minipi_pi::agent::registration())
        .expect("unique built-in agent");
    RuntimeDependencies::from_registration(
        registry
            .registration(&AgentKey::new(minipi_pi::agent::KEY))
            .expect("built-in agent registered"),
    )
    .expect("built-in agent has its catalog")
}
