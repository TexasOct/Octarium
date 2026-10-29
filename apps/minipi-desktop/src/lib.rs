//! Concrete native adapters consumed by application composition.
#[path = "composition/terminal.rs"]
mod terminal;
pub use terminal::{LocalTerminalFactory, LocalTerminalRuntime, ScopedTerminalFactory};
#[path = "composition/capture.rs"]
mod capture;
pub use capture::dock_to_gpui;
#[path = "composition/discovery.rs"]
pub mod discovery;
#[path = "composition/draft_delivery.rs"]
pub mod draft_delivery;
#[path = "composition/file_drafts.rs"]
pub mod file_drafts;
#[path = "composition/files.rs"]
pub mod files;
#[path = "composition/instrumentation.rs"]
pub mod instrumentation;
#[path = "composition/logging_lifetime.rs"]
pub mod logging_lifetime;
#[path = "composition/native.rs"]
pub mod native;
#[path = "composition/persistence.rs"]
pub mod persistence;
#[path = "composition/project_validation.rs"]
pub mod project_validation;
#[path = "composition/startup.rs"]
pub mod startup;
#[path = "composition/workspaces.rs"]
pub mod workspaces;

#[path = "composition/agent.rs"]
pub mod agent;
