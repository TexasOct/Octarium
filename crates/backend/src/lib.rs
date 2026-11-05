//! Local backend orchestration over the state layer in `minipi-store`, the Git
//! controller in `minipi-git`, the agent directory in `minipi-agents` and the
//! evidence seam in `minipi-telemetry`.
use minipi_domain as domain;
#[cfg(test)]
use minipi_pi as pi;

pub mod app;
pub mod backend;
mod runtime;
pub mod sessions;
pub mod terminal;

// Temporary internal aliases: the state layer lives in `minipi-store`, the Git
// controller in `minipi-git`, the agent directory in `minipi-agents` and the
// evidence seam in `minipi-telemetry`; none has a public facade on the backend.
// The agent directory and the evidence seam keep their backend module spelling:
// call sites inside the crate say `crate::agents` and `crate::instrumentation`.
pub(crate) use minipi_agents as agents;
#[allow(
    unused_imports,
    reason = "backend-internal `crate::git` paths have no caller after the tests moved"
)]
pub(crate) use minipi_git as git;
pub(crate) use minipi_store::{files, persistence, workspaces};
pub(crate) use minipi_telemetry as instrumentation;

#[cfg(test)]
mod agents_owner_tests;
#[cfg(test)]
mod instrumentation_tests;
#[cfg(test)]
mod test_support;
