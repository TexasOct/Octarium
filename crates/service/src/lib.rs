//! Local composition of the transport-independent service contract.
//!
//! [`LocalBackend`] is the single local owner behind [`octarium_api::Backend`]. It
//! composes the headless session execution service ([`RuntimeService`], B1-E),
//! the contained file adapter ([`FileServiceAdapter`], B1-M) and the durable
//! workspace registry adapter ([`WorkspaceRegistryAdapter`], B1-M), and it
//! publishes change notifications through one [`EventHub`].
//!
//! `command`/`query` only admit a bounded request and return a typed
//! [`octarium_api::RequestHandle`]; a dedicated worker owns the mutable
//! authoritative state and performs the real work, so no UI frame ever holds a
//! service lock.
//!
//! Contract boundaries deliberately preserved here:
//!
//! - admission is nonblocking; a full or closed queue is a structured error and never an accepted
//!   operation;
//! - dropping a handle does not replay or cancel an admitted operation;
//! - snapshot capture and listener registration share one revision barrier;
//! - request outcomes are retained separately from the event stream.

#[cfg(test)]
use std::path::PathBuf;
use std::{
    collections::{HashMap, VecDeque},
    num::NonZeroUsize,
    sync::{Arc, Mutex, PoisonError, atomic::AtomicU64},
};

use octarium_api::{
    Backend, BackendError, BackendHandle, BackendSnapshot, Capabilities, Command, CommandResult,
    ErrorCode, Query, QueryResult, SnapshotSubscription,
    events::{BackendEvent, EventHub},
    files::SaveTarget,
    identity::{
        BackendId, EventCursor, RequestId, ResourceKey, ServiceId, SessionKey, WorkspaceKey,
    },
    requests::{
        AdmittedRequest, Completion, RequestHandle, RequestQueue, RequestReceiver, RequestSequence,
        RetainedOutcome,
    },
    snapshots::SessionSnapshot,
};
pub(crate) use octarium_domain as domain;
use octarium_domain::session::catalog::SessionCatalog;
#[cfg(test)]
use octarium_pi as pi;
pub(crate) use octarium_sessions as sessions;
#[cfg(test)]
pub(crate) use octarium_store::persistence;
pub(crate) use octarium_store::{files, workspaces};
pub(crate) use octarium_telemetry as instrumentation;

use crate::{
    domain::SessionId,
    files::FileServiceAdapter,
    sessions::{
        resource::SessionResource,
        service::{RuntimeAdapter, RuntimeService},
    },
    workspaces::WorkspaceRegistryAdapter,
};

/// Bounded admission capacity for the local service queue.
pub const REQUEST_CAPACITY: usize = 256;
/// Bounded per-observer event capacity before the stream requires a resync.
pub const SUBSCRIPTION_CAPACITY: usize = 256;
/// Bounded retained-request outcomes. Eviction returns `Expired`, never replay.
pub const OUTCOME_CAPACITY: usize = 1024;

type CommandRequest = RequestHandle<CommandResult>;
pub mod capabilities;
mod close_ownership;
mod command_completion;
#[cfg(test)]
mod instrumentation_tests;
mod queue_recovery;
mod runtime;
mod terminal_agents;
#[cfg(test)]
mod test_support;

use command_completion::CommandCompletion;
pub use terminal_agents::{TerminalAgentAdmission, TerminalAgentReporter};

/// The crate's own root, so test modules written for `crate::backend::…`
/// resolve unchanged now that the state machine is its own crate.
#[cfg(test)]
pub(crate) use crate as backend;
type QueryRequest = RequestHandle<QueryResult>;
type QueryCompletion = Completion<QueryResult>;

/// Read-only identity shared with every clone of the handle.
struct ServiceIdentity {
    service: ServiceId,
    capabilities: Capabilities,
}

/// Mutable authoritative state, owned exclusively by the worker thread.
struct BackendState<A: RuntimeAdapter + 'static> {
    terminal_agents:
        HashMap<octarium_api::terminal_agents::TerminalAgentRunId, terminal_agents::Run>,
    sessions: HashMap<SessionId, SessionResource>,
    workspace: WorkspaceKey,
    runtime: RuntimeService<A>,
    files: FileServiceAdapter,
    registry: WorkspaceRegistryAdapter,
    published_registry_revision: Option<u64>,
    /// Retained request outcomes, bounded and eviction-marked as expired.
    outcomes: HashMap<RequestId, RetainedOutcome>,
    order: VecDeque<RequestId>,
    /// Monotonic service-scoped preparation-token sequence for close and release
    /// coordination. Tokens are never reused across one service lifetime.
    next_preparation: u64,
    /// Live session-close preparations keyed by token sequence, with the
    /// captured session identity and the exact runtime generation the decision
    /// was recorded for.
    session_closes: HashMap<u64, SessionClosePreparation>,
    /// Live workspace-release preparations keyed by token sequence, carrying the
    /// captured per-session generations that must be revalidated before commit.
    workspace_releases: HashMap<u64, WorkspaceReleasePreparation>,
    /// Backend-owned session catalog: active/archived ordering and timestamps.
    catalog: SessionCatalog,
    /// Offline model/thinking catalog reader used by the Refresh/Retry intents.
    offline_reader: octarium_agent_protocol::ModelCatalogReader,
    history_refresh: std::collections::HashSet<SessionId>,
    history_recovery: std::collections::HashSet<SessionId>,
    deferred_history_reads: HashMap<SessionId, history_reads::DeferredHistoryRead>,
    opening: opening::OpeningState,
    prompts: HashMap<SessionId, prompt::PendingPrompt>,
    runtime_intents: HashMap<SessionId, runtime_intent::PendingRuntimeIntent>,
    releases: release::ReleaseState,
    queue_controls: HashMap<SessionId, queue_control::PendingQueueControl>,
    queue_admissions: VecDeque<queue_control::PendingQueueAdmission>,
    queue_reconciliation: queue_reconciliation::ReconciliationLedger,
    queue_recovery_publication_error: Option<BackendError>,
    queue_terminal_order: VecDeque<RequestId>,
    extensions: extension::ExtensionState,
    editor_text: editor_text::EditorTextState,
    command_discoveries: Vec<inspection::PendingCommandDiscovery>,
    native_commands: HashMap<SessionId, native_commands::PendingCompact>,
    permission_decisions: HashMap<(SessionId, String), permissions::PendingDecision>,
    inspections: HashMap<(SessionId, String), inspection::PendingInspection>,
    child_history: child_history::ChildHistoryState,
    preparations: preparation_admission::PreparationAdmission,
}

impl<A: RuntimeAdapter + 'static> BackendState<A> {
    fn retain(&mut self, id: RequestId, outcome: RetainedOutcome) {
        if self.outcomes.insert(id.clone(), outcome).is_none() {
            self.order.push_back(id);
        }
        while self.order.len() > OUTCOME_CAPACITY {
            if let Some(evicted) = self.order.pop_front() {
                self.outcomes.insert(evicted, RetainedOutcome::Expired);
            }
        }
    }
}

/// Shared handle state: bounded queues, the event hub, and the completion
/// registry used by `cancel` and `RequestOutcome` lookups.
struct Inner {
    permission_consumer: octarium_domain::session::permission::PermissionConsumer,
    terminal_ingress: terminal_agents::Sender,
    terminal_sequence: AtomicU64,
    agents: Option<Arc<dyn octarium_sessions::agents::SessionAgentDirectory>>,
    workspace: WorkspaceKey,
    profile: Option<Arc<dyn octarium_agent_protocol::AgentProfile>>,
    command_started: Arc<Mutex<HashMap<RequestId, std::time::Instant>>>,
    identity: ServiceIdentity,
    requests: RequestQueue<Command, CommandResult>,
    query_queue: RequestQueue<Query, QueryResult>,
    hub: EventHub<BackendSnapshot, BackendEvent>,
    command_completions: Mutex<HashMap<RequestId, CommandCompletion>>,
    query_completions: Mutex<HashMap<RequestId, QueryCompletion>>,
    admission: Mutex<retirement::Admission>,
}

/// The local backend handle. Cloneable through [`LocalBackend::handle`].
pub struct LocalBackend {
    inner: Arc<Inner>,
}

/// Owns the worker thread and the exclusive mutable state.
pub struct LocalBackendWorker<A: RuntimeAdapter + 'static> {
    terminal_rx: terminal_agents::Inbox,
    inner: Arc<Inner>,
    state: BackendState<A>,
    command_rx: RequestReceiver<Command, CommandResult>,
    query_rx: RequestReceiver<Query, QueryResult>,
    retain_until_close: bool,
    #[cfg(test)]
    settled_clock: Option<std::time::Instant>,
}

/// Parameters required to bring a local backend online.
pub struct LocalBackendConfig {
    /// Stable identity persisted once by storage, independent of any endpoint.
    pub backend_id: BackendId,
    /// Workspace scope every resource reference is validated against.
    pub workspace: WorkspaceKey,
    pub capabilities: Capabilities,
    /// Reads the workspace's offline model/thinking catalog without starting Pi.
    /// Production captures [`octarium_agent_protocol::AgentCatalog::model_catalog`]; tests
    /// inject a deterministic semantic reader. It never consults a developer SDK store
    /// unless the caller supplies it.
    pub offline_reader: octarium_agent_protocol::ModelCatalogReader,
}

impl LocalBackend {
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_with_admission_held(&self, held: impl FnOnce(Self)) -> Result<(), BackendError> {
        let guard = self
            .inner
            .admission
            .try_lock()
            .map_err(retirement::lock_error)?;
        held(Self {
            inner: Arc::clone(&self.inner),
        });
        drop(guard);
        Ok(())
    }
    /// Compose a backend over the delivered headless services.
    ///
    /// `runtime`, `files` and `registry` must already be scoped to
    /// `config.workspace`; the worker adopts them unchanged and never
    /// manufactures state in their place.
    pub fn new<A: RuntimeAdapter + 'static>(
        config: LocalBackendConfig,
        runtime: RuntimeService<A>,
        files: FileServiceAdapter,
        registry: WorkspaceRegistryAdapter,
    ) -> (Self, LocalBackendWorker<A>) {
        // The service identity of one lifetime is shared with the runtime
        // service, so a runtime lease issued by the execution owner validates
        // against this backend without a second epoch. Request/query/hub scopes
        // all use that same identity.
        let service = runtime.service_id().clone();
        debug_assert_eq!(service.backend, config.backend_id);
        let sequence = RequestSequence::new(service.clone());
        let (requests, command_rx) = RequestQueue::bounded_with_sequence(
            sequence.clone(),
            NonZeroUsize::new(REQUEST_CAPACITY).unwrap(),
        );
        let (query_queue, query_rx) = RequestQueue::bounded_with_sequence(
            sequence.clone(),
            NonZeroUsize::new(REQUEST_CAPACITY).unwrap(),
        );
        let initial_snapshot = BackendSnapshot {
            terminal_agents: Vec::new(),
            queue_recoveries: Vec::new(),
            cursor: EventCursor {
                service: service.clone(),
                revision: 0,
            },
            registry: registry.snapshot(),
            sessions: Vec::new(),
        };
        let hub = EventHub::new(service.clone(), initial_snapshot);
        let (terminal_ingress, terminal_rx) = terminal_agents::channel();
        let inner = Arc::new(Inner {
            permission_consumer: runtime.permission_consumer(),
            terminal_ingress,
            terminal_sequence: AtomicU64::new(1),
            agents: runtime.agent_directory(),
            workspace: config.workspace.clone(),
            profile: runtime.agent_profile(),
            identity: ServiceIdentity {
                service: service.clone(),
                capabilities: config.capabilities,
            },
            requests,
            query_queue,
            hub,
            command_started: Arc::new(Mutex::new(HashMap::new())),
            command_completions: Mutex::new(HashMap::new()),
            query_completions: Mutex::new(HashMap::new()),
            admission: Mutex::new(retirement::Admission::new(sequence)),
        });
        let state = BackendState {
            terminal_agents: HashMap::new(),
            sessions: HashMap::new(),
            workspace: config.workspace,
            runtime,
            files,
            registry,
            published_registry_revision: None,
            outcomes: HashMap::new(),
            order: VecDeque::new(),
            next_preparation: 0,
            session_closes: HashMap::new(),
            workspace_releases: HashMap::new(),
            catalog: SessionCatalog::default(),
            offline_reader: config.offline_reader,
            history_refresh: Default::default(),
            history_recovery: Default::default(),
            deferred_history_reads: HashMap::new(),
            opening: opening::OpeningState::new(),
            prompts: HashMap::new(),
            runtime_intents: HashMap::new(),
            releases: release::ReleaseState::default(),
            queue_controls: HashMap::new(),
            queue_admissions: VecDeque::new(),
            queue_reconciliation: queue_reconciliation::ReconciliationLedger::default(),
            queue_recovery_publication_error: None,
            queue_terminal_order: VecDeque::new(),
            extensions: extension::ExtensionState::default(),
            editor_text: editor_text::EditorTextState::default(),
            command_discoveries: Vec::new(),
            native_commands: HashMap::new(),
            permission_decisions: HashMap::new(),
            inspections: HashMap::new(),
            child_history: Default::default(),
            preparations: Default::default(),
        };
        let worker = LocalBackendWorker {
            terminal_rx,
            inner: Arc::clone(&inner),
            state,
            command_rx,
            query_rx,
            retain_until_close: false,
            #[cfg(test)]
            settled_clock: None,
        };
        (Self { inner }, worker)
    }

    /// Shared, transport-independent handle for UI capabilities.
    pub fn handle(&self) -> BackendHandle {
        Arc::new(Self {
            inner: Arc::clone(&self.inner),
        })
    }

    fn lock_command_completions(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<RequestId, CommandCompletion>> {
        self.inner
            .command_completions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_query_completions(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<RequestId, QueryCompletion>> {
        self.inner
            .query_completions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl Backend for LocalBackend {
    fn new_subagent_inspection_for(
        &self,
        owner: &SessionKey,
        target: octarium_domain::session::subagents::SubagentInspectionTarget,
        lines: usize,
    ) -> Result<octarium_domain::session::subagents::SubagentInspectionRequest, BackendError> {
        if owner.workspace != self.inner.workspace {
            return Err(BackendError::new(
                ErrorCode::WrongBackend,
                "foreign session owner",
            ));
        }
        let Some(directory) = &self.inner.agents else {
            return self.new_subagent_inspection(target, lines);
        };
        directory
            .profile(&owner.session)
            .filter(|profile| {
                profile
                    .capabilities()
                    .supports(octarium_agent_protocol::Capability::SubagentControl)
            })
            .ok_or_else(|| {
                BackendError::new(
                    ErrorCode::Unsupported,
                    "agent does not support active subagent requests",
                )
            })?
            .new_subagent_inspection(target, lines)
            .map_err(|message| BackendError::new(ErrorCode::InvalidInput, message))
    }
    fn new_subagent_steering_for(
        &self,
        owner: &SessionKey,
        target: octarium_domain::session::subagents::observation::ObservationTarget,
        text: String,
    ) -> Result<
        octarium_domain::session::subagents::observation::ObservationSteerRequest,
        BackendError,
    > {
        if owner.workspace != self.inner.workspace {
            return Err(BackendError::new(
                ErrorCode::WrongBackend,
                "foreign session owner",
            ));
        }
        let Some(directory) = &self.inner.agents else {
            return self.new_subagent_steering(target, text);
        };
        directory
            .profile(&owner.session)
            .filter(|profile| {
                profile
                    .capabilities()
                    .supports(octarium_agent_protocol::Capability::SubagentControl)
            })
            .ok_or_else(|| {
                BackendError::new(
                    ErrorCode::Unsupported,
                    "agent does not support active subagent requests",
                )
            })?
            .new_subagent_steering(target, text)
            .map_err(|message| BackendError::new(ErrorCode::InvalidInput, message))
    }
    fn new_subagent_inspection(
        &self,
        target: octarium_domain::session::subagents::SubagentInspectionTarget,
        lines: usize,
    ) -> Result<octarium_domain::session::subagents::SubagentInspectionRequest, BackendError> {
        self.inner
            .profile
            .as_ref()
            .filter(|profile| {
                profile
                    .capabilities()
                    .supports(octarium_agent_protocol::Capability::SubagentControl)
            })
            .ok_or_else(|| {
                BackendError::new(
                    ErrorCode::Unsupported,
                    "agent does not support active subagent requests",
                )
            })?
            .new_subagent_inspection(target, lines)
            .map_err(|message| BackendError::new(ErrorCode::InvalidInput, message))
    }

    fn new_subagent_steering(
        &self,
        target: octarium_domain::session::subagents::observation::ObservationTarget,
        text: String,
    ) -> Result<
        octarium_domain::session::subagents::observation::ObservationSteerRequest,
        BackendError,
    > {
        self.inner
            .profile
            .as_ref()
            .filter(|profile| {
                profile
                    .capabilities()
                    .supports(octarium_agent_protocol::Capability::SubagentControl)
            })
            .ok_or_else(|| {
                BackendError::new(
                    ErrorCode::Unsupported,
                    "agent does not support active subagent requests",
                )
            })?
            .new_subagent_steering(target, text)
            .map_err(|message| BackendError::new(ErrorCode::InvalidInput, message))
    }

    fn permission_consumer(
        &self,
        workspace: &WorkspaceKey,
    ) -> Result<octarium_domain::session::permission::PermissionConsumerGuard, BackendError> {
        if workspace != &self.inner.workspace {
            return Err(BackendError::new(
                ErrorCode::Rejected,
                "permission consumer belongs to another workspace",
            ));
        }
        let admission = self
            .inner
            .admission
            .try_lock()
            .map_err(retirement::lock_error)?;
        admission.require_active()?;
        Ok(self.inner.permission_consumer.acquire())
    }
    fn identity(&self) -> ServiceId {
        self.inner.identity.service.clone()
    }

    fn capabilities(&self) -> Capabilities {
        self.inner.identity.capabilities.clone()
    }

    fn command(&self, command: Command) -> Result<CommandRequest, BackendError> {
        if matches!(
            &command,
            Command::ClaimQueueRecovery { .. } | Command::AcknowledgeQueueRecovery { .. }
        ) {
            return Err(queue_recovery::withdrawn());
        }
        self.admit_owned_command(command, None, None, None)
    }

    fn session_close_command(
        &self,
        command: Command,
        owner: octarium_api::SessionCloseOwner,
    ) -> Result<CommandRequest, BackendError> {
        if !close_ownership::is_session_close(&command) {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "not a session-close command",
            ));
        }
        if owner.is_revoked() {
            return Err(close_ownership::revoked());
        }
        self.admit_owned_command(command, Some(owner), None, None)
    }

    fn permission_decision_command(
        &self,
        command: Command,
        owner: octarium_api::PermissionDecisionOwner,
    ) -> Result<CommandRequest, BackendError> {
        if !matches!(&command, Command::DecidePermission { .. }) {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "not a permission decision",
            ));
        }
        owner
            .admit(|| self.admit_owned_command(command, None, Some(owner.clone()), None))
            .ok_or_else(permissions::withdrawn)?
    }

    fn queue_recovery_consumer(
        &self,
        workspace: &WorkspaceKey,
    ) -> Result<octarium_api::QueueRecoveryConsumer, BackendError> {
        self.new_queue_recovery_consumer(workspace)
    }

    fn queue_recovery_command(
        &self,
        command: Command,
        owner: octarium_api::QueueRecoveryOwner,
    ) -> Result<CommandRequest, BackendError> {
        self.admit_queue_recovery(command, owner)
    }

    fn query(&self, query: Query) -> Result<QueryRequest, BackendError> {
        let mut admission = self
            .inner
            .admission
            .try_lock()
            .map_err(retirement::lock_error)?;
        if admission.retired {
            return admission.query(query, &self.inner.identity.service);
        }
        if admission.retiring && !matches!(query, Query::RequestOutcome { .. }) {
            return Err(retirement::closed());
        }
        let mut completions = self
            .inner
            .query_completions
            .try_lock()
            .map_err(retirement::lock_error)?;
        let (handle, completion) = self.inner.query_queue.admit(query)?;
        completions.insert(handle.id().clone(), completion);
        Ok(handle)
    }

    fn snapshot_subscribe(
        &self,
        _resources: Vec<ResourceKey>,
        wake: Option<octarium_api::events::Wake>,
    ) -> Result<SnapshotSubscription, BackendError> {
        let admission = self
            .inner
            .admission
            .try_lock()
            .map_err(retirement::lock_error)?;
        admission.require_active()?;
        let bootstrap = self
            .inner
            .hub
            .snapshot_subscribe(NonZeroUsize::new(SUBSCRIPTION_CAPACITY).unwrap(), wake)?;
        let mut snapshot = bootstrap.snapshot;
        // The hub captures state, cursor and listener under one lock. Its
        // generic state does not update this embedded cursor during publish.
        snapshot.cursor = bootstrap.cursor;
        Ok(SnapshotSubscription {
            snapshot,
            subscription: bootstrap.subscription,
        })
    }

    fn cancel(&self, request: &RequestId) -> Result<octarium_api::Cancellation, BackendError> {
        self.inner.identity.service.validate_request(request)?;
        if let Some(completion) = self.lock_command_completions().get(request).cloned() {
            return completion.cancel();
        }
        if let Some(completion) = self.lock_query_completions().get(request).cloned() {
            return completion.cancel();
        }
        Err(BackendError::new(
            ErrorCode::NotFound,
            "no retained request with this identity",
        ))
    }
}

impl<A: RuntimeAdapter + 'static> LocalBackendWorker<A> {
    fn log_command_result(
        &self,
        request: &RequestId,
        result: &Result<CommandResult, BackendError>,
        kind: &'static str,
        prompt: bool,
        won: bool,
    ) {
        use crate::instrumentation as log;
        let completion = self
            .inner
            .command_completions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(request)
            .cloned();
        if !won && completion.is_none() {
            return;
        }
        // A lost completion cannot re-label cancellation using a proposed late error.
        let original = if !won {
            completion
                .as_ref()
                .and_then(|completion| match completion.handle().try_poll() {
                    Ok(octarium_api::RequestPoll::Ready(result)) => Some(result),
                    _ => None,
                })
        } else {
            None
        };
        if !won && original.is_none() {
            return;
        }
        let result = original.as_ref().unwrap_or(result);
        if let Some(completion) = &completion
            && !completion.observe_once()
        {
            return;
        }
        let duration = completion
            .as_ref()
            .and_then(CommandCompletion::take_duration);
        if completion.as_ref().is_some_and(CommandCompletion::is_quiet) {
            return;
        }
        let Some(logger) = self.state.runtime.logger() else {
            return;
        };
        let failure = log::command_failure(result);
        let reason = failure.map(log::reason).unwrap_or("none");
        let spec = if !won {
            &log::DISPOSITION
        } else if prompt && (result.is_err() || matches!(result, Ok(CommandResult::Delivered(_)))) {
            match reason {
                "none" => &log::PROMPT_DELIVERED,
                "cancelled" => &log::PROMPT_CANCELLED,
                "superseded" => &log::PROMPT_SUPERSEDED,
                _ => &log::PROMPT_FAILED,
            }
        } else if matches!(reason, "cancelled" | "superseded") {
            &log::DISPOSITION
        } else if failure.is_none()
            && completion
                .as_ref()
                .is_some_and(|c| c.is_restore() && c.operation() == "open_session")
        {
            &log::RESTORE_OPENED
        } else if failure.is_none() {
            &log::OP_COMPLETED
        } else {
            &log::OP_FAILED
        };
        let context = match result {
            Ok(CommandResult::Delivered(receipt)) => log::delivered_context(logger, receipt),
            Ok(CommandResult::RuntimeAttached { lease }) => {
                log::attached_context(logger, request, lease)
            }
            _ => log::request_context(logger, request),
        };
        let operation = self
            .inner
            .command_completions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(request)
            .map(CommandCompletion::operation)
            .unwrap_or("unknown");
        octarium_logging::LogScope::new(logger.clone(), context).run(|| {
            octarium_logging::event!(spec, |f: &mut octarium_logging::EventFields| {
                if let Some(duration) = duration {
                    f.unsigned(
                        "duration_ms",
                        duration.as_millis().min(u64::MAX as u128) as u64,
                    );
                }
                f.label("reason", reason);
                f.label("kind", kind);
                f.label("operation", operation);
                f.label("result", log::result_kind(result));
                f.label(
                    "phase",
                    if completion
                        .as_ref()
                        .is_some_and(|completion| !completion.execution_started())
                    {
                        "admission"
                    } else if prompt {
                        "transport_admission"
                    } else {
                        match kind {
                            "queue" => "queue",
                            "release" => "release",
                            "compaction" => "compaction",
                            "runtime_attachment" => "attachment",
                            _ => "execute",
                        }
                    },
                );
                f.label(
                    "effect",
                    if completion
                        .as_ref()
                        .is_some_and(CommandCompletion::effect_is_none)
                    {
                        "none"
                    } else if failure.is_none() {
                        "confirmed"
                    } else {
                        "uncertain"
                    },
                );
            });
        });
    }
    /// Application-owned scopes retain healthy processes through quiet turns.
    /// Explicit release and physical retirement keep their existing authority.
    pub fn retain_until_explicit_close(&mut self) {
        self.retain_until_close = true;
    }

    /// Advancess the service by one bounded step: apply completed start/stop
    /// lifecycle outcomes, claim one runtime poll batch, route its events
    /// through the owning retained resources, and republish changed session
    /// projections. Returns how many requests were executed, mirroring
    /// [`Self::run_once`], so a caller can loop until both are zero.
    ///
    /// This is the production worker step; the process driver (start/poll/stop
    /// scheduling) lives in the runtime service, and this method only applies
    /// its completed outcomes. It never blocks on the runtime mutex.
    pub fn pump(&mut self) -> usize {
        self.drain_terminal_agents();
        let budget = std::time::Duration::from_millis(4);
        self.advance_queue_controls(std::time::Instant::now());
        self.state.runtime.pause_prompt_delivery(true);
        self.check_prompt_ownership();
        self.state.runtime.tick_startups(std::time::Instant::now());
        self.state.runtime.drain(budget);
        self.collect_prompt_delivery();
        let mut changed = self.sync_session_runtimes();
        // Reuse the existing worker tick, not a separate catalog poller. All
        // resident scopes share this in-memory durable registry authority.
        if self.state.runtime.agent_directory().is_some()
            && let Ok(crate::workspaces::RegistryAccess::Ready((revision, _))) =
                self.state.registry.try_snapshot_with_revision()
            && self.state.published_registry_revision != Some(revision)
            && self.publish_registry().is_ok()
        {
            let mut published = true;
            for id in self.state.sessions.keys().cloned().collect::<Vec<_>>() {
                published &= self.publish_session(&id).is_ok();
            }
            if published {
                self.state.published_registry_revision = Some(revision);
            }
        }
        let events = self.state.runtime.take_events();
        for event in events {
            if let crate::runtime::RuntimeEventKind::PromptDispatched { receipt } = &event.kind {
                // A commit predating close/quarantine must retire unsent-payload
                // custody even when its presentation event is no longer admitted.
                // This helper independently fences exact service-owned generation.
                let id = &event.session_id;
                if self
                    .state
                    .runtime
                    .consume_dispatched_prompt(id, event.generation, receipt)
                    && !changed.contains(id)
                {
                    changed.push(id.clone());
                }
                continue;
            }
            if let crate::runtime::RuntimeEventKind::Response(response) = &event.kind
                && self.project_detached_queue_response(
                    &event.session_id,
                    event.generation,
                    response,
                )
            {
                continue;
            }
            match self.state.runtime.route_event(event) {
                crate::sessions::service::RoutedExecutionEvent::Delivered(event) => {
                    let event = *event;
                    let id = event.session_id.clone();
                    let generation = event.generation;
                    if !self.admit_child_reply(&event) {
                        event.observation.trace(
                            self.state.runtime.logger(),
                            &id.0,
                            generation,
                            "worker",
                            "rejected",
                            ("unknown", "unknown"),
                        );
                        continue;
                    }
                    if !self.state.sessions.contains_key(&id) {
                        event.observation.trace(
                            self.state.runtime.logger(),
                            &id.0,
                            generation,
                            "worker",
                            "rejected",
                            ("unknown", "unknown"),
                        );
                    }
                    let bootstrap_source = matches!(
                        &event.kind,
                        crate::runtime::RuntimeEventKind::HistoryBootstrapEntryUpdated(_)
                    )
                    .then(|| self.prompt_bootstrap_source(&id, generation))
                    .flatten();
                    if let Some(resource) = self.state.sessions.get_mut(&id) {
                        if matches!(
                            resource.runtime_state(),
                            crate::domain::RuntimeState::Crashed { .. }
                        ) {
                            event.observation.trace(
                                self.state.runtime.logger(),
                                &id.0,
                                generation,
                                "worker",
                                "rejected",
                                ("unknown", "unknown"),
                            );
                            continue;
                        }
                        let extension_arrived = matches!(&event.kind,
                            crate::runtime::RuntimeEventKind::Session(pi_event)
                                if matches!(pi_event, octarium_domain::session::event::SessionEvent::ExtensionRequest(_)));
                        let selection_feedback = matches!(&event.kind,
                            crate::runtime::RuntimeEventKind::Session(pi_event)
                                if matches!(pi_event, octarium_domain::session::event::SessionEvent::ThinkingLevelChanged { .. }))
                            && resource.settings.operation.as_ref().is_some_and(|op| {
                                op.stage == crate::sessions::SettingsStage::Synchronizing
                                    && op.state_done
                            });
                        let settled = matches!(&event.kind,
                            crate::runtime::RuntimeEventKind::Session(pi_event)
                                if (matches!(pi_event, octarium_domain::session::event::SessionEvent::AgentSettled)
                                    || matches!(pi_event, octarium_domain::session::event::SessionEvent::SessionLiveness(value) if !value.active && value.subagents_registered)));
                        let editor_text = match &event.kind {
                            crate::runtime::RuntimeEventKind::Session(
                                octarium_domain::session::event::SessionEvent::ExtensionEditorText {
                                    text,
                                    ..
                                },
                            ) => Some(text.clone()),
                            _ => None,
                        };
                        let consumed_request = match &event.kind {
                            crate::runtime::RuntimeEventKind::Session(
                                octarium_domain::session::event::SessionEvent::MessageStart {
                                    message,
                                },
                            ) => self.state.runtime.matching_prompt_images(&id, message),
                            _ => None,
                        };
                        let manual_event = match &event.kind {
                            crate::runtime::RuntimeEventKind::Session(pi_event) => {
                                Some(pi_event.clone())
                            }
                            _ => None,
                        };
                        let observation = event.observation.clone();
                        let routed = resource.route_runtime_event(event);
                        if matches!(routed, crate::sessions::resource::RoutedEvent::Applied) {
                            self.handoff_prompt_bootstrap_source(&id, bootstrap_source, false);
                            if let Some(event) = manual_event {
                                self.observe_manual_compact(&id, generation, &event);
                                self.observe_refresh_snapshot(&id, generation, &event);
                            }
                            if let Some(request) = consumed_request {
                                self.state.runtime.consume_prompt_images(&id, &request);
                            }
                            self.note_applied_settlement(
                                &id,
                                generation,
                                settled,
                                self.settled_now(),
                            );
                        }
                        if extension_arrived
                            && matches!(routed, crate::sessions::resource::RoutedEvent::Applied)
                        {
                            self.state.extensions.arrived(id.clone(), generation);
                        }
                        let editor_updated = editor_text.map(|text| {
                            matches!(routed, crate::sessions::resource::RoutedEvent::Applied)
                                && self.record_editor_text(&id, generation, text)
                        });
                        let updated = match routed {
                            crate::sessions::resource::RoutedEvent::RpcResponse(response) => self
                                .project_observed_session_response(
                                    &id,
                                    generation,
                                    *response,
                                    Some(&observation),
                                ),
                            crate::sessions::resource::RoutedEvent::SelectionChanged(selection) => {
                                self.project_observed_selection_changed(&id, generation, *selection)
                            }
                            crate::sessions::resource::RoutedEvent::PromptDispatched(receipt) => {
                                self.state
                                    .runtime
                                    .consume_dispatched_prompt(&id, generation, &receipt)
                            }
                            crate::sessions::resource::RoutedEvent::Rejected(_) => false,
                            _ => editor_updated.unwrap_or(true),
                        };
                        if selection_feedback && updated {
                            let key = SessionKey {
                                workspace: self.state.workspace.clone(),
                                session: id.clone(),
                            };
                            let _ = self.refresh_attached_settings(&key);
                        }
                        if updated && !changed.contains(&id) {
                            changed.push(id);
                        }
                    }
                }
                crate::sessions::service::RoutedExecutionEvent::Released {
                    observation,
                    code,
                    session_id,
                    generation,
                } => {
                    if let Some(resource) = self.state.sessions.get_mut(&session_id) {
                        let _ = code; // Exit status is transport evidence, not a new crash-classification policy.
                        resource.note_observed_exit(None, &observation);
                        for payload in self.state.runtime.take_retained_prompt_images(&session_id) {
                            resource.drafts_mut().restore_payload(
                                payload.slot,
                                payload.text,
                                payload.images,
                            );
                        }
                        self.state.history_refresh.remove(&session_id);
                        self.state.history_recovery.remove(&session_id);
                        self.state.deferred_history_reads.remove(&session_id);
                        let _ = generation;
                        if !changed.contains(&session_id) {
                            changed.push(session_id);
                        }
                    }
                }
                crate::sessions::service::RoutedExecutionEvent::Rejected => {}
            }
        }
        self.finish_queue_response_drains();
        if self.state.queue_reconciliation.reclaim_withdrawn() {
            let _ = self.publish_queue_recoveries();
        }
        if self.state.queue_recovery_publication_error.is_some()
            && let Err(error) = self.publish_queue_recoveries()
        {
            self.state.queue_recovery_publication_error = Some(error);
        }
        for id in self.sync_session_runtimes() {
            if !changed.contains(&id) {
                changed.push(id);
            }
        }
        self.tick_settings(std::time::Instant::now(), &mut changed);
        self.advance_settings_reads(std::time::Instant::now(), &mut changed);
        self.advance_history_reads(std::time::Instant::now(), &mut changed);
        self.invalidate_opening_transitions(&mut changed);
        self.receive_opening(&mut changed);
        self.advance_runtime_intents();
        self.check_prompt_ownership();
        for (id, resource) in &self.state.sessions {
            let input = resource
                .settings
                .runtime_confirmed
                .then_some(resource.settings.confirmed.as_ref())
                .flatten()
                .and_then(|selection| selection.settings.as_ref())
                .and_then(|facts| facts.input);
            let ready = resource.settings.synchronized
                && resource.settings.operation.is_none()
                && resource.settings.failure.is_none();
            self.state.runtime.set_prompt_input_policy(
                id,
                resource.runtime_generation(),
                input,
                ready,
            );
            let revision = resource
                .settings
                .confirmed
                .as_ref()
                .filter(|_| resource.settings.runtime_confirmed)
                .and_then(|selection| selection.settings.as_ref())
                .map(|facts| facts.revision);
            self.state.runtime.set_queue_dispatch_authority(
                id,
                resource.runtime_generation(),
                revision,
                ready
                    && matches!(
                        resource.close_phase(),
                        crate::sessions::resource::ClosePhase::Open
                    )
                    && !resource.workspace_switch_prepared(),
            );
        }
        self.state.runtime.pause_prompt_delivery(false);
        self.advance_prompts(std::time::Instant::now());
        // Capture a Prompt-owned attempt before synchronization advances its opening fence.
        self.advance_runtime_intents();
        self.collect_prompt_delivery();
        for id in self.sync_session_runtimes() {
            if !changed.contains(&id) {
                changed.push(id);
            }
        }
        self.reconcile_extensions();
        self.expire_inspections(std::time::Instant::now());
        self.tick_child_history(&mut changed);
        self.expire_command_discoveries();
        self.expire_native_commands();
        self.expire_permission_decisions();
        for id in self.reconcile_editor_text() {
            if !changed.contains(&id) {
                changed.push(id);
            }
        }
        for id in changed {
            let _ = self.publish_session(&id);
        }
        self.advance_releases(std::time::Instant::now());
        self.advance_queue_controls(std::time::Instant::now());
        let processed = self.run_once();
        if !self.retain_until_close {
            self.tick_settled_idle(self.settled_now());
        }
        processed
    }

    /// Mirrors each retained resource's runtime slot onto the generation the
    /// runtime service currently owns, so the projected snapshot reports the
    /// exact generation the execution owner attached or released. The resource
    /// remains the projection owner; the service remains the authority.
    fn sync_session_runtimes(&mut self) -> Vec<SessionId> {
        let mut changed = Vec::new();
        let mut attached = Vec::new();
        let ids: Vec<SessionId> = self.state.sessions.keys().cloned().collect();
        for id in ids {
            let service_generation = self.state.runtime.generation(&id);
            let native_session_id = self.state.runtime.native_session_id(&id).cloned();
            let Some(resource) = self.state.sessions.get_mut(&id) else {
                continue;
            };
            if let Some(native) = native_session_id {
                resource.adopt_native_session_id(native);
            }
            match (resource.runtime_generation(), service_generation) {
                (Some(current), Some(live)) if current == live => {}
                (_, Some(live)) => {
                    // History admission/recovery belongs to one runtime lease.
                    // Clear the former generation before bootstrap can coalesce.
                    self.state.deferred_history_reads.remove(&id);
                    self.state.history_refresh.remove(&id);
                    self.state.history_recovery.remove(&id);
                    if resource.runtime_generation().is_some() {
                        resource.note_exit(None);
                    }
                    if resource.attach_runtime(live).is_ok() {
                        attached.push(id.clone());
                    }
                    changed.push(id.clone());
                }
                (Some(current), None) => {
                    resource.settings.invalidate_runtime();
                    if !resource.note_stopped(current) {
                        resource.note_exit(None);
                    }
                    self.state.history_refresh.remove(&id);
                    self.state.history_recovery.remove(&id);
                    self.state.deferred_history_reads.remove(&id);
                    changed.push(id.clone());
                }
                (None, None) => {}
            }
        }
        for session in attached {
            let key = SessionKey {
                workspace: self.state.workspace.clone(),
                session,
            };
            // Attachment invalidates offline/previous-generation capabilities.
            // Begin and stamp the current context before issuing any read; the
            // existing projection owns state -> levels -> coalesced history.
            let _ = self.bootstrap_attached_settings(&key);
        }
        changed
    }
    /// Drain and execute every currently-admitted request. Returns how many
    /// requests were executed.
    pub fn run_once(&mut self) -> usize {
        let mut processed = self.abandon_session_closes();
        processed += self.advance_preparation_admission(std::time::Instant::now());
        for _ in 0..REQUEST_CAPACITY {
            let Ok(admitted) = self.command_rx.try_recv() else {
                break;
            };
            self.execute_command(admitted);
            processed += 1;
        }
        for _ in 0..REQUEST_CAPACITY {
            let Ok(admitted) = self.query_rx.try_recv() else {
                break;
            };
            self.execute_query(admitted);
            processed += 1;
        }
        processed += self.abandon_session_closes();
        self.evict_preparation_outcomes();
        processed
    }

    fn execute_command(&mut self, admitted: AdmittedRequest<Command, CommandResult>) {
        self.collect_prompt_delivery();
        self.advance_queue_controls(std::time::Instant::now());
        let AdmittedRequest {
            payload,
            completion,
        } = admitted;
        let completion = self
            .inner
            .command_completions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(completion.id())
            .cloned()
            .unwrap_or_else(|| {
                CommandCompletion::new(completion, &self.inner.command_started, false)
            });
        let id = completion.id().clone();
        if let Err(error) = self.validate_close_owner(&payload, &completion) {
            self.refuse_preparation(&completion, error);
            return;
        }
        if self.admit_preparation(&payload, completion.clone(), std::time::Instant::now()) {
            return;
        }
        // Pre-execution cancellation is settled here; an already-cancelled
        // request never reaches the service.
        match completion.begin_execution() {
            Ok(true) => {}
            Ok(false) => {
                self.log_command_result(
                    &id,
                    &Err(BackendError::new(ErrorCode::Cancelled, "")),
                    "command",
                    false,
                    false,
                );
                self.state.retain(id, RetainedOutcome::Expired);
                return;
            }
            Err(error) => {
                self.state.retain(id, RetainedOutcome::Command(Err(error)));
                return;
            }
        }
        let extension_scope = match &payload {
            Command::RespondToExtension { lease, .. } => self.validate_lease(lease),
            _ => Ok(()),
        };
        if let Err(error) = extension_scope.and_then(|()| self.queue_mutation_guard(&payload)) {
            completion.mark_no_effect();
            let result = Err(error.clone());
            let won = matches!(completion.complete(result.clone()), Ok(true));
            self.log_command_result(&id, &result, "command", false, won);
            self.state.retain(id, RetainedOutcome::Command(Err(error)));
            return;
        }
        if self.admit_queue_command(&payload, completion.clone()) {
            return;
        }
        if self.defer_opening_command(&payload, completion.clone()) {
            return;
        }
        if self.admit_release_command(&payload, completion.clone()) {
            return;
        }
        if let Command::InspectSubagentObservation { lease, request } = payload {
            self.admit_inspection(
                lease,
                octarium_domain::session::subagents::SubagentInspectionRequest::Observation(
                    request,
                ),
                completion,
            );
            return;
        }
        if let Command::SteerSubagentObservation { lease, request } = payload {
            self.admit_child_steering(lease, request, completion);
            return;
        }
        if let Command::RefreshSubagentObservation { lease } = payload {
            self.admit_observation_refresh(lease, completion);
            return;
        }
        if let Command::CompactSession {
            lease,
            custom_instructions,
        } = payload
        {
            self.admit_compact(lease, custom_instructions, completion);
            return;
        }
        if let Command::DecidePermission {
            lease,
            request,
            decision,
        } = payload
        {
            self.admit_permission_decision(lease, request, decision, completion);
            return;
        }
        if let Command::EnsureSessionRuntime { session } = payload {
            self.admit_runtime_intent(session, completion);
            return;
        }
        if let Command::DiscoverSessionCommands { session } = payload {
            self.admit_command_discovery_intent(session, completion);
            return;
        }
        if let Command::RenameSession { session, name } = payload {
            self.admit_rename(session, name, completion);
            return;
        }
        if let Command::Prompt {
            session,
            text,
            mode,
        } = payload
        {
            self.admit_prompt(session, text, Vec::new(), mode, completion);
            return;
        }
        if let Command::PromptWithImages {
            session,
            text,
            images,
            mode,
        } = payload
        {
            self.admit_prompt(session, text, images, mode, completion);
            return;
        }
        let result = if matches!(
            &payload,
            Command::ClaimQueueRecovery { .. } | Command::AcknowledgeQueueRecovery { .. }
        ) {
            self.apply_queue_recovery(payload, &id, completion.recovery_owner())
        } else {
            self.apply_command(payload, &id)
        };
        self.retain_close_owner(&result, &completion);
        match result {
            Ok(value) => {
                let retained = value.clone();
                let result = Ok(value);
                let won = matches!(completion.complete(result.clone()), Ok(true));
                self.log_command_result(&id, &result, "command", false, won);
                self.state
                    .retain(id, RetainedOutcome::Command(Ok(Box::new(retained))));
            }
            Err(error) => {
                let result = Err(error.clone());
                let won = matches!(completion.complete(result.clone()), Ok(true));
                self.log_command_result(&id, &result, "command", false, won);
                self.state.retain(id, RetainedOutcome::Command(Err(error)));
            }
        }
    }

    fn execute_query(&mut self, admitted: AdmittedRequest<Query, QueryResult>) {
        let AdmittedRequest {
            payload,
            completion,
        } = admitted;
        let id = completion.id().clone();
        match completion.begin_execution() {
            Ok(true) => {}
            Ok(false) => {
                if let Query::PreviewSessionHistory { session, .. } = payload {
                    self.observe_unexecuted_preview(session, completion);
                } else {
                    self.state.retain(id, RetainedOutcome::Expired);
                }
                return;
            }
            Err(error) => {
                self.state.retain(id, RetainedOutcome::Query(Err(error)));
                return;
            }
        }
        if self.defer_opening_query(&payload, completion.clone()) {
            return;
        }
        if let Query::SessionCommands { session } = payload {
            self.admit_command_discovery(session, false, completion);
            return;
        }
        if let Query::SessionCommandCatalog { session } = payload {
            self.admit_command_discovery(session, true, completion);
            return;
        }
        match self.apply_query(payload) {
            Ok(value) => {
                let retained = value.clone();
                let _ = completion.complete(Ok(value));
                self.state
                    .retain(id, RetainedOutcome::Query(Ok(Box::new(retained))));
            }
            Err(error) => {
                let _ = completion.complete(Err(error.clone()));
                self.state.retain(id, RetainedOutcome::Query(Err(error)));
            }
        }
    }

    /// Executes one command against the composed services. Every arm performs
    /// real work; an operation with no composed owner is a typed refusal, never
    /// a fabricated success.
    fn apply_command(
        &mut self,
        command: Command,
        _request: &RequestId,
    ) -> Result<CommandResult, BackendError> {
        match command {
            Command::ClaimQueueRecovery { .. } | Command::AcknowledgeQueueRecovery { .. } => {
                Err(queue_recovery::withdrawn())
            }
            Command::CancelSubagentInspection { lease, request_id } => {
                self.cancel_inspection_discovery(lease, &request_id)
            }
            Command::InspectSubagentObservation { .. }
            | Command::RefreshSubagentObservation { .. }
            | Command::SteerSubagentObservation { .. } => Err(BackendError::new(
                ErrorCode::Unsupported,
                "inspection requires its original completion",
            )),
            Command::OpenSession { session } => self.open_session(session),
            Command::OpenSessionAt {
                session,
                source,
                workspace_root,
            } => self.open_session_at(session, source, workspace_root),
            Command::OpenSessionInitialized {
                session,
                source,
                workspace_root,
                initial,
            } => self.open_session_initialized(session, source, workspace_root, initial),
            Command::CreateSession { workspace } => self.create_session(workspace),
            Command::CreateSessionInitialized { workspace, initial } => {
                self.create_session_initialized(workspace, initial)
            }
            Command::CreateSessionWithProjectAgent { workspace, agent } => {
                self.create_session_with_project_agent(workspace, agent)
            }
            Command::Prompt { .. } | Command::PromptWithImages { .. } => Err(BackendError::new(
                ErrorCode::InvalidInput,
                "prompt requires its admitted completion",
            )),
            Command::RenameSession { .. } => Err(BackendError::new(
                ErrorCode::InvalidInput,
                "rename requires its admitted completion",
            )),
            Command::SetSessionTitle { session, name } => self.set_session_title(session, name),
            Command::EnsureSessionRuntime { .. } | Command::DiscoverSessionCommands { .. } => {
                Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "runtime intent requires its admitted completion",
                ))
            }
            Command::Settings { session, intent } => self.settings(session, intent),
            Command::CompactSession { .. } => Err(BackendError::new(
                ErrorCode::InvalidInput,
                "compact requires original completion",
            )),
            Command::DecidePermission { .. } => Err(BackendError::new(
                ErrorCode::InvalidInput,
                "permission decision requires its original completion",
            )),
            Command::ClearQueue { lease } => self.clear_queue(lease),
            Command::StopWork { lease } => self.stop_work(lease),
            Command::ChangeQueueItem { .. } => Err(BackendError::new(
                ErrorCode::InvalidInput,
                "item mutation requires its original completion",
            )),
            Command::ReleaseSession { lease } => self.release_session(lease),
            Command::PrepareSessionClose { session } => self.prepare_session_close(session),
            Command::PrepareSessionCloseAt {
                session,
                incarnation,
                lease,
            } => self.prepare_session_close_at(session, incarnation, lease),
            Command::PrepareSessionCloseAtBy { .. } | Command::PrepareWorkspaceReleaseBy { .. } => {
                Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "bounded preparation requires its original queued completion",
                ))
            }
            Command::CancelSessionClose { token } => self.cancel_session_close(token),
            Command::CommitSessionClose { token } => self.commit_session_close(token),
            Command::RespondToExtension {
                lease,
                request,
                version,
                answer,
            } => self.respond_to_extension(lease, request, version, answer),
            Command::ArchiveSession {
                session,
                archived_at,
            } => self.archive_session(session, archived_at),
            Command::RestoreSession { session } => self.restore_session(session),
            Command::PrepareWorkspaceRelease { workspace } => {
                self.prepare_workspace_release(workspace)
            }
            Command::ApproveWorkspaceRelease { token, leases } => {
                self.approve_workspace_release(token, leases)
            }
            Command::CancelWorkspaceRelease { token } => self.cancel_workspace_release(token),
            Command::CommitWorkspaceRelease { token } => self.commit_workspace_release(token),
            Command::RegisterProject {
                root,
                display_name,
                description,
            } => self.registry_command(|registry| {
                registry.register_project(root, display_name, description)
            }),
            Command::UpdateProject { project } => {
                self.registry_command(|registry| registry.update_project(project))
            }
            Command::SetProjectAgent { project, agent } => {
                let directory = self.state.runtime.agent_directory().ok_or_else(|| {
                    BackendError::new(ErrorCode::Unsupported, "Agent directory is unavailable")
                })?;
                directory.choose_project(&self.state.registry, &project, &agent)?;
                self.publish_registry()?;
                for id in self.state.sessions.keys().cloned().collect::<Vec<_>>() {
                    self.publish_session(&id)?;
                }
                Ok(CommandResult::Applied { revision: 0 })
            }
            Command::RemoveProject { project } => {
                self.registry_command(|registry| registry.remove_project(&project))
            }
            Command::RegisterWorkspace { definition } => {
                self.registry_command(|registry| registry.register_workspace(definition))
            }
            Command::UpdateWorkspace { definition } => {
                self.registry_command(|registry| registry.update_workspace(definition))
            }
            Command::RemoveWorkspace { workspace } => {
                self.registry_command(|registry| registry.remove_workspace(&workspace.workspace))
            }
            Command::SaveFile {
                file,
                generation,
                text,
                target,
                line_ending,
            } => self.save_file(file, generation, &text, &target, line_ending),
            Command::FlushPersistence => self.flush_persistence(),
        }
    }

    /// Runs one durable registry mutation on the worker and republishes the
    /// registry snapshot to observers under the hub's revision barrier. The
    /// adapter persists each mutation before returning, so a reported identity
    /// is already durable when the event is published.
    fn registry_command(
        &mut self,
        change: impl FnOnce(&WorkspaceRegistryAdapter) -> Result<CommandResult, BackendError>,
    ) -> Result<CommandResult, BackendError> {
        let result = change(&self.state.registry)?;
        self.publish_registry()?;
        Ok(result)
    }

    /// Publishes the current durable registry projection to every observer.
    fn publish_registry(&mut self) -> Result<(), BackendError> {
        let snapshot = self.state.registry.snapshot();
        self.inner.hub.publish(|state| {
            state.registry = snapshot.clone();
            BackendEvent::RegistryChanged(snapshot.clone())
        })?;
        Ok(())
    }

    /// Saves through the composed contained file service. A successful save
    /// advances the file generation so a later stale save is refused; the
    /// result echoes the file, its new generation and the on-disk fingerprint.
    fn save_file(
        &mut self,
        file: octarium_api::identity::FileKey,
        generation: u64,
        text: &str,
        target: &SaveTarget,
        _line_ending: octarium_api::files::LineEnding,
    ) -> Result<CommandResult, BackendError> {
        self.validate_workspace(&file.workspace)?;
        let fingerprint = self.state.files.save(&file, generation, text, target)?;
        Ok(CommandResult::FileSaved {
            file,
            generation: generation + 1,
            fingerprint,
        })
    }

    fn apply_query(&mut self, query: Query) -> Result<QueryResult, BackendError> {
        match query {
            Query::TerminalAgents { workspace } => {
                self.validate_workspace(&workspace)?;
                Ok(QueryResult::TerminalAgents(
                    self.state
                        .terminal_agents
                        .values()
                        .filter(|run| run.in_workspace(&workspace))
                        .map(|run| run.snapshot())
                        .collect(),
                ))
            }
            Query::SessionCommands { .. } | Query::SessionCommandCatalog { .. } => {
                Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "command discovery requires retained completion",
                ))
            }
            Query::Registry => Ok(QueryResult::Registry(self.state.registry.snapshot())),
            Query::Agents => Ok(QueryResult::Agents(
                self.state
                    .runtime
                    .agent_directory()
                    .map(|directory| directory.descriptors())
                    .unwrap_or_default(),
            )),
            Query::ProjectAgentSettings { .. } => Err(BackendError::new(
                ErrorCode::InvalidInput,
                "project settings require retained completion",
            )),
            Query::Session { session } => {
                self.inner
                    .identity
                    .service
                    .validate_workspace(&session.workspace)?;
                let snapshot = self.session_snapshot(&session)?;
                Ok(QueryResult::Session(Box::new(snapshot)))
            }
            Query::ResolveFile { workspace, path } => {
                self.validate_workspace(&workspace)?;
                let key = self.state.files.resolve(&workspace, &path)?;
                Ok(QueryResult::FileResolved(key))
            }
            Query::ListDirectory { workspace, path } => {
                self.validate_workspace(&workspace)?;
                let entries = self.state.files.list_directory(&workspace, path.as_ref())?;
                Ok(QueryResult::Directory(entries))
            }
            Query::PreviewFile { file } => {
                self.validate_workspace(&file.workspace)?;
                let preview = self.state.files.preview(&file)?;
                Ok(QueryResult::Preview(preview))
            }
            Query::LoadFile { file, generation } => {
                self.validate_workspace(&file.workspace)?;
                let text = self.state.files.load(&file, generation)?;
                Ok(QueryResult::FileLoaded { generation, text })
            }
            Query::StatFile { file, generation } => {
                self.validate_workspace(&file.workspace)?;
                let fingerprint = self.state.files.stat(&file, generation)?;
                Ok(QueryResult::FileStat {
                    file,
                    generation,
                    fingerprint,
                })
            }
            Query::RequestOutcome { request } => Ok(QueryResult::RequestOutcome(
                self.preview_request_outcome(&request)?
                    .or_else(|| self.pending_prompt_outcome(&request))
                    .or_else(|| self.pending_runtime_intent_outcome(&request))
                    .or_else(|| self.pending_command_discovery_outcome(&request))
                    .or_else(|| self.pending_inspection_outcome(&request))
                    .or_else(|| self.pending_permission_outcome(&request))
                    .or_else(|| self.pending_release_outcome(&request))
                    .or_else(|| self.pending_queue_outcome(&request))
                    .or_else(|| self.state.outcomes.get(&request).cloned())
                    .unwrap_or(RetainedOutcome::Expired),
            )),
            Query::DiscoverSessions { workspace } => self.discover_sessions(workspace),
            Query::History { session, since } => self.session_history(session, since),
            Query::PreviewSessionHistory { .. } => Err(BackendError::new(
                ErrorCode::InvalidInput,
                "preview requires its original admitted completion",
            )),
            Query::Settings { session } => self.session_settings(session),
            Query::ValidateWorkspaceRelease { token } => self.validate_workspace_release(token),
            Query::WorkspaceReleaseProgress { token } => self.workspace_release_progress(token),
        }
    }

    /// Rejects a resource reference that does not belong to this backend's
    /// workspace scope before any service call.
    fn validate_workspace(&self, key: &WorkspaceKey) -> Result<(), BackendError> {
        self.inner.identity.service.validate_workspace(key)?;
        if key != &self.state.workspace {
            return Err(BackendError::new(
                ErrorCode::WrongBackend,
                "resource belongs to another workspace scope",
            ));
        }
        Ok(())
    }

    fn session_snapshot(&self, key: &SessionKey) -> Result<SessionSnapshot, BackendError> {
        let resource = self
            .state
            .sessions
            .get(&key.session)
            .ok_or_else(|| BackendError::new(ErrorCode::NotOpen, "session is not open"))?;
        let mut snapshot = session_snapshot(
            resource,
            key,
            &self.inner.identity.service,
            self.state.opening.snapshot(&key.session),
            self.extension_version(&key.session),
            self.state.editor_text.snapshot(&key.session),
            !self.session_preparations(key).is_empty(),
        );
        snapshot.queue = self.projected_queue(key);
        snapshot.input_capabilities = self.input_capabilities(&key.session);
        self.decorate_agent_settings(&key.session, &mut snapshot.settings);
        Ok(snapshot)
    }

    pub(crate) fn input_capabilities(
        &self,
        id: &SessionId,
    ) -> Option<octarium_api::snapshots::InputCapabilities> {
        use octarium_agent_protocol::Capability;
        self.state.runtime.session_profile(id).map(|profile| {
            let capabilities = profile.capabilities();
            octarium_api::snapshots::InputCapabilities::new(
                capabilities.supports(Capability::QueueSteering),
                capabilities.supports(Capability::QueueFollowUp),
                capabilities.supports(Capability::Compaction),
            )
            .with_command_targets(capabilities.supports(Capability::CommandTargets))
            .with_queue_resume(capabilities.supports(Capability::QueueResume))
            .with_settings(
                capabilities.supports(Capability::ModelSwitch),
                capabilities.supports(Capability::ThinkingLevels),
            )
        })
    }

    pub(crate) fn decorate_agent_settings(
        &self,
        id: &SessionId,
        settings: &mut octarium_api::snapshots::SettingsSnapshot,
    ) {
        settings.session_settings_required =
            self.state
                .runtime
                .session_profile(id)
                .is_some_and(|profile| {
                    profile.settings_discovery()
                        == octarium_agent_protocol::SettingsDiscovery::Session
                });
        if let Some(directory) = self.state.runtime.agent_directory() {
            settings.agent = directory.key(id).ok().map(|key| key.as_str().to_owned());
            settings.agents = directory.descriptors();
            settings.project = self
                .state
                .registry
                .registered(&self.state.workspace.workspace)
                .map(|(_, project)| project.id);
            settings.project_agent = self
                .state
                .registry
                .registered(&self.state.workspace.workspace)
                .and_then(|(_, project)| {
                    self.state
                        .registry
                        .project_agent(&project.id, directory.default_key().as_str())
                        .ok()
                });
        }
        let key = SessionKey {
            workspace: self.state.workspace.clone(),
            session: id.clone(),
        };
        let resource = self.state.sessions.get(id);
        project_settings_controls(
            settings,
            self.input_capabilities(id),
            resource.map(|resource| resource.conversation()),
            &key,
            resource.is_some_and(|resource| resource.runtime_generation().is_some()),
        );
    }

    /// Whether the composed runtime service retained this identity.
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_idle_stop_pending(&self, session: &SessionKey, generation: u64) -> bool {
        self.validate_session(session).is_ok()
            && self
                .state
                .runtime
                .test_idle_stop_pending(&session.session, generation)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn test_observe_stop(
        &self,
        lease: &octarium_api::identity::RuntimeLease,
    ) -> Option<crate::sessions::service::TestStopObservation> {
        self.validate_session(&lease.session).ok()?;
        self.state.runtime.test_observe_stop(lease)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn test_capture_next_stop(
        &mut self,
        lease: octarium_api::identity::RuntimeLease,
        sender: std::sync::mpsc::SyncSender<crate::sessions::service::WorkerJob>,
    ) {
        self.validate_session(&lease.session)
            .expect("actual retained session");
        self.state.runtime.test_capture_next_stop(lease, sender);
    }

    /// Whether the composed runtime service retained this identity.
    #[cfg(test)]
    pub(crate) fn is_session_open(&self, key: &SessionKey) -> bool {
        self.state.runtime.is_open(&key.session)
    }

    /// Root the composed service captured for an open identity, if any.
    #[cfg(test)]
    pub(crate) fn session_root_of(&self, key: &SessionKey) -> Option<PathBuf> {
        self.state
            .sessions
            .get(&key.session)
            .map(|resource| resource.summary().workspace_root.clone())
    }

    /// Generation currently attached by the composed runtime service.
    #[cfg(test)]
    pub(crate) fn attached_generation(&self, key: &SessionKey) -> Option<u64> {
        self.state.runtime.generation(&key.session)
    }

    /// Test inspection: whether the session's retained conversation projects a
    /// delivered turn or a deferred prompt version.
    #[cfg(test)]
    pub(crate) fn deferred_prompt_version(&self, key: &SessionKey) -> Option<u64> {
        self.state
            .runtime
            .deferred_prompt(&key.session)
            .map(|receipt| receipt.version)
    }

    /// Test seam: replace the offline catalog reader so a failing read path can
    /// be driven deterministically.
    #[cfg(test)]
    pub(crate) fn set_offline_reader(
        &mut self,
        reader: octarium_agent_protocol::ModelCatalogReader,
    ) {
        self.state.offline_reader = reader;
    }
}

/// Build the observer projection of one authoritative session resource. The
/// projection excludes unsubmitted client drafts; the transcript stamps are the
/// production revision's own snapshot.
///
/// The caller supplies the observation scope and the separately owned opening,
/// extension, editor and preparation facts. This immutable projection grants no
/// execution authority and never exposes the resource's mutable state.
pub fn session_snapshot(
    resource: &SessionResource,
    key: &SessionKey,
    service: &ServiceId,
    opening: Option<octarium_api::snapshots::OpeningSnapshot>,
    extension_request_version: Option<octarium_api::identity::ExtensionRequestVersion>,
    editor_text: Option<octarium_api::snapshots::EditorTextObservation>,
    transition_prepared: bool,
) -> SessionSnapshot {
    SessionSnapshot {
        key: key.clone(),
        summary: resource.summary().clone(),
        opening,
        generation: resource.runtime_generation(),
        input_capabilities: None,
        permissions: resource.permissions().to_vec(),
        permission_timeout: resource.permission_timeout().cloned(),
        commands: resource.command_inventory().map(|inventory| {
            octarium_api::snapshots::SessionCommandInventory::new(
                resource.command_inventory_version(),
                inventory
                    .commands
                    .iter()
                    .map(|command| octarium_api::queries::SessionCommand {
                        name: command.name.clone(),
                        description: command.description.clone(),
                        input_hint: command.input_hint.clone(),
                        source: command.source.clone(),
                    })
                    .collect(),
            )
        }),
        transition_prepared,
        extension_request_version,
        editor_text,
        revision: resource.transcript_revision().sources,
        transcript: resource.transcript_revision().snapshot(),
        conversation: resource.conversation().into(),
        settings: settings_snapshot(resource, key, service),
        runtime: resource.runtime_state().clone(),
        queue: Vec::new(),
        queue_state: resource.queue_state(),
    }
}

fn settings_snapshot(
    resource: &SessionResource,
    key: &SessionKey,
    service: &ServiceId,
) -> octarium_api::snapshots::SettingsSnapshot {
    let settings = &resource.settings;
    octarium_api::snapshots::SettingsSnapshot {
        controls: Default::default(),
        agent: None,
        project_agent: None,
        project: None,
        agents: Vec::new(),
        local: settings.local.as_ref().map(selection_from_snapshot),
        recorded_model: settings.recorded_model().map(model_choice),
        recorded: settings
            .recorded
            .as_ref()
            .map(|recorded| octarium_api::snapshots::Selection {
                model: recorded.model.as_ref().map(model_choice),
                selected_model: None,
                thinking: recorded
                    .thinking
                    .as_ref()
                    .map(|level| octarium_api::commands::ThinkingChoice(level.as_str().to_owned())),
            }),
        confirmed: settings
            .runtime_confirmed
            .then_some(settings.confirmed.as_ref())
            .flatten()
            .map(selection_from_snapshot),
        confirmed_lease: settings
            .runtime_confirmed
            .then(|| resource.runtime_generation())
            .flatten()
            .map(|generation| octarium_api::identity::RuntimeLease {
                service: service.clone(),
                session: key.clone(),
                generation,
            }),
        context: settings.context,
        session_settings_required: false,
        session_settings: settings
            .runtime_confirmed
            .then_some(settings.confirmed.as_ref())
            .flatten()
            .and_then(|selection| selection.settings.as_ref())
            .map(|facts| {
                octarium_api::snapshots::SessionSettingsAvailability::new(
                    facts.revision,
                    facts.model_available,
                    facts.thinking_available,
                )
                .with_input(facts.input)
                .with_choices(facts.model_choices.clone(), facts.thinking_choices.clone())
                .with_options(facts.options.clone())
            }),
        models: settings
            .models
            .iter()
            .map(|model| {
                let mut option = model_option(model);
                // Runtime levels take precedence for their exact model; the offline
                // catalog supplies capabilities for other initial model choices.
                let levels = if settings.levels_model.as_ref() == Some(&model.identity()) {
                    Some(&settings.levels)
                } else {
                    settings
                        .local_capabilities
                        .iter()
                        .find(|c| c.model == model.identity())
                        .map(|c| &c.levels)
                };
                option.levels = levels
                    .into_iter()
                    .flatten()
                    .map(|level| octarium_api::commands::ThinkingChoice(level.as_str().to_owned()))
                    .collect();
                option
            })
            .collect(),
        levels_model: settings.levels_model.as_ref().map(model_choice),
        levels: settings
            .levels
            .iter()
            .map(|level| octarium_api::commands::ThinkingChoice(level.as_str().to_owned()))
            .collect(),
        pending: settings.operation.is_some(),
        operation: settings.operation.as_ref().map(|operation| {
            use octarium_api::snapshots::{SettingsProgress, SettingsStage};
            SettingsProgress {
                stage: match operation.stage {
                    crate::sessions::SettingsStage::Loading => SettingsStage::Loading,
                    crate::sessions::SettingsStage::Setting => SettingsStage::Setting,
                    crate::sessions::SettingsStage::Synchronizing => SettingsStage::Synchronizing,
                },
                state_done: operation.state_done,
                levels_done: operation.levels_done,
                history_done: operation.history_done,
            }
        }),
        local_explicit: settings.local_explicit,
        catalog_loading: settings.catalog_loading,
        catalog_loaded: settings.catalog_loaded,
        catalog_error: settings.catalog_error.clone(),
        failure: settings.failure.as_ref().map(|failure| {
            use crate::sessions::SettingsFailureKind;
            let code = match failure.kind {
                SettingsFailureKind::Read => ErrorCode::ReadFailed,
                SettingsFailureKind::Rejected => ErrorCode::Rejected,
                SettingsFailureKind::Sync => ErrorCode::SynchronizationFailed,
                SettingsFailureKind::UnknownOutcome => ErrorCode::UnknownOutcome,
                SettingsFailureKind::Busy => ErrorCode::Busy,
            };
            let mut error = BackendError::new(code, failure.detail.clone());
            error.resource = Some(Box::new(ResourceKey::Session(key.clone())));
            error
        }),
    }
}

fn selection_from_snapshot(
    selection: &octarium_agent_protocol::SessionSelection,
) -> octarium_api::snapshots::Selection {
    octarium_api::snapshots::Selection {
        model: selection.model.as_ref().map(model_choice_from_available),
        selected_model: selection.model.as_ref().map(|model| {
            octarium_api::snapshots::SelectedModel {
                identity: model_choice_from_available(model),
                name: model.name.clone(),
                reasoning: model.reasoning,
                context_window: model_context_window(model),
            }
        }),
        thinking: selection
            .thinking_level
            .as_ref()
            .map(|level| octarium_api::commands::ThinkingChoice(level.as_str().to_owned())),
    }
}

fn model_choice(
    model: &octarium_agent_protocol::ModelIdentity,
) -> octarium_api::commands::ModelChoice {
    octarium_api::commands::ModelChoice {
        provider: model.provider.clone(),
        id: model.id.clone(),
    }
}

fn model_choice_from_available(
    model: &octarium_agent_protocol::AvailableModel,
) -> octarium_api::commands::ModelChoice {
    octarium_api::commands::ModelChoice {
        provider: model.provider.clone(),
        id: model.id.clone(),
    }
}

fn model_option(
    model: &octarium_agent_protocol::AvailableModel,
) -> octarium_api::snapshots::ModelOption {
    octarium_api::snapshots::ModelOption {
        identity: model_choice_from_available(model),
        name: model.name.clone(),
        reasoning: model.reasoning,
        context_window: model_context_window(model),
        // Per-model levels are read from the runtime's level catalog, not the
        // model metadata map; the composed owner fills them on sync.
        levels: Vec::new(),
    }
}

fn model_context_window(model: &octarium_agent_protocol::AvailableModel) -> Option<u64> {
    model
        .metadata
        .get("contextWindow")
        .and_then(serde_json::Value::as_u64)
}

/// Allocates a fresh service identity for one backend lifetime; see
/// [`octarium_api::identity::allocate_service_id`].
pub fn allocate_service_id(backend_id: BackendId) -> ServiceId {
    octarium_api::identity::allocate_service_id_or_panic(backend_id)
}

/// Fallible form used by the backend host, the git controller and desktop
/// startup, which must surface a structured error instead of panicking.
pub fn try_allocate_service_id(backend_id: BackendId) -> Result<ServiceId, BackendError> {
    octarium_api::identity::allocate_service_id(backend_id)
}

#[cfg(test)]
mod tests;

mod child_history;
mod editor_text;
mod extension;
mod history_preview;
mod history_reads;
mod idle;
mod inspection;
mod native_commands;
mod opening;
mod permissions;
mod preparation_admission;
mod prompt;
mod queue_control;
mod queue_reconciliation;
mod release;
mod retirement;
mod runtime_intent;
mod session;
mod session_projection;
mod settings_controls;
pub use settings_controls::project_settings_controls;

/// One live product-close preparation. Captured at prepare time and revalidated
/// before the commit acknowledgement, so an intervening exit or replacement
/// generation cannot satisfy a stale token.
pub(crate) struct SessionClosePreparation {
    pub(crate) session: SessionKey,
    pub(crate) generation: Option<u64>,
    capture: release::SessionCapture,
    token: octarium_api::identity::PreparationToken,
    owner: Option<octarium_api::SessionCloseOwner>,
}

/// One live workspace-release preparation. Captures the exact generation each
/// captured session owned when the release began.
pub(crate) struct WorkspaceReleasePreparation {
    pub(crate) workspace: WorkspaceKey,
    pub(crate) leases: Vec<octarium_api::identity::RuntimeLease>,
    captures: Vec<release::SessionCapture>,
    openings: Vec<octarium_api::commands::PreparedOpening>,
    registry: octarium_api::commands::CapturedRegistryAuthority,
    token: octarium_api::identity::PreparationToken,
    approved: bool,
    committed: bool,
    terminal: Option<Result<CommandResult, BackendError>>,
    observers: Vec<CommandCompletion>,
    progress: octarium_api::snapshots::ReleaseProgress,
}
