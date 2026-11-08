//! API-conformant adapter over the durable backend registry.
//!
//! The adapter owns the versioned `BackendStateV1` document and persists each
//! registry mutation before it reports success. Client ordering/preferences may
//! then reference the returned identities without racing an unflushed registry
//! change.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use octarium_api::{
    commands::CommandResult,
    error::{BackendError, ErrorCode},
    identity::{ResourceKey, WorkspaceKey},
    snapshots::RegistrySnapshot,
};
use octarium_domain::{
    SessionId,
    workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId},
};

use crate::persistence::{
    BackendStateError, BackendStateV1, DraftStore, MigrationError, MigrationOutcome,
    MigrationRequest, SplitStorePaths, UiMetadataStore, migrate, paths_for_metadata_store,
};

#[cfg(test)]
mod tests;

/// Durable registry mutations. Each call validates and persists the candidate
/// document before returning, so a reported identity is already durable.
/// Clones serialize mutations through the same registry state.
#[derive(Clone)]
pub struct WorkspaceRegistryAdapter {
    paths: SplitStorePaths,
    backend_key: WorkspaceRegistryKey,
    state: Arc<Mutex<AdapterState>>,
}

struct AdapterState {
    generation: String,
    state: BackendStateV1,
}

/// Contention is an unstarted read, distinct from a missing registry target.
pub enum RegistryAccess<T> {
    Ready(T),
    WouldBlock,
}

/// The final, original-intent deletion. Client references must already have
/// been retired; this call never rebases authority or expands project members.
#[derive(Clone, Debug)]
pub struct CapturedRegistryRemoval {
    pub authority: octarium_api::commands::CapturedRegistryAuthority,
    pub workspaces: Vec<WorkspaceId>,
    pub project: Option<ProjectId>,
    pub deadline: std::time::Instant,
}

#[derive(Clone, Debug)]
pub struct RegistryRemovalReceipt {
    pub backend_id: octarium_api::BackendId,
    pub generation: String,
    pub original_revision: u64,
    pub revision: u64,
    pub removed: Vec<WorkspaceDefinition>,
    pub project: Option<ProjectMetadata>,
}

#[derive(Clone, Debug)]
pub struct RegistryRemovalFailure {
    pub error: BackendError,
    /// A write was attempted; failed acknowledgment does not prove no effect.
    pub effect_uncertain: bool,
}

/// The local backend identity plus its active generation directory.
#[derive(Clone, Debug)]
pub struct WorkspaceRegistryKey {
    pub generation: String,
    pub backend_id: octarium_api::BackendId,
}

impl WorkspaceRegistryAdapter {
    /// Nonblocking UI capture of the current registry identity. Final durable
    /// removal revalidates this complete authority on the background worker.
    pub fn capture_current_authority(
        &self,
    ) -> Result<octarium_api::commands::CapturedRegistryAuthority, BackendError> {
        let guard = self
            .state
            .try_lock()
            .map_err(|_| BackendError::new(ErrorCode::Busy, "registry capture unavailable"))?;
        Ok(octarium_api::commands::CapturedRegistryAuthority {
            backend_id: guard.state.backend_id.clone(),
            generation: guard.generation.clone(),
            revision: guard.state.revision,
            session_epochs: guard.state.session_epochs.clone(),
            projects: guard.state.projects.clone(),
            workspaces: guard.state.workspaces.clone(),
        })
    }
    /// Keep memory-only captures unavailable until a client writer's durable
    /// membership admission has been published. Lock order matches `mutate`:
    /// adapter first, then split store. Refresh even after partial write failure.
    pub(crate) fn with_client_write<T>(
        &self,
        write: impl FnOnce() -> T,
    ) -> Result<T, BackendError> {
        let mut guard = self.state.lock().map_err(|_| {
            BackendError::new(ErrorCode::WorkerFailed, "registry ownership is poisoned")
        })?;
        let result = write();
        let _write_guard = crate::persistence::SPLIT_STORE_WRITE_LOCK
            .lock()
            .map_err(|_| {
                BackendError::new(ErrorCode::WriteFailed, "split-state write lock is poisoned")
            })?;
        let current = self.read_current(&guard.generation)?;
        guard.state = current;
        Ok(result)
    }

    /// Nonblocking, in-memory publication fence for the original application
    /// owner's deferred GUI cleanup. The caller must still match its captured
    /// owner/controller/resources. No disk access or split-store waits here.
    /// Keep the callback short: no client writes, retirement or physical joins.
    pub fn with_removal_receipt<T>(
        &self,
        receipt: &RegistryRemovalReceipt,
        publish: impl FnOnce() -> T,
    ) -> Result<T, BackendError> {
        let guard = self.state.try_lock().map_err(|error| match error {
            std::sync::TryLockError::WouldBlock => {
                BackendError::new(ErrorCode::Busy, "registry publication is contended")
            }
            std::sync::TryLockError::Poisoned(_) => {
                BackendError::new(ErrorCode::WorkerFailed, "registry ownership is poisoned")
            }
        })?;
        if receipt.backend_id != guard.state.backend_id
            || receipt.generation != guard.generation
            || receipt.revision != guard.state.revision
            || receipt.original_revision.checked_add(1) != Some(receipt.revision)
            || receipt
                .removed
                .iter()
                .any(|row| guard.state.workspaces.contains_key(&row.id))
            || receipt
                .project
                .as_ref()
                .is_some_and(|row| guard.state.projects.contains_key(&row.id))
        {
            return Err(BackendError::new(
                ErrorCode::StaleRevision,
                "removed registry publication was replaced",
            ));
        }
        Ok(publish())
    }

    /// Background-only final deletion, after retirement and the exact client
    /// acknowledgment. Both guards cover compare, one write and publication,
    /// never physical retirement or client flushing.
    pub fn remove_captured(
        &self,
        removal: CapturedRegistryRemoval,
    ) -> Result<RegistryRemovalReceipt, RegistryRemovalFailure> {
        self.remove_captured_inner(removal, false)
    }

    /// Daemon-only migration handoff: the connected client has already durably
    /// retired its independent references. Retire the obsolete paired document
    /// as well, under the same original registry fence, before deleting rows.
    /// A failed backend write never restores references or retries the mutation.
    pub fn remove_captured_after_client_handoff(
        &self,
        removal: CapturedRegistryRemoval,
    ) -> Result<RegistryRemovalReceipt, RegistryRemovalFailure> {
        self.remove_captured_inner(removal, true)
    }

    fn remove_captured_inner(
        &self,
        removal: CapturedRegistryRemoval,
        client_handoff: bool,
    ) -> Result<RegistryRemovalReceipt, RegistryRemovalFailure> {
        let reject = |error| RegistryRemovalFailure {
            error,
            effect_uncertain: false,
        };
        let expired = || {
            BackendError::new(
                ErrorCode::DeadlineExceeded,
                "original registry removal deadline exceeded",
            )
        };
        if std::time::Instant::now() >= removal.deadline {
            return Err(reject(expired()));
        }
        let mut guard = self.state.try_lock().map_err(|error| {
            reject(match error {
                std::sync::TryLockError::WouldBlock => {
                    BackendError::new(ErrorCode::Busy, "registry ownership is contended")
                }
                std::sync::TryLockError::Poisoned(_) => {
                    BackendError::new(ErrorCode::WorkerFailed, "registry ownership is poisoned")
                }
            })
        })?;
        let _write = crate::persistence::SPLIT_STORE_WRITE_LOCK
            .try_lock()
            .map_err(|error| {
                reject(match error {
                    std::sync::TryLockError::WouldBlock => {
                        BackendError::new(ErrorCode::Busy, "registry durable mutation is contended")
                    }
                    std::sync::TryLockError::Poisoned(_) => BackendError::new(
                        ErrorCode::WorkerFailed,
                        "split-state write ownership is poisoned",
                    ),
                })
            })?;
        let mut current = self.read_current(&guard.generation).map_err(reject)?;
        let expected = &removal.authority;
        if expected.backend_id != current.backend_id
            || expected.generation != current.generation
            || expected.revision != current.revision
            || expected.projects != current.projects
            || expected.workspaces != current.workspaces
        {
            return Err(reject(BackendError::new(
                ErrorCode::StaleRevision,
                "original registry authority changed",
            )));
        }
        let ids: std::collections::HashSet<_> = removal.workspaces.iter().cloned().collect();
        if ids.len() != removal.workspaces.len()
            || ids.iter().any(|id| !current.workspaces.contains_key(id))
        {
            return Err(reject(BackendError::new(
                ErrorCode::InvalidInput,
                "captured removal scope is invalid",
            )));
        }
        let project = removal
            .project
            .as_ref()
            .map(|id| {
                current.projects.get(id).cloned().ok_or_else(|| {
                    reject(BackendError::new(
                        ErrorCode::InvalidInput,
                        "captured project is absent",
                    ))
                })
            })
            .transpose()?;
        if let Some(project) = &project {
            let members: std::collections::HashSet<_> = current
                .workspaces
                .values()
                .filter(|row| row.project_id == project.id)
                .map(|row| row.id.clone())
                .collect();
            if members != ids {
                return Err(reject(BackendError::new(
                    ErrorCode::InvalidInput,
                    "captured project membership is incomplete",
                )));
            }
        } else if ids.is_empty() {
            return Err(reject(BackendError::new(
                ErrorCode::InvalidInput,
                "empty workspace removal",
            )));
        }
        let removed = removal
            .workspaces
            .iter()
            .map(|id| current.workspaces[id].clone())
            .collect();
        current
            .mutate(|candidate| {
                for id in &ids {
                    candidate.workspaces.remove(id);
                }
                if let Some(project) = &project {
                    candidate.projects.remove(&project.id);
                }
                Ok(())
            })
            .map_err(|error| reject(backend_state_error(error)))?;
        // A later client update may have referenced an original row again.
        // Never publish an invalid pair or erase those preferences here.
        let activation = crate::persistence::load_activation(&self.paths)
            .map_err(|error| reject(migration_error(error)))?
            .ok_or_else(|| {
                reject(BackendError::new(
                    ErrorCode::NotFound,
                    "no activation manifest",
                ))
            })?;
        let mut published = crate::persistence::read_generation(&self.paths, &activation)
            .map_err(|error| reject(migration_error(error)))?;
        if client_handoff {
            for entry in &mut published.client_state.backends {
                if entry.backend_id == current.backend_id {
                    entry.workspace_order.retain(|id| !ids.contains(id));
                    entry.snapshots.retain(|id, _| !ids.contains(id));
                    entry.file_languages.retain(|id, _| !ids.contains(id));
                    if let Some(project) = &project {
                        entry.project_order.retain(|id| id != &project.id);
                    }
                }
            }
            if published
                .client_state
                .active_workspace
                .as_ref()
                .is_some_and(|key| {
                    key.backend == current.backend_id && ids.contains(&key.workspace)
                })
            {
                published.client_state.active_workspace = None;
            }
            published
                .client_state
                .validate_against_registry(&current)
                .map_err(|error| {
                    reject(BackendError::new(
                        ErrorCode::StaleRevision,
                        error.to_string(),
                    ))
                })?;
            crate::persistence::write_client_state_atomic(
                &self.paths.client_state_path(&guard.generation),
                &published.client_state,
            )
            .map_err(|error| RegistryRemovalFailure {
                error: BackendError::new(ErrorCode::WriteFailed, error.to_string()),
                effect_uncertain: true,
            })?;
        }
        published
            .client_state
            .validate_against_registry(&current)
            .map_err(|error| {
                reject(BackendError::new(
                    ErrorCode::StaleRevision,
                    format!("client references changed after removal: {error}"),
                ))
            })?;
        if std::time::Instant::now() >= removal.deadline {
            return Err(reject(expired()));
        }
        write_document(&self.paths.backend_state_path(&guard.generation), &current).map_err(
            |error| RegistryRemovalFailure {
                error: BackendError::new(
                    ErrorCode::WriteFailed,
                    format!("failed to persist captured removal: {error}"),
                ),
                effect_uncertain: true,
            },
        )?;
        let receipt = RegistryRemovalReceipt {
            backend_id: current.backend_id.clone(),
            generation: current.generation.clone(),
            original_revision: expected.revision,
            revision: current.revision,
            removed,
            project,
        };
        guard.state = current;
        Ok(receipt)
    }

    /// Backend/background-only durable observation. Never call from GPUI.
    pub fn capture_release_authority(
        &self,
    ) -> Result<octarium_api::commands::CapturedRegistryAuthority, BackendError> {
        self.with_release_registry(None, |current| {
            Ok(octarium_api::commands::CapturedRegistryAuthority {
                backend_id: current.backend_id.clone(),
                generation: current.generation.clone(),
                revision: current.revision,
                session_epochs: current.session_epochs.clone(),
                projects: current.projects.clone(),
                workspaces: current.workspaces.clone(),
            })
        })
    }

    /// Serialize a short effect-admission boundary against registry mutation.
    /// Caller must not wait for retirement, physical joins or client writes.
    pub fn with_release_authority<T>(
        &self,
        expected: &octarium_api::commands::CapturedRegistryAuthority,
        admit: impl FnOnce() -> Result<T, BackendError>,
    ) -> Result<T, BackendError> {
        self.with_release_registry(Some(expected), |_| admit())
    }

    fn with_release_registry<T>(
        &self,
        expected: Option<&octarium_api::commands::CapturedRegistryAuthority>,
        read: impl FnOnce(&BackendStateV1) -> Result<T, BackendError>,
    ) -> Result<T, BackendError> {
        let guard = self.state.try_lock().map_err(|error| match error {
            std::sync::TryLockError::WouldBlock => {
                BackendError::new(ErrorCode::Busy, "registry ownership is contended")
            }
            std::sync::TryLockError::Poisoned(_) => {
                BackendError::new(ErrorCode::WorkerFailed, "registry ownership is poisoned")
            }
        })?;
        let _write = crate::persistence::SPLIT_STORE_WRITE_LOCK
            .try_lock()
            .map_err(|error| match error {
                std::sync::TryLockError::WouldBlock => {
                    BackendError::new(ErrorCode::Busy, "registry durable mutation is contended")
                }
                std::sync::TryLockError::Poisoned(_) => BackendError::new(
                    ErrorCode::WorkerFailed,
                    "split-state write ownership is poisoned",
                ),
            })?;
        let current = self.read_current(&guard.generation)?;
        if let Some(expected) = expected
            && (expected.backend_id != current.backend_id
                || expected.generation != current.generation
                || expected.revision != current.revision
                || expected.projects != current.projects
                || expected.workspaces != current.workspaces)
        {
            return Err(BackendError::new(
                ErrorCode::StaleRevision,
                "original registry authority changed",
            ));
        }
        read(&current)
    }

    /// Integration controls hold the genuine producer mutex. This seam is
    /// absent from normal builds and never manufactures registry readiness.
    #[cfg(any(test, feature = "test-support"))]
    pub fn hold_state_for_test(
        &self,
        ready: std::sync::mpsc::Sender<()>,
        release: std::sync::mpsc::Receiver<()>,
        watchdog: std::time::Duration,
    ) {
        let _guard = self.state.lock().unwrap();
        ready.send(()).unwrap();
        let _ = release.recv_timeout(watchdog);
    }
    /// Migrate/load the split store and adopt the published generation.
    ///
    /// `generation` must be a fresh name; the migration writes both documents
    /// and the activation manifest before this returns a usable registry.
    pub fn migrate_and_open(
        metadata_store: &UiMetadataStore,
        draft_store: &DraftStore,
        generation: impl Into<String>,
        backend_id: octarium_api::BackendId,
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
            state: Arc::new(Mutex::new(AdapterState {
                generation: published.generation.clone(),
                state: published.backend_state,
            })),
        })
    }

    /// Adopt an already-published generation validated at the given paths.
    pub fn open_published(
        paths: SplitStorePaths,
        generation: impl Into<String>,
        backend_id: octarium_api::BackendId,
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
            state: Arc::new(Mutex::new(AdapterState {
                generation: published.generation,
                state: published.backend_state,
            })),
        })
    }

    /// Re-persist the current in-memory registry durably and report its
    /// revision. Registry mutations already persist synchronously, so this is
    /// the explicit flush the close path uses to make the owner durable before
    /// reporting persistence completion. It performs a real synced write, not
    /// a fabricated success.
    pub fn flush(&self) -> Result<u64, BackendError> {
        let mut guard = self.state.lock().expect("registry state");
        let AdapterState { generation, state } = &mut *guard;
        let _write_guard = crate::persistence::SPLIT_STORE_WRITE_LOCK
            .lock()
            .map_err(|_| {
                BackendError::new(ErrorCode::WriteFailed, "split-state write lock is poisoned")
            })?;
        let current = self.read_current(generation)?;
        let path = self.paths.backend_state_path(generation);
        write_document(&path, &current).map_err(|error| {
            BackendError::new(
                ErrorCode::WriteFailed,
                format!("failed to flush registry: {error}"),
            )
        })?;
        *state = current;
        Ok(state.revision)
    }

    pub fn key(&self) -> &WorkspaceRegistryKey {
        &self.backend_key
    }

    pub fn matches_address(
        &self,
        paths: &SplitStorePaths,
        generation: &str,
        backend: &octarium_api::BackendId,
    ) -> bool {
        self.paths.root() == paths.root()
            && self.backend_key.generation == generation
            && &self.backend_key.backend_id == backend
    }

    pub fn snapshot(&self) -> RegistrySnapshot {
        let state = self.state.lock().expect("registry state");
        RegistrySnapshot {
            projects: state.state.projects.values().cloned().collect(),
            workspaces: state.state.workspaces.values().cloned().collect(),
        }
    }

    pub fn try_snapshot(&self) -> Result<RegistryAccess<RegistrySnapshot>, BackendError> {
        Ok(match self.try_snapshot_with_revision()? {
            RegistryAccess::Ready((_, snapshot)) => RegistryAccess::Ready(snapshot),
            RegistryAccess::WouldBlock => RegistryAccess::WouldBlock,
        })
    }

    /// Snapshot and revision from the same actual nonblocking registry read.
    pub fn try_snapshot_with_revision(
        &self,
    ) -> Result<RegistryAccess<(u64, RegistrySnapshot)>, BackendError> {
        let state = match self.state.try_lock() {
            Ok(state) => state,
            Err(std::sync::TryLockError::WouldBlock) => return Ok(RegistryAccess::WouldBlock),
            Err(std::sync::TryLockError::Poisoned(_)) => {
                return Err(BackendError::new(
                    ErrorCode::WorkerFailed,
                    "registry ownership is poisoned",
                ));
            }
        };
        Ok(RegistryAccess::Ready((
            state.state.revision,
            RegistrySnapshot {
                projects: state.state.projects.values().cloned().collect(),
                workspaces: state.state.workspaces.values().cloned().collect(),
            },
        )))
    }

    pub fn try_registered_access(
        &self,
        id: &WorkspaceId,
    ) -> Result<RegistryAccess<Option<(WorkspaceDefinition, ProjectMetadata)>>, BackendError> {
        let state = match self.state.try_lock() {
            Ok(state) => state,
            Err(std::sync::TryLockError::WouldBlock) => return Ok(RegistryAccess::WouldBlock),
            Err(std::sync::TryLockError::Poisoned(_)) => {
                return Err(BackendError::new(
                    ErrorCode::WorkerFailed,
                    "registry ownership is poisoned",
                ));
            }
        };
        Ok(RegistryAccess::Ready(
            state.state.workspaces.get(id).and_then(|definition| {
                state
                    .state
                    .projects
                    .get(&definition.project_id)
                    .map(|project| (definition.clone(), project.clone()))
            }),
        ))
    }

    /// Resolve a registered workspace definition and its owning project.
    pub fn try_registered(
        &self,
        id: &WorkspaceId,
    ) -> Result<Option<(WorkspaceDefinition, ProjectMetadata)>, BackendError> {
        let state = self.state.try_lock().map_err(|error| match error {
            std::sync::TryLockError::WouldBlock => {
                BackendError::new(ErrorCode::Busy, "registry ownership is contended")
            }
            std::sync::TryLockError::Poisoned(_) => {
                BackendError::new(ErrorCode::WorkerFailed, "registry ownership is poisoned")
            }
        })?;
        Ok(state.state.workspaces.get(id).and_then(|definition| {
            state
                .state
                .projects
                .get(&definition.project_id)
                .map(|project| (definition.clone(), project.clone()))
        }))
    }

    /// Resolve a registered workspace definition and its owning project.
    pub fn registered(&self, id: &WorkspaceId) -> Option<(WorkspaceDefinition, ProjectMetadata)> {
        let state = self.state.lock().expect("registry state");
        let definition = state.state.workspaces.get(id)?.clone();
        let project = state.state.projects.get(&definition.project_id)?.clone();
        Some((definition, project))
    }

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

    pub fn project_agent(&self, project: &ProjectId, legacy: &str) -> Result<String, BackendError> {
        let state = self
            .state
            .lock()
            .map_err(|_| BackendError::new(ErrorCode::WorkerFailed, "registry poisoned"))?;
        if !state.state.projects.contains_key(project) {
            return Err(BackendError::new(
                ErrorCode::NotFound,
                "project is not registered",
            ));
        }
        Ok(state
            .state
            .project_agents
            .get(project)
            .cloned()
            .unwrap_or_else(|| legacy.into()))
    }
    pub fn set_project_agent(
        &self,
        project: &ProjectId,
        agent: String,
        legacy: &str,
    ) -> Result<CommandResult, BackendError> {
        self.mutate(|state| {
            state.mutate(|candidate| {
                if !candidate.projects.contains_key(project) {
                    return Err(BackendStateError::InvalidProject);
                }
                for session in candidate
                    .workspaces
                    .values()
                    .flat_map(|workspace| workspace.session_ids.iter())
                {
                    candidate
                        .session_agents
                        .entry(session.clone())
                        .or_insert_with(|| legacy.into());
                }
                candidate.project_agents.insert(project.clone(), agent);
                Ok(())
            })?;
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })
    }
    pub fn session_agent(
        &self,
        workspace: &WorkspaceId,
        id: &SessionId,
        legacy: &str,
    ) -> Result<Option<String>, BackendError> {
        let state = self
            .state
            .lock()
            .map_err(|_| BackendError::new(ErrorCode::WorkerFailed, "registry poisoned"))?;
        let definition =
            state.state.workspaces.get(workspace).ok_or_else(|| {
                BackendError::new(ErrorCode::NotFound, "workspace is not registered")
            })?;
        if let Some(owner) = state.state.session_owner(id) {
            if owner != workspace {
                return Err(BackendError::new(
                    ErrorCode::Rejected,
                    "session belongs to another workspace",
                ));
            }
            return Ok(Some(
                state
                    .state
                    .session_agents
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| legacy.into()),
            ));
        }
        let _ = definition;
        Ok(None)
    }
    /// Retention atomically admits membership and immutable adapter ownership.
    /// Discovery supplies provenance, never a replacement for an existing owner.
    pub fn bind_session_agent(
        &self,
        workspace: &WorkspaceId,
        id: SessionId,
        discovered: Option<&str>,
        legacy: &str,
    ) -> Result<String, BackendError> {
        self.bind_session_launch(workspace, id, discovered, legacy)
            .map(|(agent, _)| agent)
    }

    pub fn bind_session_launch(
        &self,
        workspace: &WorkspaceId,
        id: SessionId,
        discovered: Option<&str>,
        legacy: &str,
    ) -> Result<(String, u64), BackendError> {
        let mut bound = None;
        let mut revision = 0;
        self.mutate(|state| {
            state.mutate(|candidate| {
                let agent = if let Some(owner) = candidate.session_owner(&id) {
                    if owner != workspace {
                        return Err(BackendStateError::DuplicateSessionOwner);
                    }
                    let agent = candidate
                        .session_agents
                        .get(&id)
                        .map(String::as_str)
                        .unwrap_or(legacy);
                    if discovered.is_some_and(|key| key != agent) {
                        return Err(BackendStateError::DuplicateSessionOwner);
                    }
                    agent.to_owned()
                } else {
                    let definition = candidate
                        .workspaces
                        .get(workspace)
                        .ok_or(BackendStateError::InvalidProject)?;
                    let agent = discovered
                        .or_else(|| {
                            candidate
                                .project_agents
                                .get(&definition.project_id)
                                .map(String::as_str)
                        })
                        .unwrap_or(legacy)
                        .to_owned();
                    candidate.assign_session(workspace, id.clone())?;
                    agent
                };
                candidate.session_agents.insert(id.clone(), agent.clone());
                bound = Some(agent);
                Ok(())
            })?;
            revision = state.session_epochs.get(&id).copied().unwrap_or(0);
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })?;
        Ok((bound.expect("successful session binding"), revision))
    }
    /// Creates a fresh immutable session owner and updates its project's default
    /// in one durable registry revision. Existing session ownership is unchanged.
    pub fn bind_new_session_with_project_agent(
        &self,
        workspace: &WorkspaceId,
        id: SessionId,
        agent: &str,
        legacy: &str,
    ) -> Result<(String, u64), BackendError> {
        let mut epoch = 0;
        self.mutate(|state| {
            state.mutate(|candidate| {
                if candidate.session_owner(&id).is_some() {
                    return Err(BackendStateError::DuplicateSessionOwner);
                }
                let project = candidate
                    .workspaces
                    .get(workspace)
                    .ok_or(BackendStateError::MissingWorkspace)?
                    .project_id
                    .clone();
                // Missing legacy owners must be frozen before changing any
                // inherited project preference, never rebound to today's choice.
                for session in candidate
                    .workspaces
                    .values()
                    .flat_map(|definition| definition.session_ids.iter())
                {
                    candidate
                        .session_agents
                        .entry(session.clone())
                        .or_insert_with(|| legacy.to_owned());
                }
                candidate.project_agents.insert(project, agent.to_owned());
                candidate
                    .workspaces
                    .get_mut(workspace)
                    .expect("validated workspace")
                    .session_ids
                    .push(id.clone());
                candidate
                    .session_agents
                    .insert(id.clone(), agent.to_owned());
                // BackendStateV1::mutate validates membership, capacity and
                // agent identities before publishing this single candidate.
                Ok(())
            })?;
            epoch = state.session_epochs[&id];
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })?;
        Ok((agent.to_owned(), epoch))
    }

    pub fn find_native_binding(
        &self,
        agent: &octarium_agent_protocol::AgentKey,
        native: &SessionId,
    ) -> Option<crate::persistence::SessionBinding> {
        self.state
            .lock()
            .ok()?
            .state
            .session_bindings
            .values()
            .find(|binding| binding.agent == *agent && binding.native.session_id == *native)
            .cloned()
    }
    pub fn session_binding(&self, id: &SessionId) -> Option<crate::persistence::SessionBinding> {
        self.state
            .lock()
            .ok()?
            .state
            .session_bindings
            .get(id)
            .cloned()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn confirm_session_binding(
        &self,
        binding: crate::persistence::SessionBinding,
    ) -> Result<(), BackendError> {
        self.mutate(|state| {
            state.bind_native(binding)?;
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })?;
        Ok(())
    }

    pub fn confirm_session_launch(
        &self,
        binding: crate::persistence::SessionBinding,
        revision: u64,
    ) -> Result<(), BackendError> {
        self.mutate(|state| {
            if state
                .session_epochs
                .get(&binding.session_id)
                .copied()
                .unwrap_or(0)
                != revision
            {
                return Err(BackendStateError::ConflictingSessionBinding);
            }
            state.bind_native(binding)?;
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })?;
        Ok(())
    }

    /// Retention claims exact local ownership and native identity atomically.
    pub fn admit_native_sessions(
        &self,
        workspace: &WorkspaceId,
        candidates: Vec<(
            SessionId,
            octarium_agent_protocol::AgentKey,
            octarium_agent_protocol::NativeSessionIdentity,
        )>,
    ) -> Result<Vec<SessionId>, BackendError> {
        let mut locals = Vec::with_capacity(candidates.len());
        self.mutate(|state| {
            state.mutate(|candidate| {
                for (proposed, agent, native) in candidates {
                    if let Some(binding) = candidate.session_bindings.values().find(|binding| {
                        binding.agent == agent && binding.native.session_id == native.session_id
                    }) {
                        if binding.workspace_id != *workspace
                            || binding.native != native
                            || binding.session_id != proposed
                        {
                            return Err(BackendStateError::ConflictingSessionBinding);
                        }
                        locals.push(binding.session_id.clone());
                    } else {
                        if candidate.session_bindings.contains_key(&proposed)
                            || candidate
                                .session_agents
                                .get(&proposed)
                                .is_some_and(|owner| owner != agent.as_str())
                        {
                            return Err(BackendStateError::ConflictingSessionBinding);
                        }
                        candidate.assign_session(workspace, proposed.clone())?;
                        candidate
                            .session_agents
                            .insert(proposed.clone(), agent.as_str().to_owned());
                        candidate.session_bindings.insert(
                            proposed.clone(),
                            crate::persistence::SessionBinding::new(
                                proposed.clone(),
                                workspace.clone(),
                                agent,
                                native,
                            ),
                        );
                        locals.push(proposed);
                    }
                }
                Ok(())
            })?;
            Ok(CommandResult::Applied {
                revision: state.revision,
            })
        })?;
        Ok(locals)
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
        let _write_guard = crate::persistence::SPLIT_STORE_WRITE_LOCK
            .lock()
            .map_err(|_| {
                BackendError::new(ErrorCode::WriteFailed, "split-state write lock is poisoned")
            })?;
        // The client snapshot writer may have admitted dormant membership
        // since this adapter was opened. Start from the current durable owner.
        let mut candidate = self.read_current(generation)?;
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

    fn read_current(&self, generation: &str) -> Result<BackendStateV1, BackendError> {
        let activation = crate::persistence::load_activation(&self.paths)
            .map_err(migration_error)?
            .ok_or_else(|| BackendError::new(ErrorCode::NotFound, "no activation manifest"))?;
        if activation.generation != generation
            || activation.backend_id != self.backend_key.backend_id
        {
            return Err(BackendError::new(
                ErrorCode::StaleService,
                "registry generation changed",
            ));
        }
        let published = crate::persistence::read_generation(&self.paths, &activation)
            .map_err(migration_error)?;
        published
            .client_state
            .validate_against_registry(&published.backend_state)
            .map_err(|error| BackendError::new(ErrorCode::InvalidInput, error.to_string()))?;
        Ok(published.backend_state)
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
        | BackendStateError::RevisionExhausted
        | BackendStateError::DuplicateWorkspaceName
        | BackendStateError::DuplicateSessionOwner
        | BackendStateError::ConflictingSessionBinding
        | BackendStateError::ProjectHasWorkspaces => ErrorCode::Rejected,
        BackendStateError::InvalidSessionBinding
        | BackendStateError::InvalidSessionId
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
