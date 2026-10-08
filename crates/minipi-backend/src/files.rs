//! Contained workspace filesystem and retained file policy, without GPUI.

pub(crate) mod api;
pub(crate) mod editor;
pub(crate) mod resource;
pub(crate) mod service;
pub(crate) mod tree;

pub use api::FileServiceAdapter;
pub use editor::io::{FileIoExecutor, FileIoOutcome, FileIoRequest, FileOpenRequest};
pub use resource::{
    BatchApproval, CloseDecision, CloseRequest, ConflictDecision, FileLoadRequest, FileResource,
    FileResourceActionError, FileResourceCommand, FileResourceOperation, FileResourceState,
    FileSaveRequest, FileSaveTarget, FileStatRequest, RecreateDecision, SavedBaseline,
};
pub use service::{EditableText, FileConflict, FileFingerprint, FileOperationError, LineEnding};
pub use service::{PreviewState, WorkspaceError, WorkspaceNode, WorkspaceService};
pub use tree::{
    FileNode, FileNodeKind, FileNodeState, FilesTreeModel, FilesTreePath, TreeLoadRequest,
    TreeModelError,
};
