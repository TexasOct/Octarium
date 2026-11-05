//! The desktop's choice of concrete agents, shared with the daemon.
use minipi_backend::app::RuntimeDependencies;

pub fn dependencies() -> RuntimeDependencies {
    minipi_builtin_agents::dependencies()
}

#[cfg(test)]
mod tests;
