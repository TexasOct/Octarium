//! Private client-local composer documents. Payload and import receipts are
//! replaced together; no Backend registry or runtime data is written here.
use std::{
    fs,
    io::Read,
    num::NonZeroUsize,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use octarium_api::{
    BackendError, ErrorCode, QueueRecoveryKey, RequestHandle, SessionDraft,
    SessionDraftPersistence, SessionKey, identity::allocate_service_id, requests::RequestQueue,
};
use octarium_domain::{ConversationDrafts, session::PromptImage};
use serde::{Deserialize, Serialize};

use super::{DraftScope, hex_digest};

const VERSION: u32 = 1;
const MAX_DOCUMENT_BYTES: u64 = 64 * 1024 * 1024;

/// One client namespace. Independent clients do not share or synchronize drafts.
#[derive(Clone, Debug)]
pub struct SessionDraftStore {
    root: PathBuf,
    scope: DraftScope,
}

impl SessionDraftStore {
    pub fn new(root: impl Into<PathBuf>, scope: DraftScope) -> Self {
        Self {
            root: root.into(),
            scope,
        }
    }

    /// Start a bounded local IO worker. Construction performs no filesystem IO.
    pub fn start(self) -> Result<Arc<dyn SessionDraftPersistence>, BackendError> {
        let service = allocate_service_id(self.scope.backend().clone())?;
        let (queue, receiver) = RequestQueue::bounded(service, NonZeroUsize::new(64).unwrap());
        std::thread::Builder::new()
            .name("session-drafts".into())
            .spawn(move || {
                loop {
                    let request = match receiver.recv_timeout(Duration::from_secs(60)) {
                        Ok(request) => request,
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    };
                    if !request.completion.begin_execution().unwrap_or(false) {
                        continue;
                    }
                    let result = match request.payload {
                        Operation::Load(key) => self.load(&key),
                        Operation::Commit(key, revision, drafts, imported) => {
                            self.commit(&key, revision, drafts, imported)
                        }
                    };
                    let _ = request.completion.complete(result);
                }
            })
            .map_err(|error| storage(ErrorCode::WorkerFailed, error))?;
        Ok(Arc::new(Worker(queue)))
    }

    pub fn load(&self, key: &SessionKey) -> Result<SessionDraft, BackendError> {
        self.validate_key(key)?;
        let path = self.document_path(key);
        // Missing documents are empty; malformed/unreadable documents are never
        // replaced with empty drafts, since that could discard an import proof.
        let mut file = match fs::File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(SessionDraft::default());
            }
            Err(error) => return Err(storage(ErrorCode::ReadFailed, error)),
        };
        let mut bytes = Vec::new();
        file.by_ref()
            .take(MAX_DOCUMENT_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| storage(ErrorCode::ReadFailed, error))?;
        if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
            return Err(BackendError::new(
                ErrorCode::Oversized,
                "session draft document is too large",
            ));
        }
        let document: Document = serde_json::from_slice(&bytes)
            .map_err(|error| storage(ErrorCode::ReadFailed, error))?;
        if document.version != VERSION || document.key != *key || document.revision == 0 {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "invalid session draft document identity or version",
            ));
        }
        validate_receipts(key, &document.imported)?;
        Ok(SessionDraft::new(
            document.revision,
            document.drafts.into(),
            document.imported,
        ))
    }

    /// Revision-fenced transaction. A repeated identical write is idempotent,
    /// including an uncertain directory fsync after rename. Receipts are never
    /// removed by ordinary payload updates or sending/clearing a draft.
    pub fn commit(
        &self,
        key: &SessionKey,
        expected_revision: u64,
        drafts: ConversationDrafts,
        imported: Vec<QueueRecoveryKey>,
    ) -> Result<SessionDraft, BackendError> {
        self.validate_key(key)?;
        validate_receipts(key, &imported)?;
        let path = self.document_path(key);
        let directory = path.parent().expect("session namespace");
        private_directory(directory).map_err(|error| storage(ErrorCode::WriteFailed, error))?;
        let _lock = lock_document(&path.with_extension("lock"))?;
        let previous = self.load(key)?;
        let mut receipts = previous.imported().to_vec();
        for receipt in imported {
            if !receipts.contains(&receipt) {
                receipts.push(receipt);
            }
        }
        if previous.revision() != 0
            && previous.drafts() == &drafts
            && previous.imported() == receipts
        {
            // A previous rename may have committed while its directory fsync
            // failed. Confirm directory durability before exposing success.
            sync_directory(directory).map_err(|error| storage(ErrorCode::WriteFailed, error))?;
            return Ok(previous);
        }
        if previous.revision() != expected_revision {
            return Err(BackendError::new(
                ErrorCode::StaleRevision,
                "session draft changed in another owner",
            ));
        }
        let revision = expected_revision.checked_add(1).ok_or_else(|| {
            BackendError::new(ErrorCode::Closed, "session draft revision exhausted")
        })?;
        let document = Document {
            version: VERSION,
            key: key.clone(),
            revision,
            drafts: Drafts::from(drafts.clone()),
            imported: receipts.clone(),
        };
        let bytes = serde_json::to_vec(&document)
            .map_err(|error| storage(ErrorCode::WriteFailed, error))?;
        if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
            return Err(BackendError::new(
                ErrorCode::Oversized,
                "session draft document is too large",
            ));
        }
        super::store::write_atomic(&path, &bytes)
            .map_err(|error| storage(ErrorCode::WriteFailed, error))?;
        Ok(SessionDraft::new(revision, drafts, receipts))
    }

    fn validate_key(&self, key: &SessionKey) -> Result<(), BackendError> {
        self.scope
            .validate_session_key(key)
            .map_err(|error| storage(ErrorCode::InvalidInput, error))
    }
    fn document_path(&self, key: &SessionKey) -> PathBuf {
        self.root
            .join(hex_digest(key.workspace.backend.as_str().as_bytes()))
            .join(hex_digest(key.workspace.workspace.as_str().as_bytes()))
            .join(format!("{}.json", hex_digest(key.session.0.as_bytes())))
    }
}

fn validate_receipts(key: &SessionKey, receipts: &[QueueRecoveryKey]) -> Result<(), BackendError> {
    for receipt in receipts {
        if receipt.lease.session != *key
            || receipt.operation.service != receipt.lease.service
            || receipt.lease.service.backend != key.workspace.backend
            || receipt.lease.service.epoch == 0
            || receipt.operation.sequence == 0
            || receipt.lease.generation == 0
        {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "invalid session draft import receipt",
            ));
        }
    }
    Ok(())
}

struct Worker(RequestQueue<Operation, SessionDraft>);
enum Operation {
    Load(SessionKey),
    Commit(SessionKey, u64, ConversationDrafts, Vec<QueueRecoveryKey>),
}
impl SessionDraftPersistence for Worker {
    fn load(&self, key: SessionKey) -> Result<RequestHandle<SessionDraft>, BackendError> {
        self.0.submit(Operation::Load(key))
    }
    fn commit(
        &self,
        key: SessionKey,
        revision: u64,
        drafts: ConversationDrafts,
        imported: Vec<QueueRecoveryKey>,
    ) -> Result<RequestHandle<SessionDraft>, BackendError> {
        self.0
            .submit(Operation::Commit(key, revision, drafts, imported))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u32,
    key: SessionKey,
    revision: u64,
    drafts: Drafts,
    imported: Vec<QueueRecoveryKey>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Drafts {
    prompt: String,
    steer: String,
    follow_up: String,
    prompt_images: Vec<Image>,
    steer_images: Vec<Image>,
    follow_up_images: Vec<Image>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Image {
    mime_type: String,
    data: String,
    display_name: Option<String>,
}
impl From<PromptImage> for Image {
    fn from(image: PromptImage) -> Self {
        Self {
            mime_type: image.mime_type,
            data: image.data.to_string(),
            display_name: image.display_name,
        }
    }
}
impl From<Image> for PromptImage {
    fn from(image: Image) -> Self {
        Self {
            mime_type: image.mime_type,
            data: image.data.into(),
            display_name: image.display_name,
        }
    }
}
impl From<ConversationDrafts> for Drafts {
    fn from(d: ConversationDrafts) -> Self {
        Self {
            prompt: d.prompt,
            steer: d.steer,
            follow_up: d.follow_up,
            prompt_images: d.prompt_images.into_iter().map(Into::into).collect(),
            steer_images: d.steer_images.into_iter().map(Into::into).collect(),
            follow_up_images: d.follow_up_images.into_iter().map(Into::into).collect(),
        }
    }
}
impl From<Drafts> for ConversationDrafts {
    fn from(d: Drafts) -> Self {
        Self {
            prompt: d.prompt,
            steer: d.steer,
            follow_up: d.follow_up,
            prompt_images: d.prompt_images.into_iter().map(Into::into).collect(),
            steer_images: d.steer_images.into_iter().map(Into::into).collect(),
            follow_up_images: d.follow_up_images.into_iter().map(Into::into).collect(),
        }
    }
}
fn storage(code: ErrorCode, error: impl std::fmt::Display) -> BackendError {
    BackendError::new(code, format!("session draft storage: {error}"))
}

fn private_directory(path: &Path) -> std::io::Result<()> {
    private_directory_with_sync(path, &mut sync_directory)
}

fn private_directory_with_sync(
    path: &Path,
    sync: &mut impl FnMut(&Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    if let Some(parent) = parent {
        private_directory_with_sync(parent, sync)?;
    }
    if !path.is_dir() {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && path.is_dir() => {}
            Err(error) => return Err(error),
        }
    }
    // Existence is not evidence of a previous successful fsync. In particular,
    // retry every ancestor after mkdir succeeded but directory sync failed.
    sync(path)?;
    if let Some(parent) = parent {
        sync(parent)?;
    }
    Ok(())
}
fn sync_directory(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    fs::File::open(path)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
#[cfg(unix)]
fn lock_document(path: &Path) -> Result<fs::File, BackendError> {
    use std::os::{fd::AsRawFd, unix::fs::OpenOptionsExt};
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
        .map_err(|error| storage(ErrorCode::WriteFailed, error))?;
    // SAFETY: file owns a valid descriptor for the stable lock inode. Never
    // unlink this file; closing the descriptor releases the process lock.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let error = std::io::Error::last_os_error();
        return Err(storage(
            if error.kind() == std::io::ErrorKind::WouldBlock {
                ErrorCode::Busy
            } else {
                ErrorCode::WriteFailed
            },
            error,
        ));
    }
    Ok(file)
}
#[cfg(not(unix))]
fn lock_document(_path: &Path) -> Result<fs::File, BackendError> {
    Err(BackendError::new(
        ErrorCode::Unsupported,
        "durable composer locking is unavailable on this platform",
    ))
}

#[cfg(test)]
mod tests;
