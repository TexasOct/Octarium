//! Non-GPUI dependencies constructed once for a window.
//!
//! B2-L2 introduces the desktop-owned [`LocalBackendHost`]: one stable local
//! backend identity, the split store beside the legacy document, the activated
//! `(backend-state-v1, client-state-v4)` pair and the composed [`LocalBackend`]
//! with its worker thread. The legacy `ui-metadata.json` document and
//! `drafts-v1` tree are retained as the reversible migration input.
//!
//! Transitional ownership (recorded for B2-L3): session execution stays with
//! the UI `SessionController`, and the legacy GUI-metadata writer keeps owning
//! the v3 close/flush path, so no resource is driven by two owners at once.
//! This pass moves the workspace registry, files, migration and persistence
//! bootstrap onto the backend; the driver swap is B2-L3.

use std::{path::PathBuf, time::Duration};

use super::{RuntimeDependencies, StartupConfig, backend_host::LocalBackendHost};
use crate::persistence::{DraftStore, PersistenceCoordinator, UiMetadataStore};

/// Bounded wait for the backend worker to stop during application teardown.
pub const BACKEND_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);

pub struct AppServices {
    pub runtime_dependencies: RuntimeDependencies,
    pub session_root_override: Option<PathBuf>,
    pub metadata_store: UiMetadataStore,
    pub persistence: PersistenceCoordinator,
    /// Legacy draft tree retained as the migration input and rollback snapshot.
    pub draft_store: DraftStore,
}

impl AppServices {
    pub fn from_environment(runtime_dependencies: RuntimeDependencies) -> Self {
        Self::from_config(StartupConfig::from_environment(), runtime_dependencies)
    }

    /// Share one metadata store between background restore and the writer.
    /// An explicit config also allows construction without mutating process env.
    pub fn from_config(config: StartupConfig, runtime_dependencies: RuntimeDependencies) -> Self {
        Self::from_config_with_runtime_dependencies(config, runtime_dependencies)
    }

    pub fn from_config_with_runtime_dependencies(
        config: StartupConfig,
        runtime_dependencies: RuntimeDependencies,
    ) -> Self {
        let metadata_store = UiMetadataStore::new(config.metadata_path);
        let draft_store = DraftStore::for_metadata_path(metadata_store.path());
        let persistence = PersistenceCoordinator::new(metadata_store.clone());
        Self {
            runtime_dependencies,
            session_root_override: config.session_root_override,
            metadata_store,
            persistence,
            draft_store,
        }
    }

    /// Bring the local backend online for the restored workspace.
    ///
    /// `workspace` is the resolved persisted selection; `None` still migrates
    /// and validates the split pair but composes no scoped service, so no
    /// resource can be driven against the process directory.
    pub fn open_backend(
        &self,
        workspace: Option<octarium_api::WorkspaceKey>,
    ) -> Result<LocalBackendHost, super::backend_host::HostError> {
        LocalBackendHost::open_with_runtime_dependencies(
            &self.metadata_store,
            &self.draft_store,
            workspace,
            self.session_root_override.clone(),
            self.runtime_dependencies.clone(),
        )
    }
}

#[cfg(test)]
mod tests;
