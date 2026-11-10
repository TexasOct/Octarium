//! Public Backend composition for the shared UI fixture, without UI execution.
use std::collections::VecDeque;

use octarium_api::{BackendId, CommandResult, WorkspaceKey};
use octarium_service::{LocalBackend, LocalBackendConfig, LocalBackendWorker};
use octarium_sessions::service::{RuntimeAdapter, WorkerJob, WorkerSpawner};
use octarium_store::{
    persistence::{DraftStore, UiMetadataStore},
    workspaces::WorkspaceRegistryAdapter,
};

use super::{Arc, Duration, Mutex, Path, SessionId, runtime::FakeRuntime};

pub(super) type StartPause = (
    std::sync::mpsc::SyncSender<()>,
    std::sync::mpsc::Receiver<()>,
);
pub(super) type StartDispatch = (
    std::sync::mpsc::SyncSender<WorkerJob>,
    std::sync::mpsc::Receiver<()>,
);
pub(super) struct Runtime(Arc<Mutex<FakeRuntime>>, Arc<Mutex<Option<StartPause>>>);

impl octarium_agent_protocol::QueueCustody for Runtime {
    fn reserve(&mut self, id: &SessionId, generation: u64) -> bool {
        // The shared FakeRuntime owns poll_batches independently of running;
        // its stop leaves those original frames available to poll unchanged.
        self.0.lock().unwrap().running.get(id) == Some(&generation)
    }
    fn drained(&mut self, _: &SessionId, _: u64) -> bool {
        false // This fixture supplies no physical producer join/drain proof.
    }
    fn release(&mut self, _: &SessionId, _: u64) {}
}

// Deliberate Pi transport fixture: exercise the actual optional-port encoder.
impl octarium_agent_protocol::SubagentObserver for Runtime {
    fn validate(
        &mut self,
        _: &SessionId,
        action: &octarium_agent_protocol::SubagentAction,
    ) -> Result<(), octarium_agent_protocol::AgentCommandError> {
        octarium_pi::agent::subagents::encode_action(action).map(|_| ())
    }
    fn discover(
        &mut self,
        id: &SessionId,
    ) -> Result<octarium_agent_protocol::Receipt, octarium_agent_protocol::AgentCommandError> {
        self.send(id, octarium_agent_protocol::SessionIntent::DiscoverCommands)
    }
    fn inspect(
        &mut self,
        id: &SessionId,
        request: octarium_domain::session::subagents::SubagentInspectionRequest,
    ) -> Result<octarium_agent_protocol::Receipt, octarium_agent_protocol::AgentCommandError> {
        self.child_action(
            id,
            octarium_agent_protocol::SubagentAction::Inspect(request),
        )
    }
    fn refresh(
        &mut self,
        id: &SessionId,
    ) -> Result<octarium_agent_protocol::Receipt, octarium_agent_protocol::AgentCommandError> {
        self.child_action(id, octarium_agent_protocol::SubagentAction::Refresh)
    }
    fn steer(
        &mut self,
        id: &SessionId,
        request: octarium_domain::session::subagents::observation::ObservationSteerRequest,
    ) -> Result<octarium_agent_protocol::Receipt, octarium_agent_protocol::AgentCommandError> {
        self.child_action(id, octarium_agent_protocol::SubagentAction::Steer(request))
    }
}
impl Runtime {
    fn child_action(
        &mut self,
        id: &SessionId,
        action: octarium_agent_protocol::SubagentAction,
    ) -> Result<octarium_agent_protocol::Receipt, octarium_agent_protocol::AgentCommandError> {
        self.0
            .lock()
            .unwrap()
            .send_command(id, octarium_pi::agent::subagents::encode_action(&action)?)
            .map(octarium_agent_protocol::Receipt)
            .map_err(Into::into)
    }
}
impl RuntimeAdapter for Runtime {
    fn subagents(&mut self) -> Option<&mut dyn octarium_agent_protocol::SubagentObserver> {
        Some(self)
    }

    fn queue_custody(&mut self) -> Option<&mut dyn octarium_agent_protocol::QueueCustody> {
        Some(self)
    }
    fn set_event_ready_wake(&mut self, wake: Option<octarium_agent_protocol::AgentWake>) {
        self.0.lock().unwrap().set_event_ready_wake(wake);
    }

    fn status(&self, id: &SessionId) -> octarium_agent_protocol::AgentStatus {
        self.0.lock().unwrap().status(id).into()
    }

    fn start(
        &mut self,
        request: octarium_agent_protocol::AgentLaunchRequest,
    ) -> Result<octarium_agent_protocol::AgentStartResult, octarium_agent_protocol::AgentStartError>
    {
        let native = octarium_agent_protocol::NativeSessionIdentity::new(
            request.session.clone(),
            request.resume.clone().unwrap_or_else(|| {
                octarium_agent_protocol::NativeSessionRef::file(
                    request
                        .storage_root
                        .as_ref()
                        .expect("fixture storage authority")
                        .join(format!("{}.jsonl", request.session.0)),
                )
            }),
        );
        let id = request.session;
        let workspace = request.workspace.as_path();
        let root = request
            .storage_root
            .as_deref()
            .expect("fixture storage authority");
        let source = request
            .resume
            .as_ref()
            .and_then(octarium_agent_protocol::NativeSessionRef::as_file);
        let selection = &request.selection;
        if let Some((entered, release)) = self.1.lock().unwrap().take() {
            // Receiver disposal is normal cancellation during assertion unwind.
            let _ = entered.send(());
            assert!(
                !matches!(
                    release.recv_timeout(Duration::from_secs(5)),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                ),
                "held start released within deadline"
            );
        }
        self.0
            .lock()
            .unwrap()
            .start_selected(id, workspace, root, source, selection)
            .map(|generation| octarium_agent_protocol::AgentStartResult::new(generation, native))
            .map_err(
                |error| octarium_agent_protocol::AgentStartError::Transport {
                    detail: error.to_string(),
                    phase: "unknown",
                    reason: "unknown",
                },
            )
    }

    fn send(
        &mut self,
        id: &SessionId,
        command: octarium_agent_protocol::SessionIntent,
    ) -> Result<octarium_agent_protocol::Receipt, octarium_agent_protocol::AgentCommandError> {
        self.0
            .lock()
            .unwrap()
            .send_command(id, octarium_pi::agent::commands::encode_intent(command)?)
            .map_err(Into::into)
            .map(octarium_agent_protocol::Receipt)
    }

    fn extension_response_typed(
        &mut self,
        id: &SessionId,
        response: octarium_agent_protocol::ExtensionReply,
    ) -> Result<(), octarium_agent_protocol::AgentCommandError> {
        let response: crate::pi::protocol::ExtensionUiResponse = response.into();
        let mut runtime = self.0.lock().unwrap();
        if let Some(error) = runtime.send_error.clone() {
            return Err(error.into());
        }
        let mut payload = serde_json::to_value(&response).expect("typed extension serialization");
        let object = payload
            .as_object_mut()
            .expect("flat typed extension response");
        object.remove("type");
        object.remove("id");
        runtime
            .extension_calls
            .push((id.clone(), response.id, payload));
        Ok(())
    }

    fn stop(
        &mut self,
        id: &SessionId,
        timeout: Duration,
    ) -> octarium_agent_protocol::AgentStopOutcome {
        self.0.lock().unwrap().stop(id, timeout).into()
    }

    fn poll(&mut self) -> Vec<octarium_agent_protocol::AgentEnvelope> {
        let mut runtime = self.0.lock().unwrap();
        runtime
            .poll()
            .into_iter()
            .map(|event| {
                let accepted = match &event.kind {
                    octarium_pi::process::RuntimeEventKind::Record(
                        octarium_pi::protocol::DecodedRecord::Response(response),
                    ) => runtime
                        .commands
                        .iter()
                        .find(|command| command["id"].as_str() == response.id.as_deref())
                        .and_then(|command| command["type"].as_str()),
                    _ => None,
                };
                octarium_pi::agent::runtime::normalize_event(event, accepted)
            })
            .collect()
    }
}

/// Workers are shared between the fixture owner and the test drive surface so a
/// single bounded step can be applied without moving ownership.
pub(super) trait WorkerCell {
    fn borrow_mut(&self) -> std::sync::MutexGuard<'_, LocalBackendWorker<Runtime>>;
}

impl WorkerCell for Arc<Mutex<LocalBackendWorker<Runtime>>> {
    fn borrow_mut(&self) -> std::sync::MutexGuard<'_, LocalBackendWorker<Runtime>> {
        self.lock().expect("fixture worker")
    }
}

pub(crate) struct FixtureOwner {
    pub(super) start_pause: Arc<Mutex<Option<StartPause>>>,
    pub(super) start_dispatch: Arc<Mutex<Option<StartDispatch>>>,
    pub(super) backend: LocalBackend,
    pub(super) worker: Arc<Mutex<LocalBackendWorker<Runtime>>>,
    /// Exact queued-work chronology for tests that assert bounded steps.
    pub(super) jobs: Arc<Mutex<VecDeque<WorkerJob>>>,
    pub(super) workspace: WorkspaceKey,
    pub(super) runtime: Arc<Mutex<FakeRuntime>>,
    pub(super) runtime_admission: Arc<Mutex<Runtime>>,
}

impl FixtureOwner {
    pub(super) fn new(root: &Path) -> Self {
        Self::build(root, None)
    }

    pub(super) fn with_start(root: &Path, summary: crate::domain::SessionSummary) -> Self {
        Self::build(root, Some(summary))
    }

    /// Fixture whose offline catalog comes from the caller, so a test can
    /// express delayed, per-open and virtual-model discovery without a control
    /// surface on the controller.
    pub(super) fn with_lifetime(root: &Path, lifetime: octarium_api::LocalLifetimePolicy) -> Self {
        Self::build_with(root, None, None, lifetime)
    }

    pub(super) fn with_reader(
        root: &Path,
        reader: octarium_agent_protocol::ModelCatalogReader,
    ) -> Self {
        Self::build_with(
            root,
            None,
            Some(reader),
            octarium_api::LocalLifetimePolicy::desktop(),
        )
    }

    fn build(root: &Path, initial: Option<crate::domain::SessionSummary>) -> Self {
        Self::build_catalog(root, initial, None)
    }

    pub(super) fn with_start_catalog(
        root: &Path,
        summary: crate::domain::SessionSummary,
        catalog: serde_json::Value,
    ) -> Self {
        Self::build_catalog(root, Some(summary), Some(catalog))
    }

    fn build_catalog(
        root: &Path,
        initial: Option<crate::domain::SessionSummary>,
        catalog: Option<serde_json::Value>,
    ) -> Self {
        let default_reader: octarium_agent_protocol::ModelCatalogReader = Arc::new(move |_| {
            if let Some(catalog) = &catalog {
                return serde_json::from_value(catalog.clone()).map_err(|error| error.to_string());
            }
            serde_json::from_value(serde_json::json!({
                "models":[{"provider":"p","id":"a","name":"A","reasoning":false}],
                "capabilities":[{"model":{"provider":"p","modelId":"a"},"levels":["off"],"defaultThinking":"off","continuationThinking":"off","isVirtual":false}],
                "default":{"model":{"provider":"p","modelId":"a"},"thinking":"off"}
            })).map_err(|error| error.to_string())
        });
        Self::build_with(
            root,
            initial,
            Some(default_reader),
            octarium_api::LocalLifetimePolicy::desktop(),
        )
    }

    /// Same controlled composition with an explicit offline reader and
    /// lifetime policy, so idle grace is testable without wall-clock waits.
    pub(super) fn build_with(
        root: &Path,
        initial: Option<crate::domain::SessionSummary>,
        offline_reader: Option<octarium_agent_protocol::ModelCatalogReader>,
        lifetime: octarium_api::LocalLifetimePolicy,
    ) -> Self {
        Self::build_with_session_root(root, root, initial, offline_reader, lifetime)
    }

    /// Separate isolated persistence from the actual startup directory, so an
    /// unusable directory exercises the service's create_dir_all failure.
    pub(super) fn with_session_root(root: &Path, session_root: &Path) -> Self {
        Self::build_with_session_root(
            root,
            session_root,
            None,
            None,
            octarium_api::LocalLifetimePolicy::desktop(),
        )
    }

    fn build_with_session_root(
        root: &Path,
        session_root: &Path,
        initial: Option<crate::domain::SessionSummary>,
        offline_reader: Option<octarium_agent_protocol::ModelCatalogReader>,
        lifetime: octarium_api::LocalLifetimePolicy,
    ) -> Self {
        use crate::domain::workspace::{WorkspaceDefinition, WorkspaceId};
        let metadata = UiMetadataStore::new(root.join("metadata.json"));
        let drafts = DraftStore::for_metadata_path(metadata.path());
        let backend_id = BackendId::parse("controller-fixture").unwrap();
        let registry = WorkspaceRegistryAdapter::migrate_and_open(
            &metadata,
            &drafts,
            "controller",
            backend_id.clone(),
        )
        .unwrap();
        let CommandResult::ProjectRegistered(project) = registry
            .register_project(root.to_path_buf(), "Controller".into(), None)
            .unwrap()
        else {
            panic!("actual fixture project registration")
        };
        let workspace = WorkspaceKey {
            backend: backend_id.clone(),
            workspace: WorkspaceId::parse("controller-workspace").unwrap(),
        };
        registry
            .register_workspace(WorkspaceDefinition {
                id: workspace.workspace.clone(),
                project_id: project.id.clone(),
                name: "Controller".into(),
                session_ids: vec![],
            })
            .unwrap();
        let runtime = Arc::new(Mutex::new(FakeRuntime::default()));
        let config = LocalBackendConfig {
            backend_id,
            workspace: workspace.clone(),
            capabilities: octarium_api::Capabilities {
                sessions: true,
                settings: true,
                extensions: true,
                files: true,
                file_save: true,
                workspace_registry: true,
                request_capacity: std::num::NonZeroUsize::new(256).unwrap(),
                subscription_capacity: std::num::NonZeroUsize::new(256).unwrap(),
                lifetime,
            },
            offline_reader: offline_reader.unwrap_or_else(|| {
                Arc::new(|_| {
                    serde_json::from_value(serde_json::json!({
                        "models":[{"provider":"p","id":"a","name":"A","reasoning":false}],
                        "capabilities":[{"model":{"provider":"p","modelId":"a"},"levels":["off"],"defaultThinking":"off","continuationThinking":"off","isVirtual":false}],
                        "default":{"model":{"provider":"p","modelId":"a"},"thinking":"off"}
                    }))
                    .map_err(|error| error.to_string())
                })
            }),
        };
        // The fixture owns the worker executor so tests can advance exactly one
        // queued job at a time instead of racing spawned threads.
        let jobs = Arc::new(Mutex::new(VecDeque::new()));
        let start_pause = Arc::new(Mutex::new(None));
        let start_dispatch: Arc<Mutex<Option<StartDispatch>>> = Arc::new(Mutex::new(None));
        let (backend, worker, runtime_admission) =
            crate::test_support::backend::compose_with_spawner_and_runtime(
                config,
                Runtime(runtime.clone(), start_pause.clone()),
                {
                    let queued = jobs.clone();
                    let dispatch = start_dispatch.clone();
                    WorkerSpawner::new(move |job| {
                        queued.lock().expect("worker job queue").push_back(job);
                        if let Some((run, entered)) = dispatch.lock().unwrap().take() {
                            let job = queued
                                .lock()
                                .unwrap()
                                .pop_front()
                                .expect("original queued start job");
                            assert!(
                                queued.lock().unwrap().is_empty(),
                                "exactly one original queued job"
                            );
                            run.send(job).expect("scoped start worker alive");
                            entered
                                .recv_timeout(Duration::from_secs(2))
                                .expect("canonical outer lock acquired before handoff");
                        }
                    })
                },
                session_root.to_path_buf(),
                &project.id,
                registry,
                octarium_pi::test_support::registration(),
                initial,
            );
        Self {
            start_pause,
            start_dispatch,
            backend,
            worker: Arc::new(Mutex::new(worker)),
            jobs,
            workspace,
            runtime,
            runtime_admission,
        }
    }
}
