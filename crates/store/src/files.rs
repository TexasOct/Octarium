//! Contained workspace filesystem and retained file policy, without GPUI.

pub(crate) mod api;
pub(crate) mod editor;
pub mod instrumentation;
pub(crate) mod resource;
pub(crate) mod service;
pub(crate) mod tree;
mod watch;
pub use api::{FileServiceAdapter, map_file_error};
pub use editor::io::{FileIoExecutor, FileIoOutcome, FileIoRequest, FileOpenRequest};
pub use resource::{
    BatchApproval, CloseDecision, CloseRequest, ConflictDecision, FileLoadRequest, FileResource,
    FileResourceActionError, FileResourceCommand, FileResourceOperation, FileResourceState,
    FileSaveRequest, FileSaveTarget, FileStatRequest, RecreateDecision, SavedBaseline,
};
#[cfg(unix)]
pub use service::FileCreateGrant;
pub use service::{
    DEFAULT_HISTORY_PREVIEW_BYTES, EditableText, FileConflict, FileFingerprint, FileImage,
    FileImageSnapshotExt, FileOperationError, LineEnding, MAX_IMAGE_BYTES, MAX_PREVIEW_BYTES,
    PreviewState, WorkspaceError, WorkspaceNode, WorkspaceService, encode_line_endings,
    is_image_path, valid_entry_name,
};
pub use tree::{
    FileNode, FileNodeKind, FileNodeState, FilesTreeModel, FilesTreePath, TreeLoadRequest,
    TreeModelError,
};
pub use watch::{StructureChanges, StructureWatch, StructureWatchPool};
