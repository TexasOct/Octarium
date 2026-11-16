//! Shared identity validation for client-owned file and session draft storage.

use octarium_api::{
    BackendId,
    identity::{FileKey, SessionKey, WorkspaceKey},
};
use octarium_domain::workspace::WorkspaceId;

/// A draft adapter accepts only keys in its captured backend and workspace.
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

    pub fn validate_file_key(&self, key: &FileKey) -> Result<(), DraftAdapterError> {
        self.validate_workspace_key(&key.workspace)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DraftAdapterError {
    WrongBackend,
    WrongWorkspace,
    IdentityMismatch,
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
