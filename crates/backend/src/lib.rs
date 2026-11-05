//! Local backend orchestration over the state layer in `minipi-store` and the
//! Git controller in `minipi-git`.
use minipi_domain as domain;
#[cfg(test)]
use minipi_pi as pi;

pub mod agents;
pub mod app;
pub mod backend;
pub mod instrumentation;
mod runtime;
pub mod sessions;
pub mod terminal;

// Temporary internal aliases: the state layer lives in `minipi-store`, the Git
// controller in `minipi-git`, and neither has a public facade on the backend.
#[allow(
    unused_imports,
    reason = "backend-internal `crate::git` paths have no caller after the tests moved"
)]
pub(crate) use minipi_git as git;
pub(crate) use minipi_store::{files, persistence, workspaces};

#[cfg(test)]
mod test_support;
