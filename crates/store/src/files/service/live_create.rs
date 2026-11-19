//! Live Unix directory custody for one journalled exclusive empty-file create.
//! Serialized directory identities cannot construct this grant. Daemon admission
//! must still hold its workspace-removal fence and supply its current service.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

use octarium_api::{
    BackendError, ErrorCode, ServiceId, WorkspaceKey,
    files::operations::{
        FileCreateKind, FileObjectIdentity, FileOperationAuthority, FileOperationId,
        FileOperationIntent, FileOperationKey, FileOperationRecord, FileOperationRefusal,
        FileOperationStatus,
    },
};

use super::{WorkspaceService, unix_file};
use crate::persistence::FileOperationLease;

/// Non-cloneable, non-serializable live authority. An in-root directory alias is
/// resolved once: this retains its canonical destination, never the alias text.
/// Parent/root replacement is refused, not silently reacquired from its path.
/// Consumption does not cancel or undo an uncertain operation.
pub struct FileCreateGrant {
    service: WorkspaceService,
    service_id: ServiceId,
    workspace: WorkspaceKey,
    parent: fs::File,
    parent_path: PathBuf,
    authority: FileOperationAuthority,
}

impl WorkspaceService {
    /// Blocking daemon/worker API. Capture only after exact workspace admission;
    /// the supplied service is correlation evidence, not authentication itself.
    pub fn capture_create_directory(
        &self,
        service: ServiceId,
        workspace: WorkspaceKey,
        relative: impl AsRef<Path>,
    ) -> Result<FileCreateGrant, BackendError> {
        if service.backend != workspace.backend
            || service.epoch == 0
            || workspace.workspace != self.workspace_id
        {
            return Err(failure(
                ErrorCode::InvalidInput,
                "foreign directory capture scope",
            ));
        }
        let (parent_path, parent) = self
            .verified_read_handle(relative.as_ref(), true, || {})
            .map_err(|_| {
                failure(
                    ErrorCode::Denied,
                    "directory capture is unavailable or outside the workspace",
                )
            })?;
        let canonical_relative = parent_path
            .strip_prefix(&self.root)
            .map_err(|_| failure(ErrorCode::Denied, "directory capture escaped the workspace"))?;
        let parent_relative = canonical_relative
            .to_str()
            .ok_or_else(|| {
                failure(
                    ErrorCode::InvalidInput,
                    "directory capture requires a supported UTF-8 path",
                )
            })?
            .to_owned();
        let authority = FileOperationAuthority {
            service_epoch: service.epoch,
            root: identity(&self.root_handle.metadata().map_err(read_error)?),
            parent: identity(&parent.metadata().map_err(read_error)?),
            parent_relative,
        };
        authority.validate()?;
        Ok(FileCreateGrant {
            service: self.clone(),
            service_id: service,
            workspace,
            parent,
            parent_path,
            authority,
        })
    }
}

impl FileCreateGrant {
    /// Correlation evidence only. This never reconstructs the live directory
    /// handles or grants permission to execute an operation.
    pub fn authority(&self) -> &FileOperationAuthority {
        &self.authority
    }

    /// Build the immutable original using this exact live capture. The caller
    /// must persist it with FileOperationJournal::prepare before execute.
    pub fn intent(
        &self,
        operation: FileOperationId,
        kind: FileCreateKind,
        name: String,
    ) -> Result<FileOperationIntent, BackendError> {
        let intent = FileOperationIntent {
            key: FileOperationKey {
                backend: self.workspace.backend.clone(),
                workspace: self.workspace.workspace.clone(),
                operation,
            },
            authority: self.authority.clone(),
            kind,
            name,
        };
        intent.validate()?;
        Ok(intent)
    }

    /// Execute at most once with the original exclusive journal lease. Returned
    /// Completed means entry, parent AND receipt durability succeeded. Unknown
    /// never removes an exposed entry or grants a retry. Recovered Prepared is
    /// query-only, even if this process can capture matching directory evidence.
    ///
    /// Directory creation is explicitly refused before effects: mkdir followed
    /// by open cannot prove which directory object was created under substitution.
    /// A future identity-preserving publication primitive must close that gap.
    pub fn execute(
        self,
        lease: FileOperationLease,
        current_service: &ServiceId,
    ) -> Result<FileOperationRecord, BackendError> {
        self.execute_with(lease, current_service, |_| Ok(()))
    }

    fn execute_with(
        self,
        lease: FileOperationLease,
        current_service: &ServiceId,
        at: impl FnMut(Stage) -> io::Result<()>,
    ) -> Result<FileOperationRecord, BackendError> {
        self.execute_inner(lease, current_service, at).map_err(|error| {
            if matches!(error.code, ErrorCode::WriteFailed | ErrorCode::UnknownOutcome) {
                failure(ErrorCode::UnknownOutcome, detail("original receipt is uncertain; inspect the same operation, do not replay", error))
            } else { error }
        })
    }

    fn execute_inner(
        self,
        mut lease: FileOperationLease,
        current_service: &ServiceId,
        mut at: impl FnMut(Stage) -> io::Result<()>,
    ) -> Result<FileOperationRecord, BackendError> {
        let original = record(&lease)?;
        let expected = self.intent(
            original.intent.key.operation.clone(),
            original.intent.kind,
            original.intent.name.clone(),
        )?;
        if original.intent != expected {
            return Err(failure(
                ErrorCode::Conflict,
                "live directory grant does not match the immutable original",
            ));
        }
        if !matches!(original.status, FileOperationStatus::Prepared) {
            return Err(failure(
                ErrorCode::UnknownOutcome,
                "original operation is query only; do not execute again",
            ));
        }
        if current_service != &self.service_id {
            lease.refuse(
                FileOperationRefusal::StaleAuthority,
                "captured daemon authority has been replaced".into(),
            )?;
            return record(&lease);
        }
        if original.intent.kind == FileCreateKind::Directory {
            lease.refuse(
                FileOperationRefusal::Unsupported,
                "identity-preserving exclusive directory publication is not available".into(),
            )?;
            return record(&lease);
        }
        if self
            .service
            .verify_parent(&self.parent_path, &self.parent)
            .is_err()
        {
            lease.refuse(
                FileOperationRefusal::StaleAuthority,
                "captured root or parent directory was replaced".into(),
            )?;
            return record(&lease);
        }
        // This durable boundary precedes ALL workspace mutations. Freshness is
        // consumed by begin; no duplicate/recovered lease can cross it.
        lease.begin()?;
        if let Err(error) = at(Stage::BeforeEffect) {
            lease.refuse(
                FileOperationRefusal::NoEffect,
                detail("creation stopped before the exclusive effect", error),
            )?;
            return record(&lease);
        }
        if self
            .service
            .verify_parent(&self.parent_path, &self.parent)
            .is_err()
        {
            lease.refuse(
                FileOperationRefusal::StaleAuthority,
                "captured directory changed before the exclusive effect".into(),
            )?;
            return record(&lease);
        }
        let name = unix_file::name(std::ffi::OsStr::new(&original.intent.name))
            .map_err(|error| failure(ErrorCode::InvalidInput, error))?;
        let file = match unix_file::open_named(
            &self.parent,
            &name,
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NONBLOCK,
        ) {
            Ok(file) => file,
            Err(error) => {
                let refusal = match error.raw_os_error() {
                    Some(libc::EEXIST) => Some(FileOperationRefusal::Collision),
                    Some(libc::EACCES | libc::EPERM | libc::EROFS) => {
                        Some(FileOperationRefusal::Denied)
                    }
                    Some(libc::ENOENT | libc::ENOTDIR | libc::ELOOP) => {
                        Some(FileOperationRefusal::StaleAuthority)
                    }
                    _ => None,
                };
                // Unclassified IO failures can be uncertain, particularly on
                // remote filesystems. An Err alone is not proof of no effect.
                if let Some(reason) = refusal {
                    lease.refuse(reason, detail("exclusive create was refused", error))?;
                } else {
                    lease.unknown(detail("exclusive create outcome is uncertain", error))?;
                }
                return record(&lease);
            }
        };
        let confirm = (|| -> io::Result<FileObjectIdentity> {
            at(Stage::AfterEffect)?;
            let metadata = file.metadata()?;
            if !metadata.is_file() {
                return Err(io::Error::other("created handle is not a regular file"));
            }
            file.sync_all()?;
            at(Stage::BeforeParentSync)?;
            self.parent.sync_all()?;
            at(Stage::BeforeReceipt)?;
            self.service
                .verify_parent(&self.parent_path, &self.parent)
                .map_err(|_| io::Error::other("captured root or parent changed after creation"))?;
            let present =
                unix_file::entry_stat(&self.parent, std::ffi::OsStr::new(&original.intent.name))?;
            use std::os::unix::fs::MetadataExt as _;
            if present.st_dev as u64 != metadata.dev()
                || present.st_ino != metadata.ino()
                || present.st_mode & libc::S_IFMT != libc::S_IFREG
            {
                return Err(io::Error::other(
                    "created entry was replaced before receipt",
                ));
            }
            Ok(identity(&metadata))
        })();
        match confirm {
            Ok(entry) => lease.complete(entry).map_err(|error| {
                failure(
                    ErrorCode::UnknownOutcome,
                    detail(
                        "created entry receipt durability is uncertain; inspect the original",
                        error,
                    ),
                )
            })?,
            Err(error) => lease.unknown(detail(
                "created entry outcome is uncertain; do not replay",
                error,
            ))?,
        }
        record(&lease)
    }
}

#[derive(Clone, Copy)]
enum Stage {
    BeforeEffect,
    AfterEffect,
    BeforeParentSync,
    BeforeReceipt,
}

fn identity(metadata: &fs::Metadata) -> FileObjectIdentity {
    use std::os::unix::fs::MetadataExt as _;
    FileObjectIdentity::Unix {
        device: metadata.dev(),
        inode: metadata.ino(),
    }
}
fn record(lease: &FileOperationLease) -> Result<FileOperationRecord, BackendError> {
    lease.record()?.cloned().ok_or_else(|| {
        failure(
            ErrorCode::NotFound,
            "original file operation is not recorded",
        )
    })
}
fn read_error(error: io::Error) -> BackendError {
    failure(ErrorCode::ReadFailed, error)
}
fn failure(code: ErrorCode, detail: impl std::fmt::Display) -> BackendError {
    BackendError::new(code, format!("live file create: {detail}"))
}
fn detail(context: &str, error: impl std::fmt::Display) -> String {
    let mut value = format!("{context}: {error}");
    let mut end = value.len().min(4096);
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    value.truncate(end);
    value
}

#[cfg(test)]
mod tests;
