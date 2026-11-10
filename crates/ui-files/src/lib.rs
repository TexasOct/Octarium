//! Toolkit-neutral Files behaviour.
//!
//! The crate owns what a Files surface *decides*, not how it paints: the tree
//! model and its projection, the workspace/directory ports, the git port, the
//! file policy and draft protocol in [`client`], and localized tree copy in
//! [`copy`]. No renderer type, no widget, no panel registry. The retired GPUI
//! surface (navigator view, editor, preview, git diff/details, panel and its
//! save wiring) was deleted with the renderer; invariants that must survive are
//! recorded in the migration records and the crate README.
pub mod client;
pub mod copy;
pub mod git;
pub mod navigator;
pub mod ports;

pub use navigator::{
    model::{
        FileNode, FileNodeKind, FileNodeState, FilesTreeModel, FilesTreePath, TreeLoadRequest,
        TreeModelError,
    },
    projection::{TreeProjectionItem, TreeProjectionKey, TreeProjectionKind, TreeProjectionModel},
};
pub use ports::*;
