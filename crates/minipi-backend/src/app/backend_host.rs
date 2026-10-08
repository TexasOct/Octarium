//! Desktop-owned local backend host.
//!
//! This is the B2-L2 bootstrap seam: the desktop creates one stable local
//! [`BackendId`], keeps the split store paths beside the legacy metadata
//! document, activates the reversible `v3 -> (backend-state-v1,
//! client-state-v4)` migration in the live open path, and constructs a
//! [`LocalBackend`] whose request/query worker runs on a thread this host owns.
//!
//! Ownership split for B2-L2:
//!
//! - the host owns the backend identity, the split store paths, the activation
//!   manifest and the composed [`LocalBackend`] plus its worker thread;
//! - the legacy `ui-metadata.json` and `drafts-v1` are read-only migration
//!   inputs and stay on disk as the rollback snapshot;
//! - session execution authority stays with the existing UI controller until
//!   B2-L3, so this host never drives sessions. It exposes the backend handle
//!   and the validated split documents for the desktop to adopt.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use minipi_api::Backend as _;
use minipi_api::BackendId;

use crate::backend::{LocalBackend, LocalBackendConfig, allocate_service_id};
use crate::files::WorkspaceService;
use crate::files::api::FileServiceAdapter;
use crate::persistence::{
    DraftScope, DraftStore, FilesClientPersistence, GenerationDraftStore, MemorySessionDrafts,
    MigrationError, MigrationOutcome, MigrationRequest, PublishedGeneration,
    SessionClientPersistence, SplitStorePaths, UiMetadataStore, load_activation, migrate,
    paths_for_metadata_store, read_generation,
};
use crate::sessions::service::RuntimeService;
use crate::workspaces::api::WorkspaceRegistryAdapter;

/// A fresh generation name for the first activation. A monotonic process
/// counter plus the wall clock keeps two rapid activations from colliding; the
/// migration refuses an existing generation, so a collision can never overwrite
/// a published pair.
fn allocate_generation() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let tick = COUNTER.fetch_add(1, Ordering::SeqCst);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    format!("gen-{nanos:x}-{tick:x}")
}

/// A stable local backend identity for first activation. A fresh id is only
/// created when no activation manifest exists; later starts read the id back
/// from the manifest, so it is stable across restarts.
fn allocate_backend_id() -> BackendId {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let tick = COUNTER.fetch_add(1, Ordering::SeqCst);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    BackendId::parse(format!("local-{nanos:x}-{tick:x}")).expect("generated backend identity")
}

/// Errors surfaced while bringing the local backend online.
#[derive(Debug)]
pub enum HostError {
    /// No activation manifest is published yet. This is a clean state, not a
    /// failure: the caller may migrate or fall back to the legacy document.
    NotActivated,
    /// The reversible migration could not read, validate or publish the pair.
    Migration(MigrationError),
    /// A required request, query or worker configuration was refused.
    Backend(String),
    /// The restored workspace root could not be opened as a service.
    Workspace(String),
}

impl std::fmt::Display for HostError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotActivated => formatter.write_str("no activation manifest is published"),
            Self::Migration(error) => write!(formatter, "metadata migration failed: {error}"),
            Self::Backend(detail) => formatter.write_str(detail),
            Self::Workspace(detail) => formatter.write_str(detail),
        }
    }
}

impl std::error::Error for HostError {}

impl From<MigrationError> for HostError {
    fn from(error: MigrationError) -> Self {
        Self::Migration(error)
    }
}

/// The validated split documents adopted for one desktop lifetime.
#[derive(Clone, Debug)]
pub struct AdoptedSplit {
    pub generation: String,
    pub backend_id: BackendId,
    pub published: PublishedGeneration,
}

/// A desktop-owned local backend: identity, split store, composed service and
/// its worker thread.
pub struct LocalBackendHost {
    backend: Option<LocalBackend>,
    worker: Option<JoinHandle<()>>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    paths: SplitStorePaths,
    generation: String,
    backend_id: BackendId,
    session_drafts: std::sync::Arc<MemorySessionDrafts>,
    file_drafts: Option<GenerationDraftStore>,
    workspace: Option<minipi_api::WorkspaceKey>,
}

impl LocalBackendHost {
    /// Bring the local backend online for one workspace.
    ///
    /// `workspace` selects the scope the composed backend validates resource
    /// references against. It is `None` when no workspace is restored; the
    /// host still migrates and validates the pair so a later workspace can
    /// adopt the same identity, but it composes no service in that case.
    pub fn open(
        metadata_store: &UiMetadataStore,
        draft_store: &DraftStore,
        workspace: Option<minipi_api::WorkspaceKey>,
    ) -> Result<Self, HostError> {
        let paths = paths_for_metadata_store(metadata_store);
        let adopted = activate(&paths, metadata_store, draft_store)?;
        Self::compose(paths, adopted, workspace)
    }

    /// Adopt an already-activated split store (repeat startup). The activation
    /// manifest's identity must match, and the pair is validated before use.
    pub fn open_published(
        metadata_store: &UiMetadataStore,
        workspace: Option<minipi_api::WorkspaceKey>,
    ) -> Result<Self, HostError> {
        let paths = paths_for_metadata_store(metadata_store);
        let activation = load_activation(&paths)?.ok_or_else(|| {
            HostError::Backend("no activation manifest; call open to migrate first".to_owned())
        })?;
        let published = read_generation(&paths, &activation)?;
        let adopted = AdoptedSplit {
            generation: activation.generation.clone(),
            backend_id: activation.backend_id.clone(),
            published,
        };
        Self::compose(paths, adopted, workspace)
    }

    fn compose(
        paths: SplitStorePaths,
        adopted: AdoptedSplit,
        workspace: Option<minipi_api::WorkspaceKey>,
    ) -> Result<Self, HostError> {
        let session_drafts = std::sync::Arc::new(MemorySessionDrafts::new());
        let file_drafts = workspace.as_ref().map(|key| {
            GenerationDraftStore::new(
                paths.clone(),
                adopted.generation.clone(),
                DraftScope::new(adopted.backend_id.clone(), key.workspace.clone()),
            )
        });

        // Compose the service only when a workspace is restored. A backend
        // without a workspace still validates the pair but exposes no scoped
        // service, so no resource can be driven against the cwd.
        let Some(workspace) = workspace else {
            return Ok(Self {
                backend: None,
                worker: None,
                stop: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                paths,
                generation: adopted.generation,
                backend_id: adopted.backend_id,
                session_drafts,
                file_drafts,
                workspace: None,
            });
        };

        let project_root = adopted
            .published
            .backend_state
            .workspaces
            .get(&workspace.workspace)
            .and_then(|definition| {
                adopted
                    .published
                    .backend_state
                    .projects
                    .get(&definition.project_id)
            })
            .map(|project| project.id.as_path().to_path_buf())
            .ok_or_else(|| {
                HostError::Workspace(format!(
                    "workspace {} is not registered in the activated backend state",
                    workspace.workspace
                ))
            })?;

        let service = WorkspaceService::for_workspace(&project_root, workspace.workspace.clone())
            .map_err(|error| HostError::Workspace(error.to_string()))?;
        let files = FileServiceAdapter::new(service, workspace.clone());

        let registry = WorkspaceRegistryAdapter::open_published(
            paths.clone(),
            adopted.generation.clone(),
            adopted.backend_id.clone(),
        )
        .map_err(|error| HostError::Backend(error.detail))?;

        let service_id = allocate_service_id(adopted.backend_id.clone());
        let runtime = RuntimeService::new(
            service_id,
            crate::pi::runtime::RuntimeSupervisor::new(
                crate::pi::runtime::RuntimeSupervisor::default_pi_path(),
            ),
            default_session_root(&project_root),
        );
        let config = LocalBackendConfig {
            backend_id: adopted.backend_id.clone(),
            workspace: workspace.clone(),
            capabilities: desktop_capabilities(),
            offline_reader: std::sync::Arc::new(crate::pi::offline::read_settings),
        };
        let (backend, mut worker) = LocalBackend::new(config, runtime, files, registry);

        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_stop = std::sync::Arc::clone(&stop);
        let worker_handle = thread::Builder::new()
            .name("minipi-local-backend".to_owned())
            .spawn(move || {
                while !worker_stop.load(Ordering::Acquire) {
                    if worker.pump() == 0 {
                        // No admitted work and no lifecycle progress: park
                        // briefly so the loop does not spin. The desktop wakes
                        // it by submitting through the handle.
                        thread::sleep(Duration::from_millis(5));
                    }
                }
                // Drain anything admitted before shutdown so an accepted
                // operation is not silently dropped.
                worker.pump();
            })
            .map_err(|error| {
                HostError::Backend(format!("backend worker failed to start: {error}"))
            })?;

        Ok(Self {
            backend: Some(backend),
            worker: Some(worker_handle),
            stop,
            paths,
            generation: adopted.generation,
            backend_id: adopted.backend_id,
            session_drafts,
            file_drafts,
            workspace: Some(workspace),
        })
    }

    /// Shared backend handle for UI capabilities, if a workspace is restored.
    pub fn handle(&self) -> Option<minipi_api::BackendHandle> {
        self.backend.as_ref().map(LocalBackend::handle)
    }

    /// The backend's service identity (backend id plus this lifetime's epoch),
    /// if a workspace is restored.
    pub fn service_id(&self) -> Option<minipi_api::ServiceId> {
        self.backend.as_ref().map(LocalBackend::identity)
    }

    pub fn backend_id(&self) -> &BackendId {
        &self.backend_id
    }

    pub fn paths(&self) -> &SplitStorePaths {
        &self.paths
    }

    pub fn generation(&self) -> &str {
        &self.generation
    }

    pub fn workspace(&self) -> Option<&minipi_api::WorkspaceKey> {
        self.workspace.as_ref()
    }

    pub fn session_drafts(&self) -> std::sync::Arc<dyn SessionClientPersistence> {
        self.session_drafts.clone()
    }

    pub fn file_drafts(&self) -> Option<std::sync::Arc<dyn FilesClientPersistence>> {
        self.file_drafts.as_ref().map(|store| {
            std::sync::Arc::new(store.clone()) as std::sync::Arc<dyn FilesClientPersistence>
        })
    }

    /// Stop the worker thread and wait a bounded time for it to finish.
    ///
    /// The worker observes the stop flag and drains admitted work before
    /// exiting. Dropping the host without calling this leaves the thread
    /// joined on drop only if it is already stopping; callers that care about
    /// the exact finalization deadline must call `shutdown` explicitly.
    pub fn shutdown(&mut self, timeout: Duration) -> Result<(), HostError> {
        self.stop.store(true, Ordering::Release);
        let Some(handle) = self.worker.take() else {
            return Ok(());
        };
        let deadline = std::time::Instant::now() + timeout;
        while !handle.is_finished() && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        if handle.is_finished() {
            let _ = handle.join();
            Ok(())
        } else {
            // Report the timeout honestly; the thread observes the flag and
            // exits on its own, but the caller must not treat that as success.
            Err(HostError::Backend(
                "local backend worker did not stop within the deadline".to_owned(),
            ))
        }
    }
}

impl Drop for LocalBackendHost {
    fn drop(&mut self) {
        // Best effort: signal the worker even if shutdown was never called.
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.worker.take()
            && handle.is_finished()
        {
            let _ = handle.join();
        }
    }
}

/// Activate the reversible migration and return the validated pair.
///
/// On first run a fresh identity and generation are used. On later runs the
/// published generation is re-validated and adopted. A different already-active
/// generation is never overwritten; the original v3 document and `drafts-v1`
/// are only read, never mutated.
pub fn activate(
    paths: &SplitStorePaths,
    metadata_store: &UiMetadataStore,
    draft_store: &DraftStore,
) -> Result<AdoptedSplit, HostError> {
    match load_activation(paths)? {
        Some(existing) => {
            let published = read_generation(paths, &existing)?;
            Ok(AdoptedSplit {
                generation: existing.generation,
                backend_id: existing.backend_id,
                published,
            })
        }
        None => {
            let backend_id = allocate_backend_id();
            let generation = allocate_generation();
            let outcome = migrate(MigrationRequest {
                metadata_store,
                draft_store,
                paths: paths.clone(),
                generation: generation.clone(),
                backend_id: backend_id.clone(),
            })?;
            let published = match outcome {
                MigrationOutcome::Activated(published)
                | MigrationOutcome::AlreadyActive(published) => published,
            };
            Ok(AdoptedSplit {
                generation,
                backend_id,
                published: *published,
            })
        }
    }
}

fn default_session_root(root: &Path) -> PathBuf {
    crate::pi::history::index::default_session_root(root)
        .unwrap_or_else(|| root.join(".pi-sessions"))
}

/// The local backend's capability advertisement. Kept here so the desktop and
/// tests share one declaration.
pub fn desktop_capabilities() -> minipi_api::Capabilities {
    // The queue capacities are non-zero compile-time constants; a `min` fallback
    // keeps this total without an infallible `expect`.
    let nonzero =
        |value: usize| std::num::NonZeroUsize::new(value).unwrap_or(std::num::NonZeroUsize::MIN);
    minipi_api::Capabilities {
        sessions: true,
        settings: true,
        extensions: true,
        files: true,
        file_save: true,
        workspace_registry: true,
        request_capacity: nonzero(crate::backend::REQUEST_CAPACITY),
        subscription_capacity: nonzero(crate::backend::SUBSCRIPTION_CAPACITY),
        lifetime: minipi_api::LocalLifetimePolicy::desktop(),
    }
}

#[cfg(test)]
mod tests;
