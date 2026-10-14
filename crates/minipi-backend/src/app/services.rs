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

use std::path::PathBuf;
use std::time::Duration;

use super::backend_host::LocalBackendHost;
use super::{RuntimeDependencies, StartupConfig};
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
    pub fn from_environment() -> Self {
        Self::from_config(StartupConfig::from_environment())
    }

    /// Share one metadata store between background restore and the writer.
    /// An explicit config also allows construction without mutating process env.
    pub fn from_config(config: StartupConfig) -> Self {
        Self::from_config_with_runtime_dependencies(config, RuntimeDependencies::default())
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
        workspace: Option<minipi_api::WorkspaceKey>,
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
mod runtime_dependencies_tests;

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use super::*;
    use crate::persistence::{SplitStorePaths, UiStateV3, load_activation};

    #[test]
    fn configured_services_share_the_store_used_by_the_persistence_worker() {
        let dir = tempfile::tempdir().unwrap();
        let metadata_path = dir.path().join("ui-metadata.json");
        let session_root_override = Some(PathBuf::from("/sessions"));
        let services = AppServices::from_config(StartupConfig {
            session_root_override: session_root_override.clone(),
            metadata_path: metadata_path.clone(),
        });

        assert_eq!(services.session_root_override, session_root_override);
        assert_eq!(services.metadata_store.path(), metadata_path.as_path());
        // The legacy draft tree sits beside the retained v3 document: it is the
        // migration input, so it is built from the metadata path rather than an
        // independent root.
        let expected_draft_root = metadata_path.with_file_name("drafts-v1");
        assert_eq!(services.draft_store.root(), expected_draft_root.as_path());

        let mut persistence = services.persistence;
        let metadata = UiStateV3::default();
        let revision = persistence.schedule(metadata.clone()).unwrap();
        assert_eq!(persistence.flush(Duration::from_secs(2)), Ok(revision));
        assert_eq!(services.metadata_store.load().unwrap(), metadata);
        persistence.shutdown(Duration::from_secs(2)).unwrap();
    }

    #[test]
    fn opening_the_backend_activates_the_split_store_beside_the_legacy_document() {
        let dir = tempfile::tempdir().unwrap();
        let metadata_path = dir.path().join("ui-metadata.json");
        let services = AppServices::from_config(StartupConfig {
            session_root_override: None,
            metadata_path: metadata_path.clone(),
        });

        // Seed a valid legacy document so the rollback input exists on disk.
        let legacy = UiStateV3::default();
        services.metadata_store.save(&legacy).unwrap();
        let legacy_bytes = std::fs::read(&metadata_path).unwrap();

        // No workspace: the migration still runs and publishes the pair.
        let mut host = services.open_backend(None).unwrap();
        assert!(host.handle().is_none());
        let paths = SplitStorePaths::new(metadata_path.parent().unwrap());
        let activation = load_activation(&paths)
            .unwrap()
            .expect("activation published");
        assert_eq!(activation.backend_id, *host.backend_id());
        // The legacy document path is preserved byte-for-byte as the rollback
        // input; migration never rewrites it.
        assert_eq!(std::fs::read(&metadata_path).unwrap(), legacy_bytes);
        host.shutdown(Duration::from_secs(2)).unwrap();
    }
}

#[cfg(test)]
mod configured_tests {
    use super::{AppServices, StartupConfig};
    use crate::persistence::UiStateV3;
    use std::time::Duration;

    #[test]
    fn captured_session_override_reaches_actual_host_discovery() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let sessions = dir.path().join("configured-sessions");
        std::fs::create_dir(&sessions).unwrap();
        let services = AppServices::from_config(StartupConfig {
            session_root_override: Some(sessions.clone()),
            metadata_path: dir.path().join("metadata.json"),
        });
        let project = crate::domain::workspace::ProjectId::from_persisted_path(&root).unwrap();
        let workspace = crate::domain::workspace::WorkspaceId::parse("config-workset").unwrap();
        let mut state = UiStateV3::default();
        state.projects.insert(
            project.clone(),
            crate::domain::workspace::ProjectMetadata {
                id: project.clone(),
                display_name: "Config".into(),
                description: None,
            },
        );
        state.project_order.push(project.clone());
        state.workspaces.insert(
            workspace.clone(),
            crate::domain::workspace::WorkspaceDefinition {
                id: workspace.clone(),
                project_id: project,
                name: "Config".into(),
                session_ids: vec![],
            },
        );
        state.workspace_order.push(workspace.clone());
        state.snapshots.insert(
            workspace.clone(),
            crate::workspaces::dock::WorkspaceSnapshot::for_workspace(workspace.clone(), &root),
        );
        services.metadata_store.save(&state).unwrap();
        let mut unselected = services.open_backend(None).unwrap();
        assert!(unselected.handle().is_none());
        let key = minipi_api::WorkspaceKey {
            backend: unselected.backend_id().clone(),
            workspace,
        };
        unselected.shutdown(Duration::from_secs(2)).unwrap();
        let bytes = format!(
            "{{\"type\":\"session\",\"version\":3,\"id\":\"configured-service\",\"cwd\":{}}}\n",
            serde_json::to_string(&root).unwrap()
        );
        let file = sessions.join("unrelated-name.jsonl");
        std::fs::write(&file, &bytes).unwrap();
        let mut host = services.open_backend(Some(key.clone())).unwrap();
        let request = host
            .handle()
            .unwrap()
            .query(minipi_api::Query::DiscoverSessions {
                workspace: key.clone(),
            })
            .unwrap();
        let minipi_api::RequestPoll::Ready(Ok(minipi_api::QueryResult::Sessions(records))) =
            request.wait_timeout(Duration::from_secs(2)).unwrap()
        else {
            panic!("configured discovery did not finish");
        };
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].key.workspace, key);
        assert_eq!(records[0].summary.id.0, "configured-service");
        assert_eq!(records[0].summary.session_file.as_ref(), Some(&file));
        assert_eq!(std::fs::read(file).unwrap(), bytes.as_bytes());
        host.shutdown(Duration::from_secs(2)).unwrap();
    }
}
