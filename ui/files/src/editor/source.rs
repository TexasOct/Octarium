//! The editor's source-file I/O seam: semantic requests and typed results,
//! no transport. The client adapts its acquired workspace lane (Remote/Wire
//! path, value and failure encoding) to this trait.
//!
//! Every call may block and runs on the editor's I/O thread, never the actor
//! or UI thread. Draft recovery is not here: the editor consults the existing
//! `FilesClientPersistence` before it asks for source text.
use octarium_domain::workspace::WorkspaceFileId;
use octarium_store::files::{
    EditableText, FileFingerprint, FileImage, FileOperationError, FileSaveRequest,
};

pub trait SourceFiles: Send + Sync {
    /// The canonical identity this workspace names `file` by. Canonical alias
    /// de-duplication happens before any buffer is created or bound.
    fn resolve(&self, file: WorkspaceFileId) -> Result<WorkspaceFileId, String>;
    /// The current source text and its fingerprint; the returned `file_id` is
    /// the canonical path the workspace read.
    fn load(&self, file: &WorkspaceFileId) -> Result<EditableText, FileOperationError>;
    /// The encoded raster payload and fingerprint for a read-only image file.
    fn load_image(&self, _file: &WorkspaceFileId) -> Result<FileImage, FileOperationError> {
        Err(FileOperationError::Binary)
    }
    /// Write against the request's save target (expected fingerprint or a
    /// confirmed recreate) and return the new fingerprint.
    fn save(&self, request: FileSaveRequest) -> Result<FileFingerprint, FileOperationError>;
    /// The on-disk fingerprint, for conflict and deletion checks.
    fn stat(&self, file: &WorkspaceFileId) -> Result<FileFingerprint, FileOperationError>;
}
