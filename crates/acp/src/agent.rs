//! Reusable ACP runtime and captured discovery mechanisms.
//! Product profiles, launch defaults and registration belong to octarium-daemon.
mod catalog;
mod controls;
mod host;
mod queue;
mod runtime;

pub use catalog::Catalog;
pub use host::AcpHost;

/// Namespace used by the native storage and protocol codec.
pub const KEY: &str = "codex-acp";
