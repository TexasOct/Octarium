//! Concrete native adapters grouped by the application capability they compose.
pub mod agents;
pub mod app;
pub mod files;
pub mod instrumentation;
mod loader;
pub mod locale;
pub mod logging;
pub mod os_locale;
pub mod windows;
pub mod workspaces;

// Retain established imports while implementations live with their owners.
pub use agents as agent;
pub use app::{persistence, project_validation, startup};
pub use files::drafts::{delivery as draft_delivery, store as file_drafts};
pub use loader::{capture::dock_to_gpui, discovery};
pub use logging as logging_lifetime;
pub use windows as native;
pub use workspaces::{LocalTerminalFactory, LocalTerminalRuntime, ScopedTerminalFactory};
