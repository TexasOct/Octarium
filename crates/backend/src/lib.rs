//! Local filesystem, session state, workspace and persistence capabilities.
use minipi_domain as domain;
#[cfg(test)]
use minipi_pi as pi;

pub mod agents;
pub mod app;
pub mod backend;
pub mod files;
pub mod git;
pub mod instrumentation;
pub mod persistence;
mod runtime;
pub mod sessions;
pub mod settings;
pub mod terminal;
pub mod workspaces;

#[cfg(test)]
mod test_support;
