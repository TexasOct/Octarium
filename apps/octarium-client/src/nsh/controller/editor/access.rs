//! Remote-only source-file IO. All operations run off the controller/UI thread.
use std::sync::Arc;

use octarium_api::identity::FileKey;
use octarium_domain::workspace::WorkspaceFileId;
use octarium_store::{
    files::{
        EditableText, FileFingerprint, FileLoadRequest, FileOperationError, FileSaveRequest,
        FileSaveTarget, FileStatRequest,
    },
    persistence::{FileDraft, FilesClientPersistence},
};
use octarium_wire::{WireFileFailure, WireFileOperation, WireFileValue, WirePath, WireSaveTarget};

pub(super) enum Operation {
    Resolve(WorkspaceFileId),
    Load {
        request: FileLoadRequest,
        key: FileKey,
        drafts: Arc<dyn FilesClientPersistence>,
    },
    Reload(FileLoadRequest),
    Save(FileSaveRequest),
    Stat(FileStatRequest),
}

pub(super) enum Reply {
    Resolved(WorkspaceFileId),
    Restored(u64, FileDraft),
    Loaded(u64, Result<EditableText, FileOperationError>),
    Saved(u64, Result<FileFingerprint, FileOperationError>),
    Stat(u64, Result<FileFingerprint, FileOperationError>),
}

impl Operation {
    pub(super) fn failed(&self, message: String) -> Option<Reply> {
        let error = FileOperationError::ReadFailed(message);
        match self {
            Self::Resolve(_) => None,
            Self::Load { request, .. } | Self::Reload(request) => {
                Some(Reply::Loaded(request.generation, Err(error)))
            }
            Self::Save(request) => Some(Reply::Saved(request.generation, Err(error))),
            Self::Stat(request) => Some(Reply::Stat(request.generation, Err(error))),
        }
    }
}

pub(super) fn remote(workspace: crate::RemoteWorkspace) -> super::Execute {
    // A separate acquisition remains owned by the editor/in-flight operation,
    // independent of the connection worker's session observation.
    Arc::new(move |operation| {
        let files = workspace.files();
        match operation {
            Operation::Resolve(file) => {
                let value = call(
                    &files,
                    WireFileOperation::Resolve {
                        path: path(&file).map_err(|e| e.to_string())?,
                    },
                )
                .map_err(|e| e.to_string())?;
                let WireFileValue::Resolved { path } = value else {
                    return Err("Unexpected resolve response".into());
                };
                let path = path.to_path_buf();
                let file = if path.is_absolute() {
                    WorkspaceFileId::from_absolute_path(path)
                } else {
                    WorkspaceFileId::new(path)
                }
                .map_err(|e| e.to_string())?;
                Ok(Reply::Resolved(file))
            }
            Operation::Load {
                request,
                key,
                drafts,
            } => {
                match drafts.load_file(&key) {
                    Ok(Some(draft)) => return Ok(Reply::Restored(request.generation, draft)),
                    Err(error) => {
                        return Ok(Reply::Loaded(
                            request.generation,
                            Err(FileOperationError::ReadFailed(error.to_string())),
                        ));
                    }
                    Ok(None) => {}
                }
                Ok(load(&files, request))
            }
            Operation::Reload(request) => Ok(load(&files, request)),
            Operation::Save(request) => {
                let result = (|| {
                    let target = match request.target {
                        FileSaveTarget::Existing { expected } => WireSaveTarget::Existing {
                            expected: (&expected).into(),
                        },
                        FileSaveTarget::RecreateConfirmed => WireSaveTarget::RecreateConfirmed,
                    };
                    fingerprint(call(
                        &files,
                        WireFileOperation::Save {
                            path: path(&request.file_id)?,
                            text: request.text.as_ref().clone(),
                            line_ending: request.line_ending.into(),
                            target,
                        },
                    )?)
                })();
                Ok(Reply::Saved(request.generation, result))
            }
            Operation::Stat(request) => {
                let result = (|| {
                    fingerprint(call(
                        &files,
                        WireFileOperation::Stat {
                            path: path(&request.file_id)?,
                        },
                    )?)
                })();
                Ok(Reply::Stat(request.generation, result))
            }
        }
    })
}
fn load(files: &crate::RemoteFiles, request: FileLoadRequest) -> Reply {
    let result = (|| {
        let WireFileValue::Loaded {
            path: canonical,
            text,
            fingerprint,
            line_ending,
            logical_lines,
        } = call(
            files,
            WireFileOperation::Load {
                path: path(&request.file_id)?,
            },
        )?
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
    })();
    Reply::Loaded(request.generation, result)
}
fn path(file: &WorkspaceFileId) -> Result<WirePath, FileOperationError> {
    WirePath::from_path(file.as_path()).map_err(|_| FileOperationError::Denied)
}
fn fingerprint(value: WireFileValue) -> Result<FileFingerprint, FileOperationError> {
    match value {
        WireFileValue::Fingerprint { fingerprint } => Ok((&fingerprint).into()),
        _ => Err(unexpected()),
    }
}
fn unexpected() -> FileOperationError {
    FileOperationError::ReadFailed("Unexpected daemon editor response".into())
}
fn call(
    files: &crate::RemoteFiles,
    operation: WireFileOperation,
) -> Result<WireFileValue, FileOperationError> {
    files
        .execute(operation)
        .map_err(|e| FileOperationError::ReadFailed(e.to_string()))?
        .map_err(failure)
}
fn failure(error: WireFileFailure) -> FileOperationError {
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
