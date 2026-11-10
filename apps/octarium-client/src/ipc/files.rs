//! Typed file operations on an already acquired daemon lane. All calls block
//! and therefore belong on a background executor, never the presentation loop.
use std::sync::Arc;

use octarium_api::WorkspaceKey;
use octarium_wire::{
    OPERATION_FILE_ACCESS, WIRE_SCHEMA_VERSION, WireFileAccess, WireFileFailure, WireFileOperation,
    WireFileReply, WireFileValue, WireWorkspaceKey,
};

use super::remote::{RemoteClient, RemoteError};
#[derive(Clone)]
pub struct RemoteFiles {
    client: Arc<RemoteClient>,
    workspace: WorkspaceKey,
}
impl RemoteFiles {
    pub(crate) fn new(client: Arc<RemoteClient>, workspace: WorkspaceKey) -> Self {
        Self { client, workspace }
    }
    pub fn workspace(&self) -> &WorkspaceKey {
        &self.workspace
    }
    pub fn execute(
        &self,
        operation: WireFileOperation,
    ) -> Result<Result<WireFileValue, WireFileFailure>, RemoteError> {
        let request = WireFileAccess {
            schema: WIRE_SCHEMA_VERSION,
            workspace: WireWorkspaceKey::from(&self.workspace),
            operation,
        };
        let reply: WireFileReply = self
            .client
            .call(OPERATION_FILE_ACCESS, serde_json::to_value(&request)?)?;
        if !octarium_wire::schema_is_supported(reply.schema)
            || reply
                .workspace
                .to_api()
                .map_err(|e| RemoteError::Closed(e.detail))?
                != self.workspace
        {
            return Err(RemoteError::Closed(
                "file response names another workspace or schema".into(),
            ));
        }
        Ok(reply.outcome)
    }
}
