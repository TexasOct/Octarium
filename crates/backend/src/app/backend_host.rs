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
//! - the host owns the backend identity, the split store paths, the activation manifest and the
//!   composed [`LocalBackend`] plus its worker thread;
//! - the legacy `ui-metadata.json` and `drafts-v1` are read-only migration inputs and stay on disk
//!   as the rollback snapshot;
//! - session execution authority stays with the existing UI controller until B2-L3, so this host
//!   never drives sessions. It exposes the backend handle and the validated split documents for the
//!   desktop to adopt.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use minipi_api::{Backend as _, BackendId};

use crate::{
    backend::{LocalBackend, LocalBackendConfig, try_allocate_service_id},
    files::{FileServiceAdapter, WorkspaceService},
    persistence::{
        DraftScope, DraftStore, FilesClientPersistence, GenerationDraftStore, MemorySessionDrafts,
        MigrationError, MigrationOutcome, MigrationRequest, PublishedGeneration,
        SessionClientPersistence, SplitStorePaths, UiMetadataStore, load_activation, migrate,
        paths_for_metadata_store, read_generation,
    },
    sessions::service::RuntimeService,
    workspaces::WorkspaceRegistryAdapter,
};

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

/// Wall-clock source for host deadlines. Tests can install a manual clock so
/// rebind and shutdown deadlines are driven explicitly instead of racing the
/// real scheduler. Every clone shares the same cell, so a candidate and its
/// parent observe the same time.
#[derive(Clone, Default)]
pub(crate) struct HostClock(std::sync::Arc<std::sync::Mutex<HostClockState>>);

#[derive(Default)]
struct HostClockState {
    manual: Option<std::time::Instant>,
}

impl HostClock {
    fn now(&self) -> std::time::Instant {
        self.0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .manual
            .unwrap_or_else(std::time::Instant::now)
    }

    fn is_manual(&self) -> bool {
        self.0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .manual
            .is_some()
    }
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
    session_root_override: Option<PathBuf>,
    runtime_dependencies: RuntimeDependencies,
    shared_registry: Option<WorkspaceRegistryAdapter>,
    owner: u64,
    revision: u64,
    next_transition: u64,
    transition: Option<binding::TransitionState>,
    candidate_cleanup: Option<Box<LocalBackendHost>>,
    predecessor: Option<(HostTransition, HostRebindPoll)>,
    retirement_deadline: Option<std::time::Instant>,
    retirement_error: Option<String>,
    closed: bool,
    finished_at: std::sync::Arc<std::sync::Mutex<Option<std::time::Instant>>>,
    clock: HostClock,
    #[cfg(test)]
    factory: Option<binding::TestFactory>,
    #[cfg(test)]
    validation_hook: Option<binding::ValidationHook>,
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
        runtime_dependencies: RuntimeDependencies,
    ) -> Result<Self, HostError> {
        let paths = paths_for_metadata_store(metadata_store);
        let adopted = activate(&paths, metadata_store, draft_store)?;
        Self::compose(paths, adopted, workspace, runtime_dependencies)
    }

    /// Open using the captured process policy for the exact session directory.
    pub fn open_with_session_root_override(
        metadata_store: &UiMetadataStore,
        draft_store: &DraftStore,
        workspace: Option<minipi_api::WorkspaceKey>,
        session_root_override: Option<PathBuf>,
        runtime_dependencies: RuntimeDependencies,
    ) -> Result<Self, HostError> {
        let paths = paths_for_metadata_store(metadata_store);
        let adopted = activate(&paths, metadata_store, draft_store)?;
        Self::compose_configured(
            paths,
            adopted,
            workspace,
            session_root_override,
            runtime_dependencies,
        )
    }

    /// Open with captured adapter and offline-reader policy.
    pub fn open_with_runtime_dependencies(
        metadata_store: &UiMetadataStore,
        draft_store: &DraftStore,
        workspace: Option<minipi_api::WorkspaceKey>,
        session_root_override: Option<PathBuf>,
        runtime_dependencies: RuntimeDependencies,
    ) -> Result<Self, HostError> {
        let paths = paths_for_metadata_store(metadata_store);
        let adopted = activate(&paths, metadata_store, draft_store)?;
        Self::compose_configured(
            paths,
            adopted,
            workspace,
            session_root_override,
            runtime_dependencies,
        )
    }

    /// Adopt an already-activated split store (repeat startup). The activation
    /// manifest's identity must match, and the pair is validated before use.
    pub fn open_published(
        metadata_store: &UiMetadataStore,
        workspace: Option<minipi_api::WorkspaceKey>,
        runtime_dependencies: RuntimeDependencies,
    ) -> Result<Self, HostError> {
        Self::open_published_with_session_root_override(
            metadata_store,
            workspace,
            None,
            runtime_dependencies,
        )
    }

    /// Reopen the published pair with the same captured directory policy.
    pub fn open_published_with_session_root_override(
        metadata_store: &UiMetadataStore,
        workspace: Option<minipi_api::WorkspaceKey>,
        session_root_override: Option<PathBuf>,
        runtime_dependencies: RuntimeDependencies,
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
        Self::compose_configured(
            paths,
            adopted,
            workspace,
            session_root_override,
            runtime_dependencies,
        )
    }

    fn compose(
        paths: SplitStorePaths,
        adopted: AdoptedSplit,
        workspace: Option<minipi_api::WorkspaceKey>,
        runtime_dependencies: RuntimeDependencies,
    ) -> Result<Self, HostError> {
        Self::compose_configured(paths, adopted, workspace, None, runtime_dependencies)
    }

    fn compose_configured(
        paths: SplitStorePaths,
        adopted: AdoptedSplit,
        workspace: Option<minipi_api::WorkspaceKey>,
        session_root_override: Option<PathBuf>,
        runtime_dependencies: RuntimeDependencies,
    ) -> Result<Self, HostError> {
        Self::compose_configured_shared(
            paths,
            adopted,
            workspace,
            session_root_override,
            runtime_dependencies,
            None,
        )
    }

    pub(super) fn compose_configured_shared(
        paths: SplitStorePaths,
        adopted: AdoptedSplit,
        workspace: Option<minipi_api::WorkspaceKey>,
        session_root_override: Option<PathBuf>,
        runtime_dependencies: RuntimeDependencies,
        registry: Option<WorkspaceRegistryAdapter>,
    ) -> Result<Self, HostError> {
        let registry = match (runtime_dependencies.agent_directory(), registry) {
            (Some(_), None) => Some(
                WorkspaceRegistryAdapter::open_published(
                    paths.clone(),
                    adopted.generation.clone(),
                    adopted.backend_id.clone(),
                )
                .map_err(|error| HostError::Backend(error.to_string()))?,
            ),
            (_, registry) => registry,
        };
        let runtime_dependencies = match (&registry, &workspace) {
            (Some(registry), Some(workspace)) => runtime_dependencies.scope_agents(
                registry.clone(),
                workspace.clone(),
                session_root_override.clone(),
            ),
            _ => runtime_dependencies,
        };
        let runtime_root_override = session_root_override.clone();
        let runtime_policy = runtime_dependencies.clone();
        let mut host = Self::compose_with_registry(
            paths,
            adopted,
            workspace,
            |service_id, root| {
                let runtime = RuntimeService::with_catalog_runtime(
                    service_id.clone(),
                    runtime_policy.scoped_runtime(service_id),
                    crate::sessions::WorkerSpawner::threaded(),
                    match runtime_root_override {
                        Some(root) => root,
                        None => runtime_policy
                            .storage_root(root)
                            .map_err(|error| HostError::Backend(error.to_string()))?,
                    },
                    runtime_policy.catalog(),
                );
                let runtime = runtime
                    .with_logger(runtime_policy.logger().cloned())
                    .with_agent_profile(runtime_policy.profile())
                    .with_agent_directory(runtime_policy.agent_directory().map(|directory| {
                        Arc::new(directory)
                            as Arc<dyn minipi_sessions::agents::SessionAgentDirectory>
                    }));
                let runtime =
                    runtime.with_history_preview_policy(runtime_policy.history_preview_policy());
                let runtime = match runtime_policy.opening_executor() {
                    Some(executor) => runtime.with_opening_executor(executor),
                    None => runtime,
                };
                Ok(match runtime_policy.discovery_executor() {
                    Some(executor) => runtime.with_discovery_executor(executor),
                    None => runtime,
                })
            },
            runtime_dependencies.offline_reader(),
            registry,
            runtime_dependencies.clone(),
        )?;
        host.session_root_override = session_root_override;
        host.runtime_dependencies = runtime_dependencies;
        Ok(host)
    }

    #[cfg(test)]
    fn compose_with<A: crate::sessions::service::RuntimeAdapter + 'static>(
        paths: SplitStorePaths,
        adopted: AdoptedSplit,
        workspace: Option<minipi_api::WorkspaceKey>,
        runtime: impl FnOnce(minipi_api::ServiceId, &Path) -> RuntimeService<A>,
        offline_reader: minipi_agent_protocol::ModelCatalogReader,
    ) -> Result<Self, HostError> {
        Self::compose_with_registry(
            paths,
            adopted,
            workspace,
            |service, root| Ok(runtime(service, root)),
            offline_reader,
            None,
            RuntimeDependencies::default(),
        )
    }

    fn compose_with_registry<A: crate::sessions::service::RuntimeAdapter + 'static>(
        paths: SplitStorePaths,
        adopted: AdoptedSplit,
        workspace: Option<minipi_api::WorkspaceKey>,
        runtime: impl FnOnce(minipi_api::ServiceId, &Path) -> Result<RuntimeService<A>, HostError>,
        offline_reader: minipi_agent_protocol::ModelCatalogReader,
        registry: Option<WorkspaceRegistryAdapter>,
        runtime_dependencies: RuntimeDependencies,
    ) -> Result<Self, HostError> {
        if registry.as_ref().is_some_and(|registry| {
            !registry.matches_address(&paths, &adopted.generation, &adopted.backend_id)
        }) {
            return Err(HostError::Backend("shared registry address changed".into()));
        }
        let shared_registry = registry.clone();
        let owner = binding::allocate_owner()?;
        if workspace
            .as_ref()
            .is_some_and(|key| key.backend != adopted.backend_id)
        {
            return Err(HostError::Workspace(
                "workspace belongs to another backend".into(),
            ));
        }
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
                session_root_override: None,
                runtime_dependencies,
                shared_registry,
                owner,
                revision: 1,
                next_transition: 0,
                transition: None,
                candidate_cleanup: None,
                predecessor: None,
                retirement_deadline: None,
                retirement_error: None,
                closed: false,
                finished_at: std::sync::Arc::new(std::sync::Mutex::new(None)),
                clock: HostClock::default(),
                #[cfg(test)]
                factory: None,
                #[cfg(test)]
                validation_hook: None,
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

        let registry = match registry {
            Some(registry) => registry,
            None => WorkspaceRegistryAdapter::open_published(
                paths.clone(),
                adopted.generation.clone(),
                adopted.backend_id.clone(),
            )
            .map_err(|error| HostError::Backend(error.detail))?,
        };

        let snapshot = registry.snapshot();
        let projects: std::collections::HashMap<_, _> = snapshot
            .projects
            .into_iter()
            .map(|project| (project.id.clone(), project))
            .collect();
        let workspaces: std::collections::HashMap<_, _> = snapshot
            .workspaces
            .into_iter()
            .map(|workspace| (workspace.id.clone(), workspace))
            .collect();
        if projects != adopted.published.backend_state.projects
            || workspaces != adopted.published.backend_state.workspaces
        {
            return Err(HostError::Backend(
                "registry changed during host composition".into(),
            ));
        }

        let service_id = try_allocate_service_id(adopted.backend_id.clone())
            .map_err(|error| HostError::Backend(error.to_string()))?;
        let runtime = runtime(service_id, &project_root)?;
        let config = LocalBackendConfig {
            backend_id: adopted.backend_id.clone(),
            workspace: workspace.clone(),
            capabilities: desktop_capabilities(),
            offline_reader,
        };
        let (backend, mut worker) = LocalBackend::new(config, runtime, files, registry);
        if shared_registry.is_some() {
            worker.retain_until_explicit_close();
        }

        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_stop = std::sync::Arc::clone(&stop);
        let finished_at = std::sync::Arc::new(std::sync::Mutex::new(None));
        let worker_finished_at = std::sync::Arc::clone(&finished_at);
        let worker_handle = thread::Builder::new()
            .name("minipi-local-backend".to_owned())
            .spawn(move || {
                loop {
                    if worker_stop.load(Ordering::Acquire) {
                        worker.begin_retirement();
                    }
                    if worker.pump() == 0 {
                        // No admitted work and no lifecycle progress: park
                        // briefly so the loop does not spin. The desktop wakes
                        // it by submitting through the handle.
                        thread::sleep(Duration::from_millis(5));
                    }
                    if worker_stop.load(Ordering::Acquire) {
                        match worker.finish_retirement() {
                            Ok(true) => break,
                            Ok(false) => {}
                            Err(error) if error.code == minipi_api::ErrorCode::Busy => {}
                            Err(error) => panic!("backend retirement failed: {error}"),
                        }
                    }
                }
                drop(worker);
                *worker_finished_at.lock().expect("worker completion clock") =
                    Some(std::time::Instant::now());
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
            session_root_override: None,
            runtime_dependencies,
            shared_registry,
            owner,
            revision: 1,
            next_transition: 0,
            transition: None,
            candidate_cleanup: None,
            predecessor: None,
            retirement_deadline: None,
            retirement_error: None,
            closed: false,
            finished_at,
            clock: HostClock::default(),
            #[cfg(test)]
            factory: None,
            #[cfg(test)]
            validation_hook: None,
        })
    }

    /// Freeze host deadlines at the current instant. Candidates inherit the
    /// same cell, so advancing the parent advances them too.
    #[cfg(test)]
    pub(crate) fn install_manual_clock(&mut self) {
        let now = std::time::Instant::now();
        self.clock
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .manual = Some(now);
    }

    #[cfg(test)]
    pub(crate) fn advance_clock(&mut self, by: std::time::Duration) {
        let mut state = self
            .clock
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(now) = &mut state.manual {
            *now += by;
        }
    }

    #[cfg(test)]
    pub(crate) fn clock_now(&self) -> std::time::Instant {
        self.clock.now()
    }

    /// Shared backend handle for UI capabilities, if a workspace is restored.
    pub fn handle(&self) -> Option<minipi_api::BackendHandle> {
        self.backend.as_ref().map(LocalBackend::handle)
    }

    pub fn terminal_agent_admission(&self) -> Option<crate::backend::TerminalAgentAdmission> {
        self.backend
            .as_ref()
            .map(LocalBackend::terminal_agent_admission)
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
        if !self.closed {
            self.closed = true;
            if let Some(revision) = self.revision.checked_add(1) {
                self.revision = revision;
            }
            // Closed admission invalidates every binding even when the
            // revision has no successor. Cleanup still uses the real worker;
            // exhaustion never issues a wrapped or replacement binding.
        }
        let deadline = *self
            .retirement_deadline
            .get_or_insert_with(|| self.clock.now() + timeout);
        let outgoing_retirement = self.start_retirement(deadline);
        let mut cleanup_polls = 0;
        loop {
            match self.poll_candidate_cleanup() {
                Ok(true) => break,
                Err(error) => {
                    self.retirement_error.get_or_insert(error.to_string());
                    break;
                }
                Ok(false) if self.clock.now() >= deadline => {
                    self.retirement_error.get_or_insert(
                        "candidate cleanup did not retire within the shutdown deadline".into(),
                    );
                    break;
                }
                Ok(false) => {
                    cleanup_polls += 1;
                    if cleanup_polls >= 20_000 {
                        self.retirement_error.get_or_insert(
                            "candidate cleanup did not retire within the shutdown budget".into(),
                        );
                        break;
                    }
                    thread::sleep(Duration::from_millis(2));
                }
            }
        }
        outgoing_retirement?;
        if let Some(mut transition) = self.transition.take() {
            if let Err(error) = transition.join_validation(deadline) {
                self.retirement_error.get_or_insert(error.to_string());
            }
            if let Some(candidate) = transition.candidate.as_mut() {
                let result =
                    candidate.shutdown(deadline.saturating_duration_since(self.clock.now()));
                if let Err(error) = result {
                    self.retirement_error.get_or_insert(error.to_string());
                }
            }
            self.transition = Some(transition);
        }
        let mut retirement_polls = 0;
        while !self.poll_retirement()? {
            retirement_polls += 1;
            if retirement_polls >= 20_000 {
                return Err(HostError::Backend(
                    "local backend worker did not stop within the shutdown budget".into(),
                ));
            }
            self.start_retirement(deadline)?;
            thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    }

    fn start_retirement(&mut self, deadline: std::time::Instant) -> Result<(), HostError> {
        self.retirement_deadline.get_or_insert(deadline);
        if let Some(backend) = &self.backend {
            match backend.begin_retirement() {
                Ok(()) => {}
                Err(error) if error.code == minipi_api::ErrorCode::Busy => return Ok(()),
                Err(error) => return Err(HostError::Backend(error.to_string())),
            }
        }
        self.stop.store(true, Ordering::Release);
        Ok(())
    }

    fn poll_retirement(&mut self) -> Result<bool, HostError> {
        if self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            let completion = match self.finished_at.try_lock() {
                Ok(value) => *value,
                Err(std::sync::TryLockError::WouldBlock) => return Ok(false),
                Err(_) => {
                    self.retirement_error
                        .get_or_insert("worker completion clock poisoned".into());
                    None
                }
            };
            if self.worker.take().expect("finished worker").join().is_err() {
                self.retirement_error
                    .get_or_insert("local backend worker panicked".into());
            }
            if !self.clock.is_manual()
                && completion.is_some_and(|finished| {
                    self.retirement_deadline
                        .is_some_and(|deadline| finished > deadline)
                })
            {
                self.retirement_error.get_or_insert(
                    "local backend worker completed after the retirement deadline".into(),
                );
            }
        } else if self.worker.is_some()
            && self
                .retirement_deadline
                .is_some_and(|deadline| self.clock.now() >= deadline)
        {
            self.retirement_error
                .get_or_insert("local backend worker did not stop within the deadline".into());
        }
        if let Some(error) = &self.retirement_error {
            return Err(HostError::Backend(error.clone()));
        }
        Ok(self.worker.is_none())
    }
}

impl Drop for LocalBackendHost {
    fn drop(&mut self) {
        // Best effort: signal the worker even if shutdown was never called.
        self.stop.store(true, Ordering::Release);
        if let Some(backend) = &self.backend {
            let _ = backend.begin_retirement();
        }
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
    activate_with_logger(paths, metadata_store, draft_store, None)
}
pub fn activate_with_logger(
    paths: &SplitStorePaths,
    metadata_store: &UiMetadataStore,
    draft_store: &DraftStore,
    logger: Option<&minipi_logging::Logger>,
) -> Result<AdoptedSplit, HostError> {
    let mut mode = "adopted";
    let result = (|| match load_activation(paths)? {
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
                MigrationOutcome::Activated(published) => {
                    mode = "migrated";
                    published
                }
                MigrationOutcome::AlreadyActive(published) => {
                    mode = "already_active";
                    published
                }
            };
            Ok(AdoptedSplit {
                generation,
                backend_id,
                published: *published,
            })
        }
    })();
    if let Some(logger) = logger {
        logger.emit(
            if result.is_ok() {
                &crate::instrumentation::ACTIVATION_COMPLETED
            } else {
                &crate::instrumentation::ACTIVATION_FAILED
            },
            &minipi_logging::LogScope::capture()
                .map(|scope| scope.context().clone())
                .unwrap_or_default(),
            |f| {
                f.label("mode", mode);
                f.label(
                    "reason",
                    result
                        .as_ref()
                        .err()
                        .map(activation_reason)
                        .unwrap_or("none"),
                );
            },
        );
    }
    result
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

mod binding;
pub use binding::{HostBinding, HostRebindPhase, HostRebindPoll, HostTransition};

mod runtime_dependencies;
pub use runtime_dependencies::RuntimeDependencies;

mod owner;
pub use owner::{
    LocalBackendOwner, OwnerAdmissionToken, OwnerShutdownPoll, WorkspaceAcquirePoll,
    WorkspaceAcquireToken,
};

mod execution;

fn activation_reason(error: &HostError) -> &'static str {
    match error {
        HostError::NotActivated => "not_activated",
        HostError::Backend(_) => "backend",
        HostError::Workspace(_) => "workspace",
        HostError::Migration(error) => match error {
            MigrationError::InvalidGeneration => "invalid_generation",
            MigrationError::AlreadyActivated(_) => "already_active",
            MigrationError::SourceUnreadable(_) => "read_failed",
            MigrationError::Encoding(_) => "encoding",
            MigrationError::BackendValidation(_) | MigrationError::ClientValidation(_) => {
                "validation"
            }
            MigrationError::Draft(_) => "draft",
            MigrationError::Io(_) => "io",
        },
    }
}
