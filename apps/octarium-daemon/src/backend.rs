//! Daemon-owned backend composition, storage ownership and execution services.
pub(crate) mod files;
pub(crate) mod git;
pub(crate) mod host;
pub(crate) mod lock;
pub(crate) mod project_validation;
pub(crate) mod pty;
pub(crate) mod state;
