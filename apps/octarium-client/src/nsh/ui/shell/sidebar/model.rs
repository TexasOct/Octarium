//! Navigation disclosure and selection, keyed only by stable domain identities.
//!
//! The binding supplies ordered rows and the selected workspace. This model
//! never acquires workspaces, persists data or decides resource lifecycle effects.
use std::collections::HashSet;

use octarium_domain::workspace::{ProjectId, WorkspaceId};

pub(super) struct ProjectRow {
    pub(super) id: ProjectId,
    pub(super) workspaces: Vec<WorkspaceId>,
}

#[derive(Default)]
pub(super) struct NavigationModel {
    active_workspace: Option<WorkspaceId>,
    collapsed: HashSet<ProjectId>,
}

impl NavigationModel {
    /// Preserve disclosure by identity. Only a changed selection reveals its
    /// parent; an ordinary refresh respects collapse.
    pub(super) fn hydrate(&mut self, projects: &[ProjectRow], active: Option<WorkspaceId>) {
        self.collapsed
            .retain(|id| projects.iter().any(|row| &row.id == id));
        if self.active_workspace != active
            && let Some(parent) = projects.iter().find(|project| {
                project
                    .workspaces
                    .iter()
                    .any(|workspace| active.as_ref() == Some(workspace))
            })
        {
            self.collapsed.remove(&parent.id);
        }
        self.active_workspace = active;
    }

    pub(super) fn is_active(&self, id: &WorkspaceId) -> bool {
        self.active_workspace.as_ref() == Some(id)
    }

    pub(super) fn is_expanded(&self, id: &ProjectId) -> bool {
        !self.collapsed.contains(id)
    }

    pub(super) fn toggle_project(&mut self, id: &ProjectId) {
        if !self.collapsed.remove(id) {
            self.collapsed.insert(id.clone());
        }
    }
}
