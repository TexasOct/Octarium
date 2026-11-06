//! The desktop's choice of concrete agents, shared with the daemon.
use octarium_host::RuntimeDependencies;

pub fn dependencies() -> RuntimeDependencies {
    octarium_builtin_agents::dependencies()
}

#[cfg(test)]
mod tests;
