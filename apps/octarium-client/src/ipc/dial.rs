//! Dialing the daemon: one lifecycle authority, one handshake, bounded frames.
//!
//! Both children stay transport-level. Registry, workspace and control
//! contracts live in the sibling IPC modules and reach this seam only through
//! the captured profile and the lane factory declared here.
pub(crate) mod connection;
pub(crate) mod connector;
mod daemon;
mod local;
pub use daemon::LocalDaemon;
