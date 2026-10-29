//! Contained workspace filesystem and retained file policy, without GPUI.

pub(crate) mod api;
pub(crate) mod editor;
pub mod instrumentation;
pub(crate) mod resource;
pub(crate) mod service;
pub(crate) mod tree;
mod watch;
pub use api::FileServiceAdapter;
pub use editor::io::{FileIoExecutor, FileIoOutcome, FileIoRequest, FileOpenRequest};
pub use resource::{
    BatchApproval, CloseDecision, CloseRequest, ConflictDecision, FileLoadRequest, FileResource,
    FileResourceActionError, FileResourceCommand, FileResourceOperation, FileResourceState,
    FileSaveRequest, FileSaveTarget, FileStatRequest, RecreateDecision, SavedBaseline,
};
pub use service::{
    EditableText, FileConflict, FileFingerprint, FileImage, FileOperationError, LineEnding,
    MAX_IMAGE_BYTES, PreviewState, WorkspaceError, WorkspaceNode, WorkspaceService, is_image_path,
};
pub use tree::{
    FileNode, FileNodeKind, FileNodeState, FilesTreeModel, FilesTreePath, TreeLoadRequest,
    TreeModelError,
};
pub use watch::{StructureChanges, StructureWatch};
