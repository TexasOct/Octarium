//! Local filesystem, session state, workspace and persistence capabilities.

pub mod app;
pub mod backend;
pub use backend::allocate_service_id;
use minipi_domain as domain;
use minipi_pi as pi;
pub mod files;
pub mod persistence;
pub mod sessions;
pub mod settings;
pub mod workspaces;
