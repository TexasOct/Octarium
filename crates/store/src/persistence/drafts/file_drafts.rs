//! File draft adapter contract and its split-generation implementation.
//!
//! Validated file drafts are copied into the active generation's
//! `client-drafts/<backend-digest>/<workspace-digest>/` namespace. The original
//! `drafts-v1` tree is never moved or deleted, preserving older-version rollback.
//! Backend registry documents never contain draft text.

use std::{fs, path::Path};

use octarium_domain::workspace::{WorkspaceFileId, WorkspaceId};

#[cfg(test)]
mod tests;

use super::{
    DraftStore, FileDraft,
    draft_scope::{DraftAdapterError, DraftScope},
    redb_drafts::RedbDraftStore,
};
use crate::persistence::SplitStorePaths;

pub use octarium_api::files::FilesClientPersistence;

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

    fn draft_store(&self) -> RedbDraftStore {
        RedbDraftStore::new(self.workspace_dir().join("drafts.redb"))
    }

    /// Copy one validated draft from a legacy draft store into the generation
    /// namespace without touching the source. Existing destination records are
    /// preserved, so repeated activation is idempotent.
    pub fn import_draft(&self, draft: &FileDraft) -> Result<(), DraftAdapterError> {
        self.import_drafts(std::slice::from_ref(draft))
    }

    /// Copy multiple validated drafts in one database write transaction.
    pub fn import_drafts(&self, drafts: &[FileDraft]) -> Result<(), DraftAdapterError> {
        for draft in drafts {
            if &draft.workspace_id != self.scope.workspace() {
                return Err(DraftAdapterError::WrongWorkspace);
            }
        }
        self.draft_store()
            .import_batch_if_absent(drafts)
            .map_err(|error| DraftAdapterError::Storage(error.to_string()))
    }
}

impl FilesClientPersistence for GenerationDraftStore {
    fn load_workspace(
        &self,
        workspace: &octarium_api::WorkspaceKey,
    ) -> Result<(Vec<FileDraft>, Vec<String>), DraftAdapterError> {
        self.scope.validate_workspace_key(workspace)?;
        Ok(self.draft_store().load_workspace(&workspace.workspace))
    }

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
    destination.import_drafts(&drafts)?;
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
