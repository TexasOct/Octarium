use super::{ProjectId, WorkspaceId};
use crate::domain::SessionId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectMetadata {
    pub id: ProjectId,
    pub display_name: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspaceDefinition {
    pub id: WorkspaceId,
    pub project_id: ProjectId,
    pub name: String,
    pub session_ids: Vec<SessionId>,
}

impl WorkspaceDefinition {
    /// Session ownership is a registry value, independent of open tabs.
    pub fn owns_session(&self, id: &SessionId) -> bool {
        self.session_ids.contains(id)
    }
}
