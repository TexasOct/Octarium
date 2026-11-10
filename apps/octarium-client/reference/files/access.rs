//! Editor transport selection. Remote variants never open a local workspace
//! path: only client-owned editor state and draft persistence stay in this app.
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use octarium_domain::workspace::{WorkspaceFileId, WorkspaceId};
use octarium_store::files::*;
use octarium_wire::*;

#[derive(Clone)]
pub enum FileAccess {
    Daemon {
        files: crate::RemoteFiles,
        root: PathBuf,
        logger: Option<octarium_logging::Logger>,
    },
}
impl FileAccess {
    pub fn root(&self) -> &Path {
        match self {
            Self::Daemon { root, .. } => root,
        }
    }
    pub fn workspace_id(&self) -> Result<WorkspaceId, octarium_domain::workspace::IdentityError> {
        match self {
            Self::Daemon { files, .. } => Ok(files.workspace().workspace.clone()),
        }
    }
    pub fn logger(&self) -> Option<&octarium_logging::Logger> {
        match self {
            Self::Daemon { logger, .. } => logger.as_ref(),
        }
    }
    pub fn list_dir(&self, path: &Path) -> Result<Vec<WorkspaceNode>, WorkspaceError> {
        match self {
            Self::Daemon { files, .. } => {
                let path = if path.as_os_str().is_empty() {
                    None
                } else {
                    Some(wire_path(path).map_err(workspace_error)?)
                };
                match call(files, WireFileOperation::List { path }).map_err(workspace_error)? {
                    WireFileValue::Directory { entries } => Ok(entries
                        .into_iter()
                        .map(|e| WorkspaceNode {
                            name: e.name,
                            relative_path: e.path.to_path_buf(),
                            is_directory: e.is_directory,
                            is_symlink: e.is_symlink,
                            size: e.size,
                            modified: e.modified,
                        })
                        .collect()),
                    _ => Err(WorkspaceError::Unreadable(
                        "unexpected daemon directory answer".into(),
                    )),
                }
            }
        }
    }
    pub fn load_image(&self, file: &WorkspaceFileId) -> Result<FileImage, FileOperationError> {
        match self {
            Self::Daemon { files, .. } => image(files, file),
        }
    }
    /// Memory-only observer admission; native registrations live off-thread.
    pub fn directory_watch(&self) -> Result<Box<dyn octarium_ui_files::DirectoryWatch>, String> {
        match self {
            Self::Daemon { files, .. } => super::watch::DaemonDirectoryWatch::new(files.clone())
                .map(|watch| Box::new(watch) as Box<dyn octarium_ui_files::DirectoryWatch>),
        }
    }
    pub fn executor(&self) -> EditorExecutor {
        EditorExecutor {
            access: self.clone(),
            context: Default::default(),
        }
    }
}
#[derive(Clone)]
pub struct EditorExecutor {
    access: FileAccess,
    context: octarium_logging::LogContext,
}
impl EditorExecutor {
    pub fn with_log_context(mut self, context: octarium_logging::LogContext) -> Self {
        self.context = context;
        self
    }
    pub fn logger(&self) -> Option<&octarium_logging::Logger> {
        self.access.logger()
    }
    pub fn run(&self, request: FileIoRequest) -> FileIoOutcome {
        let files = match &self.access {
            FileAccess::Daemon { files, .. } => files,
        };
        match request {
            FileIoRequest::ResolveOpen(r) => FileIoOutcome::OpenResolved {
                workspace_id: r.workspace_id.clone(),
                file_id: r.file_id.clone(),
                generation: r.generation,
                result: self
                    .validate(&r.workspace_id)
                    .and_then(|()| {
                        match call(
                            files,
                            WireFileOperation::Resolve {
                                path: wire_path(r.file_id.as_path())?,
                            },
                        )? {
                            WireFileValue::Resolved { path } => file_id(path),
                            _ => Err(unexpected()),
                        }
                    })
                    .map_err(workspace_error),
            },
            FileIoRequest::Load(r) => FileIoOutcome::Loaded {
                workspace_id: r.workspace_id.clone(),
                file_id: r.file_id.clone(),
                generation: r.generation,
                result: self.validate(&r.workspace_id).and_then(|()| {
                    match call(
                        files,
                        WireFileOperation::Load {
                            path: wire_path(r.file_id.as_path())?,
                        },
                    )? {
                        WireFileValue::Loaded {
                            path,
                            text,
                            fingerprint,
                            line_ending,
                            logical_lines,
                        } => Ok(EditableText {
                            file_id: file_id(path)?,
                            text,
                            fingerprint: (&fingerprint).into(),
                            line_ending: line_ending.into(),
                            logical_lines: usize::try_from(logical_lines)
                                .map_err(|_| unexpected())?,
                        }),
                        _ => Err(unexpected()),
                    }
                }),
            },
            FileIoRequest::LoadImage(r) => FileIoOutcome::ImageLoaded {
                workspace_id: r.workspace_id.clone(),
                file_id: r.file_id.clone(),
                generation: r.generation,
                result: self
                    .validate(&r.workspace_id)
                    .and_then(|()| image(files, &r.file_id)),
            },
            FileIoRequest::Stat(r) => FileIoOutcome::Stat {
                workspace_id: r.workspace_id.clone(),
                file_id: r.file_id.clone(),
                generation: r.generation,
                result: self.validate(&r.workspace_id).and_then(|()| {
                    fingerprint(call(
                        files,
                        WireFileOperation::Stat {
                            path: wire_path(r.file_id.as_path())?,
                        },
                    )?)
                }),
            },
            FileIoRequest::Save(r) => FileIoOutcome::Saved {
                workspace_id: r.workspace_id.clone(),
                file_id: r.file_id.clone(),
                generation: r.generation,
                result: self.validate(&r.workspace_id).and_then(|()| {
                    let target = match r.target {
                        FileSaveTarget::Existing { expected } => WireSaveTarget::Existing {
                            expected: (&expected).into(),
                        },
                        FileSaveTarget::RecreateConfirmed => WireSaveTarget::RecreateConfirmed,
                    };
                    fingerprint(call(
                        files,
                        WireFileOperation::Save {
                            path: wire_path(r.file_id.as_path())?,
                            text: r.text.as_ref().clone(),
                            line_ending: r.line_ending.into(),
                            target,
                        },
                    )?)
                }),
            },
        }
    }
    fn validate(&self, workspace: &WorkspaceId) -> Result<(), FileOperationError> {
        if self.access.workspace_id().ok().as_ref() == Some(workspace) {
            Ok(())
        } else {
            Err(FileOperationError::Denied)
        }
    }
}
fn fingerprint(value: WireFileValue) -> Result<FileFingerprint, FileOperationError> {
    match value {
        WireFileValue::Fingerprint { fingerprint } => Ok((&fingerprint).into()),
        _ => Err(unexpected()),
    }
}
fn image(
    files: &crate::RemoteFiles,
    file: &WorkspaceFileId,
) -> Result<FileImage, FileOperationError> {
    let WireFileValue::Image {
        image,
        path,
        fingerprint,
        size,
    } = call(
        files,
        WireFileOperation::ImageOpen {
            path: wire_path(file.as_path())?,
        },
    )?
    else {
        return Err(unexpected());
    };
    let result = (|| {
        if size > MAX_IMAGE_BYTES {
            return Err(FileOperationError::Oversized {
                size,
                limit: MAX_IMAGE_BYTES,
            });
        }
        let mut bytes = Vec::with_capacity(size as usize);
        while bytes.len() < size as usize {
            let offset = bytes.len() as u64;
            let WireFileValue::ImageChunk {
                image: actual,
                offset: actual_offset,
                bytes: chunk,
            } = call(files, WireFileOperation::ImageRead { image, offset })?
            else {
                return Err(unexpected());
            };
            if actual != image
                || actual_offset != offset
                || chunk.is_empty()
                || chunk.len() > FILE_IMAGE_CHUNK_BYTES
                || bytes.len().saturating_add(chunk.len()) > size as usize
            {
                return Err(unexpected());
            }
            bytes.extend_from_slice(&chunk);
        }
        FileImage::from_snapshot(file_id(path)?, Arc::from(bytes), (&fingerprint).into())
    })();
    // No retry of a possibly completed write; image release is idempotent and
    // the daemon also revokes it on connection/scope loss and idle expiry.
    let _ = files.execute(WireFileOperation::ImageClose { image });
    result
}
fn call(
    files: &crate::RemoteFiles,
    operation: WireFileOperation,
) -> Result<WireFileValue, FileOperationError> {
    files
        .execute(operation)
        .map_err(|e| {
            FileOperationError::ReadFailed(format!(
                "daemon file operation: {e}; no operation was replayed"
            ))
        })?
        .map_err(failure)
}
fn wire_path(path: &Path) -> Result<WirePath, FileOperationError> {
    WirePath::from_path(path).map_err(|_| FileOperationError::Denied)
}
fn file_id(path: WirePath) -> Result<WorkspaceFileId, FileOperationError> {
    let path = path.to_path_buf();
    if path.is_absolute() {
        WorkspaceFileId::from_absolute_path(path)
    } else {
        WorkspaceFileId::new(path)
    }
    .map_err(|_| FileOperationError::Denied)
}
fn unexpected() -> FileOperationError {
    FileOperationError::ReadFailed("unexpected or inconsistent daemon file answer".into())
}
fn workspace_error(error: FileOperationError) -> WorkspaceError {
    match error {
        FileOperationError::Denied => WorkspaceError::Denied,
        FileOperationError::Missing => WorkspaceError::Missing,
        other => WorkspaceError::Unreadable(other.to_string()),
    }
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
