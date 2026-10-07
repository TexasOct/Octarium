//! Composition boundary for application-wide dependencies.

pub mod bootstrap;
pub(crate) mod services;

pub use bootstrap::open_app;
