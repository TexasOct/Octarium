//! Off-thread workspace file operations for the retained file editor.
//!
//! Every request runs on a background executor thread. The GPUI thread only
//! builds a request and applies the returned outcome, so no filesystem read,
//! write, flush, or digest runs inside render or an interaction handler.
//!
//! An outcome carries the workspace, file, and generation tokens that created
//! its request. The controller compares those tokens against the live resource
//! before applying anything, so a completion that lost the race — a folder
//! closed, a tab closed and reopened, a newer save started — is discarded
//! instead of overwriting current state.

use crate::{
    domain::workspace::{WorkspaceFileId, WorkspaceId},
    files::{
        resource::{FileLoadRequest, FileSaveRequest, FileSaveTarget, FileStatRequest},
        service::{
            EditableText, FileFingerprint, FileImage, FileOperationError, WorkspaceError,
            WorkspaceService, encode_line_endings,
        },
    },
};

/// One unit of background filesystem work.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileOpenRequest {
    pub workspace_id: WorkspaceId,
    pub file_id: WorkspaceFileId,
    pub generation: u64,
}

#[derive(Clone, Debug)]
pub enum FileIoRequest {
    ResolveOpen(FileOpenRequest),
    Load(FileLoadRequest),
    LoadImage(FileLoadRequest),
    Stat(FileStatRequest),
    Save(FileSaveRequest),
}

/// The result of one background filesystem request.
#[derive(Clone, Debug)]
pub enum FileIoOutcome {
    OpenResolved {
        workspace_id: WorkspaceId,
        file_id: WorkspaceFileId,
        generation: u64,
        result: Result<WorkspaceFileId, WorkspaceError>,
    },
    Loaded {
        workspace_id: WorkspaceId,
        file_id: WorkspaceFileId,
        generation: u64,
        result: Result<EditableText, FileOperationError>,
    },
    ImageLoaded {
        workspace_id: WorkspaceId,
        file_id: WorkspaceFileId,
        generation: u64,
        result: Result<FileImage, FileOperationError>,
    },
    Stat {
        workspace_id: WorkspaceId,
        file_id: WorkspaceFileId,
        generation: u64,
        result: Result<FileFingerprint, FileOperationError>,
    },
    Saved {
        workspace_id: WorkspaceId,
        file_id: WorkspaceFileId,
        generation: u64,
        result: Result<FileFingerprint, FileOperationError>,
    },
}

impl FileIoOutcome {
    pub fn workspace_id(&self) -> &WorkspaceId {
        match self {
            Self::OpenResolved { workspace_id, .. }
            | Self::Loaded { workspace_id, .. }
            | Self::ImageLoaded { workspace_id, .. }
            | Self::Stat { workspace_id, .. }
            | Self::Saved { workspace_id, .. } => workspace_id,
        }
    }

    pub fn file_id(&self) -> &WorkspaceFileId {
        match self {
            Self::OpenResolved { file_id, .. }
            | Self::Loaded { file_id, .. }
            | Self::ImageLoaded { file_id, .. }
            | Self::Stat { file_id, .. }
            | Self::Saved { file_id, .. } => file_id,
        }
    }
}

/// Runs workspace-owned editor operations, including explicit external files.
///
/// The executor is cheap to clone and runs no I/O until [`Self::run`] is
/// called, so it can be moved into a background task per request.
#[derive(Clone, Debug)]
pub struct FileIoExecutor {
    service: WorkspaceService,
    log_context: minipi_logging::LogContext,
}

impl FileIoExecutor {
    pub fn new(service: WorkspaceService) -> Self {
        Self {
            service,
            log_context: Default::default(),
        }
    }

    pub fn with_log_context(mut self, context: minipi_logging::LogContext) -> Self {
        self.log_context = context;
        self
    }
    pub fn service(&self) -> &WorkspaceService {
        &self.service
    }

    /// Runs one request to completion on the calling thread.
    ///
    /// Call this from a background executor task only. `stat_file` hashes the
    /// whole file, and both save paths flush and sync before they report
    /// success, so a UI-thread call would stall interaction.
    pub fn run(&self, request: FileIoRequest) -> FileIoOutcome {
        match request {
            FileIoRequest::ResolveOpen(request) => FileIoOutcome::OpenResolved {
                workspace_id: request.workspace_id.clone(),
                file_id: request.file_id.clone(),
                generation: request.generation,
                result: if self.service.workspace_id().ok().as_ref() == Some(&request.workspace_id)
                {
                    self.service.editor_file_id(&request.file_id)
                } else {
                    Err(WorkspaceError::Denied)
                },
            },
            FileIoRequest::Load(request) => FileIoOutcome::Loaded {
                workspace_id: request.workspace_id.clone(),
                file_id: request.file_id.clone(),
                generation: request.generation,
                result: self
                    .service
                    .load_editable_text(&request.workspace_id, &request.file_id),
            },
            FileIoRequest::LoadImage(request) => FileIoOutcome::ImageLoaded {
                workspace_id: request.workspace_id.clone(),
                file_id: request.file_id.clone(),
                generation: request.generation,
                result: self
                    .service
                    .load_image(&request.workspace_id, &request.file_id),
            },
            FileIoRequest::Stat(request) => FileIoOutcome::Stat {
                workspace_id: request.workspace_id.clone(),
                file_id: request.file_id.clone(),
                generation: request.generation,
                result: self
                    .service
                    .stat_file(&request.workspace_id, &request.file_id),
            },
            FileIoRequest::Save(request) => {
                let write_started = std::time::Instant::now();
                // Encode once, immediately before the write, so the service
                // always receives the bytes that belong on disk and borrows
                // them instead of copying the buffer again.
                let encoded = encode_line_endings(request.text.as_str(), request.line_ending);
                let text: &str = &encoded;
                let result = match &request.target {
                    FileSaveTarget::Existing { expected } => self.service.save_existing_file(
                        &request.workspace_id,
                        &request.file_id,
                        expected,
                        text,
                    ),
                    FileSaveTarget::RecreateConfirmed => {
                        self.service.recreate_missing_file_confirmed(
                            &request.workspace_id,
                            &request.file_id,
                            text,
                        )
                    }
                };
                if let Some(logger) = &self.service.logger {
                    let (context, file_ref) = crate::files::instrumentation::context(
                        logger,
                        &request.workspace_id.to_string(),
                        request.file_id.as_path(),
                    );
                    logger.emit(
                        if result.is_ok() {
                            &crate::files::instrumentation::SAVE_WRITTEN
                        } else {
                            &crate::files::instrumentation::SAVE_FAILED
                        },
                        &if self.log_context.is_empty() {
                            context
                        } else {
                            self.log_context.clone()
                        },
                        |f| {
                            if let Some(reference) = &file_ref {
                                f.reference("file_ref", reference);
                            }
                            f.unsigned("write_generation", request.generation);
                            f.unsigned(
                                "duration_ms",
                                write_started.elapsed().as_millis().min(u64::MAX as u128) as u64,
                            );
                            f.label(
                                "reason",
                                result
                                    .as_ref()
                                    .err()
                                    .map(crate::files::instrumentation::reason)
                                    .unwrap_or("none"),
                            );
                            f.label(
                                "target",
                                match request.target {
                                    FileSaveTarget::Existing { .. } => "existing",
                                    FileSaveTarget::RecreateConfirmed => "recreate",
                                },
                            );
                        },
                    );
                }
                FileIoOutcome::Saved {
                    workspace_id: request.workspace_id.clone(),
                    file_id: request.file_id.clone(),
                    generation: request.generation,
                    result,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
