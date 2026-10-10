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
