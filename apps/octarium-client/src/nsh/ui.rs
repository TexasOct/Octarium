//! Native presentation, layered by interface surface.
//!
//! - [`shell`]: safe-area layout, Modern styling, native material, navigation rail.
//! - [`sessions`]: the session list, the reading column, message rendering and the composer stack
//!   it hosts (editor protocol, adoption binding, completion).
//! - [`files`]: the workspace file tree (editor/preview land next).
//! - [`subagents`]: the observed child runs of the selected session.
//! - [`settings`]: settings page and agent picker.
//!
//! [`app`] composes them and [`state`] owns view state.

pub(crate) mod app;
pub(crate) mod editor;
pub(crate) mod files;
pub(crate) mod git;
pub(crate) mod sessions;
pub(crate) mod settings;
pub(crate) mod shell;
pub(crate) mod state;
pub(crate) mod subagents;

/// The native editor protocol under its historical path.
pub(crate) use sessions::native_editor;
/// The agent picker belongs to the settings layer.
pub(crate) use settings::agent_picker;

/// The daemon profile the connection starts from.
pub(crate) use super::profile;
