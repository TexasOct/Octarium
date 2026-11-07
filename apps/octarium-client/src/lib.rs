//! Client side of a remote Octarium backend.
//!
//! [`Connection`] is the framing boundary. [`RemoteClient`] owns the reader
//! thread, correlates interleaved results and performs typed operations.
//! [`RemoteWorkspace`] and [`RemoteBackend`] expose that client as the
//! production `octarium-api` backend for one acquired daemon workspace.
//!
//! Boundary rules:
//! - `Connection` never spawns; [`RemoteClient`] owns its single reader thread so interleaved
//!   responses reach the matching pending request.
//! - Frames are encoded and decoded with the *negotiated* limits, never with a local default, so a
//!   peer cannot widen its own bound after the handshake.
//! - Protocol values stay wire values: `octarium-api` types are mapped before they reach this crate
//!   and after they leave it.
mod ipc;

// UI modules live in the client. The daemon uses the connection library with
// default features disabled, so headless tests never pull in GPUI.
#[cfg(feature = "ui")]
pub mod app;
#[cfg(feature = "ui")]
pub mod files;
#[cfg(feature = "ui")]
pub mod instrumentation;
#[cfg(feature = "ui")]
mod loader;
#[cfg(feature = "ui")]
pub mod locale;
#[cfg(feature = "ui")]
pub mod logging;
#[cfg(feature = "ui")]
pub mod os_locale;
#[cfg(feature = "ui")]
pub mod windows;
#[cfg(feature = "ui")]
pub mod workspaces;
#[cfg(feature = "ui")]
pub use app::{persistence, project_validation, startup};
#[cfg(feature = "ui")]
pub use files::drafts::{delivery as draft_delivery, store as file_drafts};
pub use ipc::*;
#[cfg(feature = "ui")]
pub use loader::{capture::dock_to_gpui, discovery};
#[cfg(feature = "ui")]
pub use logging as logging_lifetime;
#[cfg(feature = "ui")]
pub use windows as native;
#[cfg(feature = "legacy-test-support")]
pub use workspaces::LocalTerminalFactory;
#[cfg(feature = "ui")]
pub use workspaces::{LocalTerminalRuntime, ScopedTerminalFactory};
