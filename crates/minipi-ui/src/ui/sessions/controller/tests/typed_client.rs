use super::super::typed_client::{ClientObservation, TypedSessionClient};
use super::{
    Duration, EVENT_QUOTA, Instant, SessionId, TestAppContext, diagnostic_event, drain_all, open,
    pi_event, probe, push_event, resource_entity, run_jobs, summary,
};
use crate::domain::workspace::{ProjectId, WorkspaceDefinition, WorkspaceId};
use minipi_api::{
    Backend, BackendError, BackendHandle, BackendId, BackendSnapshot, Cancellation, Capabilities,
    Command, CommandResult, ErrorCode, LocalLifetimePolicy, Query, QueryResult, RequestHandle,
    RequestId, ServiceId, SessionKey, SnapshotSubscription, Wake, WorkspaceKey,
    events::{BackendEvent, Event, EventHub},
    identity::{EventCursor, ResourceKey},
    requests::{AdmittedRequest, RequestQueue, RequestReceiver},
    snapshots::{RegistrySnapshot, SessionRecord},
};
use std::{
    num::NonZeroUsize,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
};

struct CatalogBackend {
    service: ServiceId,
    hub: EventHub<BackendSnapshot, BackendEvent>,
    queue: RequestQueue<Query, QueryResult>,
    receiver: Mutex<RequestReceiver<Query, QueryResult>>,
    capacity: NonZeroUsize,
    snapshots: AtomicUsize,
    queries: AtomicUsize,
    saved_wake: Mutex<Option<Wake>>,
    busy_bootstrap: std::sync::atomic::AtomicBool,
}

impl CatalogBackend {
    fn new(capacity: usize) -> (Arc<Self>, WorkspaceKey) {
        let backend = BackendId::parse("typed-component").unwrap();
        let service = ServiceId {
            backend: backend.clone(),
            epoch: 19,
        };
        let workspace = WorkspaceKey {
            backend,
            workspace: WorkspaceId::parse("typed-workspace").unwrap(),
        };
        let capacity = NonZeroUsize::new(capacity).unwrap();
        let snapshot = BackendSnapshot {
            cursor: EventCursor {
                service: service.clone(),
                revision: 0,
            },
            registry: RegistrySnapshot {
                projects: Vec::new(),
                workspaces: vec![WorkspaceDefinition {
                    id: workspace.workspace.clone(),
                    project_id: ProjectId::from_persisted_path(Path::new("/typed-project"))
                        .unwrap(),
                    name: "Typed project".into(),
                    session_ids: Vec::new(),
                }],
            },
            sessions: Vec::new(),
        };
        let hub = EventHub::new(service.clone(), snapshot);
        let (queue, receiver) = RequestQueue::bounded(service.clone(), capacity);
        (
            Arc::new(Self {
                service,
                hub,
                queue,
                receiver: Mutex::new(receiver),
                capacity,
                snapshots: AtomicUsize::new(0),
                queries: AtomicUsize::new(0),
                saved_wake: Mutex::new(None),
                busy_bootstrap: std::sync::atomic::AtomicBool::new(false),
            }),
            workspace,
        )
    }
    fn handle(self: &Arc<Self>) -> BackendHandle {
        self.clone()
    }
    fn publish(&self, workspace: &WorkspaceKey) -> EventCursor {
        self.hub
            .publish(|_| BackendEvent::Diagnostic {
                resource: ResourceKey::Workspace(workspace.clone()),
                error: BackendError::new(ErrorCode::ReadFailed, "observer diagnostic"),
            })
            .unwrap()
    }
    fn admitted(&self) -> AdmittedRequest<Query, QueryResult> {
        let admitted = self.receiver.lock().unwrap().try_recv().unwrap();
        assert!(admitted.completion.begin_execution().unwrap());
        admitted
    }
}
impl Backend for CatalogBackend {
    fn identity(&self) -> ServiceId {
        self.service.clone()
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            sessions: true,
            settings: false,
            extensions: false,
            files: false,
            file_save: false,
            workspace_registry: true,
            request_capacity: self.capacity,
            subscription_capacity: self.capacity,
            lifetime: LocalLifetimePolicy::desktop(),
        }
    }
    fn command(&self, _: Command) -> Result<RequestHandle<CommandResult>, BackendError> {
        Err(BackendError::new(
            ErrorCode::Unsupported,
            "observer has no commands",
        ))
    }
    fn query(&self, query: Query) -> Result<RequestHandle<QueryResult>, BackendError> {
        let handle = self.queue.submit(query)?;
        self.queries.fetch_add(1, Ordering::SeqCst);
        Ok(handle)
    }
    fn snapshot_subscribe(
        &self,
        resources: Vec<ResourceKey>,
        wake: Option<Wake>,
    ) -> Result<SnapshotSubscription, BackendError> {
        assert_eq!(resources.len(), 1);
        assert!(matches!(resources[0], ResourceKey::Workspace(_)));
        self.snapshots.fetch_add(1, Ordering::SeqCst);
        *self.saved_wake.lock().unwrap() = wake.clone();
        let bootstrap = if self.busy_bootstrap.load(Ordering::SeqCst) {
            let mut result = None;
            self.hub.publish(|_| {
                // Refuse replacement using the actual atomic hub lock.
                result = Some(self.hub.snapshot_subscribe(self.capacity, wake));
                BackendEvent::RegistryChanged(RegistrySnapshot::default())
            })?;
            result.expect("bootstrap attempted under actual lock")?
        } else {
            self.hub.snapshot_subscribe(self.capacity, wake)?
        };
        let mut snapshot = bootstrap.snapshot;
        snapshot.cursor = bootstrap.cursor;
        Ok(SnapshotSubscription {
            snapshot,
            subscription: bootstrap.subscription,
        })
    }
    fn cancel(&self, _: &RequestId) -> Result<Cancellation, BackendError> {
        panic!("observer must not cancel Backend work")
    }
}
fn record(workspace: &WorkspaceKey, id: &str) -> SessionRecord {
    SessionRecord {
        key: SessionKey {
            workspace: workspace.clone(),
            session: SessionId::new(id),
        },
        summary: summary(id),
    }
}
fn code<T>(result: Result<T, BackendError>) -> ErrorCode {
    result.err().expect("expected refusal").code
}

#[test]
fn catalog_completion_wakes_initial_restore_without_events_and_keeps_original_request() {
    let (backend, workspace) = CatalogBackend::new(4);
    let wakes = Arc::new(AtomicUsize::new(0));
    let signal = wakes.clone();
    let mut client = TypedSessionClient::new(
        backend.handle(),
        workspace.clone(),
        Some(Arc::new(move || {
            signal.fetch_add(1, Ordering::SeqCst);
        })),
    )
    .unwrap();
    client.bootstrap().unwrap();
    client.start_catalog(73).unwrap();
    let original = backend.admitted();
    let request = original.completion.id().clone();
    assert!(!client.poll_catalog_completion());
    assert_eq!(wakes.load(Ordering::SeqCst), 0);
    original
        .completion
        .complete(Ok(QueryResult::Sessions(vec![record(
            &workspace, "restored",
        )])))
        .unwrap();
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    assert!(client.poll_catalog_completion());
    let outcome = client.take_catalog().unwrap();
    assert_eq!(outcome.request, request);
    assert_eq!(outcome.generation, 73);
    assert_eq!(
        outcome.result.unwrap()[0].key.session,
        SessionId::new("restored")
    );
    assert!(!client.poll_catalog_completion());
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Empty
    ));
    assert_eq!(backend.queries.load(Ordering::SeqCst), 1);
}

#[test]
fn construction_and_atomic_bootstrap_preserve_exact_identity_and_before_after_events() {
    let (backend, workspace) = CatalogBackend::new(4);
    let before = backend.publish(&workspace);
    let mut client = TypedSessionClient::new(backend.handle(), workspace.clone(), None).unwrap();
    assert_eq!(backend.snapshots.load(Ordering::SeqCst), 0);
    assert_eq!(backend.queries.load(Ordering::SeqCst), 0);
    assert_eq!(client.service(), &backend.service);
    assert_eq!(client.workspace(), &workspace);
    assert_eq!(client.bootstrap().unwrap().cursor, before);
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Empty
    ));
    let after = backend.publish(&workspace);
    let ClientObservation::Event(event) = client.poll_observation().unwrap() else {
        panic!("matching event");
    };
    assert_eq!(event.cursor, after);
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Empty
    ));
    let mut foreign = workspace.clone();
    foreign.backend = BackendId::parse("foreign").unwrap();
    assert_eq!(
        code(TypedSessionClient::new(backend.handle(), foreign, None)),
        ErrorCode::WrongBackend
    );
    let mut absent = workspace;
    absent.workspace = WorkspaceId::parse("absent").unwrap();
    let mut absent = TypedSessionClient::new(backend.handle(), absent, None).unwrap();
    assert_eq!(code(absent.bootstrap()), ErrorCode::NotFound);
}

#[test]
fn global_cursors_filter_scope_and_refuse_foreign_duplicate_or_regressing_events() {
    let (backend, workspace) = CatalogBackend::new(8);
    let mut client = TypedSessionClient::new(backend.handle(), workspace.clone(), None).unwrap();
    client.bootstrap().unwrap();
    let mut other = workspace.clone();
    other.workspace = WorkspaceId::parse("other").unwrap();
    let ignored = backend.publish(&other);
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Ignored
    ));
    let matching = backend.publish(&workspace);
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Event(_)
    ));
    for cursor in [ignored, matching.clone()] {
        assert_eq!(
            code(client.accept_event(Event {
                cursor,
                value: BackendEvent::WorkspaceReleased(workspace.clone())
            })),
            ErrorCode::StaleRevision
        );
    }
    for service in [
        ServiceId {
            epoch: 20,
            ..backend.service.clone()
        },
        ServiceId {
            backend: BackendId::parse("foreign").unwrap(),
            epoch: 19,
        },
    ] {
        let expected = if service.backend == backend.service.backend {
            ErrorCode::StaleService
        } else {
            ErrorCode::WrongBackend
        };
        assert_eq!(
            code(client.accept_event(Event {
                cursor: EventCursor {
                    service,
                    revision: matching.revision + 1
                },
                value: BackendEvent::WorkspaceReleased(workspace.clone())
            })),
            expected
        );
    }
    let next = backend.publish(&workspace);
    let ClientObservation::Event(event) = client.poll_observation().unwrap() else {
        panic!("next event");
    };
    assert_eq!(event.cursor, next);
}

#[test]
fn original_discovery_survives_overflow_actual_busy_resync_and_one_completion() {
    let (backend, workspace) = CatalogBackend::new(1);
    let mut client = TypedSessionClient::new(backend.handle(), workspace.clone(), None).unwrap();
    client.bootstrap().unwrap();
    client.start_catalog(17).unwrap();
    let admitted = backend.admitted();
    assert!(
        matches!(&admitted.payload, Query::DiscoverSessions { workspace: query } if query == &workspace)
    );
    let original = admitted.completion.id().clone();
    assert!(!client.poll_catalog_completion());
    backend.publish(&workspace);
    backend.publish(&workspace);
    backend
        .hub
        .publish(|_| {
            assert_eq!(code(client.poll_observation()), ErrorCode::Busy);
            assert!(!client.poll_catalog_completion());
            BackendEvent::WorkspaceReleased(workspace.clone())
        })
        .unwrap();
    backend.busy_bootstrap.store(true, Ordering::SeqCst);
    assert_eq!(code(client.poll_observation()), ErrorCode::Busy);
    assert_eq!(code(client.poll_observation()), ErrorCode::Busy);
    assert!(!client.poll_catalog_completion());
    assert_eq!(backend.queries.load(Ordering::SeqCst), 1);
    backend.busy_bootstrap.store(false, Ordering::SeqCst);
    let ClientObservation::Snapshot(snapshot) = client.poll_observation().unwrap() else {
        panic!("atomic resync");
    };
    assert_eq!(snapshot.cursor.revision, 5);
    assert_eq!(code(client.start_catalog(18)), ErrorCode::Busy);
    assert_eq!(backend.queries.load(Ordering::SeqCst), 1);
    assert!(
        admitted
            .completion
            .complete(Ok(QueryResult::Sessions(vec![record(&workspace, "saved")])))
            .unwrap()
    );
    assert!(client.poll_catalog_completion());
    assert!(!client.poll_catalog_completion());
    assert_eq!(code(client.start_catalog(18)), ErrorCode::Busy);
    let outcome = client.take_catalog().unwrap();
    assert_eq!(outcome.request, original);
    assert_eq!(outcome.workspace, workspace);
    assert_eq!(outcome.service, backend.service);
    assert_eq!(outcome.generation, 17);
    assert_eq!(
        outcome.result.unwrap()[0].key.session,
        SessionId::new("saved")
    );
    assert!(client.take_catalog().is_none());
    assert!(backend.receiver.lock().unwrap().try_recv().is_err());
    client.start_catalog(18).unwrap();
    assert_ne!(backend.admitted().completion.id(), &original);
    assert_eq!(backend.queries.load(Ordering::SeqCst), 2);
}

#[test]
fn discovery_refuses_wrong_scope_summary_or_variant_and_preserves_original_errors() {
    for case in 0..5 {
        let (backend, workspace) = CatalogBackend::new(4);
        let mut client =
            TypedSessionClient::new(backend.handle(), workspace.clone(), None).unwrap();
        client.start_catalog(9).unwrap();
        let admitted = backend.admitted();
        let original = admitted.completion.id().clone();
        let mut bad = record(&workspace, "saved");
        let error = BackendError::new(ErrorCode::ReadFailed, "verbatim original failure");
        let result = match case {
            0 => {
                bad.key.workspace.workspace = WorkspaceId::parse("other").unwrap();
                Ok(QueryResult::Sessions(vec![bad]))
            }
            1 => {
                bad.key.workspace.backend = BackendId::parse("foreign").unwrap();
                Ok(QueryResult::Sessions(vec![bad]))
            }
            2 => {
                bad.summary.id = SessionId::new("different");
                Ok(QueryResult::Sessions(vec![bad]))
            }
            3 => Ok(QueryResult::Registry(RegistrySnapshot::default())),
            _ => Err(error.clone()),
        };
        admitted.completion.complete(result).unwrap();
        assert!(client.poll_catalog_completion());
        let outcome = client.take_catalog().unwrap();
        assert_eq!(outcome.request, original);
        assert_eq!(outcome.generation, 9);
        let actual = outcome.result.unwrap_err();
        assert_eq!(
            actual.code,
            match case {
                1 => ErrorCode::WrongBackend,
                4 => ErrorCode::ReadFailed,
                _ => ErrorCode::InvalidInput,
            }
        );
        if case == 4 {
            assert_eq!(actual, error);
        }
        assert_eq!(backend.queries.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn closed_and_dropped_observation_preserve_original_work_and_late_wakes_are_harmless() {
    let (backend, workspace) = CatalogBackend::new(4);
    let (tx, rx) = mpsc::sync_channel(1);
    let wake: Wake = Arc::new(move || {
        let _ = tx.try_send(());
    });
    let mut client =
        TypedSessionClient::new(backend.handle(), workspace.clone(), Some(wake)).unwrap();
    client.bootstrap().unwrap();
    let saved = backend.saved_wake.lock().unwrap().clone().unwrap();
    backend.publish(&workspace);
    backend.publish(&workspace);
    assert_eq!(rx.try_recv(), Ok(()));
    assert!(rx.try_recv().is_err());
    client.start_catalog(5).unwrap();
    let admitted = backend.admitted();
    let handle = admitted.completion.handle();
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Event(_)
    ));
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Event(_)
    ));
    backend.hub.close().unwrap();
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Closed
    ));
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Empty
    ));
    assert!(!client.poll_catalog_completion());
    assert_eq!(rx.try_recv(), Ok(()));
    drop(client);
    saved();
    assert!(rx.try_recv().is_err());
    admitted
        .completion
        .complete(Ok(QueryResult::Sessions(Vec::new())))
        .unwrap();
    assert!(matches!(
        handle.try_poll().unwrap(),
        minipi_api::RequestPoll::Ready(Ok(_))
    ));
    assert_eq!(backend.queries.load(Ordering::SeqCst), 1);
}

#[gpui_kit::test]
fn drain_is_bounded_fair_and_keeps_resources_panels_drafts_and_focus(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("retained");
    open(&probe, cx, "retained");
    run_jobs(&probe);
    drain_all(&probe, cx);
    let resource = resource_entity(&probe, &id);
    let panel = probe.controller.borrow().panel(&id).unwrap().clone();
    resource.update(cx, |resource, _| {
        resource.conversation_mut().drafts.prompt = "unsubmitted exact draft".into();
    });
    let (backend, workspace) = CatalogBackend::new(256);
    probe
        .controller
        .borrow_mut()
        .bind_typed_client(backend.handle(), workspace.clone(), None)
        .unwrap();
    probe
        .controller
        .borrow_mut()
        .discover_typed_catalog(27)
        .unwrap();
    let admitted = backend.admitted();
    let original = admitted.completion.id().clone();
    admitted
        .completion
        .complete(Ok(QueryResult::Sessions(vec![record(
            &workspace,
            "catalog-only",
        )])))
        .unwrap();
    for _ in 0..100 {
        backend.publish(&workspace);
        push_event(
            &probe,
            pi_event(&id, 0, diagnostic_event("foreign legacy generation")),
        );
    }
    let result = drain_all(&probe, cx);
    assert_eq!(result.processed, EVENT_QUOTA);
    assert!(result.deferred > 0 && result.needs_frame);
    let outcome = probe.controller.borrow_mut().poll_typed_catalog().unwrap();
    assert_eq!(outcome.request, original);
    assert_eq!(outcome.generation, 27);
    assert_eq!(outcome.result.unwrap().len(), 1);
    assert_eq!(probe.controller.borrow().open_count(), 1);
    assert_eq!(probe.controller.borrow().focused(), Some(&id));
    assert_eq!(
        resource_entity(&probe, &id).entity_id(),
        resource.entity_id()
    );
    assert_eq!(
        probe.controller.borrow().panel(&id).unwrap().entity_id(),
        panel.entity_id()
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource
            .conversation()
            .drafts
            .prompt
            .clone()),
        "unsubmitted exact draft"
    );
    backend.hub.close().unwrap();
    for _ in 0..10 {
        drain_all(&probe, cx);
        run_jobs(&probe);
    }
    assert!(!drain_all(&probe, cx).needs_frame);
    assert_eq!(
        resource_entity(&probe, &id).entity_id(),
        resource.entity_id()
    );
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .stop_calls
            .len(),
        0
    );
    probe.controller.borrow_mut().detach_typed_client();
    assert!(probe.controller.borrow().typed_client_scope().is_none());
    assert_eq!(
        code(probe.controller.borrow_mut().discover_typed_catalog(28)),
        ErrorCode::NotFound
    );
}

#[gpui_kit::test]
fn actual_busy_bootstrap_pending_and_empty_observation_never_spin_frames(cx: &mut TestAppContext) {
    let (probe, cx) = probe(cx);
    let (backend, workspace) = CatalogBackend::new(4);
    backend
        .hub
        .publish(|_| {
            probe
                .controller
                .borrow_mut()
                .bind_typed_client(backend.handle(), workspace.clone(), None)
                .unwrap();
            assert!(!drain_all(&probe, cx).needs_frame);
            BackendEvent::WorkspaceReleased(workspace.clone())
        })
        .unwrap();
    assert_eq!(
        probe.controller.borrow().typed_client_scope(),
        Some((&workspace, &backend.service))
    );
    assert!(drain_all(&probe, cx).needs_frame);
    probe
        .controller
        .borrow_mut()
        .discover_typed_catalog(6)
        .unwrap();
    let admitted = backend.admitted();
    for _ in 0..4 {
        run_jobs(&probe);
        assert!(!drain_all(&probe, cx).needs_frame);
        assert!(probe.controller.borrow_mut().poll_typed_catalog().is_none());
    }
    assert_eq!(backend.queries.load(Ordering::SeqCst), 1);
    admitted
        .completion
        .complete(Ok(QueryResult::Sessions(Vec::new())))
        .unwrap();
    let now = Instant::now();
    assert!(
        probe
            .controller
            .borrow_mut()
            .drain_with_budget(Duration::ZERO, || now, cx)
            .needs_frame
    );
    assert!(probe.controller.borrow_mut().poll_typed_catalog().is_some());
    assert!(!drain_all(&probe, cx).needs_frame);
}

#[test]
fn zero_epoch_and_atomic_foreign_service_bootstrap_are_refused_without_adoption() {
    let (mut backend, workspace) = CatalogBackend::new(4);
    Arc::get_mut(&mut backend).unwrap().service.epoch = 0;
    assert_eq!(
        code(TypedSessionClient::new(
            backend.handle(),
            workspace.clone(),
            None
        )),
        ErrorCode::StaleService
    );
    assert_eq!(backend.snapshots.load(Ordering::SeqCst), 0);
    Arc::get_mut(&mut backend).unwrap().service.epoch = 20;
    let mut client = TypedSessionClient::new(backend.handle(), workspace, None).unwrap();
    assert_eq!(code(client.bootstrap()), ErrorCode::StaleService);
    assert_eq!(code(client.poll_observation()), ErrorCode::StaleService);
    assert_eq!(backend.queries.load(Ordering::SeqCst), 0);
}

#[gpui_kit::test]
fn overflow_atomic_resync_and_zero_budget_leave_retained_client_state_in_place(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = probe(cx);
    let id = SessionId::new("overflow-retained");
    open(&probe, cx, "overflow-retained");
    run_jobs(&probe);
    drain_all(&probe, cx);
    let resource = resource_entity(&probe, &id);
    let panel = probe.controller.borrow().panel(&id).unwrap().clone();
    resource.update(cx, |resource, _| {
        resource.conversation_mut().drafts.prompt = "prompt survives overflow".into();
        resource.conversation_mut().drafts.steer = "steer survives overflow".into();
        resource.conversation_mut().drafts.follow_up = "follow-up survives overflow".into();
    });
    let (backend, workspace) = CatalogBackend::new(1);
    probe
        .controller
        .borrow_mut()
        .bind_typed_client(backend.handle(), workspace.clone(), None)
        .unwrap();
    probe
        .controller
        .borrow_mut()
        .discover_typed_catalog(34)
        .unwrap();
    let admitted = backend.admitted();
    backend.publish(&workspace);
    backend.publish(&workspace);
    backend.busy_bootstrap.store(true, Ordering::SeqCst);
    assert!(!drain_all(&probe, cx).needs_frame);
    backend.busy_bootstrap.store(false, Ordering::SeqCst);
    assert!(drain_all(&probe, cx).needs_frame);
    assert!(probe.controller.borrow_mut().poll_typed_catalog().is_none());
    backend.publish(&workspace);
    let now = Instant::now();
    let result = probe
        .controller
        .borrow_mut()
        .drain_with_budget(Duration::ZERO, || now, cx);
    assert!(result.processed > 0 && result.processed <= EVENT_QUOTA);
    assert_eq!(
        resource_entity(&probe, &id).entity_id(),
        resource.entity_id()
    );
    assert_eq!(
        probe.controller.borrow().panel(&id).unwrap().entity_id(),
        panel.entity_id()
    );
    assert_eq!(probe.controller.borrow().focused(), Some(&id));
    resource.read_with(cx, |resource, _| {
        let drafts = &resource.conversation().drafts;
        assert_eq!(drafts.prompt, "prompt survives overflow");
        assert_eq!(drafts.steer, "steer survives overflow");
        assert_eq!(drafts.follow_up, "follow-up survives overflow");
    });
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .start_calls,
        0
    );
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .stop_calls
            .len(),
        0
    );
    admitted
        .completion
        .complete(Ok(QueryResult::Sessions(Vec::new())))
        .unwrap();
    drain_all(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .poll_typed_catalog()
            .unwrap()
            .request,
        *admitted.completion.id()
    );
    assert_eq!(backend.queries.load(Ordering::SeqCst), 1);
}

#[gpui_kit::test]
fn typed_close_cancellation_waits_for_the_original_preparation(cx: &mut TestAppContext) {
    use super::super::typed_client::tests::CommandBackend;
    use minipi_api::identity::PreparationToken;
    let (probe, cx) = probe(cx);
    let backend = CommandBackend::new(8);
    probe
        .controller
        .borrow_mut()
        .bind_backend_authority(backend.clone(), backend.workspace.clone(), None)
        .unwrap();
    let id = SessionId::new("cancel-before-prepared");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(summary(&id.0), true, None);
    drain_all(&probe, cx);
    let entity = resource_entity(&probe, &id);
    entity.update(cx, |resource, _| {
        resource.set_draft(
            crate::domain::session::DraftMode::Prompt,
            "keep this draft".into(),
        )
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .request_close(&id, Instant::now(), cx),
        Some(super::super::CloseRequest::AwaitDecision)
    );
    let preparation = backend.next();
    assert!(
        matches!(preparation.payload, Command::PrepareSessionCloseAtBy { ref session, incarnation: 1, ref lease, .. } if session == &backend.session(&id.0) && lease == &Some(backend.lease(&id.0, 41)))
    );
    assert!(probe.controller.borrow_mut().cancel_close(&id, cx));
    drain_all(&probe, cx);
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 2);
    {
        let cancellations = backend.close_cancellations.lock().unwrap();
        assert!(!cancellations.is_empty());
        assert!(cancellations.iter().all(|(request, phase, cancellation)| {
            request == preparation.completion.id()
                && *phase == minipi_api::requests::RequestPhase::Executing
                && *cancellation == minipi_api::Cancellation::OutcomeUncertain
        }));
    }
    let token = PreparationToken {
        service: backend.service.clone(),
        sequence: 7,
        revision: 7,
    };
    preparation
        .completion
        .complete(Ok(CommandResult::SessionClosePrepared {
            token: token.clone(),
            session: backend.session(&id.0),
            lease: Some(backend.lease(&id.0, 41)),
        }))
        .unwrap();
    drain_all(&probe, cx);
    let cancel = backend.next();
    assert!(
        matches!(cancel.payload, Command::CancelSessionClose { token: ref original } if original == &token)
    );
    assert!(probe.controller.borrow().is_open(&id));
    cancel
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    drain_all(&probe, cx);
    assert_eq!(resource_entity(&probe, &id).entity_id(), entity.entity_id());
    assert_eq!(
        entity.read_with(cx, |resource, _| resource.close_phase()),
        super::super::ClosePhase::Open
    );
    assert_eq!(
        entity.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "keep this draft"
    );
    assert_eq!(
        entity.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(41)
    );
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 3);
    assert!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .stop_calls
            .is_empty()
    );
    assert_eq!(run_jobs(&probe), 0);
}

#[gpui_kit::test]
fn typed_close_commit_survives_on_close_and_removes_only_after_receipt(cx: &mut TestAppContext) {
    use super::super::typed_client::tests::CommandBackend;
    use minipi_api::identity::PreparationToken;
    let (probe, cx) = probe(cx);
    let backend = CommandBackend::new(8);
    probe
        .controller
        .borrow_mut()
        .bind_backend_authority(backend.clone(), backend.workspace.clone(), None)
        .unwrap();
    let id = SessionId::new("commit-before-prepared");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(summary(&id.0), true, None);
    drain_all(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .request_close(&id, Instant::now(), cx),
        Some(super::super::CloseRequest::AwaitDecision)
    );
    let preparation = backend.next();
    let key = probe.controller.borrow().backend_close_key(&id).unwrap();
    probe
        .controller
        .borrow_mut()
        .commit_close_intent(&key, Instant::now(), cx)
        .unwrap();
    assert!(!probe.controller.borrow_mut().cancel_close_intent(&key, cx));
    let token = PreparationToken {
        service: backend.service.clone(),
        sequence: 8,
        revision: 8,
    };
    preparation
        .completion
        .complete(Ok(CommandResult::SessionClosePrepared {
            token: token.clone(),
            session: backend.session(&id.0),
            lease: Some(backend.lease(&id.0, 41)),
        }))
        .unwrap();
    drain_all(&probe, cx);
    let commit = backend.next();
    assert!(
        matches!(commit.payload, Command::CommitSessionClose { token: ref original } if original == &token)
    );
    assert!(probe.controller.borrow().is_open(&id));
    assert!(!probe.controller.borrow_mut().cancel_close_intent(&key, cx));
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .commit_close_intent(&key, Instant::now(), cx),
        Ok(super::super::StopDirective::AlreadyStopping)
    );
    drain_all(&probe, cx);
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 3);
    commit
        .completion
        .complete(Ok(CommandResult::Released {
            lease: backend.lease(&id.0, 41),
        }))
        .unwrap();
    drain_all(&probe, cx);
    assert!(!probe.controller.borrow().is_open(&id));
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 3);
    assert!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .stop_calls
            .is_empty()
    );
    assert_eq!(run_jobs(&probe), 0);
}

#[gpui_kit::test]
fn typed_close_preserves_uncertain_effects_and_recovers_only_from_original_refusal(
    cx: &mut TestAppContext,
) {
    use super::super::typed_client::tests::CommandBackend;
    use minipi_api::identity::PreparationToken;
    for original_refusal in [false, true] {
        let (probe, cx) = probe(cx);
        let backend = CommandBackend::new(8);
        probe
            .controller
            .borrow_mut()
            .bind_backend_authority(backend.clone(), backend.workspace.clone(), None)
            .unwrap();
        let id = SessionId::new(if original_refusal {
            "refused-original-close"
        } else {
            "uncertain-close-result"
        });
        open(&probe, cx, &id.0);
        backend
            .next()
            .completion
            .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
            .unwrap();
        backend.publish_session(summary(&id.0), true, None);
        drain_all(&probe, cx);
        let entity = resource_entity(&probe, &id);
        entity.update(cx, |resource, _| {
            resource.set_draft(
                crate::domain::session::DraftMode::Prompt,
                "retained through refusal".into(),
            )
        });
        probe
            .controller
            .borrow_mut()
            .request_close(&id, Instant::now(), cx);
        let prepare = backend.next();
        let token = PreparationToken {
            service: backend.service.clone(),
            sequence: 9,
            revision: 9,
        };
        prepare
            .completion
            .complete(Ok(CommandResult::SessionClosePrepared {
                token: token.clone(),
                session: backend.session(&id.0),
                lease: Some(backend.lease(&id.0, 41)),
            }))
            .unwrap();
        drain_all(&probe, cx);
        let key = probe.controller.borrow().backend_close_key(&id).unwrap();
        probe
            .controller
            .borrow_mut()
            .commit_close_intent(&key, Instant::now(), cx)
            .unwrap();
        let commit = backend.next();
        if original_refusal {
            backend.publish_session_generation(summary(&id.0), false, None, Some(42));
            drain_all(&probe, cx);
            commit
                .completion
                .complete(Err(BackendError::new(
                    ErrorCode::StaleGeneration,
                    "original runtime changed",
                )))
                .unwrap();
            drain_all(&probe, cx);
            // The original terminal refusal authorizes a scoped user Cancel;
            // it does not automatically withdraw or replay the preparation.
            assert!(probe.controller.borrow_mut().cancel_close_intent(&key, cx));
            let cancel = backend.next();
            assert!(
                matches!(cancel.payload, Command::CancelSessionClose { token: ref original } if original == &token)
            );
            cancel
                .completion
                .complete(Ok(CommandResult::Applied { revision: 0 }))
                .unwrap();
            drain_all(&probe, cx);
            assert_eq!(backend.admitted.load(Ordering::SeqCst), 4);
            assert!(probe.controller.borrow().backend_close_key(&id).is_none());
            assert_eq!(
                entity.read_with(cx, |resource, _| resource.close_phase()),
                super::super::ClosePhase::Open
            );
            assert_eq!(
                entity.read_with(cx, |resource, _| resource.runtime_generation()),
                Some(42)
            );
        } else {
            // An invalid success can follow real effects. It is not a producer
            // refusal and must not trigger cancellation, release or replay.
            commit
                .completion
                .complete(Ok(CommandResult::Applied { revision: 0 }))
                .unwrap();
            drain_all(&probe, cx);
            assert_eq!(backend.admitted.load(Ordering::SeqCst), 3);
            assert_eq!(
                probe.controller.borrow().backend_close_key(&id),
                Some(key.clone())
            );
            assert!(!probe.controller.borrow_mut().cancel_close_intent(&key, cx));
            assert!(matches!(
                entity.read_with(cx, |resource, _| resource.close_phase()),
                super::super::ClosePhase::Stopping { generation: 41, .. }
            ));
        }
        assert_eq!(resource_entity(&probe, &id).entity_id(), entity.entity_id());
        assert_eq!(
            entity.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
            "retained through refusal"
        );
        assert!(
            probe
                .controller
                .borrow()
                .runtime
                .lock()
                .unwrap()
                .stop_calls
                .is_empty()
        );
        assert_eq!(run_jobs(&probe), 0);
    }
}

#[gpui_kit::test]
fn typed_backend_opening_keeps_explicit_history_provenance(cx: &mut TestAppContext) {
    use super::super::typed_client::tests::CommandBackend;
    use minipi_api::commands::SessionOpenSource;
    for path in [
        Some(std::path::PathBuf::from(
            "/previous-session-root/original.jsonl",
        )),
        None,
    ] {
        let (probe, cx) = probe(cx);
        let backend = CommandBackend::new(8);
        probe
            .controller
            .borrow_mut()
            .bind_backend_authority(backend.clone(), backend.workspace.clone(), None)
            .unwrap();
        let id = SessionId::new("explicit-source");
        let mut original = summary(&id.0);
        original.session_file = path.clone();
        probe.root.update_in(cx, |_, window, cx| {
            probe
                .controller
                .borrow_mut()
                .open_retained(original, window, cx)
        });
        let opening = backend.next();
        let actual = match opening.payload {
            Command::OpenSessionAt {
                session,
                source,
                workspace_root,
            } => {
                assert_eq!(session, backend.session(&id.0));
                assert_eq!(workspace_root, summary(&id.0).workspace_root);
                Some(match source {
                    SessionOpenSource::SavedFile(path) => Some(path),
                    SessionOpenSource::Pathless => None,
                })
            }
            Command::OpenSession { .. } => None,
            _ => panic!("expected a Session opening"),
        };
        assert_eq!(actual, Some(path));
        opening
            .completion
            .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
            .unwrap();
        assert_eq!(run_jobs(&probe), 0);
        assert_eq!(
            probe
                .controller
                .borrow()
                .runtime
                .lock()
                .unwrap()
                .start_calls,
            0
        );
    }
}

#[gpui_kit::test]
fn backend_authority_opens_and_delivers_through_original_handles_without_legacy_jobs(
    cx: &mut TestAppContext,
) {
    use super::super::{CommandFeedback, typed_client::tests::CommandBackend};
    use minipi_api::commands::DeliveryReceipt;
    let (probe, cx) = probe(cx);
    let backend = CommandBackend::new(8);
    probe
        .controller
        .borrow_mut()
        .bind_backend_authority(backend.clone(), backend.workspace.clone(), None)
        .unwrap();
    let id = SessionId::new("backend-parent");
    open(&probe, cx, &id.0);
    assert!(!probe.controller.borrow().initial_sessions_ready());
    let opening = backend.next();
    assert!(
        matches!(opening.payload, Command::OpenSessionAt { ref session, source: minipi_api::commands::SessionOpenSource::Pathless, .. } if session == &backend.session(&id.0))
    );
    let resource = resource_entity(&probe, &id);
    let panel = probe.controller.borrow().panel(&id).unwrap().clone();
    resource.update(cx, |resource, _| {
        resource.set_draft(
            crate::domain::session::DraftMode::Prompt,
            "original submitted text".into(),
        )
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "original submitted text", cx),
        Err(CommandFeedback::Busy)
    );
    opening
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(summary(&id.0), true, None);
    drain_all(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "original submitted text", cx),
        Err(CommandFeedback::Busy)
    );
    backend.publish_session(summary(&id.0), false, None);
    drain_all(&probe, cx);
    assert!(probe.controller.borrow().initial_sessions_ready());
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "original submitted text", cx),
        Err(CommandFeedback::Deferred)
    );
    let original = backend.next();
    let request = original.completion.id().clone();
    assert!(
        matches!(original.payload, Command::PromptWithImages { ref text, ref images, .. } if text == "original submitted text" && images.is_empty())
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "original submitted text", cx),
        Err(CommandFeedback::Busy)
    );
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "original submitted text"
    );
    original
        .completion
        .complete(Ok(CommandResult::Delivered(DeliveryReceipt {
            lease: backend.lease(&id.0, 41),
            request,
            prompt_version: Some(1),
        })))
        .unwrap();
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        ""
    );
    assert_eq!(
        resource_entity(&probe, &id).entity_id(),
        resource.entity_id()
    );
    assert_eq!(
        probe.controller.borrow().panel(&id).unwrap().entity_id(),
        panel.entity_id()
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(41)
    );
    assert_eq!(run_jobs(&probe), 0);
    let controller = probe.controller.borrow();
    let legacy = controller.runtime.lock().unwrap();
    assert_eq!(legacy.start_calls, 0);
    assert!(legacy.commands.is_empty());
    assert!(legacy.stop_calls.is_empty());
    assert!(legacy.extension_calls.is_empty());
    assert!(!controller.poll_in_flight);
}

#[gpui_kit::test]
fn backend_refusal_restores_original_payload_beside_edits_and_preserves_settings_uncertainty(
    cx: &mut TestAppContext,
) {
    use super::super::{CommandFeedback, typed_client::tests::CommandBackend};
    let (probe, cx) = probe(cx);
    let backend = CommandBackend::new(8);
    probe
        .controller
        .borrow_mut()
        .bind_backend_authority(backend.clone(), backend.workspace.clone(), None)
        .unwrap();
    let id = SessionId::new("backend-refusal");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(
        summary(&id.0),
        false,
        Some(BackendError::new(
            ErrorCode::SynchronizationFailed,
            "original uncertainty",
        )),
    );
    drain_all(&probe, cx);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.set_draft(
            crate::domain::session::DraftMode::Prompt,
            "submitted text".into(),
        )
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "submitted text", cx),
        Err(CommandFeedback::Deferred)
    );
    let prompt = backend.next();
    resource.update(cx, |resource, _| {
        resource.set_draft(
            crate::domain::session::DraftMode::Prompt,
            "new user edit".into(),
        )
    });
    prompt
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::Busy,
            "settings outcome uncertain",
        )))
        .unwrap();
    drain_all(&probe, cx);
    resource.read_with(cx, |resource, _| {
        assert_eq!(resource.drafts().prompt, "new user edit\n\nsubmitted text");
        assert_eq!(
            resource.settings.failure.as_ref().unwrap().kind,
            crate::sessions::SettingsFailureKind::Sync
        );
        assert_eq!(
            resource.settings.failure.as_ref().unwrap().detail,
            "original uncertainty"
        );
    });
    assert_eq!(run_jobs(&probe), 0);
    assert_eq!(
        probe
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .start_calls,
        0
    );
}

#[gpui_kit::test]
fn backend_authority_refuses_adoption_over_an_existing_legacy_resource(cx: &mut TestAppContext) {
    use super::super::typed_client::tests::CommandBackend;
    let (probe, cx) = probe(cx);
    open(&probe, cx, "legacy-retained");
    let backend = CommandBackend::new(1);
    let before = resource_entity(&probe, &SessionId::new("legacy-retained"));
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .bind_backend_authority(backend.clone(), backend.workspace.clone(), None)
            .unwrap_err()
            .code,
        ErrorCode::Busy
    );
    assert!(probe.controller.borrow().backend_authority.is_none());
    assert!(probe.controller.borrow().typed_client_scope().is_none());
    assert_eq!(
        resource_entity(&probe, &SessionId::new("legacy-retained")).entity_id(),
        before.entity_id()
    );
}

#[gpui_kit::test]
fn backend_command_adapters_keep_images_exact_drafts_settings_queue_and_editor_ownership(
    cx: &mut TestAppContext,
) {
    use super::super::{CommandFeedback, typed_client::tests::CommandBackend};
    use crate::domain::session::{DraftMode, PromptImage};
    use minipi_api::commands::{
        DeliveryReceipt, QueueControlKind, QueueControlReceipt, QueuedText,
    };
    let (probe, cx) = probe(cx);
    let backend = CommandBackend::new(16);
    probe
        .controller
        .borrow_mut()
        .bind_backend_authority(backend.clone(), backend.workspace.clone(), None)
        .unwrap();
    let id = SessionId::new("typed-payloads");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(summary(&id.0), false, None);
    drain_all(&probe, cx);
    let entity = resource_entity(&probe, &id);
    let image = PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("exact.png".into()),
    };
    let text = "  exact\nUnicode 文  ";
    entity.update(cx, |resource, _| {
        resource.set_draft(DraftMode::Prompt, text.into());
        resource.set_draft_images(DraftMode::Prompt, vec![image.clone()]);
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt_with_images(&id, text, vec![image.clone()], cx),
        Err(CommandFeedback::Deferred)
    );
    let prompt = backend.next();
    assert!(
        matches!(prompt.payload, Command::PromptWithImages { ref text, ref images, .. } if text == "  exact\nUnicode 文  " && images == std::slice::from_ref(&image))
    );
    entity.update(cx, |resource, _| {
        resource.set_draft(DraftMode::Prompt, "later edit".into())
    });
    prompt
        .completion
        .complete(Ok(CommandResult::Delivered(DeliveryReceipt {
            lease: backend.lease(&id.0, 41),
            request: prompt.completion.id().clone(),
            prompt_version: Some(1),
        })))
        .unwrap();
    drain_all(&probe, cx);
    entity.read_with(cx, |resource, _| {
        assert_eq!(resource.drafts().prompt, "later edit");
        assert_eq!(
            resource.draft_images(DraftMode::Prompt),
            std::slice::from_ref(&image)
        );
    });
    for intent in [
        crate::sessions::SettingsIntent::Refresh,
        crate::sessions::SettingsIntent::Retry,
        crate::sessions::SettingsIntent::Thinking(crate::pi::protocol::ThinkingLevel::High),
    ] {
        probe
            .controller
            .borrow_mut()
            .settings_intent(&id, intent, cx);
        let setting = backend.next();
        assert!(
            matches!(setting.payload, Command::Settings { ref session, .. } if session == &backend.session(&id.0))
        );
        setting
            .completion
            .complete(Ok(CommandResult::Applied { revision: 0 }))
            .unwrap();
        drain_all(&probe, cx);
    }
    probe
        .controller
        .borrow_mut()
        .send(&id, serde_json::json!({"type":"clear_queue"}))
        .unwrap();
    let clear = backend.next();
    assert!(
        matches!(clear.payload, Command::ClearQueue { ref lease } if lease == &backend.lease(&id.0, 41))
    );
    let original = clear.completion.id().clone();
    clear
        .completion
        .complete(Ok(CommandResult::QueueControlled(QueueControlReceipt {
            kind: QueueControlKind::ClearQueue,
            lease: backend.lease(&id.0, 41),
            request: original.clone(),
            operation: original,
            clear: Ok(QueuedText {
                steering: vec![" queued 文 ".into()],
                steering_images: vec![image.clone()],
                ..Default::default()
            }),
            abort: None,
        })))
        .unwrap();
    drain_all(&probe, cx);
    entity.read_with(cx, |resource, _| {
        assert_eq!(resource.drafts().steer, " queued 文 ");
        assert_eq!(
            resource.draft_images(DraftMode::Steer),
            std::slice::from_ref(&image)
        );
    });
    let lease = backend.lease(&id.0, 41);
    backend.mutate_session(&id, |snapshot| {
        snapshot.editor_text = Some(minipi_api::snapshots::EditorTextObservation {
            lease: lease.clone(),
            version: minipi_api::identity::EditorTextVersion::new(
                std::num::NonZeroU64::new(1).unwrap(),
            ),
            text: "editor 文".into(),
        });
        snapshot.extension_request_version =
            Some(minipi_api::identity::ExtensionRequestVersion::new(
                std::num::NonZeroU64::new(1).unwrap(),
            ));
        snapshot.conversation.pending_extension_request = Some(super::ExtensionRequest {
            id: "typed-dialog".into(),
            method: super::ExtensionMethod::Input,
            title: None,
            message: None,
            options: Vec::new(),
            placeholder: None,
            prefill: None,
            timeout_ms: None,
            raw: serde_json::json!({}),
        });
    });
    drain_all(&probe, cx);
    assert_eq!(
        entity.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "editor 文"
    );
    probe
        .controller
        .borrow_mut()
        .respond_to_extension(
            &id,
            serde_json::json!({"value":"  exact reply 文  "}),
            Instant::now(),
            cx,
        )
        .unwrap();
    let answer = backend.next();
    assert!(
        matches!(answer.payload, Command::RespondToExtension { ref lease, ref request, ref answer, .. } if lease == &backend.lease(&id.0, 41) && request == "typed-dialog" && answer == &minipi_api::commands::ExtensionAnswer::Text("  exact reply 文  ".into()))
    );
    answer
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    drain_all(&probe, cx);
    assert_eq!(run_jobs(&probe), 0);
    let controller = probe.controller.borrow();
    let legacy = controller.runtime.lock().unwrap();
    assert_eq!(legacy.start_calls, 0);
    assert!(legacy.commands.is_empty());
    assert!(legacy.extension_calls.is_empty());
    assert!(legacy.stop_calls.is_empty());
}
