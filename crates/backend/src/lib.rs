//! Local backend orchestration over the state layer in `minipi-store`.
use minipi_domain as domain;
#[cfg(test)]
use minipi_pi as pi;

pub mod agents;
pub mod app;
pub mod backend;
pub mod git;
pub mod instrumentation;
mod runtime;
pub mod sessions;
pub mod terminal;

// Temporary internal aliases: the state layer lives in `minipi-store` and has
// no public facade on the backend.
pub(crate) use minipi_store::{files, persistence, workspaces};

#[cfg(test)]
mod test_support;
