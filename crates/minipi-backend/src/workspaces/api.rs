//! API-conformant adapter over the durable backend registry.
//!
//! The adapter owns the versioned `BackendStateV1` document and persists each
//! registry mutation before it reports success. Client ordering/preferences may
//! then reference the returned identities without racing an unflushed registry
//! change.

use std::path::PathBuf;
use std::sync::Mutex;

use minipi_api::commands::CommandResult;
use minipi_api::error::{BackendError, ErrorCode};
use minipi_api::identity::{ResourceKey, WorkspaceKey};
use minipi_api::snapshots::RegistrySnapshot;
use minipi_domain::SessionId;
use minipi_domain::workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId};

use crate::persistence::{
    BackendStateError, BackendStateV1, MigrationError, MigrationOutcome, MigrationRequest,
    SplitStorePaths, migrate, paths_for_metadata_store,
};
use crate::persistence::{DraftStore, UiMetadataStore};

#[cfg(test)]
mod tests;

/// Durable registry mutations. Each call validates and persists the candidate
/// document before returning, so a reported identity is already durable.
pub struct WorkspaceRegistryAdapter {
    paths: SplitStorePaths,
    backend_key: WorkspaceRegistryKey,
    state: Mutex<AdapterState>,
}

struct AdapterState {
    generation: String,
    state: BackendStateV1,
}

/// The local backend identity plus its active generation directory.
#[derive(Clone, Debug)]
pub struct WorkspaceRegistryKey {
    pub generation: String,
    pub backend_id: minipi_api::BackendId,
}

impl WorkspaceRegistryAdapter {
    /// Migrate/load the split store and adopt the published generation.
    ///
    /// `generation` must be a fresh name; the migration writes both documents
    /// and the activation manifest before this returns a usable registry.
    pub fn migrate_and_open(
        metadata_store: &UiMetadataStore,
        draft_store: &DraftStore,
        generation: impl Into<String>,
        backend_id: minipi_api::BackendId,
    ) -> Result<Self, BackendError> {
        let generation = generation.into();
        let paths = paths_for_metadata_store(metadata_store);
        let outcome = migrate(MigrationRequest {
            metadata_store,
            draft_store,
            paths: paths.clone(),
            generation: generation.clone(),
            backend_id: backend_id.clone(),
        })
        .map_err(migration_error)?;
        let published = match outcome {
            MigrationOutcome::Activated(published) | MigrationOutcome::AlreadyActive(published) => {
                published
            }
        };
        Ok(Self {
            paths,
            backend_key: WorkspaceRegistryKey {
                generation,
                backend_id,
            },
            state: Mutex::new(AdapterState {
                generation: published.generation.clone(),
                state: published.backend_state,
            }),
        })
    }

    /// Adopt an already-published generation validated at the given paths.
    pub fn open_published(
        paths: SplitStorePaths,
        generation: impl Into<String>,
        backend_id: minipi_api::BackendId,
    ) -> Result<Self, BackendError> {
        let generation = generation.into();
        let activation = crate::persistence::load_activation(&paths)
            .map_err(migration_error)?
            .ok_or_else(|| BackendError::new(ErrorCode::NotFound, "no activation manifest"))?;
        if activation.generation != generation || activation.backend_id != backend_id {
            return Err(BackendError::new(
                ErrorCode::StaleService,
                "activation manifest does not match the requested generation",
            ));
        }
        let published =
            crate::persistence::read_generation(&paths, &activation).map_err(migration_error)?;
        Ok(Self {
            paths,
            backend_key: WorkspaceRegistryKey {
                generation,
                backend_id,
            },
            state: Mutex::new(AdapterState {
                generation: published.generation,
                state: published.backend_state,
            }),
        })
    }

    /// Re-persist the current in-memory registry durably and report its
    /// revision. Registry mutations already persist synchronously, so this is
    /// the explicit flush the close path uses to make the owner durable before
    /// reporting persistence completion. It performs a real synced write, not
    /// a fabricated success.
    pub fn flush(&self) -> Result<u64, BackendError> {
        let guard = self.state.lock().expect("registry state");
        let AdapterState { generation, state } = &*guard;
        let path = self.paths.backend_state_path(generation);
        write_document(&path, state).map_err(|error| {
            BackendError::new(
                ErrorCode::WriteFailed,
                format!("failed to flush registry: {error}"),
            )
        })?;
        Ok(state.revision)
    }

    pub fn key(&self) -> &WorkspaceRegistryKey {
        &self.backend_key
    }

    pub fn snapshot(&self) -> RegistrySnapshot {
        let state = self.state.lock().expect("registry state");
        RegistrySnapshot {
            projects: state.state.projects.values().cloned().collect(),
            workspaces: state.state.workspaces.values().cloned().collect(),
        }
    }

    /// Resolve a registered workspace definition and its owning project.
    pub fn registered(&self, id: &WorkspaceId) -> Option<(WorkspaceDefinition, ProjectMetadata)> {
        let state = self.state.lock().expect("registry state");
        let definition = state.state.workspaces.get(id)?.clone();
        let project = state.state.projects.get(&definition.project_id)?.clone();
        Some((definition, project))
    }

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
            let id = state.register_project(ProjectMetadata {
                id,
                display_name,
                description,
            })?;
            let project = state.projects.values().find(|p| {
                state
                    .workspaces
                    .get(&id)
                    .is_some_and(|w| w.project_id == p.id)
            });
            Ok(CommandResult::ProjectRegistered(
                project.cloned().expect("registered project"),
            ))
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

    /// Apply a registry change to the candidate document, validate it, persist
    /// it, and only then adopt it in memory. A persistence failure leaves the
    /// in-memory registry unchanged.
    fn mutate(
        &self,
        change: impl FnOnce(&mut BackendStateV1) -> Result<CommandResult, BackendStateError>,
    ) -> Result<CommandResult, BackendError> {
        let mut guard = self.state.lock().expect("registry state");
        let AdapterState { generation, state } = &mut *guard;
        let mut candidate = state.clone();
        let result = change(&mut candidate).map_err(backend_state_error)?;
        // Persist before publishing the in-memory change.
        let path = self.paths.backend_state_path(generation);
        write_document(&path, &candidate).map_err(|error| {
            BackendError::new(
                ErrorCode::WriteFailed,
                format!("failed to persist registry: {error}"),
            )
        })?;
        *state = candidate;
        Ok(result)
    }
}

impl WorkspaceRegistryKey {
    pub fn resource(&self) -> ResourceKey {
        ResourceKey::Backend(self.backend_id.clone())
    }
}

fn write_document(path: &std::path::Path, state: &BackendStateV1) -> Result<(), MigrationError> {
    // Reuse the migration writer so registry and activation share one durable
    // protocol (synced temp file, atomic rename, directory sync).
    crate::persistence::write_backend_state_atomic(path, state)
}

fn backend_state_error(error: BackendStateError) -> BackendError {
    let code = match error {
        BackendStateError::TooManyWorkspaces | BackendStateError::TooManySessions => {
            ErrorCode::Unsupported
        }
        BackendStateError::MissingWorkspace => ErrorCode::NotFound,
        BackendStateError::DuplicateWorkspace
        | BackendStateError::DuplicateWorkspaceName
        | BackendStateError::DuplicateSessionOwner
        | BackendStateError::ProjectHasWorkspaces => ErrorCode::Rejected,
        BackendStateError::InvalidSessionId
        | BackendStateError::InvalidProject
        | BackendStateError::InvalidWorkspace
        | BackendStateError::InvalidGeneration
        | BackendStateError::UnsupportedVersion(_) => ErrorCode::InvalidInput,
        BackendStateError::WorkspaceIdentityMismatch | BackendStateError::WorkspaceRootMismatch => {
            ErrorCode::WrongBackend
        }
    };
    BackendError::new(code, format!("{error:?}"))
}

fn migration_error(error: MigrationError) -> BackendError {
    let code = match error {
        MigrationError::AlreadyActivated(_) => ErrorCode::Rejected,
        MigrationError::InvalidGeneration => ErrorCode::InvalidInput,
        MigrationError::SourceUnreadable(_)
        | MigrationError::Encoding(_)
        | MigrationError::Draft(_)
        | MigrationError::Io(_) => ErrorCode::WriteFailed,
        MigrationError::BackendValidation(_) | MigrationError::ClientValidation(_) => {
            ErrorCode::InvalidInput
        }
    };
    BackendError::new(code, error.to_string())
}
