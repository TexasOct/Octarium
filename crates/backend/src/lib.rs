//! Local backend orchestration over the state layer in `minipi-store`, the Git
//! controller in `minipi-git`, the agent directory in `minipi-agents`, the
//! session cluster in `minipi-sessions` and the evidence seam in
//! `minipi-telemetry`.
use minipi_domain as domain;
#[cfg(test)]
use minipi_pi as pi;

pub mod app;
mod runtime;
pub mod terminal;

// Temporary internal aliases: none of these has a public facade on the backend.
// Call sites inside the crate keep their module spelling (`crate::agents`,
// `crate::git`, `crate::sessions`, `crate::instrumentation`) until the aliases
// disappear with the crate.
pub(crate) use minipi_agents as agents;
#[allow(
    unused_imports,
    reason = "backend-internal `crate::git` paths have no caller after the tests moved"
)]
pub(crate) use minipi_git as git;
pub(crate) use minipi_service as backend;
pub(crate) use minipi_sessions as sessions;
pub(crate) use minipi_store::{files, persistence, workspaces};
pub(crate) use minipi_telemetry as instrumentation;

#[cfg(test)]
mod agents_owner_tests;
#[cfg(test)]
mod instrumentation_tests;
#[cfg(test)]
mod test_support;
