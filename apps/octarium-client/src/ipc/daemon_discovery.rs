//! Finding the local daemon.
//!
//! The daemon and the client share [`LocalPaths`], so both derive the same
//! default socket without duplicating runtime-directory rules. Discovery only
//! locates and connects; it never starts a daemon implicitly.
use std::path::PathBuf;

pub use octarium_bootstrap::LocalPaths;

/// The socket a daemon started without `--listen` binds.
pub fn default_socket_path() -> PathBuf {
    LocalPaths::discover().socket().to_path_buf()
}
