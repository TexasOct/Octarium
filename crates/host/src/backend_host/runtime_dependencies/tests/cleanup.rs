//! Real directory cleanup must survive boxed/reserved service composition.
use std::{
    num::NonZeroUsize,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

use octarium_agent_protocol::*;
use octarium_api::{BackendId, WorkspaceKey};

use super::*;
use crate::{
    persistence::{DraftStore, SessionBinding, UiMetadataStore},
    sessions::{WorkerSpawner, service::RuntimeService},
    workspaces::WorkspaceRegistryAdapter,
};

#[derive(Default)]
struct CleanupState {
    stopped: AtomicBool,
    drained: AtomicBool,
    stops: AtomicUsize,
    pins: AtomicUsize,
    before_ready: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}
struct Factory(Arc<CleanupState>);
impl AgentFactory for Factory {
    fn host(&self) -> Box<dyn AgentRuntimeHost> {
        Box::new(Child {
            state: self.0.clone(),
            generation: None,
        })
    }
}
struct Child {
    state: Arc<CleanupState>,
    generation: Option<u64>,
}
impl AgentRuntimeHost for Child {
    fn status(&self, _: &SessionId) -> AgentStatus {
        match self.generation {
            Some(generation) if !self.state.stopped.load(Ordering::SeqCst) => {
                AgentStatus::Running { generation }
            }
            _ => AgentStatus::NotRunning,
        }
    }
    fn start(&mut self, request: AgentLaunchRequest) -> Result<AgentStartResult, AgentStartError> {
        self.generation = Some(1);
        self.state.before_ready.lock().unwrap().take().unwrap()();
        Ok(AgentStartResult::new(
            1,
            NativeSessionIdentity::new(
                SessionId::new("created-native"),
                NativeSessionRef::file(request.workspace.join("created.jsonl")),
            ),
        ))
    }
    fn send(&mut self, _: &SessionId, _: SessionIntent) -> Result<Receipt, AgentCommandError> {
        panic!("failed startup cannot send")
    }
    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: ExtensionReply,
    ) -> Result<(), AgentCommandError> {
        panic!("no extension")
    }
    fn stop(&mut self, id: &SessionId, _: Duration) -> AgentStopOutcome {
        self.state.stops.fetch_add(1, Ordering::SeqCst);
        AgentStopOutcome::TimedOut {
            session_id: id.clone(),
            generation: 1,
        }
    }
    fn poll(&mut self) -> Vec<AgentEnvelope> {
        Vec::new()
    }
    fn bounded_poll(&mut self) -> Option<&mut dyn BoundedPoll> {
        Some(self)
    }
    fn queue_custody(&mut self) -> Option<&mut dyn QueueCustody> {
        Some(self)
    }
}
impl BoundedPoll for Child {
    fn max_envelopes_per_record(&self) -> usize {
        1
    }
    fn poll(&mut self, _: usize) -> Vec<AgentEnvelope> {
        Vec::new()
    }
    fn poll_with_status(&mut self, quota: usize) -> BoundedPollBatch {
        if quota == 0 {
            return BoundedPollBatch::default();
        }
        BoundedPollBatch {
            envelopes: Vec::new(),
            drained: true,
        }
    }
}
impl QueueCustody for Child {
    fn reserve(&mut self, _: &SessionId, generation: u64) -> bool {
        if self.generation != Some(generation) {
            return false;
        }
        self.state.pins.fetch_add(1, Ordering::SeqCst);
        true
    }
    fn drained(&mut self, _: &SessionId, generation: u64) -> bool {
        self.generation == Some(generation)
            && self.state.drained.load(Ordering::SeqCst)
            && self.state.pins.load(Ordering::SeqCst) > 0
    }
    fn release(&mut self, _: &SessionId, _: u64) {
        assert_eq!(self.state.pins.fetch_sub(1, Ordering::SeqCst), 1);
    }
}

#[test]
fn failed_fresh_start_blocks_service_retirement_until_physical_cleanup() {
    for reserved in [false, true] {
        for bounded in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let root = root.path().canonicalize().unwrap();
            let backend = BackendId::parse("failed-start-cleanup").unwrap();
            let store = WorkspaceRegistryAdapter::migrate_and_open(
                &UiMetadataStore::new(root.join("metadata.json")),
                &DraftStore::new(root.join("drafts")),
                "cleanup-generation",
                backend.clone(),
            )
            .unwrap();
            store
                .register_project(root.clone(), "cleanup".into(), None)
                .unwrap();
            let project = store.snapshot().projects[0].id.clone();
            let definition = store.allocate_placeholder_workspace(&project).unwrap();
            let workspace = WorkspaceKey {
                backend: backend.clone(),
                workspace: definition.id,
            };
            let id = SessionId::new("failed-fresh");
            let (_, epoch) = store
                .bind_session_launch(&workspace.workspace, id.clone(), Some("pi"), "pi")
                .unwrap();
            let competing = SessionBinding::new(
                id.clone(),
                workspace.workspace.clone(),
                AgentKey::new("pi"),
                NativeSessionIdentity::new(
                    SessionId::new("competing"),
                    NativeSessionRef::file(root.join("competing.jsonl")),
                ),
            );
            let state = Arc::new(CleanupState::default());
            let conflict_store = store.clone();
            *state.before_ready.lock().unwrap() = Some(Box::new(move || {
                conflict_store
                    .confirm_session_launch(competing, epoch)
                    .unwrap()
            }));
            let mut agents = AgentRegistry::new();
            agents
                .register(
                    AgentRegistration::new(
                        Arc::new(octarium_pi::test_support::FixtureProfile),
                        Arc::new(Factory(state.clone())),
                    )
                    .with_catalog(Arc::new(
                        octarium_pi::agent::catalog::PiCatalog::with_model_reader(
                            crate::test_support::reader(),
                        ),
                    )),
                )
                .unwrap();
            let dependencies = RuntimeDependencies::from_registry(agents, AgentKey::new("pi"))
                .unwrap()
                .scope_agents(store, workspace, Some(root.join("sessions")));
            let dependencies = if reserved {
                dependencies.with_reservations(
                    super::super::super::execution::ExecutionReservations::default(),
                )
            } else {
                dependencies
            };
            let service = crate::backend::try_allocate_service_id(backend).unwrap();
            let mut adapter = dependencies.scoped_runtime(service.clone());
            let mut request = AgentLaunchRequest::new(id, &root);
            request.fresh_membership_epoch = Some(epoch);
            assert!(matches!(
                adapter.start(request),
                Err(AgentStartError::InvalidResume { .. })
            ));
            assert_eq!(state.stops.load(Ordering::SeqCst), 1);
            assert_eq!(state.pins.load(Ordering::SeqCst), 1);
            let mut runtime = RuntimeService::with_catalog_runtime(
                service,
                adapter,
                WorkerSpawner::new(|job| job()),
                root,
                dependencies.catalog(),
            );
            if bounded {
                runtime
                    .enable_bounded_poll(NonZeroUsize::new(16).unwrap())
                    .unwrap();
            }
            runtime.begin_retirement();
            for _ in 0..8 {
                runtime.drain(Duration::from_millis(10));
            }
            assert!(
                !runtime.retirement_ready().unwrap(),
                "empty output cannot release a failed running child"
            );
            state.stopped.store(true, Ordering::SeqCst);
            for _ in 0..8 {
                runtime.drain(Duration::from_millis(10));
            }
            assert!(
                !runtime.retirement_ready().unwrap(),
                "physical stop alone cannot release retained custody"
            );
            state.drained.store(true, Ordering::SeqCst);
            for _ in 0..12 {
                runtime.drain(Duration::from_millis(10));
            }
            assert!(
                runtime.retirement_ready().unwrap(),
                "cleanup polling must continue after empty/drained output"
            );
            assert_eq!(state.pins.load(Ordering::SeqCst), 0);
            assert_eq!(
                state.stops.load(Ordering::SeqCst),
                1,
                "service polling must never retry a blocking stop"
            );
        }
    }
}
