//! Local backend orchestration over the state layer in `minipi-store`.
use minipi_domain as domain;
#[cfg(test)]
use minipi_pi as pi;

pub mod agents;
pub mod app;
pub mod backend;
pub mod git;
mod runtime;
pub mod terminal;

// Temporary internal aliases: the state layer lives in `minipi-store`, the
// session cluster in `minipi-sessions`; neither has a public facade on the
// backend.
pub(crate) use minipi_sessions as sessions;
pub(crate) use minipi_sessions::instrumentation;
pub(crate) use minipi_store::{files, persistence, workspaces};

#[cfg(test)]
mod test_support;
