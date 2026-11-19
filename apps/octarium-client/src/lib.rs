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
pub mod daemon;
mod ipc;
mod logging;
#[cfg(feature = "nsh")]
mod preferences;

#[cfg(feature = "nsh")]
pub mod nsh;
#[cfg(all(feature = "nsh", target_os = "macos"))]
mod runtime;
#[cfg(all(feature = "nsh", target_os = "macos"))]
pub use nsh::App;

/// App-local components are also registered by NSH's generated native host.
#[cfg(all(feature = "nsh", target_os = "macos"))]
#[nsh_core::prelude::native_components(macos)]
pub fn app_components(components: &nsh_platform_macos::Components) {
    nsh::register_components(components);
}

// The legacy GPUI client shell and its reference sources have been removed;
// Git history retains them. Earlier `nsh-neutral-surfaces` snapshot provenance
// lives under `.archive/nsh-reference-cleanup/`.
// The independent integration suite disables default features for headless
// client controls; neither app imports the other.
pub use ipc::*;
