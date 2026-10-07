use crate::domain::workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

// Live IDs are generated at the application boundary, never during persisted decoding.
impl WorkspaceId {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        Self::from_generated(format!(
            "ws-{:x}-{:x}-{:x}",
            std::process::id(),
            time,
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}

impl Default for WorkspaceId {
    fn default() -> Self {
        Self::new()
    }
}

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
