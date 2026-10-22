//! Canonical composition shared by feature-local fixtures.
//!
//! The caller retains its original adapter spy, registry, catalog producer and
//! request completion controls. This helper constructs the real services only;
//! it does not interpret events or supply a UI execution loop.

use minipi_backend::backend::{LocalBackend, LocalBackendConfig, LocalBackendWorker};
use minipi_backend::files::{FileServiceAdapter, WorkspaceService};
use minipi_backend::sessions::service::{RuntimeAdapter, RuntimeService, WorkerSpawner};
use minipi_backend::workspaces::WorkspaceRegistryAdapter;
use std::path::PathBuf;

pub fn compose<R: RuntimeAdapter + 'static>(
    config: LocalBackendConfig,
    adapter: R,
    session_root: PathBuf,
    project: &ProjectId,
    registry: WorkspaceRegistryAdapter,
) -> (LocalBackend, LocalBackendWorker<R>) {
    compose_with_spawner(
        config,
        adapter,
        WorkerSpawner::threaded(),
        session_root,
        project,
        registry,
        None,
    )
}

/// Composition with a caller-selected job executor, so a fixture can own the
/// exact worker chronology instead of racing OS threads.
#[allow(clippy::too_many_arguments)]
pub fn compose_with_spawner<R: RuntimeAdapter + 'static>(
    config: LocalBackendConfig,
    adapter: R,
    spawner: WorkerSpawner,
    session_root: PathBuf,
    project: &ProjectId,
    registry: WorkspaceRegistryAdapter,
    initial: Option<minipi_domain::SessionSummary>,
) -> (LocalBackend, LocalBackendWorker<R>) {
    let (backend, worker, _) = compose_with_spawner_and_runtime(
        config,
        adapter,
        spawner,
        session_root,
        project,
        registry,
        initial,
    );
    (backend, worker)
}

/// Retains the actual service admission mutex for contention tests.
#[allow(clippy::too_many_arguments)]
pub fn compose_with_spawner_and_runtime<R: RuntimeAdapter + 'static>(
    config: LocalBackendConfig,
    adapter: R,
    spawner: WorkerSpawner,
    session_root: PathBuf,
    project: &ProjectId,
    registry: WorkspaceRegistryAdapter,
    initial: Option<minipi_domain::SessionSummary>,
) -> (LocalBackend, LocalBackendWorker<R>, Arc<Mutex<R>>) {
    let mut service = RuntimeService::with_runtime(
        minipi_backend::backend::allocate_service_id(config.backend_id.clone()),
        adapter,
        spawner,
        session_root,
    );
    let runtime = service.test_runtime();
    if let Some(summary) = initial {
        let id = summary.id.clone();
        service.open(config.workspace.clone(), summary);
        service
            .ensure_runtime(&id, Default::default())
            .expect("the registered no-prompt start is accepted");
    }
    let files = FileServiceAdapter::new(
        WorkspaceService::for_workspace(project.as_path(), config.workspace.workspace.clone())
            .unwrap(),
        config.workspace.clone(),
    );
    let (backend, worker) = LocalBackend::new(config, service, files, registry);
    (backend, worker, runtime)
}

// Controlled public Backend for feature tests.
//
// Execution, receipts and publication still own their real identities here:
// commands are admitted into a bounded request queue that the test completes,
// session snapshots are published through the actual [`EventHub`], and
// `RequestOutcome` queries are answered from the retained original request.
// Nothing in this module fabricates a UI-side execution owner.

use minipi_api::events::{BackendEvent, EventHub};
use minipi_api::identity::{EventCursor, ResourceKey};
use minipi_api::requests::{
    AdmittedRequest, Completion, RequestQueue, RequestReceiver, RequestSequence, RetainedOutcome,
};
use minipi_api::snapshots::{BackendSnapshot, RegistrySnapshot, SessionSnapshot};
use minipi_api::{
    Backend, BackendError, BackendHandle, Cancellation, Capabilities, Command, CommandResult,
    ErrorCode, LocalLifetimePolicy, Query, QueryResult, RequestHandle, RequestId, ServiceId,
    SnapshotSubscription, Wake, WorkspaceKey,
};
use minipi_domain::workspace::{ProjectId, WorkspaceDefinition};
use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::{Arc, Mutex};

type CommandReceiver = RequestReceiver<Command, CommandResult>;
type QueryReceiver = RequestReceiver<Query, QueryResult>;

/// One controlled Backend serving a single workspace scope.
pub struct ControlledBackend {
    service: ServiceId,
    capabilities: Capabilities,
    hub: EventHub<BackendSnapshot, BackendEvent>,
    commands: RequestQueue<Command, CommandResult>,
    command_receiver: Mutex<CommandReceiver>,
    queries: RequestQueue<Query, QueryResult>,
    query_receiver: Mutex<QueryReceiver>,
    originals: Mutex<HashMap<RequestId, Completion<CommandResult>>>,
}

impl ControlledBackend {
    /// Builds a fixture whose workspace already contains one registered project.
    pub fn for_workspace(capacity: usize, workspace: WorkspaceKey) -> Arc<Self> {
        Self::build(capacity, workspace, Self::default_capabilities(capacity))
    }

    fn default_capabilities(capacity: usize) -> Capabilities {
        let capacity = NonZeroUsize::new(capacity).expect("positive fixture capacity");
        Capabilities {
            sessions: true,
            settings: true,
            extensions: true,
            files: false,
            file_save: false,
            workspace_registry: false,
            request_capacity: capacity,
            subscription_capacity: capacity,
            lifetime: LocalLifetimePolicy::desktop(),
        }
    }

    fn build(capacity: usize, workspace: WorkspaceKey, capabilities: Capabilities) -> Arc<Self> {
        let service = ServiceId {
            backend: workspace.backend.clone(),
            epoch: 61,
        };
        let capacity = NonZeroUsize::new(capacity).expect("positive fixture capacity");
        let snapshot = BackendSnapshot {
            queue_recoveries: Vec::new(),
            cursor: EventCursor {
                service: service.clone(),
                revision: 0,
            },
            registry: RegistrySnapshot {
                projects: vec![],
                workspaces: vec![WorkspaceDefinition {
                    id: workspace.workspace.clone(),
                    project_id: ProjectId::from_persisted_path(Path::new("/workspace")).unwrap(),
                    name: "Controlled project".into(),
                    session_ids: vec![],
                }],
            },
            sessions: vec![],
        };
        let sequence = RequestSequence::new(service.clone());
        let (commands, command_receiver) =
            RequestQueue::bounded_with_sequence(sequence.clone(), capacity);
        let (queries, query_receiver) = RequestQueue::bounded_with_sequence(sequence, capacity);
        Arc::new(Self {
            hub: EventHub::new(service.clone(), snapshot),
            service,
            capabilities,
            commands,
            command_receiver: Mutex::new(command_receiver),
            queries,
            query_receiver: Mutex::new(query_receiver),
            originals: Mutex::new(HashMap::new()),
        })
    }

    pub fn service(&self) -> &ServiceId {
        &self.service
    }

    /// The exact public handle a `SessionsHandle`/`AppView` binding receives.
    pub fn handle(self: &Arc<Self>) -> BackendHandle {
        self.clone()
    }

    /// Publishes one real session projection and its matching event.
    pub fn publish_session(&self, snapshot: SessionSnapshot) {
        self.hub
            .publish(|state| {
                state.sessions.retain(|old| old.key != snapshot.key);
                state.sessions.push(snapshot.clone());
                BackendEvent::SessionChanged(Box::new(snapshot))
            })
            .expect("session publication");
    }

    /// Next admitted command whose completion has begun executing.
    #[track_caller]
    pub fn next(&self) -> AdmittedRequest<Command, CommandResult> {
        self.try_next().expect("expected an admitted command")
    }

    pub fn try_next(&self) -> Option<AdmittedRequest<Command, CommandResult>> {
        let admitted = self.command_receiver.lock().unwrap().try_recv().ok()?;
        assert!(admitted.completion.begin_execution().unwrap());
        Some(admitted)
    }

    /// Completes the next opening request with its original session identity.
    pub fn complete_open(&self) {
        let request = self.next();
        let session = match &request.payload {
            Command::OpenSession { session, .. }
            | Command::OpenSessionAt { session, .. }
            | Command::OpenSessionInitialized { session, .. } => session.clone(),
            other => panic!("expected an opening request, found {other:?}"),
        };
        request
            .completion
            .complete(Ok(CommandResult::SessionOpened(session)))
            .unwrap();
    }

    fn answer_request_outcome(&self, request: &RequestId) -> Result<QueryResult, BackendError> {
        self.service.validate_request(request)?;
        let originals = self.originals.lock().unwrap();
        let original = originals
            .get(request)
            .ok_or_else(|| BackendError::new(ErrorCode::Unsupported, "unknown original request"))?;
        let outcome = match original.handle().try_poll()? {
            minipi_api::requests::RequestPoll::Pending => {
                RetainedOutcome::Pending(original.phase()?)
            }
            minipi_api::requests::RequestPoll::Ready(result) => {
                RetainedOutcome::Command(result.map(Box::new))
            }
        };
        Ok(QueryResult::RequestOutcome(outcome))
    }
}

impl Backend for ControlledBackend {
    fn new_subagent_inspection(
        &self,
        target: minipi_domain::session::subagents::SubagentInspectionTarget,
        lines: usize,
    ) -> Result<minipi_domain::session::subagents::SubagentInspectionRequest, BackendError> {
        use minipi_domain::session::subagents::{
            SubagentInspectionRequest, SubagentInspectionTarget,
        };
        match target {
            SubagentInspectionTarget::Legacy { async_id, child_id } => {
                minipi_pi::protocol::subagents::new_inspection_request(async_id, child_id, lines)
                    .map(SubagentInspectionRequest::Legacy)
            }
            SubagentInspectionTarget::Observation(target) => {
                minipi_pi::protocol::subagents::observation::new_inspection_request(target, lines)
                    .map(SubagentInspectionRequest::Observation)
            }
        }
        .map_err(|message| BackendError::new(ErrorCode::InvalidInput, message))
    }
    fn new_subagent_steering(
        &self,
        target: minipi_domain::session::subagents::observation::ObservationTarget,
        text: String,
    ) -> Result<minipi_domain::session::subagents::observation::ObservationSteerRequest, BackendError>
    {
        minipi_pi::protocol::subagents::observation::new_steer_request(target, text)
            .map_err(|message| BackendError::new(ErrorCode::InvalidInput, message))
    }
    fn identity(&self) -> ServiceId {
        self.service.clone()
    }

    fn capabilities(&self) -> Capabilities {
        self.capabilities.clone()
    }

    fn command(&self, command: Command) -> Result<RequestHandle<CommandResult>, BackendError> {
        let (handle, completion) = self.commands.admit(command)?;
        self.originals
            .lock()
            .unwrap()
            .insert(handle.id().clone(), completion);
        Ok(handle)
    }

    fn query(&self, query: Query) -> Result<RequestHandle<QueryResult>, BackendError> {
        if let Query::RequestOutcome { ref request } = query {
            let outcome = self.answer_request_outcome(request)?;
            let handle = self.queries.submit(query)?;
            let admitted = self.query_receiver.lock().unwrap().try_recv().unwrap();
            assert!(admitted.completion.begin_execution().unwrap());
            admitted.completion.complete(Ok(outcome)).unwrap();
            return Ok(handle);
        }
        self.queries.submit(query)
    }

    fn snapshot_subscribe(
        &self,
        _resources: Vec<ResourceKey>,
        wake: Option<Wake>,
    ) -> Result<SnapshotSubscription, BackendError> {
        let bootstrap = self
            .hub
            .snapshot_subscribe(self.capabilities.subscription_capacity, wake)?;
        let mut snapshot = bootstrap.snapshot;
        snapshot.cursor = bootstrap.cursor;
        Ok(SnapshotSubscription {
            snapshot,
            subscription: bootstrap.subscription,
        })
    }

    fn cancel(&self, request: &RequestId) -> Result<Cancellation, BackendError> {
        self.service.validate_request(request)?;
        self.originals
            .lock()
            .unwrap()
            .get(request)
            .ok_or_else(|| BackendError::new(ErrorCode::Unsupported, "unknown original request"))?
            .cancel()
    }
}
