//! Native daemon dialing: local endpoint selection, startup authority and lane construction.
pub(crate) mod connector;
mod daemon;
mod local;
pub use daemon::LocalDaemon;
