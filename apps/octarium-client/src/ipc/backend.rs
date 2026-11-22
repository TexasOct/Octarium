//! The production `Backend` that speaks to a daemon over an injected connection.
//!
//! The adapter never stores or executes locally: commands and queries are
//! encoded into the wire catalog, sent as correlated operations and answered
//! from the daemon's result. Features the daemon cannot serve yet return an
//! explicit `Unsupported` error rather than a fabricated success.
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

use octarium_api::{
    Backend, BackendError, BackendHandle, BackendSnapshot, Cancellation, Capabilities, Command,
    CommandResult, ErrorCode, Query, QueryResult, RequestHandle, ServiceId, SnapshotSubscription,
    Wake, WorkspaceKey,
    events::{BackendEvent, EventWakes, SubscriptionSource},
    identity::{EventCursor, ResourceKey},
    requests::{RequestQueue, RequestReceiver, RequestSequence},
    snapshots::SessionSnapshot,
    terminal_agents::TerminalAgentSnapshot,
};
use octarium_domain::{
    session::{
        permission::{PermissionConsumer, PermissionConsumerGuard},
        subagents::{
            SubagentInspectionRequest, SubagentInspectionTarget,
            observation::{ObservationInspectRequest, ObservationSteerRequest, ObservationTarget},
        },
    },
    workspace::{ProjectId, WorkspaceId},
};
use octarium_sync::PoisonExt;
use octarium_wire::{
    WIRE_SCHEMA_VERSION,
    catalog::{
        OPERATION_COMMAND, OPERATION_QUERY, WireBootstrap, WireCommand, WireCommandRequest,
        WireCommandResult, WireQuery, WireQueryRequest, WireQueryResult,
    },
    ids::WireWorkspaceKey,
    lifecycle::{
        OPERATION_REQUEST_CANCEL, WireCancelReply, WireCancellation, WireRequestCancelRequest,
        WireSubscribeResult, WireSubscriptionEventBody, WireSubscriptionResource,
    },
};

use super::{
    connect::BusinessConnector,
    remote::{
        Invalidation, InvalidationReason, RemoteClient, RemoteError, RemoteSubscription,
        SubscriptionFrame,
    },
};

mod commands;
mod history;
pub use history::{HistoryDemand, HistoryLoad, HistoryStatus};
mod permissions;
mod queries;
mod recovery;

/// A connection-scoped handle to one workspace served by a daemon.
pub struct RemoteWorkspace {
    client: Arc<RemoteClient>,
    key: WorkspaceKey,
    backend: Arc<RemoteBackend>,
    root: PathBuf,
    connector: Arc<dyn BusinessConnector>,
    retired: bool,
}

impl RemoteWorkspace {
    pub(crate) fn archive_client(&self) -> &RemoteClient {
        &self.client
    }

    /// Daemon identity captured by this lane, distinct from the workspace epoch.
    pub fn daemon_service_id(&self) -> Result<ServiceId, RemoteError> {
        self.bootstrap()
            .service
            .to_api()
            .map_err(|error| RemoteError::Closed(error.to_string()))
    }

    /// Subscribe on the original workspace lane without opening the session.
    pub fn observe_session_detail(
        &self,
        key: octarium_api::SessionKey,
        timeline_limit: std::num::NonZeroU64,
    ) -> Result<super::remote::session_detail::SessionDetail, RemoteError> {
        if key.workspace != self.key {
            return Err(RemoteError::Operation(BackendError::new(
                ErrorCode::Denied,
                "session does not belong to this workspace",
            )));
        }
        self.client
            .observe_session_detail(&self.backend.identity(), key, timeline_limit)
    }

    /// Revalidate a display-only proof on the original leased connection.
    /// This does not open a reading, acquire a lease or fetch history.
    pub fn verify_viewport_source(
        &self,
        key: &octarium_api::SessionKey,
        source: &octarium_api::snapshots::ViewportSource,
    ) -> Result<bool, RemoteError> {
        let Some(receipt) = self.start_viewport_verification(key, source)? else {
            return Ok(false);
        };
        receipt.wait(&self.client)
    }

    pub(crate) fn start_viewport_verification(
        &self,
        key: &octarium_api::SessionKey,
        source: &octarium_api::snapshots::ViewportSource,
    ) -> Result<Option<super::remote::RemoteReceipt>, RemoteError> {
        if self.retired || key.workspace != self.key || source.service != self.backend.identity() {
            return Ok(None);
        }
        let check = octarium_wire::observe::WireVerifyViewportSource {
            session: key.into(),
            service: (&source.service).into(),
            publication: source.publication,
        };
        let request = self.client.reserve_request()?;
        self.client
            .start_call_at(
                request.sequence,
                octarium_wire::observe::OPERATION_VERIFY_VIEWPORT_SOURCE,
                serde_json::to_value(check)?,
                Some(thread::current()),
            )
            .map(Some)
    }

    pub(crate) fn poll_viewport_verification(
        &self,
        receipt: &super::remote::RemoteReceipt,
    ) -> Result<Option<bool>, RemoteError> {
        receipt.try_result(&self.client)
    }

    pub(crate) fn viewport_connection_live(&self) -> bool {
        !self.retired && self.client.closed_reason().is_none()
    }

    /// Filesystem work is evaluated by the daemon on this acquired lane.
    pub fn files(&self) -> crate::RemoteFiles {
        crate::RemoteFiles::new(self.client.clone(), self.key.clone(), &self.bootstrap())
    }
    #[cfg(feature = "nsh")]
    pub(crate) fn observe_git_overview(
        &self,
    ) -> Result<super::remote::git_overview::Overview, RemoteError> {
        self.client
            .observe_git_overview(&self.backend.identity(), self.key.clone())
    }

    /// Git work uses this acquired lane, never an unleased control connection.
    pub fn git(&self) -> crate::RemoteGit {
        crate::RemoteGit::new(self.client.clone(), self.key.clone())
    }

    pub fn pty_opener(&self) -> crate::PtyOpener {
        crate::PtyOpener::new(
            self.client.clone(),
            self.key.clone(),
            self.backend.identity(),
            self.backend.output_scope.clone(),
        )
    }

    pub(crate) fn revoke_pty_observation(&self) {
        self.backend
            .output_scope
            .revoke("workspace observation released locally");
    }

    /// Spawn a login shell in the daemon's authoritative workspace root.
    /// Call from a background executor; the daemon retains the process on drop.
    pub fn open_pty(&self, size: crate::PtySize) -> Result<crate::RemotePty, BackendError> {
        self.pty_opener().open(size)
    }

    /// Resolve a root and acquire its workspace through captured connection authority.
    pub fn open_with_connector(
        connector: Arc<dyn BusinessConnector>,
        root: impl AsRef<Path>,
    ) -> Result<Self, RemoteError> {
        let connection = connector.connect()?;
        let backend_id = connection.bootstrap.service.backend.to_api()?;
        let definition = connection.client.resolve_workspace(root.as_ref())?;
        let root = definition.project.to_path_buf();
        let key = WorkspaceKey {
            backend: backend_id,
            workspace: WorkspaceId::parse(definition.id.clone()).map_err(|error| {
                RemoteError::Unsupported(format!(
                    "the daemon returned an invalid workspace id: {error}"
                ))
            })?,
        };
        Self::acquire(
            connection.client,
            connection.bootstrap,
            key,
            root,
            connector,
        )
    }

    /// Acquire an exact registered workspace, not the first workspace sharing
    /// its project root. Workspace identity is authoritative on the daemon.
    pub fn open_key_with_connector(
        connector: Arc<dyn BusinessConnector>,
        key: WorkspaceKey,
    ) -> Result<Self, RemoteError> {
        let connection = connector.connect()?;
        Self::acquire_key(
            connection.client,
            connection.bootstrap,
            key,
            connector,
            None,
        )
    }

    pub(crate) fn open_key_at(
        connector: Arc<dyn BusinessConnector>,
        key: WorkspaceKey,
        expected: &ServiceId,
        project: &ProjectId,
    ) -> Result<Self, RemoteError> {
        let connection = connector.connect()?;
        if connection.bootstrap.service.to_api()? != *expected
            || connection.client.server().epoch.0 != expected.epoch
            || connection.client.server().backend_id != expected.backend.as_str()
        {
            return Err(RemoteError::Operation(BackendError::new(
                ErrorCode::StaleService,
                "workspace destination belongs to a different daemon service",
            )));
        }
        Self::acquire_key(
            connection.client,
            connection.bootstrap,
            key,
            connector,
            Some(project),
        )
    }

    fn acquire_key(
        client: Arc<RemoteClient>,
        bootstrap: WireBootstrap,
        key: WorkspaceKey,
        connector: Arc<dyn BusinessConnector>,
        project: Option<&ProjectId>,
    ) -> Result<Self, RemoteError> {
        if key.backend != bootstrap.service.backend.to_api()? {
            return Err(RemoteError::Operation(BackendError::new(
                ErrorCode::WrongBackend,
                "workspace belongs to a different daemon backend",
            )));
        }
        let registry: octarium_wire::catalog::WireRegistrySnapshot = client.call(
            octarium_wire::lifecycle::OPERATION_REGISTRY_SNAPSHOT,
            serde_json::to_value(octarium_wire::lifecycle::WireRegistrySnapshotRequest {
                schema: WIRE_SCHEMA_VERSION,
            })?,
        )?;
        let registry = registry.to_api()?;
        let definition = registry
            .workspaces
            .iter()
            .find(|definition| definition.id == key.workspace)
            .ok_or_else(|| {
                RemoteError::Operation(BackendError::new(
                    ErrorCode::NotFound,
                    "workspace is not registered on this daemon",
                ))
            })?;
        if project.is_some_and(|project| project != &definition.project_id) {
            return Err(RemoteError::Operation(BackendError::new(
                ErrorCode::Conflict,
                "workspace destination project changed",
            )));
        }
        let root = definition.project_id.as_path().to_path_buf();
        Self::acquire(client, bootstrap, key, root, connector)
    }

    fn acquire(
        client: Arc<RemoteClient>,
        bootstrap: WireBootstrap,
        key: WorkspaceKey,
        root: PathBuf,
        connector: Arc<dyn BusinessConnector>,
    ) -> Result<Self, RemoteError> {
        let wire_key = WireWorkspaceKey::from(&key);
        let service = client.acquire_workspace(&wire_key)?;
        let (reply, subscription) = match client
            .subscribe_workspace_control(&wire_key, all_subscription_resources(&wire_key))
        {
            Ok(subscribed) => subscribed,
            Err(error) => {
                let _ = client.release_workspace(&wire_key);
                return Err(error);
            }
        };
        let snapshot = match reply.result {
            WireSubscribeResult::MetadataSnapshot { .. } => {
                let _ = client.release_workspace(&wire_key);
                return Err(RemoteError::Unsupported(
                    "metadata is not a full workspace snapshot".into(),
                ));
            }
            WireSubscribeResult::Snapshot { snapshot } => match snapshot.to_api() {
                Ok(snapshot) => snapshot,
                Err(error) => {
                    let _ = client.release_workspace(&wire_key);
                    return Err(RemoteError::Operation(error.to_api()));
                }
            },
            WireSubscribeResult::Failed { error } => {
                let _ = client.release_workspace(&wire_key);
                return Err(RemoteError::Operation(error.to_api()));
            }
        };
        let backend = match RemoteBackend::start(
            client.clone(),
            service,
            key.clone(),
            snapshot,
            subscription,
            &bootstrap,
        ) {
            Ok(backend) => Arc::new(backend),
            Err(error) => {
                let _ = client.release_workspace(&WireWorkspaceKey::from(&key));
                return Err(error);
            }
        };
        Ok(Self {
            client,
            key,
            backend,
            root,
            connector,
            retired: false,
        })
    }

    #[cfg(all(test, feature = "nsh"))]
    pub(crate) fn acquire_for_test(
        control: &crate::ClientControl,
        key: WorkspaceKey,
        root: PathBuf,
    ) -> Result<Self, RemoteError> {
        Self::acquire(
            control.client().clone(),
            control.bootstrap().clone(),
            key,
            root,
            control.connector_for_test(),
        )
    }

    pub fn key(&self) -> &WorkspaceKey {
        &self.key
    }

    pub fn workspace_root(&self) -> &Path {
        &self.root
    }

    pub fn backend(&self) -> BackendHandle {
        self.backend.clone()
    }

    pub fn bootstrap(&self) -> WireBootstrap {
        self.backend.bootstrap.clone()
    }

    /// The typed reason this workspace connection became unusable, if any.
    pub fn invalidation(&self) -> Option<Invalidation> {
        self.client.invalidation().or_else(|| {
            self.backend
                .observation_invalidation
                .lock_or_recover()
                .clone()
        })
    }

    /// Replace read state with a fresh snapshot over the live connection.
    /// Commands are never replayed automatically.
    pub fn resnapshot(&self) -> Result<(), BackendError> {
        self.backend.resnapshot()
    }

    /// Establish a replacement through the captured connection authority. The
    /// old workspace remains usable until dropped; no operation is replayed.
    pub fn replacement(&self) -> Result<Self, RemoteError> {
        Self::open_key_with_connector(self.connector.clone(), self.key.clone())
    }

    /// Release the daemon-side slot. Already accepted execution continues on
    /// the daemon even when this call drops the client connection afterwards.
    pub fn shutdown(mut self) -> Result<(), RemoteError> {
        self.retired = true;
        self.backend.shutdown();
        self.client
            .release_workspace(&WireWorkspaceKey::from(&self.key))
    }

    /// Explicit destructive workspace retirement. Closing a view should use
    /// `shutdown` (observation release), never this operation.
    pub fn retire(mut self) -> Result<(), RemoteError> {
        self.retired = true;
        self.backend.shutdown();
        self.client
            .retire_workspace(&WireWorkspaceKey::from(&self.key))
    }
}

impl Drop for RemoteWorkspace {
    fn drop(&mut self) {
        if self.retired {
            return;
        }
        self.retired = true;
        self.backend.shutdown();
        let _ = self
            .client
            .release_workspace(&WireWorkspaceKey::from(&self.key));
    }
}

/// The remote `Backend` schedules commands by session and republishes daemon
/// events independently of command receipts through the local subscription source.
pub struct RemoteBackend {
    service: ServiceId,
    capabilities: Capabilities,
    commands: commands::Commands,
    queries: queries::Queries,
    bootstrap: WireBootstrap,
    events: Arc<SubscriptionSource<BackendEvent>>,
    snapshot: Arc<Mutex<BackendSnapshot>>,
    stop: Arc<AtomicBool>,
    observation_invalidation: Arc<Mutex<Option<Invalidation>>>,
    permissions: PermissionConsumer,
    wire_workspace: WireWorkspaceKey,
    permission_control: permissions::Permissions,
    recovery_control: recovery::Recoveries,
    next_typed_request: AtomicU64,
    client: Arc<RemoteClient>,
    output_scope: Arc<super::pty::output::OutputScope>,
    // Serialize dequeue/commit with full refresh so replaced-stream frames
    // cannot overwrite the fresh snapshot. Wakes run after both locks release.
    subscription: Arc<Mutex<Option<RemoteSubscription>>>,
    bridge: Mutex<Option<thread::JoinHandle<()>>>,
}

impl RemoteBackend {
    fn start(
        client: Arc<RemoteClient>,
        service: ServiceId,
        key: WorkspaceKey,
        snapshot: BackendSnapshot,
        subscription: RemoteSubscription,
        bootstrap: &WireBootstrap,
    ) -> Result<Self, RemoteError> {
        if snapshot.cursor.service != service {
            return Err(RemoteError::Operation(BackendError::new(
                ErrorCode::StaleService,
                "initial workspace snapshot does not match the acquired service",
            )));
        }
        let capabilities = bootstrap.capabilities.api_capabilities();
        let capacity = capabilities.request_capacity;
        let sequence = RequestSequence::new(service.clone());
        let commands = commands::Commands::start(
            sequence.clone(),
            capacity,
            client.clone(),
            WireWorkspaceKey::from(&key),
        )?;
        let queries = queries::Queries::start(sequence, capacity, {
            let client = client.clone();
            let workspace = WireWorkspaceKey::from(&key);
            move |sequence, query| execute_query(&client, &workspace, sequence, query)
        })?;
        let workspace = WireWorkspaceKey::from(&key);
        let stop = Arc::new(AtomicBool::new(false));
        let permissions = PermissionConsumer::default();
        let permission_control = permissions::Permissions::start(
            client.clone(),
            workspace.clone(),
            permissions.clone(),
            stop.clone(),
        )?;
        let recovery_control = recovery::Recoveries::start(client.clone(), key.clone())?;
        let snapshot = Arc::new(Mutex::new(snapshot));
        let events = Arc::new(SubscriptionSource::new(
            snapshot.lock_or_recover().cursor.clone(),
        ));
        let subscription = Arc::new(Mutex::new(Some(subscription)));
        let observation_invalidation = Arc::new(Mutex::new(None));
        let output_scope = client.workspace_output_scope(&key);
        let bridge = thread::Builder::new()
            .name("octarium-client-events".to_owned())
            .spawn({
                let client = client.clone();
                let workspace = workspace.clone();
                let workspace_key = key.clone();
                let service = service.clone();
                let events = events.clone();
                let snapshot = snapshot.clone();
                let subscription = subscription.clone();
                let stop = stop.clone();
                let observation_invalidation = observation_invalidation.clone();
                let output_scope = output_scope.clone();
                move || {
                    event_loop(
                        client,
                        workspace,
                        workspace_key,
                        service,
                        events,
                        snapshot,
                        subscription,
                        stop,
                        observation_invalidation,
                        output_scope,
                    )
                }
            })
            .map_err(|error| {
                RemoteError::Closed(format!("starting octarium-client-events failed: {error}"))
            })?;
        Ok(Self {
            service,
            capabilities,
            commands,
            queries,
            bootstrap: bootstrap.clone(),
            events,
            snapshot,
            stop,
            observation_invalidation,
            permissions,
            wire_workspace: workspace,
            permission_control,
            recovery_control,
            next_typed_request: AtomicU64::new(0),
            output_scope,
            client,
            subscription,
            bridge: Mutex::new(Some(bridge)),
        })
    }

    /// Stop the event bridge and wait for its subscription to unwind before a
    /// workspace retirement asks the daemon to stop the backing worker. The
    /// subscription drop performs the unsubscribe, so retiring first would
    /// leave the daemon waiting for an observer that this process still owns.
    fn shutdown(&self) {
        self.output_scope.revoke("workspace observation stopped");
        self.stop.store(true, Ordering::Release);
        if let Some(bridge) = self.bridge.lock_or_recover().take() {
            let _ = bridge.join();
        }
        self.permissions.revoke();
        let _ = self.events.close();
    }

    pub fn bootstrap(&self) -> &WireBootstrap {
        &self.bootstrap
    }

    /// Fetch and install a fresh workspace snapshot over the live connection.
    /// This only replaces read state; it never replays commands whose outcome
    /// is unknown.
    pub fn resnapshot(&self) -> Result<(), BackendError> {
        if let Some(failure) = self.observation_invalidation.lock_or_recover().as_ref() {
            return Err(BackendError::new(
                ErrorCode::StaleService,
                failure.detail.clone(),
            ));
        }
        if refresh_snapshot(
            &self.client,
            &self.wire_workspace,
            &self.events,
            &self.snapshot,
            &self.subscription,
        ) {
            Ok(())
        } else {
            Err(BackendError::new(
                ErrorCode::Closed,
                "the live connection could not resnapshot; reconnect instead",
            ))
        }
    }

    fn typed_request_id(&self, kind: &str) -> String {
        let sequence = self.next_typed_request.fetch_add(1, Ordering::Relaxed) + 1;
        format!("octarium-client-{}-{kind}-{sequence}", std::process::id())
    }
}

impl Drop for RemoteBackend {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl Backend for RemoteBackend {
    fn identity(&self) -> ServiceId {
        self.service.clone()
    }

    fn capabilities(&self) -> Capabilities {
        self.capabilities.clone()
    }

    fn permission_consumer(
        &self,
        workspace: &WorkspaceKey,
    ) -> Result<PermissionConsumerGuard, BackendError> {
        // Compatibility for explicit blocking callers. Foreground clients use
        // the retained, cancellable request below instead.
        let caller = thread::current();
        let mut request =
            self.request_permission_consumer(workspace, Some(Arc::new(move || caller.unpark())))?;
        loop {
            if let Some(guard) = request.try_take()? {
                return Ok(guard);
            }
            thread::park_timeout(Duration::from_millis(100));
        }
    }

    fn request_permission_consumer(
        &self,
        workspace: &WorkspaceKey,
        wake: Option<Wake>,
    ) -> Result<octarium_api::PermissionConsumerRequest, BackendError> {
        if WireWorkspaceKey::from(workspace) != self.wire_workspace {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "permission consumer belongs to another workspace",
            ));
        }
        if self.stop.load(Ordering::Acquire) {
            return Err(BackendError::new(
                ErrorCode::Closed,
                "the workspace observation is closed",
            ));
        }
        self.permission_control.request(wake)
    }

    fn new_subagent_inspection(
        &self,
        target: SubagentInspectionTarget,
        lines: usize,
    ) -> Result<SubagentInspectionRequest, BackendError> {
        if lines == 0 {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "an inspection must request at least one line",
            ));
        }
        match target {
            SubagentInspectionTarget::Observation(target) => Ok(
                SubagentInspectionRequest::Observation(ObservationInspectRequest {
                    request_id: self.typed_request_id("inspect"),
                    target,
                    limit: lines,
                }),
            ),
        }
    }

    fn new_subagent_steering(
        &self,
        target: ObservationTarget,
        text: String,
    ) -> Result<ObservationSteerRequest, BackendError> {
        if text.trim().is_empty() {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "steering text must not be blank",
            ));
        }
        Ok(ObservationSteerRequest {
            request_id: self.typed_request_id("steer"),
            target,
            message: text,
            receipt_only: false,
        })
    }

    fn queue_recovery_consumer(
        &self,
        workspace: &WorkspaceKey,
    ) -> Result<octarium_api::QueueRecoveryConsumer, BackendError> {
        let commands = self.commands.clone();
        self.recovery_control.acquire(
            workspace,
            move |command| commands.submit(command),
            self.stop.clone(),
        )
    }

    fn command(&self, command: Command) -> Result<RequestHandle<CommandResult>, BackendError> {
        if matches!(
            &command,
            Command::ClaimQueueRecovery { .. } | Command::AcknowledgeQueueRecovery { .. }
        ) {
            return Err(BackendError::new(
                ErrorCode::Denied,
                "queue recovery consumer is required",
            ));
        }
        let permission_grant = if matches!(&command, Command::DecidePermission { .. }) {
            Some(self.permission_control.current().ok_or_else(|| {
                BackendError::new(
                    ErrorCode::Denied,
                    "no permission responding epoch is active",
                )
            })?)
        } else {
            None
        };
        self.commands.submit(QueuedCommand {
            command,
            permission_grant,
            recovery_grant: None,
        })
    }

    fn query(&self, query: Query) -> Result<RequestHandle<QueryResult>, BackendError> {
        self.queries.submit(query)
    }

    fn snapshot_subscribe(
        &self,
        resources: Vec<ResourceKey>,
        wake: Option<Wake>,
    ) -> Result<SnapshotSubscription, BackendError> {
        // The daemon subscription is opened for the whole workspace. A
        // session-scoped observer is filtered before this local queue so
        // unrelated churn cannot exhaust it; a workspace/backend scope sees
        // the complete workspace superset.
        let workspace_scoped = resources.is_empty()
            || resources.iter().any(|resource| {
                matches!(
                    resource,
                    ResourceKey::Workspace(_) | ResourceKey::Backend(_)
                )
            });
        let sessions: Vec<_> = resources
            .iter()
            .filter_map(|resource| match resource {
                ResourceKey::Session(key) => Some(key.clone()),
                _ => None,
            })
            .collect();
        let capacity = self
            .capabilities
            .subscription_capacity
            .max(std::num::NonZeroUsize::MIN);
        // Snapshot capture and listener registration share the publication
        // barrier. Only in-memory commits hold this lock: resubscribe RPCs
        // and observer wakes run outside it, preserving local bootstrap.
        let snapshot = self.snapshot.lock().map_err(|_| {
            BackendError::new(ErrorCode::WorkerFailed, "the snapshot mutex is poisoned")
        })?;
        let subscription = self.events.subscribe(capacity, wake)?;
        if !workspace_scoped && !sessions.is_empty() {
            let wanted = sessions;
            subscription.set_filter(move |event| match event {
                BackendEvent::SessionChanged(snapshot) => wanted.contains(&snapshot.key),
                BackendEvent::SessionReleased(lease) => wanted.contains(&lease.session),
                BackendEvent::SessionRemoved(session) => wanted.contains(session),
                BackendEvent::Diagnostic { .. } => true,
                _ => false,
            });
        }
        Ok(SnapshotSubscription {
            snapshot: snapshot.clone(),
            subscription,
        })
    }

    fn cancel(&self, id: &octarium_api::RequestId) -> Result<Cancellation, BackendError> {
        self.service.validate_request(id)?;
        let request = WireRequestCancelRequest {
            schema: WIRE_SCHEMA_VERSION,
            sequence: id.sequence,
        };
        let arguments = serde_json::to_value(request).map_err(encoding_failed)?;
        let reply = self
            .client
            .call::<WireCancelReply>(OPERATION_REQUEST_CANCEL, arguments)
            .map_err(remote_failed)?;
        Ok(match reply.cancellation {
            WireCancellation::CancelledBeforeExecution => Cancellation::CancelledBeforeExecution,
            WireCancellation::TooLate => Cancellation::TooLate,
            WireCancellation::OutcomeUncertain => Cancellation::OutcomeUncertain,
            WireCancellation::AlreadyCompleted => Cancellation::AlreadyCompleted,
        })
    }
}

const WORKER_IDLE: Duration = Duration::from_millis(200);
const EVENT_POLL: Duration = Duration::from_millis(2);

fn spawn_worker(name: &str, work: impl FnOnce() + Send + 'static) -> Result<(), RemoteError> {
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(work)
        .map(|_| ())
        .map_err(|error| RemoteError::Closed(format!("starting {name} failed: {error}")))
}

struct QueuedCommand {
    command: Command,
    permission_grant: Option<u64>,
    recovery_grant: Option<u64>,
}

fn execute_query(
    client: &RemoteClient,
    workspace: &WireWorkspaceKey,
    sequence: u64,
    query: &Query,
) -> Result<QueryResult, BackendError> {
    let start = std::time::Instant::now();
    let mut stage = "encode";
    let result: Result<_, BackendError> = (|| {
        let query = WireQuery::try_from(query).map_err(|error| error.to_api())?;
        let payload = WireQueryRequest::new(workspace.clone(), query);
        let arguments = serde_json::to_value(payload).map_err(encoding_failed)?;
        let result = client
            .call_at::<WireQueryResult>(sequence, OPERATION_QUERY, arguments)
            .map_err(|error| {
                stage = match &error {
                    RemoteError::Operation(_) => "daemon_reply",
                    RemoteError::Decode(_) | RemoteError::Protocol(_) => "decode",
                    RemoteError::Timeout => "timeout",
                    _ => "transport",
                };
                remote_failed(error)
            })?;
        stage = "decode";
        result
            .try_into()
            .map_err(|error: octarium_wire::error::WireBackendError| error.to_api())
    })();
    if let Query::SessionHistoryPage { before, anchor, .. } = query {
        crate::logging::history_query(
            sequence,
            before.is_some(),
            anchor.is_some(),
            if result.is_ok() { "complete" } else { stage },
            result.as_ref().err().map(|error| error.code),
            start.elapsed(),
        );
    }
    result
}

/// Apply one daemon event to the cached snapshot and turn it into the neutral
/// event consumers already understand. `None` means only a fresh snapshot can
/// express the change.
fn apply_event(
    snapshot: &mut BackendSnapshot,
    event: WireSubscriptionEventBody,
) -> Result<Option<BackendEvent>, BackendError> {
    match event {
        WireSubscriptionEventBody::MemberObservation { .. }
        | WireSubscriptionEventBody::GitOverviewObservation { .. }
        | WireSubscriptionEventBody::SessionDetailObservation { .. } => Err(BackendError::new(
            ErrorCode::InvalidInput,
            "typed observation on a workspace subscription",
        )),
        WireSubscriptionEventBody::SessionMetadataChanged { .. } => Err(BackendError::new(
            ErrorCode::InvalidInput,
            "metadata cannot replace canonical session state",
        )),
        WireSubscriptionEventBody::RegistryChanged { registry } => {
            let registry = registry.to_api().map_err(|error| error.to_api())?;
            snapshot.registry = registry.clone();
            Ok(Some(BackendEvent::RegistryChanged(registry)))
        }
        WireSubscriptionEventBody::TerminalAgentsChanged { agents } => {
            let agents = agents
                .iter()
                .map(|agent| agent.to_api().map(Arc::new).map_err(|error| error.to_api()))
                .collect::<Result<Vec<Arc<TerminalAgentSnapshot>>, BackendError>>()?;
            snapshot.terminal_agents = agents.clone();
            Ok(Some(BackendEvent::TerminalAgentsChanged(agents)))
        }
        WireSubscriptionEventBody::QueueRecoveriesChanged => Ok(None),
        WireSubscriptionEventBody::FileDirectoryChanged { .. }
        | WireSubscriptionEventBody::FileDirectoryPatched { .. } => Err(BackendError::new(
            ErrorCode::InvalidInput,
            "Files event on a backend subscription",
        )),
        WireSubscriptionEventBody::WorkspaceReleased {
            workspace: released,
        } => {
            let released = released.to_api().map_err(|error| error.to_api())?;
            snapshot
                .sessions
                .retain(|session| session.key.workspace != released);
            Ok(Some(BackendEvent::WorkspaceReleased(released)))
        }
        WireSubscriptionEventBody::SessionChanged { session } => {
            let session = SessionSnapshot::try_from(*session).map_err(|error| error.to_api())?;
            match snapshot
                .sessions
                .iter_mut()
                .find(|current| current.key == session.key)
            {
                Some(current) => *current = Arc::new(session.clone()),
                None => snapshot.sessions.push(Arc::new(session.clone())),
            }
            Ok(Some(BackendEvent::SessionChanged(Arc::new(session))))
        }
        WireSubscriptionEventBody::SessionUpdated { update } => {
            if update.base_revision != snapshot.cursor.revision {
                return Ok(None);
            }
            let key = update.key.to_api().map_err(|error| error.to_api())?;
            let Some(current) = snapshot.sessions.iter_mut().find(|row| row.key == key) else {
                return Ok(None);
            };
            let next = Arc::new(update.apply(current).map_err(|error| error.to_api())?);
            *current = next.clone();
            Ok(Some(BackendEvent::SessionChanged(next)))
        }
        WireSubscriptionEventBody::SessionRemoved { session } => {
            let session = session.to_api().map_err(|error| error.to_api())?;
            snapshot.sessions.retain(|row| row.key != session);
            Ok(Some(BackendEvent::SessionRemoved(session)))
        }
        WireSubscriptionEventBody::SessionReleased { lease } => {
            let lease = lease.to_api().map_err(|error| error.to_api())?;
            snapshot
                .sessions
                .retain(|session| session.key != lease.session);
            Ok(Some(BackendEvent::SessionReleased(lease)))
        }
        WireSubscriptionEventBody::Diagnostic { resource, error } => {
            Ok(Some(BackendEvent::Diagnostic {
                resource: resource.to_api().map_err(|error| error.to_api())?,
                error: error.to_api(),
            }))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn event_loop(
    client: Arc<RemoteClient>,
    workspace: WireWorkspaceKey,
    workspace_key: WorkspaceKey,
    service: ServiceId,
    events: Arc<SubscriptionSource<BackendEvent>>,
    snapshot: Arc<Mutex<BackendSnapshot>>,
    subscription: Arc<Mutex<Option<RemoteSubscription>>>,
    stop: Arc<AtomicBool>,
    observation_invalidation: Arc<Mutex<Option<Invalidation>>>,
    output_scope: Arc<super::pty::output::OutputScope>,
) {
    loop {
        if stop.load(Ordering::Acquire) {
            return;
        }
        // Serialize dequeue with refresh as well as publication. A frame from
        // the replaced subscription must never overwrite a newer snapshot.
        let mut subscription = subscription.lock_or_recover();
        let frame = subscription.as_ref().and_then(RemoteSubscription::try_next);
        let (notifications, closed) = match frame {
            None => {
                drop(subscription);
                thread::sleep(EVENT_POLL);
                continue;
            }
            Some(SubscriptionFrame::Event(event)) => {
                let cursor = EventCursor {
                    service: service.clone(),
                    revision: event.revision,
                };
                let minimum_revision = cursor.revision;
                let applied = {
                    let mut snapshot = snapshot.lock_or_recover();
                    // Filtered streams may skip revisions, but never replay or rewind.
                    if cursor.revision <= snapshot.cursor.revision {
                        continue;
                    }
                    let mismatched = matches!(&event.event, WireSubscriptionEventBody::SessionUpdated { update }
                        if !update.matches_delivery(snapshot.cursor.revision, cursor.revision));
                    let merged = if mismatched {
                        Ok(None)
                    } else {
                        apply_event(&mut snapshot, event.event)
                    };
                    match merged {
                        Ok(Some(event)) => {
                            snapshot.cursor = cursor.clone();
                            Some(events.publish_deferred(cursor, event))
                        }
                        // Never advance the cursor over state we could not
                        // represent. Recover from the daemon's full snapshot.
                        Ok(None) | Err(_) => None,
                    }
                };
                let notifications = applied.unwrap_or_else(|| {
                    refresh_snapshot_locked(
                        &client,
                        &workspace,
                        &events,
                        &snapshot,
                        &mut subscription,
                        minimum_revision,
                    )
                });
                (notifications, false)
            }
            Some(SubscriptionFrame::Resync(resync)) => (
                refresh_snapshot_locked(
                    &client,
                    &workspace,
                    &events,
                    &snapshot,
                    &mut subscription,
                    resync.revision,
                ),
                false,
            ),
            Some(SubscriptionFrame::Closed(reason)) => {
                // Transport invalidation is published by the reader before
                // closing this queue. Preserve its typed cause in the adapter.
                if let Some(failure) = client.invalidation() {
                    observation_invalidation
                        .lock_or_recover()
                        .get_or_insert(failure);
                } else {
                    invalidate_observation(
                        &observation_invalidation,
                        &BackendError::new(ErrorCode::Closed, &reason),
                    );
                }
                let cursor = snapshot.lock_or_recover().cursor.clone();
                let diagnostic = BackendEvent::Diagnostic {
                    resource: ResourceKey::Workspace(workspace_key.clone()),
                    error: BackendError::new(ErrorCode::Closed, reason),
                };
                (events.publish_deferred(cursor, diagnostic), true)
            }
        };
        drop(subscription);
        if let Err(error) = &notifications {
            invalidate_observation(&observation_invalidation, error);
            output_scope.revoke("workspace observation publication failed");
        } else if closed {
            // Revocation wakes consumers synchronously. Publish the cause and
            // release the revision barrier before any callback can reenter.
            output_scope.revoke("workspace observation closed");
        }
        if !publish_observation(notifications, &events, &observation_invalidation) {
            return;
        }
        if closed {
            let _ = events.close();
            return;
        }
    }
}

fn publish_observation(
    result: Result<EventWakes, BackendError>,
    events: &SubscriptionSource<BackendEvent>,
    invalidation: &Mutex<Option<Invalidation>>,
) -> bool {
    match result {
        Ok(notifications) => {
            notifications.notify();
            true
        }
        Err(error) => {
            invalidate_observation(invalidation, &error);
            let _ = events.close();
            false
        }
    }
}

fn invalidate_observation(invalidation: &Mutex<Option<Invalidation>>, error: &BackendError) {
    // Publish the workspace-local failure BEFORE waking subscribers. Keep the
    // transport and original request outcomes alive; replacement acquires the
    // exact workspace without replaying any business mutation.
    invalidation
        .lock_or_recover()
        .get_or_insert_with(|| Invalidation {
            reason: InvalidationReason::ObservationFailed,
            error_code: Some(error.code),
            detail: format!("workspace observation failed: {error}"),
        });
}

/// Replace both the cached snapshot and the remote subscription after a lag or
/// a change that only a full snapshot expresses. The synchronous RPC runs only
/// on the caller/bridge worker, outside the snapshot publication lock.
fn refresh_snapshot(
    client: &Arc<RemoteClient>,
    workspace: &WireWorkspaceKey,
    events: &SubscriptionSource<BackendEvent>,
    snapshot: &Mutex<BackendSnapshot>,
    subscription: &Mutex<Option<RemoteSubscription>>,
) -> bool {
    let notifications = {
        let mut subscription = subscription.lock_or_recover();
        refresh_snapshot_locked(client, workspace, events, snapshot, &mut subscription, 0)
    };
    match notifications {
        Ok(notifications) => {
            notifications.notify();
            true
        }
        Err(_) => false,
    }
}

/// The subscription lock is the revision barrier, including the subscribe RPC:
/// neither an old frame nor another refresh can commit while it is in flight.
fn refresh_snapshot_locked(
    client: &Arc<RemoteClient>,
    workspace: &WireWorkspaceKey,
    events: &SubscriptionSource<BackendEvent>,
    snapshot: &Mutex<BackendSnapshot>,
    subscription: &mut Option<RemoteSubscription>,
    minimum_revision: u64,
) -> Result<EventWakes, BackendError> {
    let subscribe =
        || client.subscribe_workspace_control(workspace, all_subscription_resources(workspace));
    let (reply, fresh_subscription) = match subscribe() {
        Err(RemoteError::Operation(error)) if error.code == ErrorCode::Backpressure => {
            // At the subscription cap the old observer occupies the slot the
            // replacement needs. Retire it under the same publication barrier
            // and wait for the daemon's acknowledgement before retrying once.
            let Some(mut old) = subscription.take() else {
                return Err(error);
            };
            old.unsubscribe().map_err(remote_failed)?;
            subscribe().map_err(remote_failed)?
        }
        result => result.map_err(remote_failed)?,
    };
    let fresh = match reply.result {
        WireSubscribeResult::MetadataSnapshot { .. } => {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "metadata cannot replace a full workspace snapshot",
            ));
        }
        WireSubscribeResult::Snapshot { snapshot } => {
            snapshot.to_api().map_err(|error| error.to_api())?
        }
        WireSubscribeResult::Failed { error } => return Err(error.to_api()),
    };
    let mut snapshot = snapshot.lock_or_recover();
    validate_fresh_snapshot(&snapshot, &fresh, minimum_revision)?;
    let cursor = fresh.cursor.clone();
    *snapshot = fresh;
    *subscription = Some(fresh_subscription);
    events.require_resync_deferred(cursor)
}

fn validate_fresh_snapshot(
    before: &BackendSnapshot,
    fresh: &BackendSnapshot,
    minimum_revision: u64,
) -> Result<(), BackendError> {
    if fresh.cursor.service != before.cursor.service
        || fresh.cursor.revision < before.cursor.revision.max(minimum_revision)
    {
        return Err(BackendError::new(
            ErrorCode::Closed,
            "resubscription changed service identity or rewound its cursor",
        ));
    }
    Ok(())
}

/// The adapter publishes every resource through one revisioned subscription;
/// the local Backend also ignores the per-observer `resources` filter, so a
/// superset here preserves equivalence without hiding registry or queue
/// changes behind an observer that asked only for sessions.
fn all_subscription_resources(workspace: &WireWorkspaceKey) -> Vec<WireSubscriptionResource> {
    vec![
        WireSubscriptionResource::Registry,
        WireSubscriptionResource::TerminalAgents,
        WireSubscriptionResource::QueueRecoveries,
        WireSubscriptionResource::Workspace(workspace.clone()),
    ]
}

fn encoding_failed(error: serde_json::Error) -> BackendError {
    BackendError::new(
        ErrorCode::InvalidInput,
        format!("the request could not be encoded: {error}"),
    )
}

pub(crate) fn remote_failed(error: RemoteError) -> BackendError {
    match error {
        RemoteError::Operation(error) => error,
        RemoteError::Closed(reason) => BackendError::new(ErrorCode::Closed, reason),
        RemoteError::PendingFull { limit } => BackendError::new(
            ErrorCode::Backpressure,
            format!("the client already holds {limit} pending requests"),
        ),
        RemoteError::Oversized { limit } => BackendError::new(
            ErrorCode::Oversized,
            format!("the request exceeds the {limit}-byte daemon transport limit"),
        ),
        RemoteError::Unsupported(detail) => BackendError::new(ErrorCode::Unsupported, detail),
        RemoteError::ComposeTimeout { workspace, seconds } => BackendError::new(
            ErrorCode::DeadlineExceeded,
            format!("workspace {workspace} did not compose within {seconds}s"),
        ),
        RemoteError::Protocol(error) => BackendError::new(
            ErrorCode::SynchronizationFailed,
            format!("the daemon frame could not be decoded: {error}"),
        ),
        RemoteError::Handshake(error) => BackendError::new(
            ErrorCode::SynchronizationFailed,
            format!("the daemon handshake failed: {error}"),
        ),
        RemoteError::Startup(detail) => BackendError::new(ErrorCode::NotRunning, detail),
        RemoteError::Management(error) => {
            use octarium_daemon_manager::FailureKind;
            let code = match error.kind() {
                FailureKind::Unavailable | FailureKind::Startup => ErrorCode::NotRunning,
                FailureKind::Denied => ErrorCode::Denied,
                FailureKind::WrongBackend => ErrorCode::WrongBackend,
                FailureKind::Incompatible | FailureKind::Unsupported => ErrorCode::Unsupported,
                FailureKind::InvalidState => ErrorCode::InvalidInput,
                _ => ErrorCode::SynchronizationFailed,
            };
            BackendError::new(code, error.to_string())
        }
        RemoteError::Unauthorized(detail) => BackendError::new(ErrorCode::Denied, detail),
        RemoteError::Transport(error) => {
            BackendError::new(ErrorCode::UnknownOutcome, error.to_string())
        }
        RemoteError::Timeout => BackendError::new(
            ErrorCode::UnknownOutcome,
            "the daemon did not answer before the request deadline",
        ),
        RemoteError::Decode(error) => BackendError::new(
            ErrorCode::UnknownOutcome,
            format!("the daemon result could not be decoded: {error}"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    mod command_order;
    mod discovery;
    mod observation;
    mod receipts;
    mod session_updates;

    #[test]
    fn failed_observation_is_invalidated_before_closed_subscribers_wake() {
        use std::{num::NonZeroUsize, sync::atomic::AtomicUsize};

        use octarium_api::{events::SubscriptionPoll, identity::BackendId};
        let source = SubscriptionSource::<BackendEvent>::new(EventCursor {
            service: ServiceId {
                backend: BackendId::parse("bridge-test").unwrap(),
                epoch: 1,
            },
            revision: 0,
        });
        let invalidation = Arc::new(Mutex::new(None::<Invalidation>));
        let observed = Arc::new(AtomicUsize::new(0));
        let reader = source
            .subscribe(
                NonZeroUsize::new(1).unwrap(),
                Some(Arc::new({
                    let invalidation = invalidation.clone();
                    let observed = observed.clone();
                    move || {
                        if invalidation.lock().unwrap().is_some() {
                            observed.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                })),
            )
            .unwrap();
        assert!(!publish_observation(
            Err(BackendError::new(
                ErrorCode::SynchronizationFailed,
                "refresh failed"
            )),
            &source,
            &invalidation
        ));
        assert_eq!(
            observed.load(Ordering::Relaxed),
            1,
            "owner must see the failure before close wakes it"
        );
        assert!(matches!(
            reader.try_poll().unwrap(),
            SubscriptionPoll::Closed
        ));
        let failure = invalidation.lock().unwrap().clone().unwrap();
        assert_eq!(failure.reason, InvalidationReason::ObservationFailed);
        assert_eq!(failure.error_code, Some(ErrorCode::SynchronizationFailed));
        assert!(failure.detail.contains("refresh failed"));
    }

    #[test]
    fn remote_failures_keep_actionable_error_codes() {
        assert_eq!(
            remote_failed(RemoteError::Closed("stale".to_owned())).code,
            ErrorCode::Closed
        );
        assert_eq!(
            remote_failed(RemoteError::PendingFull { limit: 256 }).code,
            ErrorCode::Backpressure
        );
        assert_eq!(
            remote_failed(RemoteError::Oversized { limit: 16 }).code,
            ErrorCode::Oversized
        );
        assert_eq!(
            remote_failed(RemoteError::Unsupported("not served".to_owned())).code,
            ErrorCode::Unsupported
        );
        assert_eq!(
            remote_failed(RemoteError::ComposeTimeout {
                workspace: "ws".to_owned(),
                seconds: 60,
            })
            .code,
            ErrorCode::DeadlineExceeded
        );
        assert_eq!(
            remote_failed(RemoteError::Timeout).code,
            ErrorCode::UnknownOutcome
        );
        assert_eq!(
            remote_failed(RemoteError::Transport(
                octarium_transport::TransportError::Closed
            ))
            .code,
            ErrorCode::UnknownOutcome
        );
    }
}
