//! Base storage primitives: no business types, no operation state machines.
//!
//! Modules outside this file may use these directly, but nothing here may
//! mention workspaces, sessions, files, drafts or UI layout. The eventual move
//! is file-for-file into this directory; the re-exports keep call sites stable
//! during that migration.
pub(crate) mod kv;

#[allow(unused_imports, reason = "facade: consumers arrive as files move in")]
pub(crate) use super::draft_io::{
    lock_document, private_directory, private_directory_with_sync, sync_directory,
    verify_private_directory,
};
pub use super::private_blob::PrivateBlobStore;
#[allow(unused_imports, reason = "facade: consumers arrive as files move in")]
pub(crate) use super::private_directory::Directory;
