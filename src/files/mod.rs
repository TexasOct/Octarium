//! Contained workspace filesystem and retained file policy, without GPUI.

pub(crate) mod editor;
pub(crate) mod resource;
pub(crate) mod service;
pub(crate) mod tree;

pub use service::{PreviewState, WorkspaceError, WorkspaceNode, WorkspaceService};
