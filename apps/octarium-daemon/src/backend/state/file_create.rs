//! Authenticated file creation inside the workspace-removal fence.
use std::path::Path;

use octarium_api::{
    BackendError, ErrorCode,
    files::operations::{FileOperationIntent, FileOperationKey, FileOperationRecord},
};
use octarium_store::files::WorkspaceService;

use super::*;

#[cfg(test)]
mod tests;
use crate::backend::files::create::{DirectoryCapture, inspect};

struct FileMutation<'a> {
    state: &'a DaemonState,
    workspace: WorkspaceKey,
    ticket: u64,
}
impl Drop for FileMutation<'_> {
    fn drop(&mut self) {
        let mut slots = self.state.workspaces.lock_or_recover();
        if let Some(slot) = slots
            .get_mut(&self.workspace)
            .filter(|slot| slot.ticket == self.ticket)
        {
            slot.active_file_creates -= 1;
            // Also covers failure/unwind. No proof observed during an external
            // mutation is usable when the removal fence is finally released.
            slot.release = None;
        }
    }
}

impl DaemonState {
    pub(crate) fn capture_file_create(
        &self,
        origin: u64,
        workspace: &WorkspaceKey,
        relative: &Path,
    ) -> Result<DirectoryCapture, WireBackendError> {
        let _admission = self.workspace_operation()?;
        self.handle(origin, workspace)?;
        self.files
            .capture_create(origin, workspace, &self.service, relative, || {
                let root = self
                    .file_workspace_root(workspace)
                    .map_err(|error| BackendError::new(ErrorCode::ReadFailed, error.to_string()))?;
                WorkspaceService::for_workspace(root, workspace.workspace.clone())
                    .map_err(|error| BackendError::new(ErrorCode::ReadFailed, error.to_string()))
            })
            .map_err(|error| WireBackendError::from(&error))
    }

    pub(crate) fn create_file(
        &self,
        origin: u64,
        workspace: &WorkspaceKey,
        grant: u64,
        intent: FileOperationIntent,
    ) -> Result<FileOperationRecord, WireBackendError> {
        let _admission = self.workspace_operation()?;
        self.handle(origin, workspace)?;
        let admitted = self
            .files
            .admit_create(origin, workspace, grant, intent)
            .map_err(|error| WireBackendError::from(&error))?;
        // Revoke earlier proof and fence concurrent release preparation through
        // effect AND receipt. No workspace/owner mutex survives filesystem IO.
        let _mutation = self.begin_file_create(workspace)?;
        admitted
            .execute(&self.file_operations, &self.service)
            .map_err(|error| WireBackendError::from(&error))
    }

    fn begin_file_create(
        &self,
        workspace: &WorkspaceKey,
    ) -> Result<FileMutation<'_>, WireBackendError> {
        let mut slots = self.workspaces.lock_or_recover();
        let slot = slots.get_mut(workspace).ok_or_else(|| {
            WireBackendError::new(
                WireErrorCode::NotOpen,
                "file workspace is no longer retained",
            )
        })?;
        let active = slot.active_file_creates.checked_add(1).ok_or_else(|| {
            WireBackendError::new(
                WireErrorCode::QueueFull,
                "workspace file mutation count exhausted",
            )
        })?;
        slot.release_revision = slot.release_revision.checked_add(1).ok_or_else(|| {
            WireBackendError::new(
                WireErrorCode::QueueFull,
                "workspace command revision exhausted",
            )
        })?;
        slot.release = None;
        slot.active_file_creates = active;
        Ok(FileMutation {
            state: self,
            workspace: workspace.clone(),
            ticket: slot.ticket,
        })
    }

    /// Shared-token backend namespace, not a per-GUI privacy boundary. Query
    /// neither acquires a workspace nor reconstructs a root/grant after restart.
    pub(crate) fn inspect_file_operation(
        &self,
        key: &FileOperationKey,
    ) -> Result<Option<FileOperationRecord>, WireBackendError> {
        inspect(&self.file_operations, key).map_err(|error| WireBackendError::from(&error))
    }
}
