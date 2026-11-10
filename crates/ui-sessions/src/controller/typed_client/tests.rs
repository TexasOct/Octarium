use std::{
    num::NonZeroUsize,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use octarium_api::{
    Backend, BackendError, BackendHandle, BackendId, BackendSnapshot, Cancellation, Capabilities,
    Command, CommandResult, ErrorCode, LocalLifetimePolicy, Query, QueryResult, RequestHandle,
    RequestId, ServiceId, SessionKey, SnapshotSubscription, Wake, WorkspaceKey,
    commands::{DeliveryReceipt, PromptMode},
    events::{BackendEvent, EventHub},
    identity::{EventCursor, PreparationToken, ResourceKey, RuntimeLease},
    requests::{
        AdmittedRequest, Completion, RequestQueue, RequestReceiver, RequestSequence,
        RetainedOutcome,
    },
    snapshots::RegistrySnapshot,
};

use super::{ClientObservation, CommandOwner, TypedSessionClient};
use crate::domain::{
    SessionId,
    workspace::{ProjectId, WorkspaceDefinition, WorkspaceId},
};

#[test]
fn permission_response_interest_tracks_a_usable_shared_client_not_subscription_replacement() {
    let backend = CommandBackend::new(4);
    let mut first = backend.client();
    assert_eq!(backend.permission_consumer.current(), None);
    first.bootstrap().unwrap();
    let epoch = backend.permission_consumer.current().unwrap();
    let mut second = backend.client();
    second.bootstrap().unwrap();
    first.refresh_observations();
    assert_eq!(backend.permission_consumer.current(), Some(epoch));
    first.bootstrap().unwrap();
    assert_eq!(backend.permission_consumer.current(), Some(epoch));
    drop(second);
    assert_eq!(backend.permission_consumer.current(), Some(epoch));
    backend.hub.close().unwrap();
    assert!(matches!(
        first.poll_observation().unwrap(),
        ClientObservation::Closed
    ));
    assert_eq!(backend.permission_consumer.current(), None);
    drop(first);
}

#[test]
fn pending_permission_registration_keeps_observations_live_without_early_authority() {
    let backend = CommandBackend::new(4);
    backend.permission_pending.store(true, Ordering::SeqCst);
    let mut client = backend.client();
    client.bootstrap().unwrap();
    assert_eq!(backend.permission_requests.load(Ordering::SeqCst), 1);
    assert!(backend.permission_consumer.current().is_none());
    backend.publish();
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Event(_)
    ));
    client.refresh_observations();
    client.bootstrap().unwrap();
    assert_eq!(backend.permission_requests.load(Ordering::SeqCst), 1);
    assert!(backend.permission_consumer.current().is_none());
    backend.permission_pending.store(false, Ordering::SeqCst);
    client.poll_observation().unwrap();
    assert!(backend.permission_consumer.current().is_some());
    drop(client);
    assert!(backend.permission_consumer.current().is_none());
}

#[test]
fn terminal_observation_withdraws_pending_permission_registration_without_reopening_it() {
    for termination in ["closed", "released", "refused", "dropped"] {
        let backend = CommandBackend::new(4);
        backend.permission_pending.store(true, Ordering::SeqCst);
        let mut client = backend.client();
        client.bootstrap().unwrap();
        match termination {
            "closed" => {
                backend.close_observations();
                assert!(matches!(
                    client.poll_observation().unwrap(),
                    ClientObservation::Closed
                ));
            }
            "released" => {
                backend.publish_event(BackendEvent::WorkspaceReleased(backend.workspace.clone()));
                assert!(matches!(
                    client.poll_observation().unwrap(),
                    ClientObservation::Event(_)
                ));
            }
            "refused" => {
                backend
                    .permission_poll_failure
                    .store(true, Ordering::SeqCst);
                assert_eq!(
                    client.poll_observation().err().unwrap().code,
                    ErrorCode::ReadFailed
                );
            }
            "dropped" => {}
            _ => unreachable!(),
        }
        if termination != "dropped" {
            assert_eq!(backend.permission_withdrawals.load(Ordering::SeqCst), 1);
            backend.permission_pending.store(false, Ordering::SeqCst);
            let _ = client.poll_observation();
            assert_eq!(backend.permission_requests.load(Ordering::SeqCst), 1);
            assert!(backend.permission_consumer.current().is_none());
        }
        if termination == "released" || termination == "refused" {
            backend
                .permission_poll_failure
                .store(false, Ordering::SeqCst);
            client.refresh_observations();
            client.bootstrap().unwrap();
            assert_eq!(backend.permission_requests.load(Ordering::SeqCst), 2);
            assert!(backend.permission_consumer.current().is_some());
        }
        drop(client);
        assert_eq!(backend.permission_withdrawals.load(Ordering::SeqCst), 1);
        assert!(backend.permission_consumer.current().is_none());
    }
}

#[test]
fn typed_command_completion_wakes_without_a_session_event() {
    let backend = CommandBackend::new(4);
    let wakes = Arc::new(AtomicUsize::new(0));
    let signal = wakes.clone();
    let mut client = TypedSessionClient::new(
        backend.clone(),
        backend.workspace.clone(),
        Some(Arc::new(move || {
            signal.fetch_add(1, Ordering::SeqCst);
        })),
    )
    .unwrap();
    let request = client
        .command(Command::RenameSession {
            session: backend.session("one"),
            name: "client title".into(),
        })
        .unwrap();
    let original = backend.next();
    assert_eq!(wakes.load(Ordering::SeqCst), 0);
    original
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    assert!(client.poll_commands(2));
    assert_eq!(client.take_command().unwrap().request, request);
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 1);
}

#[test]
fn coalesced_fresh_stop_keeps_each_request_and_the_first_operation() {
    let backend = CommandBackend::new(8);
    let mut client = backend.client();
    let lease = backend.lease("one", 41);
    let original = backend
        .command(Command::ClearQueue {
            lease: lease.clone(),
        })
        .unwrap();
    backend
        .next()
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::DeadlineExceeded,
            "clear held",
        )))
        .unwrap();
    let first = client
        .command(Command::StopWork {
            lease: lease.clone(),
        })
        .unwrap();
    let second = client
        .command(Command::StopWork {
            lease: lease.clone(),
        })
        .unwrap();
    for request in [&first, &second] {
        let admitted = backend.next();
        assert_eq!(admitted.completion.id(), request);
        admitted
            .completion
            .complete(Ok(CommandResult::StopAfterQueueReconciliation {
                request: request.clone(),
                operation: first.clone(),
                lease: lease.clone(),
                observed: octarium_api::commands::QueueRecoveryKey {
                    operation: original.id().clone(),
                    lease: lease.clone(),
                },
                abort: None,
                error: None,
            }))
            .unwrap();
    }
    assert!(client.poll_commands(8));
    for _ in 0..2 {
        let outcome = client.take_command().unwrap();
        assert!(outcome.correlated);
        assert!(
            matches!(outcome.result, Ok(CommandResult::StopAfterQueueReconciliation { operation, .. }) if operation == first)
        );
    }
}

#[test]
fn remote_queue_item_observer_keeps_the_stable_backend_operation() {
    let backend = CommandBackend::new(8);
    let mut client = backend.client();
    let lease = backend.lease("one", 41);
    let operation = RequestId {
        service: backend.identity(),
        sequence: 19,
    };
    let item = octarium_api::identity::QueueItemId::new(
        lease.clone(),
        std::num::NonZeroU64::new(1).unwrap(),
    );
    for wrong_observer in [false, true] {
        let request = client
            .command(Command::ChangeQueueItem {
                lease: lease.clone(),
                item: item.clone(),
                action: octarium_api::commands::QueueItemAction::Delete,
            })
            .unwrap();
        let mut observer = request.clone();
        if wrong_observer {
            observer.sequence += 1;
        }
        backend
            .next()
            .completion
            .complete(Ok(CommandResult::QueueItemChanged(
                octarium_api::commands::QueueItemReceipt {
                    request: observer,
                    operation: operation.clone(),
                    lease: lease.clone(),
                    item: item.clone(),
                    action: octarium_api::commands::QueueItemAction::Delete,
                    disposition: octarium_api::commands::QueueItemDisposition::Applied,
                    recovery: Vec::new(),
                    error: None,
                },
            )))
            .unwrap();
        assert!(client.poll_commands(8));
        let outcome = client.take_command().unwrap();
        assert_eq!(outcome.result.is_ok(), !wrong_observer);
        if let Ok(CommandResult::QueueItemChanged(receipt)) = outcome.result {
            assert_eq!(receipt.operation, operation);
            assert_eq!(receipt.request, request);
        }
    }
}

#[test]
fn fresh_opening_discards_old_lookahead_and_retains_the_original_command() {
    let backend = CommandBackend::new(4);
    let mut client = backend.client();
    client.bootstrap().unwrap();
    backend.publish();
    let old = client.poll_observation().unwrap();
    assert!(matches!(old, ClientObservation::Event(_)));
    client.retain_observation(old);
    let request = client
        .command(Command::Prompt {
            session: backend.session("one"),
            text: "original".into(),
            mode: PromptMode::Prompt,
        })
        .unwrap();
    let original = backend.next();
    backend.busy_bootstrap.store(true, Ordering::SeqCst);
    client.refresh_observations();
    assert!(client.buffered.is_none());
    assert!(client.subscription.is_none());
    assert_eq!(
        client.poll_observation().err().unwrap().code,
        ErrorCode::Busy
    );
    assert!(!client.poll_commands(2));
    backend.busy_bootstrap.store(false, Ordering::SeqCst);
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Snapshot(_)
    ));
    original
        .completion
        .complete(Ok(CommandResult::Delivered(DeliveryReceipt {
            request: request.clone(),
            lease: backend.lease("one", 41),
            prompt_version: Some(1),
        })))
        .unwrap();
    assert!(client.poll_commands(2));
    let result = client.take_command().unwrap();
    assert_eq!(result.request, request);
    assert!(matches!(result.result, Ok(CommandResult::Delivered(_))));
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 1);
}

pub(crate) struct CommandBackend {
    pub(in crate::controller) service: ServiceId,
    pub(crate) workspace: WorkspaceKey,
    hub: EventHub<BackendSnapshot, BackendEvent>,
    queue: RequestQueue<Command, CommandResult>,
    receiver: Mutex<RequestReceiver<Command, CommandResult>>,
    query_queue: RequestQueue<Query, QueryResult>,
    query_receiver: Mutex<RequestReceiver<Query, QueryResult>>,
    original_commands: Mutex<std::collections::HashMap<RequestId, Completion<CommandResult>>>,
    close_preparations: Mutex<std::collections::HashSet<RequestId>>,
    pub(in crate::controller) close_cancellations: Mutex<
        Vec<(
            RequestId,
            octarium_api::requests::RequestPhase,
            Cancellation,
        )>,
    >,
    pub(in crate::controller) admitted: AtomicUsize,
    busy_bootstrap: AtomicBool,
    permission_consumer: octarium_domain::session::permission::PermissionConsumer,
    permission_pending: Arc<AtomicBool>,
    permission_poll_failure: Arc<AtomicBool>,
    permission_requests: AtomicUsize,
    permission_withdrawals: Arc<AtomicUsize>,
    pub(in crate::controller) recovery_owners: Mutex<Vec<octarium_api::QueueRecoveryOwner>>,
    pub(in crate::controller) command_scopes: Mutex<Vec<Option<octarium_logging::OperationOrigin>>>,
}

#[allow(
    dead_code,
    reason = "harness for the reference-only controller tests; the compiled subset uses a smaller surface"
)]
impl CommandBackend {
    pub(in crate::controller) fn publish_recoveries(
        &self,
        recoveries: Vec<octarium_api::commands::QueueRecoverySnapshot>,
    ) {
        self.hub
            .publish(|snapshot| {
                snapshot.queue_recoveries = recoveries;
                BackendEvent::QueueRecoveriesChanged
            })
            .unwrap();
    }
    pub(in crate::controller) fn mutate_session(
        &self,
        id: &SessionId,
        mutate: impl FnOnce(&mut octarium_api::snapshots::SessionSnapshot),
    ) {
        self.hub
            .publish(|snapshot| {
                let session = snapshot
                    .sessions
                    .iter_mut()
                    .find(|s| s.key.session == *id)
                    .unwrap();
                mutate(Arc::make_mut(session));
                BackendEvent::SessionChanged(session.clone())
            })
            .unwrap();
    }

    pub(crate) fn new(capacity: usize) -> Arc<Self> {
        let backend = BackendId::parse("typed-execution").unwrap();
        Self::for_workspace(
            capacity,
            WorkspaceKey {
                backend,
                workspace: WorkspaceId::parse("workspace").unwrap(),
            },
        )
    }

    pub(crate) fn for_workspace(capacity: usize, workspace: WorkspaceKey) -> Arc<Self> {
        let service = ServiceId {
            backend: workspace.backend.clone(),
            epoch: 61,
        };
        let snapshot = BackendSnapshot {
            terminal_agents: Vec::new(),
            queue_recoveries: Vec::new(),
            cursor: EventCursor {
                service: service.clone(),
                revision: 0,
            },
            registry: RegistrySnapshot {
                projects: Vec::new(),
                workspaces: vec![WorkspaceDefinition {
                    id: workspace.workspace.clone(),
                    project_id: ProjectId::from_persisted_path(Path::new("/workspace")).unwrap(),
                    name: "Typed project".into(),
                    session_ids: Vec::new(),
                }],
            },
            sessions: Vec::new(),
        };
        let hub = EventHub::new(service.clone(), snapshot);
        let sequence = RequestSequence::new(service.clone());
        let (queue, receiver) = RequestQueue::bounded_with_sequence(
            sequence.clone(),
            NonZeroUsize::new(capacity).unwrap(),
        );
        let (query_queue, query_receiver) =
            RequestQueue::bounded_with_sequence(sequence, NonZeroUsize::new(capacity).unwrap());
        Arc::new(Self {
            service,
            workspace,
            hub,
            queue,
            receiver: Mutex::new(receiver),
            query_queue,
            query_receiver: Mutex::new(query_receiver),
            original_commands: Mutex::new(Default::default()),
            close_preparations: Mutex::new(Default::default()),
            close_cancellations: Mutex::new(Default::default()),
            admitted: AtomicUsize::new(0),
            busy_bootstrap: AtomicBool::new(false),
            permission_consumer: Default::default(),
            permission_pending: Arc::new(AtomicBool::new(false)),
            permission_poll_failure: Arc::new(AtomicBool::new(false)),
            permission_requests: AtomicUsize::new(0),
            permission_withdrawals: Arc::new(AtomicUsize::new(0)),
            recovery_owners: Mutex::new(Vec::new()),
            command_scopes: Mutex::new(Vec::new()),
        })
    }
    fn client(self: &Arc<Self>) -> TypedSessionClient {
        let backend: BackendHandle = self.clone();
        TypedSessionClient::new(backend, self.workspace.clone(), None).unwrap()
    }
    pub(crate) fn session(&self, id: &str) -> SessionKey {
        SessionKey {
            workspace: self.workspace.clone(),
            session: SessionId::new(id),
        }
    }
    pub(crate) fn lease(&self, id: &str, generation: u64) -> RuntimeLease {
        RuntimeLease {
            service: self.service.clone(),
            session: self.session(id),
            generation,
        }
    }
    pub(crate) fn next(&self) -> AdmittedRequest<Command, CommandResult> {
        self.try_next().expect("expected an admitted command")
    }
    /// Drop the actual receiver backing the service queue. This produces a
    /// synchronous Closed admission while retaining already-issued completions.
    pub(crate) fn close_command_admission(&self) {
        let (_sender, disconnected) =
            RequestQueue::bounded(self.service.clone(), NonZeroUsize::new(1).unwrap());
        *self.receiver.lock().unwrap() = disconnected;
    }
    pub(crate) fn try_next(&self) -> Option<AdmittedRequest<Command, CommandResult>> {
        let admitted = self.receiver.lock().unwrap().try_recv().ok()?;
        assert!(admitted.completion.begin_execution().unwrap());
        Some(admitted)
    }
    fn publish(&self) {
        self.hub
            .publish(|_| BackendEvent::Diagnostic {
                resource: ResourceKey::Workspace(self.workspace.clone()),
                error: BackendError::new(ErrorCode::ReadFailed, "observation only"),
            })
            .unwrap();
    }

    pub(in crate::controller) fn publish_event(&self, event: BackendEvent) {
        self.hub.publish(|_| event).unwrap();
    }

    pub(in crate::controller) fn close_observations(&self) {
        self.hub.close().unwrap();
    }

    pub(crate) fn publish_session(
        &self,
        summary: crate::domain::SessionSummary,
        history_loading: bool,
        failure: Option<BackendError>,
    ) {
        self.publish_session_generation(summary, history_loading, failure, Some(41));
    }

    pub(crate) fn publish_session_generation(
        &self,
        summary: crate::domain::SessionSummary,
        history_loading: bool,
        failure: Option<BackendError>,
        generation: Option<u64>,
    ) {
        let snapshot = octarium_api::snapshots::SessionSnapshot {
            key: self.session(&summary.id.0),
            generation,
            input_capabilities: Some(octarium_api::snapshots::InputCapabilities::new(
                true, true, true,
            )),
            permissions: Vec::new(),
            permission_timeout: None,
            commands: None,
            transition_prepared: false,
            summary,
            opening: Some(octarium_api::snapshots::OpeningSnapshot {
                incarnation: 1,
                history_loading,
                history_error: None,
                source_revision: 0,
            }),
            extension_request_version: None,
            editor_text: None,
            queue: Vec::new(),
            queue_state: None,
            revision: 0,
            transcript: crate::domain::session::provenance::TranscriptSnapshot {
                sources: 0,
                stream: 0,
                active: None,
                retained: None,
                completed: Vec::new(),
            },
            conversation: (&crate::domain::ConversationState::default()).into(),
            settings: octarium_api::snapshots::SettingsSnapshot {
                failure,
                catalog_loaded: true,
                ..Default::default()
            },
            runtime: crate::domain::RuntimeState::Idle,
        };
        let snapshot = Arc::new(snapshot);
        self.hub
            .publish(|state| {
                state
                    .sessions
                    .retain(|previous| previous.key != snapshot.key);
                state.sessions.push(snapshot.clone());
                BackendEvent::SessionChanged(snapshot)
            })
            .unwrap();
    }
}
impl Backend for CommandBackend {
    fn queue_recovery_consumer(
        &self,
        workspace: &WorkspaceKey,
    ) -> Result<octarium_api::QueueRecoveryConsumer, BackendError> {
        assert_eq!(workspace, &self.workspace);
        let queue = self.queue.clone();
        let owner = octarium_api::QueueRecoveryOwner::default();
        self.recovery_owners.lock().unwrap().push(owner.clone());
        let release = owner.clone();
        Ok(octarium_api::QueueRecoveryConsumer::new(
            move |command| {
                assert!(matches!(
                    &command,
                    Command::ClaimQueueRecovery { .. } | Command::AcknowledgeQueueRecovery { .. }
                ));
                owner
                    .admit(|| queue.submit(command))
                    .expect("live fixture consumer")
            },
            move || release.revoke(),
        ))
    }
    fn permission_consumer(
        &self,
        workspace: &WorkspaceKey,
    ) -> Result<octarium_domain::session::permission::PermissionConsumerGuard, BackendError> {
        self.service.validate_workspace(workspace)?;
        Ok(self.permission_consumer.acquire())
    }
    fn request_permission_consumer(
        &self,
        workspace: &WorkspaceKey,
        _wake: Option<Wake>,
    ) -> Result<octarium_api::PermissionConsumerRequest, BackendError> {
        self.service.validate_workspace(workspace)?;
        self.permission_requests.fetch_add(1, Ordering::SeqCst);
        if !self.permission_pending.load(Ordering::SeqCst) {
            return Ok(octarium_api::PermissionConsumerRequest::ready(
                self.permission_consumer.acquire(),
            ));
        }
        let pending = self.permission_pending.clone();
        let failure = self.permission_poll_failure.clone();
        let consumer = self.permission_consumer.clone();
        let withdrawals = self.permission_withdrawals.clone();
        Ok(octarium_api::PermissionConsumerRequest::new(
            move || {
                if failure.load(Ordering::SeqCst) {
                    return Err(BackendError::new(
                        ErrorCode::ReadFailed,
                        "permission registration refused",
                    ));
                }
                Ok((!pending.load(Ordering::SeqCst)).then(|| consumer.acquire()))
            },
            move || {
                withdrawals.fetch_add(1, Ordering::SeqCst);
            },
        ))
    }
    fn new_subagent_inspection(
        &self,
        target: octarium_domain::session::subagents::SubagentInspectionTarget,
        lines: usize,
    ) -> Result<octarium_domain::session::subagents::SubagentInspectionRequest, BackendError> {
        use octarium_domain::session::subagents::{
            SubagentInspectionRequest, SubagentInspectionTarget,
        };
        let request = match target {
            SubagentInspectionTarget::Observation(target) => {
                crate::pi::protocol::subagents::observation::new_inspection_request(target, lines)
                    .map(SubagentInspectionRequest::Observation)
            }
        };
        request.map_err(|message| BackendError::new(ErrorCode::InvalidInput, message))
    }

    fn new_subagent_steering(
        &self,
        target: octarium_domain::session::subagents::observation::ObservationTarget,
        text: String,
    ) -> Result<
        octarium_domain::session::subagents::observation::ObservationSteerRequest,
        BackendError,
    > {
        crate::pi::protocol::subagents::observation::new_steer_request(target, text)
            .map_err(|message| BackendError::new(ErrorCode::InvalidInput, message))
    }

    fn identity(&self) -> ServiceId {
        self.service.clone()
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            sessions: true,
            settings: true,
            extensions: true,
            files: false,
            file_save: false,
            workspace_registry: false,
            request_capacity: NonZeroUsize::new(256).unwrap(),
            subscription_capacity: NonZeroUsize::new(1).unwrap(),
            lifetime: LocalLifetimePolicy::desktop(),
        }
    }
    fn command(&self, command: Command) -> Result<RequestHandle<CommandResult>, BackendError> {
        self.command_scopes
            .lock()
            .unwrap()
            .push(octarium_logging::LogScope::capture().map(|scope| scope.origin()));
        let close_preparation = matches!(&command, Command::PrepareSessionCloseAtBy { .. });
        let (handle, completion) = self.queue.admit(command)?;
        self.original_commands
            .lock()
            .unwrap()
            .insert(handle.id().clone(), completion);
        if close_preparation {
            self.close_preparations
                .lock()
                .unwrap()
                .insert(handle.id().clone());
        }
        self.admitted.fetch_add(1, Ordering::SeqCst);
        Ok(handle)
    }
    fn query(&self, query: Query) -> Result<RequestHandle<QueryResult>, BackendError> {
        let Query::RequestOutcome { ref request } = query else {
            panic!("command completion must not rediscover or replace an original request");
        };
        self.service.validate_request(request)?;
        let originals = self.original_commands.lock().unwrap();
        let original = originals
            .get(request)
            .expect("query must address an owned original command");
        // Predecessor unit fixture: correlate the actual original Completion,
        // including its phase/result, rather than inventing admission evidence.
        let outcome = match original.handle().try_poll()? {
            octarium_api::RequestPoll::Pending => RetainedOutcome::Pending(original.phase()?),
            octarium_api::RequestPoll::Ready(result) => {
                RetainedOutcome::Command(result.map(Box::new))
            }
        };
        let handle = self.query_queue.submit(query)?;
        let admitted = self.query_receiver.lock().unwrap().try_recv().unwrap();
        assert!(admitted.completion.begin_execution()?);
        admitted
            .completion
            .complete(Ok(QueryResult::RequestOutcome(outcome)))?;
        Ok(handle)
    }
    fn snapshot_subscribe(
        &self,
        _: Vec<ResourceKey>,
        wake: Option<Wake>,
    ) -> Result<SnapshotSubscription, BackendError> {
        let bootstrap = if self.busy_bootstrap.load(Ordering::SeqCst) {
            let mut captured = None;
            self.hub.publish(|snapshot| {
                captured = Some(
                    self.hub
                        .snapshot_subscribe(NonZeroUsize::new(1).unwrap(), wake),
                );
                BackendEvent::RegistryChanged(snapshot.registry.clone())
            })?;
            captured.unwrap()?
        } else {
            self.hub
                .snapshot_subscribe(NonZeroUsize::new(1).unwrap(), wake)?
        };
        let mut snapshot = bootstrap.snapshot;
        snapshot.cursor = bootstrap.cursor;
        Ok(SnapshotSubscription {
            snapshot,
            subscription: bootstrap.subscription,
        })
    }
    fn cancel(&self, request: &RequestId) -> Result<Cancellation, BackendError> {
        self.service.validate_request(request)?;
        assert!(
            self.close_preparations.lock().unwrap().contains(request),
            "observation replacement cannot cancel admitted execution"
        );
        // Use the actual original phase. next() already began execution in the
        // late-token control, so cancellation is OutcomeUncertain; execution
        // alone is not downstream acceptance and no outcome is fabricated.
        let original = self
            .original_commands
            .lock()
            .unwrap()
            .get(request)
            .cloned()
            .expect("exact original close preparation");
        let phase = original.phase()?;
        let cancellation = original.cancel()?;
        self.close_cancellations
            .lock()
            .unwrap()
            .push((request.clone(), phase, cancellation));
        Ok(cancellation)
    }
}

#[test]
fn original_prompt_completion_survives_busy_resync_and_is_observed_once() {
    let backend = CommandBackend::new(8);
    let mut client = backend.client();
    client.bootstrap().unwrap();
    let session = backend.session("parent");
    let original = client
        .command(Command::Prompt {
            session: session.clone(),
            text: "exact original prompt".into(),
            mode: PromptMode::Prompt,
        })
        .unwrap();
    let admitted = backend.next();
    assert_eq!(admitted.completion.id(), &original);
    assert!(
        matches!(admitted.payload, Command::Prompt { ref text, .. } if text == "exact original prompt")
    );
    assert!(!client.poll_commands(16));
    backend.publish();
    backend.publish();
    backend.busy_bootstrap.store(true, Ordering::SeqCst);
    assert_eq!(
        client.poll_observation().err().unwrap().code,
        ErrorCode::Busy
    );
    assert!(!client.poll_commands(16));
    backend.busy_bootstrap.store(false, Ordering::SeqCst);
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Snapshot(_)
    ));
    admitted
        .completion
        .complete(Ok(CommandResult::Delivered(DeliveryReceipt {
            lease: backend.lease("parent", 41),
            request: original.clone(),
            prompt_version: Some(7),
        })))
        .unwrap();
    assert!(client.poll_commands(16));
    let outcome = client.take_command().unwrap();
    assert_eq!(outcome.request, original);
    assert!(matches!(outcome.owner, CommandOwner::Prompt(key) if key == session));
    let CommandResult::Delivered(receipt) = outcome.result.unwrap() else {
        panic!("original delivery receipt")
    };
    assert_eq!(receipt.lease, backend.lease("parent", 41));
    assert_eq!(receipt.prompt_version, Some(7));
    assert!(!client.poll_commands(16));
    assert!(client.take_command().is_none());
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 1);
    assert!(backend.receiver.lock().unwrap().try_recv().is_err());
}

#[test]
fn pending_open_does_not_starve_later_failure_or_replay_after_subscription_close() {
    let backend = CommandBackend::new(8);
    let mut client = backend.client();
    client.bootstrap().unwrap();
    let first = client
        .command(Command::OpenSession {
            session: backend.session("slow"),
        })
        .unwrap();
    let opening = backend.next();
    let second = client
        .command(Command::Settings {
            session: backend.session("ready"),
            intent: octarium_api::commands::SettingsIntent::Refresh,
        })
        .unwrap();
    let settings = backend.next();
    let failure = BackendError::new(
        ErrorCode::SynchronizationFailed,
        "original failed synchronization",
    );
    settings.completion.complete(Err(failure.clone())).unwrap();
    assert!(!client.poll_commands(1));
    assert!(client.poll_commands(1));
    let outcome = client.take_command().unwrap();
    assert_eq!(outcome.request, second);
    assert_eq!(outcome.result.unwrap_err(), failure);
    backend.hub.close().unwrap();
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Closed
    ));
    assert!(!client.poll_commands(16));
    opening
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session("slow"))))
        .unwrap();
    assert!(client.poll_commands(16));
    assert_eq!(client.take_command().unwrap().request, first);
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 2);
}

#[test]
fn wrong_scope_and_full_receipt_capacity_refuse_before_backend_admission() {
    let backend = CommandBackend::new(1);
    let mut client = backend.client();
    let mut foreign = backend.session("foreign");
    foreign.workspace.workspace = WorkspaceId::parse("other").unwrap();
    assert_eq!(
        client
            .command(Command::OpenSession { session: foreign })
            .unwrap_err()
            .code,
        ErrorCode::Denied
    );
    assert_eq!(
        client.command(Command::FlushPersistence).unwrap_err().code,
        ErrorCode::Unsupported
    );
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 0);
    let first = client
        .command(Command::OpenSession {
            session: backend.session("s"),
        })
        .unwrap();
    assert_eq!(
        client
            .command(Command::OpenSession {
                session: backend.session("s")
            })
            .unwrap_err()
            .code,
        ErrorCode::QueueFull
    );
    let admitted = backend.next();
    admitted
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session("s"))))
        .unwrap();
    assert!(client.poll_commands(1));
    for _ in 1..256 {
        client
            .command(Command::OpenSession {
                session: backend.session("s"),
            })
            .unwrap();
        backend
            .next()
            .completion
            .complete(Ok(CommandResult::SessionOpened(backend.session("s"))))
            .unwrap();
        assert!(client.poll_commands(1));
    }
    assert_eq!(
        client
            .command(Command::OpenSession {
                session: backend.session("s")
            })
            .unwrap_err()
            .code,
        ErrorCode::Backpressure
    );
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 256);
    assert_eq!(client.take_command().unwrap().request, first);
    client
        .command(Command::OpenSession {
            session: backend.session("s"),
        })
        .unwrap();
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 257);
}

#[test]
fn close_results_must_match_the_original_preparation_and_exact_generation() {
    let backend = CommandBackend::new(8);
    let mut client = backend.client();
    let session = backend.session("parent");
    let token = PreparationToken {
        service: backend.service.clone(),
        sequence: 9,
        revision: 9,
    };
    assert_eq!(
        client
            .command(Command::CommitSessionClose {
                token: token.clone()
            })
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    client
        .command(Command::PrepareSessionClose {
            session: session.clone(),
        })
        .unwrap();
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionClosePrepared {
            token: token.clone(),
            session: session.clone(),
            lease: Some(backend.lease("parent", 41)),
        }))
        .unwrap();
    assert!(client.poll_commands(1));
    client.take_command().unwrap().result.unwrap();
    let mut changed = token.clone();
    changed.revision = 10;
    assert_eq!(
        client
            .command(Command::CommitSessionClose { token: changed })
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    let commit = client
        .command(Command::CommitSessionClose {
            token: token.clone(),
        })
        .unwrap();
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::Released {
            lease: backend.lease("parent", 42),
        }))
        .unwrap();
    assert!(client.poll_commands(1));
    let rejected = client.take_command().unwrap();
    assert_eq!(rejected.request, commit);
    assert_eq!(
        rejected.result.unwrap_err().code,
        ErrorCode::StaleGeneration
    );
    // A refused result retains cancellation authority for the original preparation.
    client
        .command(Command::CancelSessionClose {
            token: token.clone(),
        })
        .unwrap();
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    client.poll_commands(1);
    client.take_command().unwrap().result.unwrap();
    assert_eq!(
        client
            .command(Command::CommitSessionClose { token })
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 3);
}

#[test]
fn a_delivery_for_another_request_or_session_cannot_clear_the_original_draft() {
    for wrong_session in [false, true] {
        let backend = CommandBackend::new(1);
        let mut client = backend.client();
        let original = client
            .command(Command::Prompt {
                session: backend.session("parent"),
                text: "keep this draft".into(),
                mode: PromptMode::Prompt,
            })
            .unwrap();
        let admitted = backend.next();
        let receipt = DeliveryReceipt {
            lease: backend.lease(
                if wrong_session {
                    "replacement"
                } else {
                    "parent"
                },
                41,
            ),
            request: if wrong_session {
                original.clone()
            } else {
                RequestId {
                    sequence: original.sequence + 1,
                    ..original.clone()
                }
            },
            prompt_version: Some(1),
        };
        admitted
            .completion
            .complete(Ok(CommandResult::Delivered(receipt)))
            .unwrap();
        assert!(client.poll_commands(1));
        let outcome = client.take_command().unwrap();
        assert_eq!(outcome.request, original);
        assert_eq!(outcome.result.unwrap_err().code, ErrorCode::InvalidInput);
        assert_eq!(backend.admitted.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn command_discovery_retains_the_original_observer_and_rejects_foreign_results() {
    for invalid in [
        None,
        Some("service"),
        Some("session"),
        Some("workspace"),
        Some("generation"),
        Some("result"),
    ] {
        let backend = CommandBackend::new(1);
        let wakes = Arc::new(AtomicUsize::new(0));
        let signal = wakes.clone();
        let mut client = TypedSessionClient::new(
            backend.clone(),
            backend.workspace.clone(),
            Some(Arc::new(move || {
                signal.fetch_add(1, Ordering::SeqCst);
            })),
        )
        .unwrap();
        client.bootstrap().unwrap();
        let session = backend.session("discovery-owner");
        let request = client
            .command(Command::DiscoverSessionCommands {
                session: session.clone(),
            })
            .unwrap();
        let admitted = backend.next();
        assert_eq!(admitted.completion.id(), &request);
        assert!(
            matches!(admitted.payload, Command::DiscoverSessionCommands { session: actual } if actual == session)
        );
        assert!(!client.poll_commands(1));
        client.refresh_observations();
        assert!(matches!(
            client.poll_observation().unwrap(),
            ClientObservation::Snapshot(_)
        ));
        let mut lease = backend.lease("discovery-owner", 41);
        match invalid {
            Some("service") => lease.service.epoch += 1,
            Some("session") => lease.session.session = SessionId::new("another-session"),
            Some("workspace") => {
                lease.session.workspace.workspace = WorkspaceId::parse("other").unwrap()
            }
            Some("generation") => lease.generation = 0,
            Some("result") | None => {}
            _ => unreachable!(),
        }
        let result = if invalid == Some("result") {
            // An intermediate attachment is not the final discovery result.
            CommandResult::RuntimeAttached {
                lease: lease.clone(),
            }
        } else {
            CommandResult::SessionCommandsDiscovered {
                lease: lease.clone(),
                commands: vec!["actual".into()],
            }
        };
        let before = wakes.load(Ordering::SeqCst);
        admitted.completion.complete(Ok(result)).unwrap();
        assert_eq!(wakes.load(Ordering::SeqCst), before + 1);
        assert!(client.poll_commands(1));
        let outcome = client.take_command().unwrap();
        assert_eq!(outcome.request, request);
        assert!(
            matches!(outcome.owner, CommandOwner::DiscoverCommands(actual) if actual == session)
        );
        assert_eq!(outcome.correlated, invalid.is_none(), "{invalid:?}");
        if invalid.is_some() {
            assert!(outcome.result.is_err());
        } else {
            assert!(
                matches!(outcome.result.unwrap(), CommandResult::SessionCommandsDiscovered { lease: actual, commands } if actual == lease && commands.len() == 1)
            );
        }
        assert!(!client.poll_commands(1));
        assert!(client.take_command().is_none());
        assert_eq!(backend.admitted.load(Ordering::SeqCst), 1);
        assert!(backend.receiver.lock().unwrap().try_recv().is_err());
    }
}

#[test]
fn runtime_attachment_retains_its_original_handle_and_wake_across_busy_resync() {
    let backend = CommandBackend::new(4);
    let wakes = Arc::new(AtomicUsize::new(0));
    let signal = wakes.clone();
    let mut client = TypedSessionClient::new(
        backend.clone(),
        backend.workspace.clone(),
        Some(Arc::new(move || {
            signal.fetch_add(1, Ordering::SeqCst);
        })),
    )
    .unwrap();
    client.bootstrap().unwrap();
    let session = backend.session("attachment-owner");
    let request = client
        .command(Command::EnsureSessionRuntime {
            session: session.clone(),
        })
        .unwrap();
    let admitted = backend.next();
    assert_eq!(admitted.completion.id(), &request);
    assert!(
        matches!(admitted.payload, Command::EnsureSessionRuntime { session: actual } if actual == session)
    );
    assert!(!client.poll_commands(8));
    backend.busy_bootstrap.store(true, Ordering::SeqCst);
    client.refresh_observations();
    assert_eq!(
        client.poll_observation().err().unwrap().code,
        ErrorCode::Busy
    );
    assert!(!client.poll_commands(8));
    backend.busy_bootstrap.store(false, Ordering::SeqCst);
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Snapshot(_)
    ));
    // A protocol result exercises correlation; this peer establishes no native
    // startup or semantic Running state.
    let lease = backend.lease("attachment-owner", 41);
    let before = wakes.load(Ordering::SeqCst);
    admitted
        .completion
        .complete(Ok(CommandResult::RuntimeAttached {
            lease: lease.clone(),
        }))
        .unwrap();
    assert_eq!(wakes.load(Ordering::SeqCst), before + 1);
    assert!(client.poll_commands(8));
    let outcome = client.take_command().unwrap();
    assert_eq!(outcome.request, request);
    assert!(matches!(outcome.owner, CommandOwner::EnsureRuntime(actual) if actual == session));
    assert!(outcome.correlated);
    let CommandResult::RuntimeAttached { lease: actual } = outcome.result.unwrap() else {
        panic!("original runtime attachment result")
    };
    assert_eq!(actual, lease);
    assert!(!client.poll_commands(8));
    assert!(client.take_command().is_none());
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 1);
    assert!(backend.receiver.lock().unwrap().try_recv().is_err());
}

#[test]
fn runtime_attachment_rejects_foreign_zero_and_non_attachment_results() {
    for invalid in ["service", "session", "workspace", "generation", "result"] {
        let backend = CommandBackend::new(1);
        let mut client = backend.client();
        let session = backend.session("attachment-owner");
        let request = client
            .command(Command::EnsureSessionRuntime {
                session: session.clone(),
            })
            .unwrap();
        let admitted = backend.next();
        let mut lease = backend.lease("attachment-owner", 41);
        match invalid {
            "service" => lease.service.epoch += 1,
            "session" => lease.session.session = SessionId::new("another-session"),
            "workspace" => lease.session.workspace.workspace = WorkspaceId::parse("other").unwrap(),
            "generation" => lease.generation = 0,
            "result" => {}
            _ => unreachable!(),
        }
        let result = if invalid == "result" {
            CommandResult::Applied { revision: 0 }
        } else {
            CommandResult::RuntimeAttached { lease }
        };
        admitted.completion.complete(Ok(result)).unwrap();
        assert!(client.poll_commands(1));
        let outcome = client.take_command().unwrap();
        assert_eq!(outcome.request, request);
        assert!(matches!(outcome.owner, CommandOwner::EnsureRuntime(actual) if actual == session));
        assert!(!outcome.correlated, "{invalid}");
        assert!(outcome.result.is_err(), "{invalid}");
        assert!(!client.poll_commands(1));
        assert!(client.take_command().is_none());
        assert_eq!(backend.admitted.load(Ordering::SeqCst), 1);
        assert!(backend.receiver.lock().unwrap().try_recv().is_err());
    }
}
