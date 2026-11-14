//! The Files feature: workspace tree, canonical file editor, read-only Git and
//! their NSH views.
//!
//! [`navigator`] is the tree model and its projection; [`browser`] is the
//! directory actor over the injected [`WorkspaceService`] and its
//! [`DirectoryWatch`]. [`editor`] owns retained canonical buffers, each with one
//! `store::FileResource`, and runs source I/O through
//! [`editor::source::SourceFiles`] and draft recovery through the existing
//! `FilesClientPersistence`. [`git`] is the read-only Git reader over the
//! [`git::port::GitService`] seam. [`view`] holds the NSH panes. Remote/Wire
//! encoding stays in the client's IPC adapters; nothing here names a transport.
//! Localized tree copy is [`copy`].
pub mod browser;
pub mod copy;
pub mod editor;
pub mod git;
pub mod navigator;
pub mod ports;
pub mod view;

pub use navigator::{
    model::{
        FileNode, FileNodeKind, FileNodeState, FilesTreeModel, FilesTreePath, TreeLoadRequest,
        TreeModelError,
    },
    projection::{TreeProjectionItem, TreeProjectionKey, TreeProjectionKind, TreeProjectionModel},
};
pub use ports::*;
