//! Base storage primitives: no business types, no operation state machines.
//!
//! Nothing under `persistence::base` may mention workspaces, sessions, files,
//! drafts, or UI layout.

pub(crate) mod atomic;
pub(crate) mod draft_io;
pub(crate) mod kv;
mod private_blob;
pub(crate) mod private_directory;

#[allow(unused_imports, reason = "base facade used by store domains and tests")]
pub(crate) use draft_io::{
    lock_document, private_directory, private_directory_with_sync, sync_directory,
    verify_private_directory,
};
pub use private_blob::PrivateBlobStore;
pub(crate) use private_directory::Directory;
