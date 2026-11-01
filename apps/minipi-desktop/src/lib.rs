//! Concrete native adapters consumed by application composition.
mod terminal;
pub use terminal::{LocalTerminalFactory, LocalTerminalRuntime, ScopedTerminalFactory};
mod capture;
pub use capture::dock_to_gpui;
pub mod discovery;
pub mod draft_delivery;
pub mod file_drafts;
pub mod files;
pub mod instrumentation;
pub mod logging_lifetime;
pub mod native;
pub mod persistence;
pub mod project_validation;
pub mod startup;
pub mod workspaces;

pub mod agent;
