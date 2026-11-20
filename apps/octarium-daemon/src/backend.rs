//! Daemon-owned backend composition, storage ownership and execution services.
pub(crate) mod files;
pub(crate) mod git;
pub(crate) mod host;
pub(crate) mod provisioning;
pub(crate) mod pty;
// Foundation primitives; production admission and owner adapters are not wired yet.
#[allow(dead_code)]
pub(crate) mod resources;
pub(crate) mod state;
