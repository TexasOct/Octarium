//! The editor's `SourceFiles` over an acquired workspace: Wire path, value and
//! failure encoding for resolve/load/save/stat. Each call takes the
//! workspace's file lane at call time, so a separate acquisition stays owned by
//! the editor's in-flight operation, independent of the connection worker's
//! session observation.
use octarium_domain::workspace::WorkspaceFileId;
use octarium_store::files::{
    EditableText, FileFingerprint, FileImage, FileOperationError, FileSaveRequest, FileSaveTarget,
};
use octarium_ui_files::editor::source::SourceFiles;
use octarium_wire::{
    files::{WireFileFailure, WireFileOperation, WireFileValue, WireSaveTarget},
    ids::WirePath,
};

use super::RemoteFiles;
use crate::RemoteWorkspace;

impl SourceFiles for RemoteWorkspace {
    fn resolve(&self, file: WorkspaceFileId) -> Result<WorkspaceFileId, String> {
        let value = call(
            &self.files(),
            WireFileOperation::Resolve {
                path: path(&file).map_err(|e| e.to_string())?,
            },
        )
        .map_err(|e| e.to_string())?;
        let WireFileValue::Resolved { path } = value else {
            return Err("Unexpected resolve response".into());
        };
        let path = path.to_path_buf();
        if path.is_absolute() {
            WorkspaceFileId::from_absolute_path(path)
        } else {
            WorkspaceFileId::new(path)
        }
        .map_err(|e| e.to_string())
    }

    fn load(&self, file: &WorkspaceFileId) -> Result<EditableText, FileOperationError> {
        let WireFileValue::Loaded {
            path: canonical,
            text,
            fingerprint,
            line_ending,
            logical_lines,
        } = call(&self.files(), WireFileOperation::Load { path: path(file)? })?
        else {
            return Err(unexpected());
        };
        let canonical = canonical.to_path_buf();
        let file_id = if canonical.is_absolute() {
            WorkspaceFileId::from_absolute_path(canonical)
        } else {
            WorkspaceFileId::new(canonical)
        }
        .map_err(|_| FileOperationError::Denied)?;
        Ok(EditableText {
            file_id,
            text,
            fingerprint: (&fingerprint).into(),
            line_ending: line_ending.into(),
            logical_lines: usize::try_from(logical_lines).map_err(|_| unexpected())?,
        })
    }

    fn load_image(&self, file: &WorkspaceFileId) -> Result<FileImage, FileOperationError> {
        crate::async_runtime::block_on(self.files().load_image_async(file))
    }

    fn save(&self, request: FileSaveRequest) -> Result<FileFingerprint, FileOperationError> {
        let target = match request.target {
            FileSaveTarget::Existing { expected } => WireSaveTarget::Existing {
                expected: (&expected).into(),
            },
            FileSaveTarget::RecreateConfirmed => WireSaveTarget::RecreateConfirmed,
        };
        fingerprint(call(
            &self.files(),
            WireFileOperation::Save {
                path: path(&request.file_id)?,
                text: request.text.as_ref().clone(),
                line_ending: request.line_ending.into(),
                target,
            },
        )?)
    }

    fn stat(&self, file: &WorkspaceFileId) -> Result<FileFingerprint, FileOperationError> {
        fingerprint(call(
            &self.files(),
            WireFileOperation::Stat { path: path(file)? },
        )?)
    }
}

pub(super) fn path(file: &WorkspaceFileId) -> Result<WirePath, FileOperationError> {
    WirePath::from_path(file.as_path()).map_err(|_| FileOperationError::Denied)
}
fn fingerprint(value: WireFileValue) -> Result<FileFingerprint, FileOperationError> {
    match value {
        WireFileValue::Fingerprint { fingerprint } => Ok((&fingerprint).into()),
        _ => Err(unexpected()),
    }
}
pub(super) fn unexpected() -> FileOperationError {
    FileOperationError::ReadFailed("Unexpected daemon editor response".into())
}
fn call(
    files: &RemoteFiles,
    operation: WireFileOperation,
) -> Result<WireFileValue, FileOperationError> {
    files
        .execute(operation)
        .map_err(|e| FileOperationError::ReadFailed(e.to_string()))?
        .map_err(failure)
}
pub(super) fn failure(error: WireFileFailure) -> FileOperationError {
    match error {
        WireFileFailure::Denied => FileOperationError::Denied,
        WireFileFailure::Missing => FileOperationError::Missing,
        WireFileFailure::NotRegularFile => FileOperationError::NotRegularFile,
        WireFileFailure::UnsupportedEncoding => FileOperationError::UnsupportedEncoding,
        WireFileFailure::Binary => FileOperationError::Binary,
        WireFileFailure::Oversized { size, limit } => FileOperationError::Oversized { size, limit },
        WireFileFailure::TooManyLines { lines, limit } => FileOperationError::TooManyLines {
            lines: lines.min(usize::MAX as u64) as usize,
            limit: limit.min(usize::MAX as u64) as usize,
        },
        WireFileFailure::Conflict { expected, actual } => {
            FileOperationError::conflict(expected.as_ref().into(), actual.as_ref().into())
        }
        WireFileFailure::ChangedDuringOperation => FileOperationError::ChangedDuringOperation,
        WireFileFailure::ReadFailed { detail } => FileOperationError::ReadFailed(detail),
        WireFileFailure::WriteFailed { detail } => FileOperationError::WriteFailed(detail),
    }
}
