//! Toolkit-neutral navigation projection and local interaction state.
//!
//! Hosts supply ordered rows, selection and busy status. This model never
//! acquires workspaces, persists data or decides resource lifecycle effects.
use std::collections::HashSet;

use octarium_domain::workspace::{ProjectId, WorkspaceId};

#[derive(Clone)]
pub struct WorkspaceRow {
    pub id: WorkspaceId,
    pub name: String,
}

#[derive(Clone)]
pub struct ProjectRow {
    pub id: ProjectId,
    pub display_name: String,
    pub workspaces: Vec<WorkspaceRow>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavigationIntent {
    SelectWorkspace(WorkspaceId),
    AddProject,
    OpenSearch,
    /// Open the guided new-workspace page. The host registers nothing until
    /// the page's first prompt names the workspace.
    NewWorkspace(ProjectId),
    RenameProject(ProjectId),
    RemoveProject(ProjectId),
    RenameWorkspace(WorkspaceId),
    RemoveWorkspace(WorkspaceId),
    SubmitRename {
        target: NavigationRenameTarget,
        name: String,
    },
    CancelRename(NavigationRenameTarget),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavigationRenameTarget {
    Project(ProjectId),
    Workspace(WorkspaceId),
}
impl NavigationRenameTarget {
    pub fn rename_intent(&self) -> NavigationIntent {
        match self {
            Self::Project(id) => NavigationIntent::RenameProject(id.clone()),
            Self::Workspace(id) => NavigationIntent::RenameWorkspace(id.clone()),
        }
    }

    pub fn remove_intent(&self) -> NavigationIntent {
        match self {
            Self::Project(id) => NavigationIntent::RemoveProject(id.clone()),
            Self::Workspace(id) => NavigationIntent::RemoveWorkspace(id.clone()),
        }
    }
}

/// Rename policy only; text, focus and editor handles belong to the adapter.
pub struct NavigationRename {
    target: NavigationRenameTarget,
    error: Option<String>,
}

impl NavigationRename {
    pub fn target(&self) -> &NavigationRenameTarget {
        &self.target
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

/// Retained navigation state, keyed only by stable domain identities.
#[derive(Default)]
pub struct NavigationModel {
    projects: Vec<ProjectRow>,
    active_workspace: Option<WorkspaceId>,
    collapsed: HashSet<ProjectId>,
    busy: bool,
    root_unavailable: bool,
    rename: Option<NavigationRename>,
    rename_generation: u64,
}

impl NavigationModel {
    pub fn new(projects: Vec<ProjectRow>, active_workspace: Option<WorkspaceId>) -> Self {
        Self {
            projects,
            active_workspace,
            ..Self::default()
        }
    }

    /// Preserve supplied order and disclosure by identity. Only a changed
    /// selection reveals its parent; an ordinary refresh respects collapse.
    /// Hydration does not retire or replace a retained rename editor.
    pub fn hydrate(&mut self, projects: Vec<ProjectRow>, active_workspace: Option<WorkspaceId>) {
        self.collapsed
            .retain(|id| projects.iter().any(|row| &row.id == id));
        if self.active_workspace != active_workspace
            && let Some(parent) = projects.iter().find(|project| {
                project
                    .workspaces
                    .iter()
                    .any(|workspace| active_workspace.as_ref() == Some(&workspace.id))
            })
        {
            self.collapsed.remove(&parent.id);
        }
        self.projects = projects;
        self.active_workspace = active_workspace;
    }

    pub fn projects(&self) -> &[ProjectRow] {
        &self.projects
    }

    pub fn active_workspace(&self) -> Option<&WorkspaceId> {
        self.active_workspace.as_ref()
    }

    pub fn is_active(&self, id: &WorkspaceId) -> bool {
        self.active_workspace.as_ref() == Some(id)
    }

    pub fn is_expanded(&self, id: &ProjectId) -> bool {
        !self.collapsed.contains(id)
    }

    pub fn toggle_project(&mut self, id: &ProjectId) {
        if !self.collapsed.remove(id) {
            self.collapsed.insert(id.clone());
        }
    }

    pub fn expand_project(&mut self, id: &ProjectId) {
        self.collapsed.remove(id);
    }

    /// Reflect host state; busy is not a local admission/lifecycle authority.
    /// Returns whether presentation changed so adapters can notify observers.
    pub fn set_busy(&mut self, busy: bool) -> bool {
        let changed = self.busy != busy;
        self.busy = busy;
        changed
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn set_root_unavailable(&mut self, unavailable: bool) {
        self.root_unavailable = unavailable;
    }

    pub fn root_unavailable(&self) -> bool {
        self.root_unavailable
    }

    /// Begin only for an exact current key; return the editor's initial text.
    pub fn begin_rename(&mut self, target: NavigationRenameTarget) -> Option<String> {
        let name = match &target {
            NavigationRenameTarget::Project(id) => self
                .projects
                .iter()
                .find(|row| &row.id == id)
                .map(|row| row.display_name.clone()),
            NavigationRenameTarget::Workspace(id) => self
                .projects
                .iter()
                .flat_map(|row| &row.workspaces)
                .find(|row| &row.id == id)
                .map(|row| row.name.clone()),
        }?;
        self.rename_generation = self.rename_generation.wrapping_add(1);
        self.rename = Some(NavigationRename {
            target,
            error: None,
        });
        Some(name)
    }

    pub fn rename(&self) -> Option<&NavigationRename> {
        self.rename.as_ref()
    }

    pub fn is_renaming(&self, target: &NavigationRenameTarget) -> bool {
        self.rename
            .as_ref()
            .is_some_and(|edit| &edit.target == target)
    }

    /// Hosts capture this generation to fence delayed results after edits or
    /// reopening. Target matching alone deliberately does not fence generations.
    pub fn rename_generation(&self) -> u64 {
        self.rename_generation
    }

    pub fn rename_changed(&mut self) {
        self.rename_generation = self.rename_generation.wrapping_add(1);
    }

    pub fn submit_rename(&self, name: String) -> Option<NavigationIntent> {
        self.rename
            .as_ref()
            .map(|edit| NavigationIntent::SubmitRename {
                target: edit.target.clone(),
                name,
            })
    }

    pub fn cancel_rename(&mut self) -> Option<NavigationIntent> {
        let edit = self.rename.take()?;
        self.rename_generation = self.rename_generation.wrapping_add(1);
        Some(NavigationIntent::CancelRename(edit.target))
    }

    /// Apply only to the captured target. Errors retain the editor; success
    /// retires it. The host remains responsible for generation validation.
    pub fn resolve_rename(
        &mut self,
        target: &NavigationRenameTarget,
        error: Option<String>,
    ) -> bool {
        let Some(edit) = self.rename.as_mut().filter(|edit| &edit.target == target) else {
            return false;
        };
        if let Some(error) = error {
            edit.error = Some(error);
        } else {
            self.rename = None;
        }
        true
    }
}
