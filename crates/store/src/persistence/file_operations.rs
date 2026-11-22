//! Daemon-owned original operation journal. Blocking worker/headless API only.
//! No method here opens a workspace entry or executes a filesystem mutation.
use std::{
    fs::File,
    io::Read,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use octarium_api::{
    BackendError, BackendId, ErrorCode,
    files::operations::{
        FileObjectIdentity, FileOperationIntent, FileOperationKey, FileOperationRecord,
        FileOperationRefusal, FileOperationStatus,
    },
};
use serde::{Deserialize, Serialize};

use super::private_directory::Directory;

const VERSION: u32 = 1;
const MAX_DOCUMENT_BYTES: u64 = 64 * 1024;
const RECOVERED_UNKNOWN: &str =
    "the original executor ended without a confirmed durable receipt; query only, do not replay";

#[derive(Clone, Debug)]
pub struct FileOperationJournal {
    root: PathBuf,
    backend: BackendId,
    directory: Arc<Mutex<Option<Arc<Directory>>>>,
}
impl FileOperationJournal {
    /// A dedicated private daemon directory, never client preferences/drafts or
    /// a workspace root. Construction performs no IO. Caller retains its daemon
    /// store ownership; the root must be absolute and no code may replace it or
    /// unlink live lock files.
    pub fn new(root: impl Into<PathBuf>, backend: BackendId) -> Self {
        Self {
            root: root.into(),
            backend,
            directory: Arc::new(Mutex::new(None)),
        }
    }

    /// Persist an immutable original BEFORE any effect. An existing identity
    /// returns its old receipt but never a fresh execution permission. Differing
    /// arguments conflict without altering the original document.
    pub fn prepare(&self, intent: FileOperationIntent) -> Result<FileOperationLease, BackendError> {
        intent.validate()?;
        let mut lease = self.open(&intent.key, true)?;
        if let Some(previous) = &lease.record {
            if previous.intent != intent {
                return Err(storage(
                    ErrorCode::Conflict,
                    "original file operation arguments differ",
                ));
            }
            lease.recover()?;
            return Ok(lease);
        }
        let record = FileOperationRecord {
            intent,
            revision: 1,
            status: FileOperationStatus::Prepared,
        };
        lease.replace(record)?;
        lease.fresh = true;
        Ok(lease)
    }

    /// Recover only after acquiring the stable exclusive operation lock. A live
    /// executor returns Busy, not a false crash. InFlight becomes durable Unknown;
    /// object existence, watch events and transport request ledgers are not proof.
    pub fn inspect(&self, key: &FileOperationKey) -> Result<FileOperationLease, BackendError> {
        let mut lease = self.open(key, false)?;
        lease.recover()?;
        Ok(lease)
    }

    fn open(
        &self,
        key: &FileOperationKey,
        create: bool,
    ) -> Result<FileOperationLease, BackendError> {
        if !self.root.is_absolute() {
            return Err(storage(
                ErrorCode::InvalidInput,
                "file operation journal requires an absolute private root",
            ));
        }
        if key.backend != self.backend {
            return Err(storage(
                ErrorCode::WrongBackend,
                "foreign file operation backend",
            ));
        }
        let directory = {
            let mut pinned = self.directory.lock().map_err(|_| {
                storage(ErrorCode::WorkerFailed, "journal directory owner poisoned")
            })?;
            if pinned.is_none() {
                *pinned = Some(Arc::new(Directory::open(&self.root)?));
            }
            pinned
                .as_ref()
                .expect("initialized journal directory")
                .clone()
        };
        directory.verify_path(&self.root)?;
        // Hash the full strict typed key, not a caller-controlled path. Distinct
        // workspaces/backends cannot alias merely by reusing an operation ID.
        let bytes =
            serde_json::to_vec(key).map_err(|error| storage(ErrorCode::InvalidInput, error))?;
        let stem = super::hex_digest(&bytes);
        // Inspection never allocates a per-key lock for an absent original.
        // Prepare publishes/locks that stable inode BEFORE writing a record; a
        // concurrent first prepare may linearize after this absent observation.
        let lock = directory.lock(&stem, create)?;
        let record = if lock.is_some() {
            read_record(&directory, &stem, key)?
        } else {
            if directory.read(&stem)?.is_some() {
                return Err(storage(
                    ErrorCode::ReadFailed,
                    "file operation record has no stable lock",
                ));
            }
            None
        };
        Ok(FileOperationLease {
            directory,
            _lock: lock,
            stem,
            record,
            fresh: false,
            poisoned: false,
        })
    }
}

/// Non-cloneable exclusive custody. Retain this across effect execution AND
/// receipt publication; dropping does not cancel an effect or erase its record.
/// A recovered/duplicate lease cannot call begin, even for Prepared. There is no
/// replay, reset, delete or Unknown-to-success shortcut in this API.
pub struct FileOperationLease {
    directory: Arc<Directory>,
    _lock: Option<File>,
    stem: String,
    record: Option<FileOperationRecord>,
    fresh: bool,
    poisoned: bool,
}
impl FileOperationLease {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(crate) fn directory_stage(&self) -> (&File, String) {
        (
            self.directory.handle(),
            format!(".{}.create-dir", self.stem),
        )
    }

    pub fn record(&self) -> Result<Option<&FileOperationRecord>, BackendError> {
        if self.poisoned {
            return Err(storage(
                ErrorCode::UnknownOutcome,
                "journal write outcome is uncertain; inspect the original operation again",
            ));
        }
        Ok(self.record.as_ref())
    }

    /// Only the original fresh owner may proceed. Success means InFlight was
    /// synced before execution, NOT that a workspace directory grant is valid.
    /// The caller must still revalidate its live handles and exclusive effect.
    pub fn begin(&mut self) -> Result<(), BackendError> {
        if !self.fresh || !matches!(self.current()?.status, FileOperationStatus::Prepared) {
            return Err(storage(
                ErrorCode::UnknownOutcome,
                "only a fresh original file operation may begin; do not replay",
            ));
        }
        self.fresh = false;
        self.transition(FileOperationStatus::InFlight)
    }

    /// The trusted effect owner supplies identity only after its exclusive
    /// create and required workspace-entry/directory durability have succeeded.
    /// Journal durability does not supply that filesystem guarantee by itself.
    pub fn complete(&mut self, entry: FileObjectIdentity) -> Result<(), BackendError> {
        if !matches!(self.current()?.status, FileOperationStatus::InFlight) {
            return Err(storage(
                ErrorCode::Conflict,
                "file operation is not executing",
            ));
        }
        self.transition(FileOperationStatus::Completed { entry })
    }

    /// Refusal is terminal and may assert no effect only from positive owner
    /// knowledge. If effect completion is uncertain, use unknown instead.
    pub fn refuse(
        &mut self,
        reason: FileOperationRefusal,
        detail: String,
    ) -> Result<(), BackendError> {
        match self.current()?.status {
            FileOperationStatus::Prepared if !self.fresh => {
                return Err(storage(
                    ErrorCode::UnknownOutcome,
                    "recovered file operations are query only",
                ));
            }
            FileOperationStatus::Prepared | FileOperationStatus::InFlight => {}
            _ => {
                return Err(storage(
                    ErrorCode::Conflict,
                    "file operation already has a terminal outcome",
                ));
            }
        }
        self.transition(FileOperationStatus::Refused { reason, detail })?;
        self.fresh = false;
        Ok(())
    }

    pub fn unknown(&mut self, detail: String) -> Result<(), BackendError> {
        if !matches!(self.current()?.status, FileOperationStatus::InFlight) {
            return Err(storage(
                ErrorCode::Conflict,
                "only an executing operation can become unknown",
            ));
        }
        self.transition(FileOperationStatus::Unknown { detail })
    }

    fn current(&self) -> Result<&FileOperationRecord, BackendError> {
        if self.poisoned {
            return Err(storage(
                ErrorCode::UnknownOutcome,
                "journal write outcome is uncertain; drop the lease and inspect the same original operation",
            ));
        }
        self.record
            .as_ref()
            .ok_or_else(|| storage(ErrorCode::NotFound, "file operation is not recorded"))
    }
    fn recover(&mut self) -> Result<(), BackendError> {
        if self
            .record
            .as_ref()
            .is_some_and(|record| matches!(record.status, FileOperationStatus::InFlight))
        {
            self.transition(FileOperationStatus::Unknown {
                detail: RECOVERED_UNKNOWN.into(),
            })?;
        }
        Ok(())
    }
    fn transition(&mut self, status: FileOperationStatus) -> Result<(), BackendError> {
        let mut record = self.current()?.clone();
        record.revision = record
            .revision
            .checked_add(1)
            .ok_or_else(|| storage(ErrorCode::Closed, "file operation revision exhausted"))?;
        record.status = status;
        self.replace(record)
    }
    fn replace(&mut self, record: FileOperationRecord) -> Result<(), BackendError> {
        self.replace_with(record, |directory, stem, bytes| {
            directory.write(stem, bytes)
        })
    }
    fn replace_with(
        &mut self,
        record: FileOperationRecord,
        write: impl FnOnce(&Directory, &str, &[u8]) -> Result<(), BackendError>,
    ) -> Result<(), BackendError> {
        record.validate()?;
        let bytes = serde_json::to_vec(&Document {
            version: VERSION,
            record: record.clone(),
        })
        .map_err(|error| storage(ErrorCode::WriteFailed, error))?;
        if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
            return Err(storage(
                ErrorCode::Oversized,
                "file operation document exceeds its limit",
            ));
        }
        if let Err(error) = write(&self.directory, &self.stem, &bytes) {
            // A failed directory fsync can follow a successful atomic rename.
            // Never execute/transition again from stale in-memory Prepared.
            self.poisoned = true;
            self.fresh = false;
            return Err(error);
        }
        self.record = Some(record);
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u32,
    record: FileOperationRecord,
}
fn read_record(
    directory: &Directory,
    stem: &str,
    key: &FileOperationKey,
) -> Result<Option<FileOperationRecord>, BackendError> {
    let Some(mut file) = directory.read(stem)? else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_DOCUMENT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| storage(ErrorCode::ReadFailed, error))?;
    if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
        return Err(storage(
            ErrorCode::Oversized,
            "file operation document exceeds its limit",
        ));
    }
    let document: Document =
        serde_json::from_slice(&bytes).map_err(|error| storage(ErrorCode::ReadFailed, error))?;
    if document.version != VERSION || document.record.intent.key != *key {
        return Err(storage(
            ErrorCode::InvalidInput,
            "foreign or unsupported file operation document",
        ));
    }
    document.record.validate()?;
    // Confirm uncertain post-rename durability before adopting a receipt.
    directory.sync(&file)?;
    Ok(Some(document.record))
}
fn storage(code: ErrorCode, detail: impl std::fmt::Display) -> BackendError {
    BackendError::new(code, format!("file operation journal: {detail}"))
}

#[cfg(all(test, unix))]
mod tests;
