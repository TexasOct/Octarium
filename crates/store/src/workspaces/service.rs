use std::collections::HashMap;

use octarium_domain::workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId};

/// Looks up a registered workspace and its owning project without deriving a root from cwd.
pub fn registered_target<'a>(
    id: &WorkspaceId,
    workspaces: &'a HashMap<WorkspaceId, WorkspaceDefinition>,
    projects: &'a HashMap<ProjectId, ProjectMetadata>,
) -> Option<(&'a WorkspaceDefinition, &'a ProjectMetadata)> {
    let workset = workspaces.get(id)?;
    let project = projects.get(&workset.project_id)?;
    Some((workset, project))
}
