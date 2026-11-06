//! Client draft storage adapter contract and its split-generation implementation.
//!
//! Drafts are client state, not server API records. This module owns the
//! adapter *contract* the feature/client boundary implements, and the local
//! implementation that copies validated `drafts-v1` data into the active
//! generation's `client-drafts/<backend-digest>/<workspace-digest>/` namespace.
//!
//! The original `drafts-v1` tree is never moved or deleted; it stays readable
//! for older-version rollback. Backend registry documents never contain draft
//! text.

use std::{fs, path::Path};

use octarium_api::{
    BackendId,
    identity::{SessionKey, WorkspaceKey},
};
use octarium_domain::{
    ConversationDrafts,
    workspace::{WorkspaceFileId, WorkspaceId},
};

use super::{
    activation::SplitStorePaths,
    drafts::{DraftStore, FileDraft},
};

/// Scoped key validation for a client draft adapter. A key belongs to the
/// active backend and workspace before any storage call is honored.
#[derive(Clone, Debug)]
pub struct DraftScope {
    backend: BackendId,
    workspace: WorkspaceId,
}

impl DraftScope {
    pub fn new(backend: BackendId, workspace: WorkspaceId) -> Self {
        Self { backend, workspace }
    }

    pub fn backend(&self) -> &BackendId {
        &self.backend
    }

    pub fn workspace(&self) -> &WorkspaceId {
        &self.workspace
    }

    pub fn validate_workspace_key(&self, key: &WorkspaceKey) -> Result<(), DraftAdapterError> {
        if key.backend != self.backend {
            return Err(DraftAdapterError::WrongBackend);
        }
        if key.workspace != self.workspace {
            return Err(DraftAdapterError::WrongWorkspace);
        }
        Ok(())
    }

    pub fn validate_session_key(&self, key: &SessionKey) -> Result<(), DraftAdapterError> {
        self.validate_workspace_key(&key.workspace)
    }

    pub fn validate_file_key(
        &self,
        key: &octarium_api::identity::FileKey,
    ) -> Result<(), DraftAdapterError> {
        self.validate_workspace_key(&key.workspace)
    }
}

/// Feature/client draft persistence contract.
///
/// The trait is deliberately synchronous and local: desktop supplies the
/// concrete storage implementation and it must not expose a server document or
/// arbitrary filesystem path to a feature. The `RequestHandle` returns are
/// represented here as typed results; B2 composes the concrete adapter that
/// wraps these operations in API request handles.
pub trait FilesClientPersistence: Send + Sync {
    /// Load one scoped file draft, if the client namespace has one.
    fn load_file(
        &self,
        key: &octarium_api::identity::FileKey,
    ) -> Result<Option<FileDraft>, DraftAdapterError>;
    /// Store one scoped file draft. Returns the persisted revision.
    fn store_file(
        &self,
        key: &octarium_api::identity::FileKey,
        draft: FileDraft,
    ) -> Result<u64, DraftAdapterError>;
    /// Remove one scoped file draft through a revision bound.
    fn remove_file(
        &self,
        key: &octarium_api::identity::FileKey,
        revision: u64,
    ) -> Result<(), DraftAdapterError>;
}

/// Session draft persistence contract. Existing session drafts remain transient
/// in memory unless an accepted path persisted them; this contract does not
/// authorize new disk persistence.
pub trait SessionClientPersistence: Send + Sync {
    fn load_session(
        &self,
        key: &SessionKey,
    ) -> Result<Option<ConversationDrafts>, DraftAdapterError>;
    fn store_session(
        &self,
        key: &SessionKey,
        drafts: ConversationDrafts,
    ) -> Result<u64, DraftAdapterError>;
    fn remove_session(&self, key: &SessionKey) -> Result<(), DraftAdapterError>;
}

/// A file draft adapter that reads and writes the generation's client
/// namespace. Writes to the original `drafts-v1` are not performed; the
/// rollback input is copied once during migration and left intact.
#[derive(Clone, Debug)]
pub struct GenerationDraftStore {
    paths: SplitStorePaths,
    generation: String,
    scope: DraftScope,
}

impl GenerationDraftStore {
    pub fn new(paths: SplitStorePaths, generation: impl Into<String>, scope: DraftScope) -> Self {
        Self {
            paths,
            generation: generation.into(),
            scope,
        }
    }

    fn workspace_dir(&self) -> std::path::PathBuf {
        self.paths.client_draft_workspace_dir(
            &self.generation,
            self.scope.backend().as_str(),
            self.scope.workspace().as_str(),
        )
    }

    fn draft_store(&self) -> DraftStore {
        DraftStore::new(self.workspace_dir())
    }

    /// Copy one validated draft from a legacy draft store into the generation
    /// namespace without touching the source. Existing destination records are
    /// preserved, so repeated activation is idempotent.
    pub fn import_draft(&self, draft: &FileDraft) -> Result<(), DraftAdapterError> {
        if &draft.workspace_id != self.scope.workspace() {
            return Err(DraftAdapterError::WrongWorkspace);
        }
        let destination = self.draft_store();
        if destination
            .load(&draft.workspace_id, &draft.file_id)
            .map_err(|error| DraftAdapterError::Storage(error.to_string()))?
            .is_some()
        {
            return Ok(());
        }
        destination
            .save(draft)
            .map_err(|error| DraftAdapterError::Storage(error.to_string()))
    }
}

impl FilesClientPersistence for GenerationDraftStore {
    fn load_file(
        &self,
        key: &octarium_api::identity::FileKey,
    ) -> Result<Option<FileDraft>, DraftAdapterError> {
        self.scope.validate_file_key(key)?;
        if &key.workspace.workspace != self.scope.workspace() {
            return Err(DraftAdapterError::WrongWorkspace);
        }
        self.draft_store()
            .load(&key.workspace.workspace, &file_from_key(key))
            .map_err(|error| DraftAdapterError::Storage(error.to_string()))
    }

    fn store_file(
        &self,
        key: &octarium_api::identity::FileKey,
        draft: FileDraft,
    ) -> Result<u64, DraftAdapterError> {
        self.scope.validate_file_key(key)?;
        if draft.workspace_id != key.workspace.workspace || draft.file_id != file_from_key(key) {
            return Err(DraftAdapterError::IdentityMismatch);
        }
        let store = self.draft_store();
        store
            .save(&draft)
            .map_err(|error| DraftAdapterError::Storage(error.to_string()))?;
        Ok(draft.revision)
    }

    fn remove_file(
        &self,
        key: &octarium_api::identity::FileKey,
        revision: u64,
    ) -> Result<(), DraftAdapterError> {
        self.scope.validate_file_key(key)?;
        self.draft_store()
            .remove_through_revision(&key.workspace.workspace, &file_from_key(key), revision)
            .map_err(|error| DraftAdapterError::Storage(error.to_string()))
    }
}

/// In-memory session draft adapter preserving the transient contract.
#[derive(Default)]
pub struct MemorySessionDrafts {
    drafts: std::sync::Mutex<std::collections::HashMap<SessionKey, (u64, ConversationDrafts)>>,
}

impl MemorySessionDrafts {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SessionClientPersistence for MemorySessionDrafts {
    fn load_session(
        &self,
        key: &SessionKey,
    ) -> Result<Option<ConversationDrafts>, DraftAdapterError> {
        let drafts = self
            .drafts
            .lock()
            .map_err(|_| DraftAdapterError::Poisoned)?;
        Ok(drafts.get(key).map(|(_, value)| value.clone()))
    }

    fn store_session(
        &self,
        key: &SessionKey,
        drafts: ConversationDrafts,
    ) -> Result<u64, DraftAdapterError> {
        let mut map = self
            .drafts
            .lock()
            .map_err(|_| DraftAdapterError::Poisoned)?;
        let revision = map
            .get(key)
            .map(|(rev, _)| rev.saturating_add(1))
            .unwrap_or(1);
        map.insert(key.clone(), (revision, drafts));
        Ok(revision)
    }

    fn remove_session(&self, key: &SessionKey) -> Result<(), DraftAdapterError> {
        self.drafts
            .lock()
            .map_err(|_| DraftAdapterError::Poisoned)?
            .remove(key);
        Ok(())
    }
}

fn file_from_key(key: &octarium_api::identity::FileKey) -> WorkspaceFileId {
    key.file.clone()
}

/// Copy every readable legacy draft for one workspace into the generation
/// namespace. Unreadable legacy records are reported but never block the rest.
pub fn copy_workspace_drafts(
    source: &DraftStore,
    destination: &GenerationDraftStore,
    workspace: &WorkspaceId,
) -> Result<Vec<String>, DraftAdapterError> {
    let (drafts, errors) = source.load_workspace(workspace);
    for draft in &drafts {
        destination.import_draft(draft)?;
    }
    Ok(errors)
}

/// Ensure the generation's client-draft directory for a workspace exists and is
/// synced, so copied drafts are durable before activation is published.
pub fn prepare_client_draft_dir(
    paths: &SplitStorePaths,
    generation: &str,
    backend: &str,
    workspace: &str,
) -> Result<(), DraftAdapterError> {
    let dir = paths.client_draft_workspace_dir(generation, backend, workspace);
    fs::create_dir_all(&dir).map_err(|error| DraftAdapterError::Storage(error.to_string()))?;
    sync_dir(&dir).map_err(|error| DraftAdapterError::Storage(error.to_string()))?;
    Ok(())
}

fn sync_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        fs::File::open(path)?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DraftAdapterError {
    WrongBackend,
    WrongWorkspace,
    IdentityMismatch,
    Poisoned,
    Storage(String),
}

impl std::fmt::Display for DraftAdapterError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Storage(detail) => write!(formatter, "draft storage failed: {detail}"),
            other => write!(formatter, "{other:?}"),
        }
    }
}

impl std::error::Error for DraftAdapterError {}
