//! Terminal execution and the crate-private aliases the desktop and daemon
//! still reach. Composition lives in `minipi-host`; this crate is scheduled for
//! deletion once `terminal` moves to the desktop.
#[cfg(test)]
use minipi_domain as domain;
#[cfg(test)]
use minipi_pi as pi;

mod runtime;
pub mod terminal;

// Temporary internal aliases: none of these has a public facade on the backend.
// Call sites inside the crate keep their module spelling (`crate::agents`,
// `crate::git`, `crate::sessions`, `crate::instrumentation`) until the aliases
// disappear with the crate.
#[allow(
    unused_imports,
    reason = "backend-internal `crate::agents` paths have no caller after the tests moved"
)]
pub(crate) use minipi_agents as agents;
#[allow(
    unused_imports,
    reason = "backend-internal `crate::git` paths have no caller after the tests moved"
)]
pub(crate) use minipi_git as git;
#[allow(
    unused_imports,
    reason = "the host tree spells `crate::app::…`; the alias has no non-test caller"
)]
pub(crate) use minipi_host as app;
pub(crate) use minipi_service as backend;
#[cfg(test)]
pub(crate) use minipi_sessions as sessions;
#[cfg(test)]
pub(crate) use minipi_store::{files, persistence, workspaces};
#[cfg(test)]
pub(crate) use minipi_telemetry as instrumentation;

#[cfg(test)]
mod agents_owner_tests;
#[cfg(test)]
mod instrumentation_tests;
#[cfg(test)]
mod test_support;
