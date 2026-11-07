//! Client-side registry projection. All durable writes belong to the daemon.
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use octarium_api::{
    BackendError, Command, CommandResult, ErrorCode, commands::CapturedRegistryAuthority,
    snapshots::RegistrySnapshot,
};
use octarium_domain::workspace::{ProjectMetadata, WorkspaceDefinition};
#[cfg(feature = "legacy-test-support")]
use octarium_store::workspaces::WorkspaceRegistryAdapter;
use octarium_store::workspaces::{
    CapturedRegistryRemoval, RegistryRemovalFailure, RegistryRemovalReceipt,
};

#[derive(Clone)]
pub enum Registry {
    #[cfg(feature = "legacy-test-support")]
    Local(WorkspaceRegistryAdapter),
    Remote {
        control: Box<crate::ClientControl>,
        authority: Arc<Mutex<CapturedRegistryAuthority>>,
    },
}
impl Registry {
    pub fn remote(control: crate::ClientControl) -> Result<Self, BackendError> {
        let authority = control
            .registry_authority()
            .map_err(crate::ipc::backend::remote_failed)?;
        Ok(Self::Remote {
            control: Box::new(control),
            authority: Arc::new(Mutex::new(authority)),
        })
    }
    pub fn capture_current_authority(&self) -> Result<CapturedRegistryAuthority, BackendError> {
        match self {
            #[cfg(feature = "legacy-test-support")]
            Self::Local(registry) => registry.capture_current_authority(),
            Self::Remote { authority, .. } => authority
                .try_lock()
                .map(|value| value.clone())
                .map_err(|_| BackendError::new(ErrorCode::Busy, "registry projection unavailable")),
        }
    }
    pub fn capture_release_authority(&self) -> Result<CapturedRegistryAuthority, BackendError> {
        match self {
            #[cfg(feature = "legacy-test-support")]
            Self::Local(registry) => registry.capture_release_authority(),
            Self::Remote { control, authority } => {
                let current = control
                    .registry_authority()
                    .map_err(crate::ipc::backend::remote_failed)?;
                *authority.lock().map_err(|_| {
                    BackendError::new(ErrorCode::WorkerFailed, "registry projection poisoned")
                })? = current.clone();
                Ok(current)
            }
        }
    }
    pub fn snapshot(&self) -> RegistrySnapshot {
        match self {
            #[cfg(feature = "legacy-test-support")]
            Self::Local(registry) => registry.snapshot(),
            Self::Remote { authority, .. } => {
                let authority = authority.lock().expect("registry projection");
                RegistrySnapshot {
                    projects: authority.projects.values().cloned().collect(),
                    workspaces: authority.workspaces.values().cloned().collect(),
                }
            }
        }
    }
    pub fn command(&self, command: Command) -> Result<CommandResult, BackendError> {
        match self {
            #[cfg(feature = "legacy-test-support")]
            Self::Local(registry) => match command {
                Command::RegisterProject {
                    root,
                    display_name,
                    description,
                } => registry.register_project(root, display_name, description),
                Command::UpdateProject { project } => registry.update_project(project),
                Command::RegisterWorkspace { definition } => {
                    registry.register_workspace(definition)
                }
                Command::UpdateWorkspace { definition } => registry.update_workspace(definition),
                Command::FlushPersistence => registry
                    .flush()
                    .map(|revision| CommandResult::Applied { revision }),
                _ => Err(BackendError::new(
                    ErrorCode::Unsupported,
                    "operation is not a registry definition mutation",
                )),
            },
            Self::Remote { control, .. } => {
                let result = control
                    .registry_command(&command)
                    .map_err(crate::ipc::backend::remote_failed)?;
                self.capture_release_authority()?;
                Ok(result)
            }
        }
    }
    pub fn flush(&self) -> Result<u64, BackendError> {
        match self {
            #[cfg(feature = "legacy-test-support")]
            Self::Local(registry) => registry.flush(),
            Self::Remote { .. } => self
                .capture_release_authority()
                .map(|authority| authority.revision),
        }
    }
    pub fn register_project(
        &self,
        root: PathBuf,
        display_name: String,
        description: Option<String>,
    ) -> Result<CommandResult, BackendError> {
        self.command(Command::RegisterProject {
            root,
            display_name,
            description,
        })
    }
    pub fn update_project(&self, project: ProjectMetadata) -> Result<CommandResult, BackendError> {
        self.command(Command::UpdateProject { project })
    }
    pub fn register_workspace(
        &self,
        definition: WorkspaceDefinition,
    ) -> Result<CommandResult, BackendError> {
        self.command(Command::RegisterWorkspace { definition })
    }
    pub fn update_workspace(
        &self,
        definition: WorkspaceDefinition,
    ) -> Result<CommandResult, BackendError> {
        self.command(Command::UpdateWorkspace { definition })
    }
    pub fn remove_captured(
        &self,
        removal: CapturedRegistryRemoval,
    ) -> Result<RegistryRemovalReceipt, RegistryRemovalFailure> {
        self.remove_captured_released(removal, &[])
    }
    pub fn remove_captured_released(
        &self,
        removal: CapturedRegistryRemoval,
        releases: &[octarium_api::commands::ReleasePreparation],
    ) -> Result<RegistryRemovalReceipt, RegistryRemovalFailure> {
        match self {
            #[cfg(feature = "legacy-test-support")]
            Self::Local(registry) => registry.remove_captured(removal),
            Self::Remote { control, .. } => {
                let remaining = removal
                    .deadline
                    .saturating_duration_since(std::time::Instant::now());
                if remaining.is_zero() {
                    return Err(RegistryRemovalFailure {
                        error: BackendError::new(
                            ErrorCode::DeadlineExceeded,
                            "original registry removal deadline exceeded",
                        ),
                        effect_uncertain: false,
                    });
                }
                let request = octarium_wire::WireRegistryRemoval {
                    schema: octarium_wire::WIRE_SCHEMA_VERSION,
                    authority: octarium_wire::WireCapturedRegistryAuthority::from(
                        &removal.authority,
                    ),
                    workspaces: removal
                        .workspaces
                        .iter()
                        .map(|id| id.as_str().to_owned())
                        .collect(),
                    project: removal.project.as_ref().map(|id| id.as_str().to_owned()),
                    releases: releases
                        .iter()
                        .map(octarium_wire::WireReleasePreparation::try_from)
                        .collect::<Result<_, _>>()
                        .map_err(|error| RegistryRemovalFailure {
                            error: error.to_api(),
                            effect_uncertain: false,
                        })?,
                    client_state_flushed: true,
                    timeout_ms: remaining.as_millis().min(10_000) as u64,
                };
                let result = (|| -> Result<RegistryRemovalReceipt, crate::RemoteError> {
                    let receipt: octarium_wire::WireRegistryRemovalReceipt =
                        control.control_client()?.call(
                            octarium_wire::OPERATION_REGISTRY_REMOVE,
                            serde_json::to_value(request)?,
                        )?;
                    if receipt.schema != octarium_wire::WIRE_SCHEMA_VERSION {
                        return Err(octarium_wire::WireBackendError::invalid(
                            "registry receipt schema mismatch",
                        )
                        .into());
                    }
                    Ok(RegistryRemovalReceipt {
                        backend_id: receipt.backend.to_api()?,
                        generation: receipt.generation,
                        original_revision: receipt.original_revision,
                        revision: receipt.revision,
                        removed: receipt
                            .removed
                            .iter()
                            .map(|row| row.to_api())
                            .collect::<Result<_, _>>()?,
                        project: receipt
                            .project
                            .as_ref()
                            .map(|row| row.to_api())
                            .transpose()?,
                    })
                })()
                .map_err(|error| RegistryRemovalFailure {
                    error: crate::ipc::backend::remote_failed(error),
                    effect_uncertain: true,
                })?;
                self.capture_release_authority()
                    .map_err(|error| RegistryRemovalFailure {
                        error,
                        effect_uncertain: true,
                    })?;
                Ok(result)
            }
        }
    }
    pub fn with_removal_receipt<T>(
        &self,
        receipt: &RegistryRemovalReceipt,
        publish: impl FnOnce() -> T,
    ) -> Result<T, BackendError> {
        match self {
            #[cfg(feature = "legacy-test-support")]
            Self::Local(registry) => registry.with_removal_receipt(receipt, publish),
            Self::Remote { authority, .. } => {
                let current = authority.try_lock().map_err(|_| {
                    BackendError::new(ErrorCode::Busy, "registry publication unavailable")
                })?;
                if current.backend_id != receipt.backend_id
                    || current.generation != receipt.generation
                    || current.revision != receipt.revision
                    || receipt.original_revision.checked_add(1) != Some(receipt.revision)
                    || receipt
                        .removed
                        .iter()
                        .any(|row| current.workspaces.contains_key(&row.id))
                    || receipt
                        .project
                        .as_ref()
                        .is_some_and(|row| current.projects.contains_key(&row.id))
                {
                    return Err(BackendError::new(
                        ErrorCode::StaleRevision,
                        "removed registry publication was replaced",
                    ));
                }
                Ok(publish())
            }
        }
    }
}
