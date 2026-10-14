use super::{ClientObservation, CommandOwner, TypedSessionClient};
use crate::domain::{
    SessionId,
    workspace::{ProjectId, WorkspaceDefinition, WorkspaceId},
};
use minipi_api::{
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
use std::{
    num::NonZeroUsize,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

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

pub(in crate::ui) struct CommandBackend {
    pub(in crate::ui::sessions::controller) service: ServiceId,
    pub(in crate::ui) workspace: WorkspaceKey,
    hub: EventHub<BackendSnapshot, BackendEvent>,
    queue: RequestQueue<Command, CommandResult>,
    receiver: Mutex<RequestReceiver<Command, CommandResult>>,
    query_queue: RequestQueue<Query, QueryResult>,
    query_receiver: Mutex<RequestReceiver<Query, QueryResult>>,
    original_commands: Mutex<std::collections::HashMap<RequestId, Completion<CommandResult>>>,
    close_preparations: Mutex<std::collections::HashSet<RequestId>>,
    pub(in crate::ui::sessions::controller) close_cancellations:
        Mutex<Vec<(RequestId, minipi_api::requests::RequestPhase, Cancellation)>>,
    pub(in crate::ui::sessions::controller) admitted: AtomicUsize,
    busy_bootstrap: AtomicBool,
}

impl CommandBackend {
    pub(in crate::ui::sessions::controller) fn mutate_session(
        &self,
        id: &SessionId,
        mutate: impl FnOnce(&mut minipi_api::snapshots::SessionSnapshot),
    ) {
        self.hub
            .publish(|snapshot| {
                let session = snapshot
                    .sessions
                    .iter_mut()
                    .find(|s| s.key.session == *id)
                    .unwrap();
                mutate(session);
                BackendEvent::SessionChanged(Box::new(session.clone()))
            })
            .unwrap();
    }

    pub(in crate::ui) fn new(capacity: usize) -> Arc<Self> {
        let backend = BackendId::parse("typed-execution").unwrap();
        let service = ServiceId {
            backend: backend.clone(),
            epoch: 61,
        };
        let workspace = WorkspaceKey {
            backend,
            workspace: WorkspaceId::parse("workspace").unwrap(),
        };
        let snapshot = BackendSnapshot {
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
        })
    }
    fn client(self: &Arc<Self>) -> TypedSessionClient {
        let backend: BackendHandle = self.clone();
        TypedSessionClient::new(backend, self.workspace.clone(), None).unwrap()
    }
    pub(in crate::ui) fn session(&self, id: &str) -> SessionKey {
        SessionKey {
            workspace: self.workspace.clone(),
            session: SessionId::new(id),
        }
    }
    pub(in crate::ui) fn lease(&self, id: &str, generation: u64) -> RuntimeLease {
        RuntimeLease {
            service: self.service.clone(),
            session: self.session(id),
            generation,
        }
    }
    pub(in crate::ui) fn next(&self) -> AdmittedRequest<Command, CommandResult> {
        let admitted = self.receiver.lock().unwrap().try_recv().unwrap();
        assert!(admitted.completion.begin_execution().unwrap());
        admitted
    }
    fn publish(&self) {
        self.hub
            .publish(|_| BackendEvent::Diagnostic {
                resource: ResourceKey::Workspace(self.workspace.clone()),
                error: BackendError::new(ErrorCode::ReadFailed, "observation only"),
            })
            .unwrap();
    }

    pub(in crate::ui) fn publish_session(
        &self,
        summary: crate::domain::SessionSummary,
        history_loading: bool,
        failure: Option<BackendError>,
    ) {
        self.publish_session_generation(summary, history_loading, failure, Some(41));
    }

    pub(in crate::ui::sessions::controller) fn publish_session_generation(
        &self,
        summary: crate::domain::SessionSummary,
        history_loading: bool,
        failure: Option<BackendError>,
        generation: Option<u64>,
    ) {
        let snapshot = minipi_api::snapshots::SessionSnapshot {
            key: self.session(&summary.id.0),
            generation,
            summary,
            opening: Some(minipi_api::snapshots::OpeningSnapshot {
                incarnation: 1,
                history_loading,
                history_error: None,
                source_revision: 0,
            }),
            extension_request_version: None,
            editor_text: None,
            revision: 0,
            transcript: crate::domain::session::provenance::TranscriptSnapshot {
                sources: 0,
                stream: 0,
                active: None,
                retained: None,
                completed: Vec::new(),
            },
            conversation: (&crate::domain::ConversationState::default()).into(),
            settings: minipi_api::snapshots::SettingsSnapshot {
                failure,
                catalog_loaded: true,
                ..Default::default()
            },
            runtime: crate::domain::RuntimeState::Idle,
        };
        self.hub
            .publish(|state| {
                state
                    .sessions
                    .retain(|previous| previous.key != snapshot.key);
                state.sessions.push(snapshot.clone());
                BackendEvent::SessionChanged(Box::new(snapshot))
            })
            .unwrap();
    }
}
impl Backend for CommandBackend {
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
            minipi_api::RequestPoll::Pending => RetainedOutcome::Pending(original.phase()?),
            minipi_api::RequestPoll::Ready(result) => {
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
            intent: minipi_api::commands::SettingsIntent::Refresh,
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
