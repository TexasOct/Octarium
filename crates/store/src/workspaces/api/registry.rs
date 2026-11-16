//! Project and workspace membership mutations.

use std::path::PathBuf;

use octarium_api::{
    commands::CommandResult,
    error::{BackendError, ErrorCode},
    identity::WorkspaceKey,
};
use octarium_domain::{
    SessionId,
    workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId},
};

use super::WorkspaceRegistryAdapter;
use crate::persistence::BackendStateError;

impl WorkspaceRegistryAdapter {
    /// Register a project root. Workspaces arrive through `register_workspace`
    /// once the guided page's first prompt names one, so this writes no row a
    /// client did not ask for.
    pub fn register_project(
        &self,
        root: PathBuf,
        display_name: String,
        description: Option<String>,
    ) -> Result<CommandResult, BackendError> {
        let id = ProjectId::from_persisted_path(&root).map_err(|_| {
            BackendError::new(
                ErrorCode::InvalidInput,
                "project root must be an absolute normalized directory",
            )
        })?;
        self.mutate(|state| {
            state.register_project(ProjectMetadata {
                id: id.clone(),
                display_name,
                description,
            })?;
            // Registration stores the normalized metadata; publish that copy.
            let project = state
                .projects
                .get(&id)
                .cloned()
                .ok_or(BackendStateError::InvalidProject)?;
            Ok(CommandResult::ProjectRegistered(project))
        })
    }

    pub fn update_project(&self, project: ProjectMetadata) -> Result<CommandResult, BackendError> {
        self.mutate(|state| {
            state.update_project(
                &project.id,
                project.display_name.clone(),
                project.description.clone(),
            )?;
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })
    }

    pub fn remove_project(&self, project: &ProjectId) -> Result<CommandResult, BackendError> {
        self.mutate(|state| {
            state.remove_project(project)?;
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })
    }

    pub fn register_workspace(
        &self,
        definition: WorkspaceDefinition,
    ) -> Result<CommandResult, BackendError> {
        self.mutate(|state| {
            let id = definition.id.clone();
            state.register_workspace(definition)?;
            Ok(CommandResult::WorkspaceRegistered(WorkspaceKey {
                backend: state.backend_id.clone(),
                workspace: id,
            }))
        })
    }

    pub fn update_workspace(
        &self,
        definition: WorkspaceDefinition,
    ) -> Result<CommandResult, BackendError> {
        self.mutate(|state| {
            state.update_workspace(definition)?;
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })
    }

    pub fn remove_workspace(&self, id: &WorkspaceId) -> Result<CommandResult, BackendError> {
        self.mutate(|state| {
            state.remove_workspace(id)?;
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })
    }

    pub fn assign_session(
        &self,
        workspace: &WorkspaceId,
        session: SessionId,
    ) -> Result<CommandResult, BackendError> {
        self.mutate(|state| {
            state.assign_session(workspace, session)?;
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })
    }
}
