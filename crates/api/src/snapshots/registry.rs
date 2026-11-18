//! Registry and session-list observations.
use octarium_domain::{
    SessionSummary,
    workspace::{ProjectMetadata, WorkspaceDefinition},
};

use crate::identity::SessionKey;

#[derive(Clone, Debug, Default)]
pub struct RegistrySnapshot {
    pub projects: Vec<ProjectMetadata>,
    pub workspaces: Vec<WorkspaceDefinition>,
}
#[derive(Clone, Debug)]
pub struct SessionRecord {
    pub key: SessionKey,
    pub summary: SessionSummary,
}
