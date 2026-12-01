//! Async workspace-relative entry rename and delete over `files.access`.
use octarium_domain::workspace::WorkspaceFileId;
use octarium_store::files::FileOperationError;
use octarium_wire::files::{WireFileOperation, WireFileValue};

use super::{
    RemoteFiles,
    source::{failure, path, unexpected},
};

impl RemoteFiles {
    pub(crate) async fn rename_entry_async(
        &self,
        file: &WorkspaceFileId,
        new_name: &str,
    ) -> Result<WorkspaceFileId, FileOperationError> {
        let value = self
            .execute_async(WireFileOperation::Rename {
                path: path(file)?,
                new_name: new_name.to_owned(),
            })
            .await
            .map_err(|error| FileOperationError::WriteFailed(error.to_string()))?
            .map_err(failure)?;
        let WireFileValue::Renamed { path: renamed } = value else {
            return Err(unexpected());
        };
        let path = renamed.to_path_buf();
        if path.is_absolute() {
            return Err(FileOperationError::Denied);
        }
        WorkspaceFileId::new(path).map_err(|_| FileOperationError::Denied)
    }

    pub(crate) async fn delete_entry_async(
        &self,
        file: &WorkspaceFileId,
    ) -> Result<(), FileOperationError> {
        let value = self
            .execute_async(WireFileOperation::Delete { path: path(file)? })
            .await
            .map_err(|error| FileOperationError::WriteFailed(error.to_string()))?
            .map_err(failure)?;
        match value {
            WireFileValue::Deleted => Ok(()),
            _ => Err(unexpected()),
        }
    }
}
