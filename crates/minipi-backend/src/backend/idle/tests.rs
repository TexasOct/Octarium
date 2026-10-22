use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use crate::domain::SessionId;
use crate::domain::workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId};
use crate::persistence::{DraftStore, UiMetadataStore, UiStateV3, paths_for_metadata_store};
use crate::pi::history::saved::RecordedSelection;
use crate::pi::protocol::{DecodedRecord, ExtensionUiResponse, PiEvent, RpcResponse};
use crate::pi::runtime::{
    RuntimeCommandError, RuntimeEvent, RuntimeEventKind, RuntimeStatus, RuntimeStopOutcome,
};
use crate::sessions::RuntimeAdapter;
use minipi_api::WorkspaceKey;

#[derive(Default)]
pub(crate) struct Trace {
    pub(crate) events: VecDeque<RuntimeEvent>,
    pub(crate) commands: Vec<(SessionId, String, serde_json::Value)>,
    pub(crate) starts: Vec<(SessionId, PathBuf, PathBuf)>,
    pub(crate) stops: Vec<(SessionId, Duration)>,
    pub(crate) running: HashMap<SessionId, u64>,
    pub(crate) hold_commands: bool,
    stop_behavior: u8,
    hold_history: bool,
    held_history: VecDeque<RuntimeEvent>,
    history_reply: Option<serde_json::Value>,
    status_override: Option<RuntimeStatus>,
    status_reads: usize,
    next_generation: Option<u64>,
}

pub(crate) struct Runtime {
    pub(crate) trace: Arc<Mutex<Trace>>,
    pub(crate) stop_entered: Option<mpsc::SyncSender<SessionId>>,
    pub(crate) stop_gate: Option<mpsc::Receiver<()>>,
}

impl RuntimeAdapter for Runtime {
    fn reserve_queue_response_custody(&mut self, id: &SessionId, generation: u64) -> bool {
        // events/held_history are owned queues, not projections of running;
        // stop does not erase them and poll drains original frames unchanged.
        self.trace.lock().unwrap().running.get(id) == Some(&generation)
    }
    fn status(&self, id: &SessionId) -> RuntimeStatus {
        {
            let mut trace = self.trace.lock().unwrap();
            if let Some(status) = trace.status_override {
                trace.status_reads += 1;
                return status;
            }
        }
        self.trace
            .lock()
            .unwrap()
            .running
            .get(id)
            .map_or(RuntimeStatus::NotRunning, |generation| {
                RuntimeStatus::Running {
                    generation: *generation,
                }
            })
    }
    fn start_selected(
        &mut self,
        id: SessionId,
        root: &Path,
        sessions: &Path,
        _: Option<&Path>,
        _: &RecordedSelection,
    ) -> anyhow::Result<u64> {
        let mut trace = self.trace.lock().unwrap();
        trace
            .starts
            .push((id.clone(), root.to_owned(), sessions.to_owned()));
        let generation = trace.next_generation.take().unwrap_or(41);
        trace.running.insert(id, generation);
        Ok(generation)
    }
    fn send_command(
        &mut self,
        id: &SessionId,
        command: serde_json::Value,
    ) -> Result<String, RuntimeCommandError> {
        let mut trace = self.trace.lock().unwrap();
        let request = format!("settled-{}", trace.commands.len() + 1);
        let kind = command["type"].as_str().unwrap().to_owned();
        trace.commands.push((id.clone(), request.clone(), command));
        if !trace.hold_commands {
            let data = match kind.as_str() {
                "get_state" => {
                    serde_json::json!({"sessionId": id.0, "model":{"provider":"isolated","id":"model","name":"Injected","reasoning":false},"thinkingLevel":"off"})
                }
                "get_entries" => trace
                    .history_reply
                    .clone()
                    .unwrap_or_else(|| serde_json::json!({"entries":[]})),
                "get_available_thinking_levels" => serde_json::json!({"levels":["off"]}),
                "get_available_models" => serde_json::json!({"models":[]}),
                _ => serde_json::json!({}),
            };
            let generation = trace.running[id];
            let raw = serde_json::json!({"type":"response","id":request,"command":kind,"success":true,"data":data});
            let response = RuntimeEvent {
                session_id: id.clone(),
                generation,
                kind: RuntimeEventKind::Record(DecodedRecord::Response(RpcResponse {
                    id: Some(request.clone()),
                    command: Some(kind.clone()),
                    success: true,
                    data: Some(data),
                    error: None,
                    raw,
                })),
            };
            if kind == "get_entries" && trace.hold_history {
                trace.held_history.push_back(response);
            } else {
                trace.events.push_back(response);
            }
            if kind == "prompt" {
                trace
                    .events
                    .push_back(event(id, generation, PiEvent::AgentStart));
            }
        }
        Ok(request)
    }
    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: ExtensionUiResponse,
    ) -> Result<(), RuntimeCommandError> {
        Ok(())
    }
    fn stop(&mut self, id: &SessionId, timeout: Duration) -> RuntimeStopOutcome {
        self.trace.lock().unwrap().stops.push((id.clone(), timeout));
        if let Some(entered) = &self.stop_entered {
            entered.send(id.clone()).unwrap();
        }
        if let Some(gate) = &self.stop_gate {
            let _ = gate.recv_timeout(Duration::from_millis(600));
        }
        let mut trace = self.trace.lock().unwrap();
        let generation = trace.running[id];
        match trace.stop_behavior {
            1 => RuntimeStopOutcome::Stopped {
                session_id: SessionId("foreign-stop".into()),
                generation,
                code: Some(0),
            },
            2 => RuntimeStopOutcome::Stopped {
                session_id: id.clone(),
                generation,
                code: Some(0),
            },
            3 => RuntimeStopOutcome::TimedOut {
                session_id: id.clone(),
                generation,
            },
            _ => {
                trace.running.remove(id);
                RuntimeStopOutcome::Stopped {
                    session_id: id.clone(),
                    generation,
                    code: Some(0),
                }
            }
        }
    }
    fn poll(&mut self) -> Vec<RuntimeEvent> {
        self.trace.lock().unwrap().events.drain(..).collect()
    }
}

pub(crate) fn event(id: &SessionId, generation: u64, kind: PiEvent) -> RuntimeEvent {
    RuntimeEvent {
        session_id: id.clone(),
        generation,
        kind: RuntimeEventKind::Record(DecodedRecord::Event(Box::new(kind))),
    }
}

pub(crate) fn reader() -> crate::pi::offline::OfflineReader {
    Arc::new(|_| {
        serde_json::from_value(serde_json::json!({"models":[{"provider":"isolated","id":"model","name":"Injected","reasoning":false}],"capabilities":[],"default":{"model":{"provider":"isolated","modelId":"model"},"thinking":"off"}})).map_err(|error| error.to_string())
    })
}

pub(crate) struct Stores {
    pub(crate) directory: tempfile::TempDir,
    pub(crate) store: UiMetadataStore,
    pub(crate) drafts: DraftStore,
    pub(crate) root: PathBuf,
    pub(crate) workspace: WorkspaceKey,
    pub(crate) rollback: Vec<u8>,
}

pub(crate) fn stores() -> Stores {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let project = ProjectId::from_persisted_path(&root).unwrap();
    let workspace = WorkspaceId::parse("settled-workspace").unwrap();
    let mut state = UiStateV3::default();
    state.project_order.push(project.clone());
    state.workspace_order.push(workspace.clone());
    state.snapshots.insert(
        workspace.clone(),
        crate::workspaces::dock::WorkspaceSnapshot::for_workspace(workspace.clone(), &root),
    );
    state.projects.insert(
        project.clone(),
        ProjectMetadata {
            id: project.clone(),
            display_name: "Settled".into(),
            description: None,
        },
    );
    state.workspaces.insert(
        workspace.clone(),
        WorkspaceDefinition {
            id: workspace.clone(),
            project_id: project,
            name: "Settled".into(),
            session_ids: vec![],
        },
    );
    let store = UiMetadataStore::new(directory.path().join("metadata.json"));
    store.save(&state).unwrap();
    let rollback = std::fs::read(store.path()).unwrap();
    let drafts = DraftStore::for_metadata_path(store.path());
    let adopted = crate::app::activate(&paths_for_metadata_store(&store), &store, &drafts).unwrap();
    Stores {
        directory,
        store,
        drafts,
        root,
        workspace: WorkspaceKey {
            backend: adopted.backend_id,
            workspace,
        },
        rollback,
    }
}

use super::{LocalBackend, LocalBackendConfig, LocalBackendWorker};
use crate::files::WorkspaceService;
use crate::files::api::FileServiceAdapter;
use crate::sessions::service::{RuntimeService, WorkerJob, WorkerSpawner};
use crate::workspaces::api::WorkspaceRegistryAdapter;
use minipi_api::{
    Backend, Command, CommandResult, ErrorCode, Query, QueryResult, RequestPoll, SessionKey,
};
use std::time::Instant;

struct Harness {
    stores: Stores,
    backend: LocalBackend,
    worker: LocalBackendWorker<Runtime>,
    trace: Arc<Mutex<Trace>>,
    jobs: Arc<Mutex<VecDeque<WorkerJob>>>,
    now: Instant,
}

impl Harness {
    fn new() -> Self {
        let stores = stores();
        let trace = Arc::new(Mutex::new(Trace::default()));
        let jobs = Arc::new(Mutex::new(VecDeque::new()));
        let service = super::allocate_service_id(stores.workspace.backend.clone());
        let runtime = RuntimeService::with_runtime(
            service,
            Runtime {
                trace: Arc::clone(&trace),
                stop_entered: None,
                stop_gate: None,
            },
            WorkerSpawner::queued(Arc::clone(&jobs)),
            stores.directory.path().join("sessions"),
        );
        let files = FileServiceAdapter::new(
            WorkspaceService::for_workspace(&stores.root, stores.workspace.workspace.clone())
                .unwrap(),
            stores.workspace.clone(),
        );
        let activation =
            crate::persistence::load_activation(&paths_for_metadata_store(&stores.store))
                .unwrap()
                .unwrap();
        let registry = WorkspaceRegistryAdapter::open_published(
            paths_for_metadata_store(&stores.store),
            activation.generation,
            stores.workspace.backend.clone(),
        )
        .unwrap();
        let (backend, worker) = LocalBackend::new(
            LocalBackendConfig {
                backend_id: stores.workspace.backend.clone(),
                workspace: stores.workspace.clone(),
                capabilities: crate::app::desktop_capabilities(),
                offline_reader: reader(),
            },
            runtime,
            files,
            registry,
        );
        Self {
            stores,
            backend,
            worker,
            trace,
            jobs,
            now: Instant::now(),
        }
    }
    fn jobs(&self) {
        let jobs = std::mem::take(&mut *self.jobs.lock().unwrap());
        for job in jobs {
            job();
        }
    }
    fn step(&mut self, now: Instant) -> usize {
        self.worker.settled_clock = Some(now);
        self.jobs();
        self.worker.pump()
    }
    fn drive(&mut self, now: Instant) {
        for _ in 0..12 {
            self.step(now);
        }
    }
    fn attached(&mut self) -> SessionKey {
        let created = self
            .backend
            .command(Command::CreateSession {
                workspace: self.stores.workspace.clone(),
            })
            .unwrap();
        self.drive(self.now);
        let RequestPoll::Ready(Ok(CommandResult::SessionCreated(key))) =
            created.try_poll().unwrap()
        else {
            panic!("create pending")
        };
        let prompt = self
            .backend
            .command(Command::Prompt {
                session: key.clone(),
                text: "original prompt".into(),
                mode: minipi_api::commands::PromptMode::Prompt,
            })
            .unwrap();
        self.drive(self.now);
        assert!(matches!(
            prompt.try_poll().unwrap(),
            RequestPoll::Ready(Ok(CommandResult::Delivered(_)))
        ));
        assert_eq!(self.worker.state.runtime.generation(&key.session), Some(41));
        key
    }
    fn applied(&mut self, key: &SessionKey, kind: PiEvent, now: Instant) {
        self.trace
            .lock()
            .unwrap()
            .events
            .push_back(event(&key.session, 41, kind));
        self.drive(now);
    }
    fn settle(&mut self, key: &SessionKey, now: Instant) {
        self.applied(key, PiEvent::AgentSettled, now);
    }
    fn snapshot(&mut self, key: &SessionKey) -> minipi_api::snapshots::SessionSnapshot {
        let query = self
            .backend
            .query(Query::Session {
                session: key.clone(),
            })
            .unwrap();
        self.worker.run_once();
        let RequestPoll::Ready(Ok(QueryResult::Session(value))) = query.try_poll().unwrap() else {
            panic!("query pending")
        };
        *value
    }
    fn reserved(&self, key: &SessionKey) -> bool {
        !self
            .worker
            .state
            .runtime
            .extension_lifecycle_open(&key.session)
    }
}

fn native_liveness(id: &SessionId, active: bool, registered: bool) -> PiEvent {
    let raw = serde_json::json!({"type":"extension_ui_request","method":"setStatus",
        "statusKey":"minipi-session-liveness",
        "statusText":serde_json::json!({"kind":"minipi.session-liveness","version":1,
            "sessionId":id.0,"active":active,"subagentsRegistered":registered}).to_string()});
    let DecodedRecord::Event(event) = crate::pi::protocol::decode_record(raw) else {
        panic!("expected typed liveness observation")
    };
    *event
}

#[test]
fn native_pending_notifications_retain_original_runtime_until_provider_quiescence() {
    let mut h = Harness::new();
    let key = h.attached();
    let base = h.now;
    h.applied(&key, native_liveness(&key.session, true, true), base);
    h.settle(&key, base);
    let original = h.worker.state.runtime.lease(&key.session).unwrap();
    for seconds in [5, 10, 30] {
        h.drive(base + Duration::from_secs(seconds));
        assert_eq!(
            h.worker.state.runtime.lease(&key.session),
            Some(original.clone())
        );
        assert!(h.trace.lock().unwrap().stops.is_empty());
        assert!(h.snapshot(&key).conversation.activities.is_empty());
    }
    h.applied(
        &key,
        native_liveness(&key.session, false, false),
        base + Duration::from_secs(31),
    );
    h.drive(base + Duration::from_secs(40));
    assert!(
        h.trace.lock().unwrap().stops.is_empty(),
        "missing registration is not a finalization receipt"
    );
    h.applied(
        &key,
        native_liveness(&key.session, false, true),
        base + Duration::from_secs(41),
    );
    h.drive(base + Duration::from_secs(45));
    assert!(
        h.trace.lock().unwrap().stops.is_empty(),
        "a fresh grace period is required"
    );
    h.drive(base + Duration::from_secs(46));
    assert_eq!(h.worker.state.runtime.lease(&key.session), None);
    let trace = h.trace.lock().unwrap();
    assert_eq!(trace.starts.len(), 1);
    assert_eq!(trace.stops.len(), 1);
    assert_eq!(trace.stops[0].0, key.session);
    assert_eq!(
        trace
            .commands
            .iter()
            .filter(|(_, _, command)| command["type"] == "prompt")
            .count(),
        1
    );
}

#[test]
fn foreign_or_stale_native_liveness_cannot_discard_pending_notifications() {
    let mut h = Harness::new();
    let key = h.attached();
    let base = h.now;
    h.applied(&key, native_liveness(&key.session, true, true), base);
    h.settle(&key, base);
    h.trace.lock().unwrap().events.extend([
        event(&key.session, 40, native_liveness(&key.session, false, true)),
        event(
            &key.session,
            41,
            native_liveness(&SessionId::new("foreign"), false, true),
        ),
    ]);
    h.drive(base + Duration::from_secs(30));
    assert_eq!(h.worker.state.runtime.generation(&key.session), Some(41));
    assert!(
        h.snapshot(&key)
            .conversation
            .session_liveness
            .unwrap()
            .active
    );
    assert!(h.trace.lock().unwrap().stops.is_empty());
}

#[test]
fn quiet_attachment_observers_and_foreign_or_stale_settlement_never_arm() {
    let mut h = Harness::new();
    let created = h
        .backend
        .command(Command::CreateSession {
            workspace: h.stores.workspace.clone(),
        })
        .unwrap();
    h.drive(h.now);
    let RequestPoll::Ready(Ok(CommandResult::SessionCreated(key))) = created.try_poll().unwrap()
    else {
        panic!("create pending")
    };
    h.worker
        .state
        .runtime
        .ensure_runtime(&key.session, RecordedSelection::default())
        .unwrap();
    h.drive(h.now);
    // A benign applied record cannot stand in for a settlement.
    h.applied(
        &key,
        PiEvent::Diagnostic {
            message: "quiet attachment".into(),
            origin: crate::domain::DiagnosticOrigin::Unspecified,
        },
        h.now,
    );
    assert!(matches!(
        h.snapshot(&key).runtime,
        crate::domain::RuntimeState::Starting
    ));
    assert!(h.worker.state.sessions[&key.session].has_active_work());
    let base = h.now;
    h.trace.lock().unwrap().events.extend([
        event(&key.session, 40, PiEvent::AgentSettled),
        event(&SessionId("foreign".into()), 41, PiEvent::AgentSettled),
    ]);
    h.drive(base + Duration::from_secs(20));
    for _ in 0..4 {
        let observed = h.snapshot(&key);
        assert_eq!(observed.generation, Some(41));
        drop(h.backend.snapshot_subscribe(vec![], None).unwrap());
        h.step(base + Duration::from_secs(20));
    }
    assert!(!h.reserved(&key));
    assert!(h.trace.lock().unwrap().stops.is_empty());
    assert_eq!(h.trace.lock().unwrap().starts.len(), 1);
    // Supplemental service-owner quiet eligibility; the public resource above
    // remains Starting. Quiet eligibility alone must not create a grace origin.
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    h.worker.state.runtime.set_active_work(&key.session, false);
    for now in [base, base + Duration::from_secs(20)] {
        assert!(!h.worker.state.runtime.settled_idle_candidate(
            &key.session,
            now,
            Duration::from_secs(5),
        ));
        assert!(
            h.worker
                .state
                .runtime
                .try_release_settled(&lease, now, Duration::from_secs(5))
                .unwrap()
                .is_none()
        );
        assert_eq!(
            h.worker.state.runtime.lease(&key.session),
            Some(lease.clone())
        );
        assert!(!h.reserved(&key));
        assert!(h.trace.lock().unwrap().stops.is_empty());
    }
    assert_eq!(
        std::fs::read(h.stores.store.path()).unwrap(),
        h.stores.rollback
    );
}

#[test]
fn async_snapshot_work_keeps_the_original_parent_runtime_alive() {
    use minipi_domain::session::subagents::SubagentEvent;

    for state in ["queued", "running"] {
        for nested in [false, true] {
            let mut h = Harness::new();
            let key = h.attached();
            let base = h.now;
            h.settle(&key, base);
            let original = h.worker.state.runtime.lease(&key.session).unwrap();
            let child = serde_json::json!({
                "id":"child", "kind":"subagent", "label":"child",
                "state":state, "children":[]
            });
            let node = if nested {
                serde_json::json!({
                    "id":"workflow", "kind":"workflow", "label":"workflow",
                    "state":"complete", "children":[child]
                })
            } else {
                child
            };
            let snapshot = serde_json::from_value(serde_json::json!({
                "kind":"pi-subagents.async-status-snapshot", "version":1,
                "generatedAt":1,
                "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,
                    "maxStringLength":160,"maxSerializedBytes":32768},
                "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},
                "runs":[node]
            }))
            .unwrap();
            h.applied(
                &key,
                PiEvent::Subagents(SubagentEvent::Snapshot(Some(Box::new(snapshot)))),
                base + Duration::from_secs(1),
            );
            assert!(h.snapshot(&key).conversation.activities.is_empty());
            for seconds in [5, 10, 30] {
                h.drive(base + Duration::from_secs(seconds));
                assert_eq!(
                    h.worker.state.runtime.lease(&key.session),
                    Some(original.clone()),
                    "{state}, nested={nested}: parent runtime retired"
                );
                assert!(!h.reserved(&key));
                assert!(h.trace.lock().unwrap().stops.is_empty());
            }
            assert_eq!(
                h.trace
                    .lock()
                    .unwrap()
                    .commands
                    .iter()
                    .filter(|(_, _, command)| command["type"] == "prompt")
                    .count(),
                1
            );
        }
    }
}

#[test]
fn exact_boundary_scheduling_preserves_lease_until_original_stop_and_public_projections_agree() {
    let mut h = Harness::new();
    let key = h.attached();
    let base = h.now;
    h.settle(&key, base);
    let original = h.snapshot(&key);
    let original_lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let subscription = h
        .backend
        .snapshot_subscribe(vec![], None)
        .unwrap()
        .subscription;
    h.drive(base + Duration::from_millis(4999));
    assert!(!h.reserved(&key));
    h.step(base + Duration::from_millis(5000));
    if !h.reserved(&key) {
        h.step(base + Duration::from_millis(5000));
    }
    assert!(h.reserved(&key));
    let held = std::mem::take(&mut *h.jobs.lock().unwrap());
    assert_eq!(held.len(), 1, "retain the original exact-stop job");
    assert!(
        h.worker
            .state
            .runtime
            .test_idle_stop_pending(&key.session, 41)
    );
    assert!(h.trace.lock().unwrap().stops.is_empty(), "stop job is held");
    let waiting = h.snapshot(&key);
    assert_eq!(waiting.generation, Some(41));
    assert_eq!(
        format!("{:?}", waiting.settings),
        format!("{:?}", original.settings)
    );
    let late = h
        .backend
        .command(Command::Prompt {
            session: key.clone(),
            text: "late prompt".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    let request = late.id().clone();
    h.worker.pump();
    let version = h.worker.deferred_prompt_version(&key).unwrap();
    let outcome = late.try_poll().unwrap();
    assert!(matches!(outcome, RequestPoll::Pending), "{outcome:?}");
    assert_eq!(
        h.worker.state.runtime.lease(&key.session),
        Some(original_lease.clone())
    );
    {
        let trace = h.trace.lock().unwrap();
        assert_eq!(trace.starts.len(), 1);
        assert!(trace.stops.is_empty());
        assert_eq!(
            trace
                .commands
                .iter()
                .filter(|(_, _, c)| c["type"] == "prompt")
                .count(),
            1
        );
    }
    while let minipi_api::SubscriptionPoll::Event(delivery) = subscription.try_poll().unwrap() {
        if let minipi_api::events::BackendEvent::SessionChanged(value) = delivery.value {
            assert_eq!(value.generation, Some(41), "no premature detach");
        }
    }
    h.trace.lock().unwrap().next_generation = Some(42);
    for job in held {
        job();
    }
    // Old activity arriving after the physical stop cannot revive generation 41.
    h.trace
        .lock()
        .unwrap()
        .events
        .push_back(event(&key.session, 41, PiEvent::AgentStart));
    h.worker.settled_clock = Some(base + Duration::from_secs(6));
    for _ in 0..12 {
        h.worker.pump();
    }
    assert_eq!(h.trace.lock().unwrap().stops.len(), 1);
    assert!(matches!(
        h.worker.state.runtime.release_result(&key.session, 41),
        Some(Ok(()))
    ));
    assert!(matches!(late.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(
        h.trace.lock().unwrap().starts.len(),
        1,
        "replacement job is still queued"
    );
    assert_eq!(h.snapshot(&key).generation, None);
    let fresh = h.backend.snapshot_subscribe(vec![], None).unwrap();
    assert_eq!(fresh.snapshot.sessions[0].generation, None);
    assert_eq!(fresh.snapshot.sessions[0].summary.id, original.summary.id);
    assert_eq!(
        fresh.snapshot.sessions[0].summary.workspace_root,
        original.summary.workspace_root
    );
    assert_eq!(
        format!("{:?}", fresh.snapshot.sessions[0].conversation),
        format!("{:?}", original.conversation)
    );
    let mut saw_detach = false;
    while let minipi_api::SubscriptionPoll::Event(delivery) = subscription.try_poll().unwrap() {
        if let minipi_api::events::BackendEvent::SessionChanged(value) = delivery.value {
            saw_detach |= value.generation.is_none();
        }
    }
    assert!(saw_detach);
    h.drive(base + Duration::from_secs(6));
    let completion = late.try_poll().unwrap();
    let RequestPoll::Ready(Ok(CommandResult::Delivered(receipt))) = completion else {
        panic!("original continuation did not deliver: {completion:?}");
    };
    let replacement = h.worker.state.runtime.lease(&key.session).unwrap();
    assert_eq!(replacement.generation, 42);
    assert_eq!(replacement.service, original_lease.service);
    assert_eq!(replacement.session, original_lease.session);
    assert_eq!(receipt.lease, replacement);
    assert_eq!(receipt.request, request);
    assert_eq!(receipt.prompt_version, Some(version));
    assert_eq!(h.snapshot(&key).generation, Some(42));
    let fresh = h.backend.snapshot_subscribe(vec![], None).unwrap();
    assert_eq!(fresh.snapshot.sessions[0].generation, Some(42));
    h.drive(base + Duration::from_secs(7));
    let trace = h.trace.lock().unwrap();
    assert_eq!(trace.starts.len(), 2);
    assert_eq!(trace.starts[0], trace.starts[1], "same session and roots");
    assert_eq!(trace.stops.len(), 1);
    assert_eq!(trace.stops[0].0, key.session);
    let prompts: Vec<_> = trace
        .commands
        .iter()
        .filter(|(_, _, c)| c["type"] == "prompt")
        .collect();
    assert_eq!(
        prompts.len(),
        2,
        "one original and one continuation, no replay"
    );
    assert_eq!(prompts[0].2["message"], "original prompt");
    assert_eq!(prompts[1].2["message"], "late prompt");
}

#[test]
fn fresh_settlement_resets_origin_but_ticks_and_observers_do_not() {
    let mut h = Harness::new();
    let key = h.attached();
    let base = h.now;
    h.settle(&key, base);
    h.drive(base + Duration::from_secs(4));
    h.settle(&key, base + Duration::from_secs(4));
    h.drive(base + Duration::from_millis(8999));
    for _ in 0..4 {
        h.snapshot(&key);
        drop(h.backend.snapshot_subscribe(vec![], None).unwrap());
    }
    assert!(!h.reserved(&key));
    h.step(base + Duration::from_secs(9));
    if !h.reserved(&key) {
        h.step(base + Duration::from_secs(9));
    }
    assert!(h.reserved(&key));
}

#[test]
fn independent_sessions_keep_separate_origins_and_active_reset_requires_new_settlement() {
    let mut h = Harness::new();
    let first = h.attached();
    let second = h.attached();
    let base = h.now;
    h.settle(&first, base);
    h.settle(&second, base + Duration::from_secs(2));
    h.applied(
        &first,
        PiEvent::QueueUpdate {
            steering: vec!["owned".into()],
            follow_up: vec![],
        },
        base + Duration::from_secs(3),
    );
    h.applied(
        &first,
        PiEvent::QueueUpdate {
            steering: vec![],
            follow_up: vec![],
        },
        base + Duration::from_secs(4),
    );
    h.drive(base + Duration::from_secs(7));
    assert!(!h.reserved(&first));
    assert_eq!(h.worker.state.runtime.generation(&first.session), Some(41));
    assert_eq!(h.worker.state.runtime.generation(&second.session), None);
    assert_eq!(h.trace.lock().unwrap().stops[0].0, second.session);
    h.settle(&first, base + Duration::from_secs(8));
    h.drive(base + Duration::from_secs(13));
    assert_eq!(h.worker.state.runtime.generation(&first.session), None);
    assert_eq!(h.trace.lock().unwrap().stops.len(), 2);
}

#[test]
fn actual_prepare_cancel_preserves_origin_without_stopping_or_replaying() {
    for workspace in [false, true] {
        let mut h = Harness::new();
        let key = h.attached();
        let base = h.now;
        h.settle(&key, base);
        let preparation = h
            .backend
            .command(if workspace {
                Command::PrepareWorkspaceRelease {
                    workspace: h.stores.workspace.clone(),
                }
            } else {
                Command::PrepareSessionClose {
                    session: key.clone(),
                }
            })
            .unwrap();
        h.drive(base + Duration::from_secs(6));
        let token = match preparation.try_poll().unwrap() {
            RequestPoll::Ready(Ok(CommandResult::Prepared(value))) => value.token,
            RequestPoll::Ready(Ok(CommandResult::SessionClosePrepared { token, .. })) => token,
            other => panic!("unexpected preparation: {other:?}"),
        };
        assert!(!h.reserved(&key));
        assert!(h.trace.lock().unwrap().stops.is_empty());
        let cancel = h
            .backend
            .command(if workspace {
                Command::CancelWorkspaceRelease { token }
            } else {
                Command::CancelSessionClose { token }
            })
            .unwrap();
        h.step(base + Duration::from_secs(6));
        assert!(matches!(
            cancel.try_poll().unwrap(),
            RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
        ));
        if !h.reserved(&key) {
            h.step(base + Duration::from_secs(6));
        }
        assert!(h.reserved(&key));
        assert_eq!(
            h.trace
                .lock()
                .unwrap()
                .commands
                .iter()
                .filter(|(_, _, c)| c["type"] == "prompt")
                .count(),
            1
        );
    }
}

#[test]
fn real_settings_and_queue_operations_clear_old_settlement_and_keep_original_handles() {
    for queue in [false, true] {
        let mut h = Harness::new();
        let key = h.attached();
        let base = h.now;
        h.settle(&key, base);
        h.trace.lock().unwrap().hold_commands = true;
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let operation = h
            .backend
            .command(if queue {
                Command::ClearQueue {
                    lease: lease.clone(),
                }
            } else {
                Command::Settings {
                    session: key.clone(),
                    intent: minipi_api::commands::SettingsIntent::Refresh,
                }
            })
            .unwrap();
        h.drive(base + Duration::from_secs(10));
        assert!(!h.reserved(&key));
        assert!(h.trace.lock().unwrap().stops.is_empty());
        if queue {
            assert!(matches!(
                operation.try_poll().unwrap(),
                RequestPoll::Pending
            ));
        } else {
            assert!(h.snapshot(&key).settings.operation.is_some());
            assert!(!h.worker.state.runtime.history_pending(&key.session));
        }
        let issued = h.trace.lock().unwrap().commands.last().unwrap().clone();
        assert_eq!(
            issued.2["type"],
            if queue { "clear_queue" } else { "get_state" }
        );
        h.trace.lock().unwrap().hold_commands = false;
        let data = if queue {
            serde_json::json!({"steering":[],"followUp":[]})
        } else {
            serde_json::json!({"sessionId":key.session.0,"model":{"provider":"isolated","id":"model","name":"Injected","reasoning":false},"thinkingLevel":"off"})
        };
        let raw = serde_json::json!({"type":"response","id":issued.1,"command":issued.2["type"],"success":true,"data":data});
        h.trace.lock().unwrap().events.push_back(RuntimeEvent {
            session_id: key.session.clone(),
            generation: 41,
            kind: RuntimeEventKind::Record(crate::pi::protocol::decode_record(raw)),
        });
        h.drive(base + Duration::from_secs(11));
        assert!(
            !h.reserved(&key),
            "quiet completion cannot restore the timer"
        );
        assert_eq!(h.worker.state.runtime.generation(&key.session), Some(41));
        h.settle(&key, base + Duration::from_secs(12));
        h.drive(base + Duration::from_secs(17));
        assert_eq!(h.worker.state.runtime.generation(&key.session), None);
        assert!(operation.try_poll().is_ok());
    }
}

#[test]
fn actual_admission_contention_defers_exact_origin_and_poison_or_retirement_never_schedule() {
    for poison in [false, true] {
        let mut h = Harness::new();
        let key = h.attached();
        let base = h.now;
        h.settle(&key, base);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            h.backend
                .test_with_admission_held(|_| {
                    h.worker.settled_clock = Some(base + Duration::from_secs(6));
                    h.worker.pump();
                    if poison {
                        panic!("poison the actual admission owner");
                    }
                })
                .unwrap();
        }));
        assert_eq!(result.is_err(), poison);
        assert!(!h.reserved(&key));
        assert!(h.trace.lock().unwrap().stops.is_empty());
        h.drive(base + Duration::from_secs(6));
        if poison {
            assert!(!h.reserved(&key));
            assert_eq!(
                h.backend
                    .command(Command::PrepareSessionClose { session: key })
                    .err()
                    .unwrap()
                    .code,
                ErrorCode::WorkerFailed
            );
        } else {
            assert_eq!(
                h.trace.lock().unwrap().stops.len(),
                1,
                "the held admission must retain the original timer"
            );
        }
    }
    let mut h = Harness::new();
    let key = h.attached();
    let base = h.now;
    h.settle(&key, base);
    h.backend.begin_retirement().unwrap();
    h.worker.begin_retirement();
    h.drive(base + Duration::from_secs(10));
    assert!(!h.reserved(&key));
    assert!(h.trace.lock().unwrap().stops.is_empty());
    assert_eq!(h.worker.state.runtime.generation(&key.session), Some(41));
    assert!(h.worker.finish_retirement().unwrap());
}

#[test]
fn actual_runtime_contention_and_poison_preserve_lease_and_refuse_stop() {
    for poison in [false, true] {
        let mut h = Harness::new();
        let key = h.attached();
        let base = h.now;
        h.settle(&key, base);
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        h.jobs();
        h.worker.state.runtime.receive_poll_batch();
        assert_eq!(h.worker.state.runtime.queued_events(), 0);
        let runtime = h.worker.state.runtime.test_runtime();
        if poison {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _guard = runtime.lock().unwrap();
                panic!("poison the actual runtime mutex");
            }));
            assert!(result.is_err());
            assert_eq!(
                h.worker
                    .state
                    .runtime
                    .try_release_settled(
                        &lease,
                        base + Duration::from_secs(6),
                        Duration::from_secs(5)
                    )
                    .unwrap_err()
                    .code,
                ErrorCode::WorkerFailed
            );
            h.drive(base + Duration::from_secs(10));
            assert!(!h.reserved(&key));
        } else {
            let guard = runtime.lock().unwrap();
            assert_eq!(
                h.worker
                    .state
                    .runtime
                    .try_release_settled(
                        &lease,
                        base + Duration::from_secs(6),
                        Duration::from_secs(5)
                    )
                    .unwrap_err()
                    .code,
                ErrorCode::Busy
            );
            assert!(!h.reserved(&key));
            drop(guard);
            h.drive(base + Duration::from_secs(6));
            assert_eq!(h.trace.lock().unwrap().stops.len(), 1);
        }
    }
}

#[test]
fn owned_batch_tail_active_event_clears_a_settlement_before_reservation() {
    let mut h = Harness::new();
    let key = h.attached();
    let base = h.now;
    h.settle(&key, base);
    let mut trace = h.trace.lock().unwrap();
    trace
        .events
        .push_back(event(&key.session, 41, PiEvent::AgentSettled));
    for _ in 0..crate::sessions::service::EVENT_QUOTA {
        trace.events.push_back(event(
            &key.session,
            41,
            PiEvent::ExtensionStatus {
                key: "tail".into(),
                text: Some("quiet".into()),
                raw: serde_json::json!({}),
            },
        ));
    }
    trace
        .events
        .push_back(event(&key.session, 41, PiEvent::AgentStart));
    drop(trace);
    // The old origin is due, but the fresh accepted event and its owned tail
    // must be projected in their original order before any exact stop.
    h.drive(base + Duration::from_secs(6));
    assert!(!h.reserved(&key));
    assert!(h.trace.lock().unwrap().stops.is_empty());
    assert!(matches!(
        h.snapshot(&key).runtime,
        crate::domain::RuntimeState::Running
    ));
}

#[test]
fn actual_pending_dialog_even_expired_and_live_activity_block_and_do_not_quietly_rearm() {
    for dialog in [false, true] {
        let mut h = Harness::new();
        let key = h.attached();
        let base = h.now;
        h.settle(&key, base);
        let raw = if dialog {
            serde_json::json!({"type":"extension_ui_request","id":"held-dialog","method":"confirm","timeout":0,"message":"held"})
        } else {
            serde_json::json!({"type":"tool_execution_start","toolCallId":"held-tool","toolName":"bash","args":{}})
        };
        h.trace.lock().unwrap().events.push_back(RuntimeEvent {
            session_id: key.session.clone(),
            generation: 41,
            kind: RuntimeEventKind::Record(crate::pi::protocol::decode_record(raw)),
        });
        h.drive(base + Duration::from_secs(10));
        let snapshot = h.snapshot(&key);
        if dialog {
            assert!(snapshot.conversation.pending_extension_request.is_some());
            assert!(snapshot.conversation.pending_extension_deadline.unwrap() <= Instant::now());
        } else {
            assert!(
                snapshot
                    .conversation
                    .activities
                    .values()
                    .any(|activity| activity.state == crate::domain::ActivityState::Running)
            );
        }
        assert!(!h.reserved(&key));
        assert!(h.trace.lock().unwrap().stops.is_empty());
        if !dialog {
            h.applied(
                &key,
                PiEvent::ToolEnd {
                    tool_call_id: "held-tool".into(),
                    tool_name: "bash".into(),
                    result: serde_json::json!({}),
                    is_error: false,
                },
                base + Duration::from_secs(11),
            );
            h.drive(base + Duration::from_secs(20));
            assert!(!h.reserved(&key));
        }
    }
}

#[test]
fn newly_admitted_real_settings_work_is_processed_before_due_idle_reservation() {
    let mut h = Harness::new();
    let key = h.attached();
    let base = h.now;
    h.settle(&key, base);
    h.trace.lock().unwrap().hold_commands = true;
    let operation = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Refresh,
        })
        .unwrap();
    h.worker.settled_clock = Some(base + Duration::from_secs(6));
    h.jobs();
    assert_eq!(
        h.worker.pump(),
        1,
        "pump returns the original processed-request count"
    );
    assert!(matches!(
        operation.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    assert!(h.snapshot(&key).settings.operation.is_some());
    assert!(!h.reserved(&key));
    assert!(h.trace.lock().unwrap().stops.is_empty());
}

#[test]
fn matching_idle_stop_failure_replacement_and_absolute_timeout_keep_authority_without_replay() {
    for replacement in [false, true] {
        let mut h = Harness::new();
        let key = h.attached();
        let base = h.now;
        h.settle(&key, base);
        h.step(base + Duration::from_secs(5));
        if !h.reserved(&key) {
            h.step(base + Duration::from_secs(5));
        }
        assert!(h.reserved(&key));
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let release = h
            .backend
            .command(Command::ReleaseSession {
                lease: lease.clone(),
            })
            .unwrap();
        h.worker.run_once();
        assert!(matches!(release.try_poll().unwrap(), RequestPoll::Pending));
        if replacement {
            h.trace
                .lock()
                .unwrap()
                .running
                .insert(key.session.clone(), 42);
        } else {
            std::thread::sleep(crate::sessions::service::STOP_TIMEOUT + Duration::from_millis(20));
        }
        h.drive(base + Duration::from_secs(8));
        assert!(
            matches!(release.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == if replacement { ErrorCode::StaleGeneration } else { ErrorCode::DeadlineExceeded })
        );
        assert_eq!(h.worker.state.runtime.generation(&key.session), Some(41));
        assert!(
            h.trace.lock().unwrap().stops.is_empty(),
            "replacement or expired worker dispatches no stop"
        );
        h.drive(base + Duration::from_secs(100));
        assert!(h.trace.lock().unwrap().stops.is_empty());
        assert!(matches!(
            release.try_poll().unwrap(),
            RequestPoll::Ready(Err(_))
        ));
        assert_eq!(h.snapshot(&key).summary.id, key.session);
        assert_eq!(
            std::fs::read(h.stores.store.path()).unwrap(),
            h.stores.rollback
        );
    }
}

#[test]
fn foreign_undrained_and_timed_out_real_stop_results_never_detach_or_retry() {
    for behavior in [1, 2, 3] {
        let mut h = Harness::new();
        let key = h.attached();
        let base = h.now;
        h.settle(&key, base);
        h.trace.lock().unwrap().stop_behavior = behavior;
        h.drive(base + Duration::from_secs(6));
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        assert_eq!(lease.generation, 41);
        assert_eq!(
            h.worker
                .state
                .runtime
                .release_result(&key.session, 41)
                .unwrap()
                .unwrap_err()
                .code,
            if behavior == 3 {
                ErrorCode::DeadlineExceeded
            } else {
                ErrorCode::UnknownOutcome
            }
        );
        assert_eq!(h.trace.lock().unwrap().stops.len(), 1);
        let observed = h.snapshot(&key);
        assert_eq!(observed.generation, Some(41));
        h.settle(&key, base + Duration::from_secs(10));
        h.drive(base + Duration::from_secs(30));
        assert_eq!(h.trace.lock().unwrap().stops.len(), 1);
        assert_eq!(h.snapshot(&key).generation, Some(41));
    }
}

#[test]
fn eligible_unsent_prompt_waits_for_exact_automatic_retirement_then_delivers_once() {
    let mut h = Harness::new();
    let key = h.attached();
    let base = h.now;
    h.settle(&key, base);
    h.step(base + Duration::from_secs(6));
    if !h.reserved(&key) {
        h.step(base + Duration::from_secs(6));
    }
    assert!(h.reserved(&key));
    assert!(
        h.worker
            .state
            .runtime
            .test_idle_stop_pending(&key.session, 41)
    );
    let held = std::mem::take(&mut *h.jobs.lock().unwrap());
    assert!(!held.is_empty(), "retain the actual exact-stop producer");
    let prompt = h
        .backend
        .command(Command::Prompt {
            session: key.clone(),
            text: "continue after retirement".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    h.worker.pump();
    let observed = prompt.try_poll().unwrap();
    assert!(
        matches!(observed, RequestPoll::Pending),
        "eligible unsent receipt: {observed:?}"
    );
    assert!(h.worker.deferred_prompt_version(&key).is_some());
    assert_eq!(h.trace.lock().unwrap().starts.len(), 1);
    h.trace.lock().unwrap().next_generation = Some(42);
    for job in held {
        job();
    }
    h.drive(base + Duration::from_secs(6));
    let completion = prompt.try_poll().unwrap();
    assert!(
        matches!(
            completion,
            RequestPoll::Ready(Ok(CommandResult::Delivered(_)))
        ),
        "continuation after exact stop: {completion:?}; starts={}; generation={:?}; release={:?}; reads={}",
        h.trace.lock().unwrap().starts.len(),
        h.worker.state.runtime.generation(&key.session),
        h.worker.state.runtime.release_result(&key.session, 41),
        h.worker.prompt_waits_for_reads(&key.session)
    );
    h.drive(base + Duration::from_secs(7));
    let trace = h.trace.lock().unwrap();
    assert_eq!(trace.starts.len(), 2);
    assert_eq!(trace.running.get(&key.session), Some(&42));
    assert_eq!(trace.stops.len(), 1);
    assert_eq!(trace.stops[0].0, key.session);
    let delivered: Vec<_> = trace
        .commands
        .iter()
        .filter(|(_, _, command)| command["type"] == "prompt")
        .collect();
    assert_eq!(
        delivered.len(),
        2,
        "one original and one continuation, no replay"
    );
    assert_eq!(delivered[1].2["message"], "continue after retirement");
}

#[test]
fn replacing_unsent_prompt_does_not_renew_deadline_before_late_exact_stop() {
    let mut h = Harness::new();
    let key = h.attached();
    let base = h.now;
    h.settle(&key, base);
    h.step(base + Duration::from_secs(6));
    if !h.reserved(&key) {
        h.step(base + Duration::from_secs(6));
    }
    assert!(
        h.worker
            .state
            .runtime
            .test_idle_stop_pending(&key.session, 41)
    );
    let held = std::mem::take(&mut *h.jobs.lock().unwrap());
    assert!(!held.is_empty());
    let original = h
        .backend
        .command(Command::Prompt {
            session: key.clone(),
            text: "first unsent".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    h.worker.pump();
    assert!(matches!(original.try_poll().unwrap(), RequestPoll::Pending));
    // The first deadline was admitted before this public observation. Advancing
    // to this bound+30 must expire it, even if a later payload replaces it.
    let first_observed = Instant::now();
    let latest = h
        .backend
        .command(Command::Prompt {
            session: key.clone(),
            text: "latest unsent".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    h.worker.pump();
    assert!(
        matches!(original.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Cancelled)
    );
    assert!(matches!(latest.try_poll().unwrap(), RequestPoll::Pending));
    for job in held {
        job();
    }
    h.worker
        .advance_prompts(first_observed + Duration::from_secs(30));
    assert!(
        matches!(latest.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::DeadlineExceeded)
    );
    h.drive(base + Duration::from_secs(7));
    assert_eq!(
        h.worker.state.runtime.release_result(&key.session, 41),
        Some(Ok(()))
    );
    assert_eq!(h.worker.deferred_prompt_version(&key), None);
    let trace = h.trace.lock().unwrap();
    assert_eq!(trace.starts.len(), 1);
    assert_eq!(trace.stops.len(), 1);
    assert_eq!(
        trace
            .commands
            .iter()
            .filter(|(_, _, command)| command["type"] == "prompt")
            .count(),
        1
    );
}

#[test]
fn prompts_wait_for_reserved_retirement_and_foreign_stop_cannot_restart() {
    let mut h = Harness::new();
    let key = h.attached();
    let base = h.now;
    h.settle(&key, base);
    h.step(base + Duration::from_secs(6));
    if !h.reserved(&key) {
        h.step(base + Duration::from_secs(6));
    }
    assert!(h.reserved(&key));
    let held = std::mem::take(&mut *h.jobs.lock().unwrap());
    assert!(!held.is_empty(), "actual exact-stop producer job is held");
    let setter = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Thinking(
                minipi_api::commands::ThinkingChoice("off".into()),
            ),
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(setter.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Stopping)
    );
    assert!(
        h.trace
            .lock()
            .unwrap()
            .commands
            .iter()
            .all(|(_, _, command)| command["type"] != "set_thinking_level")
    );
    let mut observers = Vec::new();
    for text in ["old", "latest", "latest"] {
        let prompt = h
            .backend
            .command(Command::Prompt {
                session: key.clone(),
                text: text.into(),
                mode: minipi_api::commands::PromptMode::Prompt,
            })
            .unwrap();
        h.worker.pump();
        assert!(h.worker.deferred_prompt_version(&key).is_some());
        observers.push(prompt);
    }
    assert_ne!(observers[1].id(), observers[2].id());
    assert!(
        matches!(observers[0].try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Cancelled)
    );
    for observer in &observers[1..] {
        assert!(matches!(observer.try_poll().unwrap(), RequestPoll::Pending));
    }
    assert_eq!(h.worker.state.runtime.generation(&key.session), Some(41));
    assert_eq!(h.trace.lock().unwrap().starts.len(), 1);
    h.trace.lock().unwrap().stop_behavior = 1;
    for job in held {
        job();
    }
    h.worker.pump();
    assert_eq!(
        h.worker
            .state
            .runtime
            .release_result(&key.session, 41)
            .unwrap()
            .unwrap_err()
            .code,
        ErrorCode::UnknownOutcome
    );
    assert_eq!(h.worker.state.runtime.generation(&key.session), Some(41));
    assert_eq!(h.trace.lock().unwrap().starts.len(), 1);
    assert_eq!(h.trace.lock().unwrap().stops.len(), 1);
    // A foreign acknowledgement cannot authorize continuation. Both observers
    // of the same retained latest payload receive the original stop failure.
    h.worker
        .advance_prompts(Instant::now() + Duration::from_secs(31));
    for observer in &observers[1..] {
        assert!(
            matches!(observer.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::UnknownOutcome)
        );
    }
    assert_eq!(h.worker.deferred_prompt_version(&key), None);
    assert_eq!(
        h.trace
            .lock()
            .unwrap()
            .commands
            .iter()
            .filter(|(_, _, command)| command["type"] == "prompt")
            .count(),
        1
    );
}

#[test]
fn real_settings_failure_precedes_due_idle_and_refuses_prompt_without_restart() {
    for unknown in [false, true] {
        let mut h = Harness::new();
        let key = h.attached();
        let base = h.now;
        h.settle(&key, base);
        h.trace.lock().unwrap().hold_commands = true;
        let setter = h
            .backend
            .command(Command::Settings {
                session: key.clone(),
                intent: minipi_api::commands::SettingsIntent::Thinking(
                    minipi_api::commands::ThinkingChoice("off".into()),
                ),
            })
            .unwrap();
        h.worker.settled_clock = Some(base + Duration::from_secs(6));
        h.worker.pump();
        assert!(matches!(
            setter.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        assert!(
            !h.reserved(&key),
            "actual setting admission precedes due idle reservation"
        );
        let issued = |h: &Harness, kind: &str| {
            h.trace
                .lock()
                .unwrap()
                .commands
                .iter()
                .rev()
                .find(|(_, _, command)| command["type"] == kind)
                .unwrap()
                .1
                .clone()
        };
        let request = issued(&h, "set_thinking_level");
        if !unknown {
            h.trace.lock().unwrap().events.push_back(RuntimeEvent {
                session_id: key.session.clone(),
                generation: 41,
                kind: RuntimeEventKind::Record(crate::pi::protocol::decode_record(
                    serde_json::json!({"type":"response","id":request,"success":true}),
                )),
            });
            h.drive(base + Duration::from_secs(6));
        }
        let kind = if unknown {
            RuntimeEventKind::Exited { code: Some(1) }
        } else {
            let read = issued(&h, "get_state");
            RuntimeEventKind::Record(crate::pi::protocol::decode_record(
                serde_json::json!({"type":"response","id":read,"success":false,"error":"actual sync failure"}),
            ))
        };
        h.trace.lock().unwrap().events.push_back(RuntimeEvent {
            session_id: key.session.clone(),
            generation: 41,
            kind,
        });
        h.drive(base + Duration::from_secs(7));
        let failure = h.snapshot(&key).settings.failure.unwrap();
        assert_eq!(
            failure.code,
            if unknown {
                ErrorCode::UnknownOutcome
            } else {
                ErrorCode::SynchronizationFailed
            }
        );
        let prompt = h
            .backend
            .command(Command::Prompt {
                session: key.clone(),
                text: "unsent".into(),
                mode: minipi_api::commands::PromptMode::Prompt,
            })
            .unwrap();
        h.worker.run_once();
        assert!(
            matches!(prompt.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
        );
        assert_eq!(h.trace.lock().unwrap().starts.len(), 1);
        assert!(h.trace.lock().unwrap().stops.is_empty());
        assert_eq!(
            h.trace
                .lock()
                .unwrap()
                .commands
                .iter()
                .filter(|(_, _, command)| command["type"] == "prompt")
                .count(),
            1
        );
        assert_eq!(h.worker.deferred_prompt_version(&key), None);
    }
}

#[test]
fn actual_resource_preparation_freezes_and_active_event_during_capture_clears_origin() {
    for active in [false, true] {
        let mut h = Harness::new();
        let key = h.attached();
        let base = h.now;
        h.settle(&key, base);
        h.worker
            .state
            .sessions
            .get_mut(&key.session)
            .unwrap()
            .prepare_workspace_switch(7)
            .unwrap();
        if active {
            h.applied(
                &key,
                PiEvent::QueueUpdate {
                    steering: vec!["captured work".into()],
                    follow_up: vec![],
                },
                base + Duration::from_secs(2),
            );
        }
        h.drive(base + Duration::from_secs(6));
        assert!(!h.reserved(&key));
        h.worker
            .state
            .sessions
            .get_mut(&key.session)
            .unwrap()
            .cancel_workspace_switch(7)
            .unwrap();
        if active {
            h.applied(
                &key,
                PiEvent::QueueUpdate {
                    steering: vec![],
                    follow_up: vec![],
                },
                base + Duration::from_secs(7),
            );
        }
        h.drive(base + Duration::from_secs(8));
        assert_eq!(h.trace.lock().unwrap().stops.len(), usize::from(!active));
    }
}

#[test]
fn actual_exact_stop_capacity_refuses_idle_before_marking_and_retains_origin() {
    let mut h = Harness::new();
    let base = h.now;
    let mut keys = Vec::new();
    // These are actual retained sessions, starts, leases and original releases.
    // Batch admission respects the public bounded queue and executes no stop job.
    for _ in 0..8 {
        let mut created = Vec::new();
        for _ in 0..128 {
            created.push(
                h.backend
                    .command(Command::CreateSession {
                        workspace: h.stores.workspace.clone(),
                    })
                    .unwrap(),
            );
        }
        h.drive(base);
        for request in created {
            let RequestPoll::Ready(Ok(CommandResult::SessionCreated(key))) =
                request.try_poll().unwrap()
            else {
                panic!("capacity creation did not complete")
            };
            keys.push(key);
        }
    }
    for batch in keys.chunks(128) {
        let mut prompts = Vec::new();
        for key in batch {
            prompts.push(
                h.backend
                    .command(Command::Prompt {
                        session: key.clone(),
                        text: "capacity prompt".into(),
                        mode: minipi_api::commands::PromptMode::Prompt,
                    })
                    .unwrap(),
            );
        }
        for _ in 0..300 {
            h.step(base);
            if prompts
                .iter()
                .all(|request| matches!(request.try_poll().unwrap(), RequestPoll::Ready(_)))
            {
                break;
            }
        }
        for request in prompts {
            assert!(
                matches!(
                    request.try_poll().unwrap(),
                    RequestPoll::Ready(Ok(CommandResult::Delivered(_)))
                ),
                "capacity prompt: {:?}",
                request.try_poll().unwrap()
            );
        }
    }
    let target = h.attached();
    h.settle(&target, base);
    h.jobs();
    h.worker.state.runtime.receive_poll_batch();
    assert_eq!(h.worker.state.runtime.queued_events(), 0);
    let started = Instant::now();
    for batch in keys.chunks(128) {
        for key in batch {
            let lease = h.worker.state.runtime.lease(&key.session).unwrap();
            h.backend
                .command(Command::ReleaseSession { lease })
                .unwrap();
        }
        h.worker.run_once();
    }
    assert!(
        started.elapsed() < crate::sessions::service::STOP_TIMEOUT,
        "capacity admission must precede original deadlines"
    );
    let lease = h.worker.state.runtime.lease(&target.session).unwrap();
    assert_eq!(
        h.worker.state.runtime.release_capacity(1).unwrap_err().code,
        ErrorCode::Busy
    );
    assert_eq!(
        h.worker
            .state
            .runtime
            .try_release_settled(
                &lease,
                base + Duration::from_secs(6),
                Duration::from_secs(5)
            )
            .unwrap_err()
            .code,
        ErrorCode::Busy
    );
    assert!(!h.reserved(&target));
    assert!(h.trace.lock().unwrap().stops.is_empty());
    // Complete the actual admitted stop jobs and receive their original results.
    // Lifecycle quotas require multiple turns; none creates a replacement timer.
    h.jobs();
    for _ in 0..520 {
        h.worker
            .state
            .runtime
            .receive_lifecycle(Duration::from_millis(4));
    }
    assert_eq!(h.trace.lock().unwrap().stops.len(), 1024);
    h.worker.tick_settled_idle(base + Duration::from_secs(6));
    assert!(
        h.reserved(&target),
        "capacity deferral keeps the original grace origin"
    );
}

#[test]
fn late_applied_activity_cannot_reopen_admission_after_idle_reservation() {
    let mut h = Harness::new();
    let key = h.attached();
    let base = h.now;
    h.settle(&key, base);
    let original = h.snapshot(&key);
    let original_lease = h.worker.state.runtime.lease(&key.session).unwrap();
    h.step(base + Duration::from_secs(5));
    if !h.reserved(&key) {
        h.step(base + Duration::from_secs(5));
    }
    assert!(h.reserved(&key));
    let held_stops = std::mem::take(&mut *h.jobs.lock().unwrap());
    assert_eq!(held_stops.len(), 1);
    h.trace
        .lock()
        .unwrap()
        .events
        .push_back(event(&key.session, 41, PiEvent::AgentStart));
    h.worker.pump();
    h.jobs();
    h.worker.pump();
    assert!(matches!(
        h.snapshot(&key).runtime,
        crate::domain::RuntimeState::Running
    ));
    assert!(h.reserved(&key));
    assert!(h.trace.lock().unwrap().stops.is_empty());
    assert_eq!(
        h.worker.state.runtime.lease(&key.session),
        Some(original_lease.clone())
    );
    assert!(
        h.worker
            .state
            .runtime
            .test_idle_stop_pending(&key.session, 41)
    );
    let waiting = h.snapshot(&key);
    assert_eq!(waiting.generation, Some(41));
    assert_eq!(
        format!("{:?}", waiting.settings),
        format!("{:?}", original.settings)
    );
    let late = h
        .backend
        .command(Command::Prompt {
            session: key.clone(),
            text: "cannot reopen".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    let request = late.id().clone();
    h.worker.pump();
    let version = h.worker.deferred_prompt_version(&key).unwrap();
    let outcome = late.try_poll().unwrap();
    assert!(matches!(outcome, RequestPoll::Pending), "{outcome:?}");
    assert!(h.reserved(&key));
    {
        let trace = h.trace.lock().unwrap();
        assert_eq!(trace.starts.len(), 1);
        assert!(trace.stops.is_empty());
        assert_eq!(
            trace
                .commands
                .iter()
                .filter(|(_, _, c)| c["type"] == "prompt")
                .count(),
            1
        );
    }
    h.trace.lock().unwrap().next_generation = Some(42);
    for job in held_stops {
        job();
    }
    h.worker.settled_clock = Some(base + Duration::from_secs(6));
    for _ in 0..12 {
        h.worker.pump();
    }
    assert!(matches!(
        h.worker.state.runtime.release_result(&key.session, 41),
        Some(Ok(()))
    ));
    assert_eq!(h.snapshot(&key).generation, None);
    assert!(matches!(late.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(h.trace.lock().unwrap().starts.len(), 1);
    h.drive(base + Duration::from_secs(6));
    let completion = late.try_poll().unwrap();
    let RequestPoll::Ready(Ok(CommandResult::Delivered(receipt))) = completion else {
        panic!("original continuation did not deliver: {completion:?}");
    };
    let replacement = h.worker.state.runtime.lease(&key.session).unwrap();
    assert_eq!(replacement.generation, 42);
    assert_eq!(replacement.service, original_lease.service);
    assert_eq!(replacement.session, original_lease.session);
    assert_eq!(receipt.lease, replacement);
    assert_eq!(receipt.request, request);
    assert_eq!(receipt.prompt_version, Some(version));
    h.trace
        .lock()
        .unwrap()
        .events
        .push_back(event(&key.session, 41, PiEvent::AgentStart));
    h.trace
        .lock()
        .unwrap()
        .events
        .push_back(event(&key.session, 41, PiEvent::AgentSettled));
    h.drive(base + Duration::from_secs(7));
    assert_eq!(
        h.worker.state.runtime.lease(&key.session),
        Some(replacement.clone())
    );
    assert_eq!(h.snapshot(&key).generation, Some(42));
    let replay_check = late.try_poll().unwrap();
    let RequestPoll::Ready(Ok(CommandResult::Delivered(again))) = replay_check else {
        panic!("original receipt changed after stale activity: {replay_check:?}");
    };
    assert_eq!(again.lease, replacement);
    assert_eq!(again.request, request);
    assert_eq!(again.prompt_version, Some(version));
    assert_eq!(h.trace.lock().unwrap().stops.len(), 1);
    let trace = h.trace.lock().unwrap();
    assert_eq!(trace.stops[0].0, key.session);
    assert_eq!(trace.starts.len(), 2);
    assert_eq!(trace.starts[0], trace.starts[1]);
    let prompts: Vec<_> = trace
        .commands
        .iter()
        .filter(|(_, _, c)| c["type"] == "prompt")
        .collect();
    assert_eq!(prompts.len(), 2);
    assert_eq!(prompts[0].2["message"], "original prompt");
    assert_eq!(prompts[1].2["message"], "cannot reopen");
}

#[test]
fn actual_unsent_prompt_and_held_catalog_preserve_original_work_without_quiet_rearm() {
    let mut h = Harness::new();
    let key = h.attached();
    let base = h.now;
    h.settle(&key, base);
    let runtime = h.worker.state.runtime.test_runtime();
    let guard = runtime.lock().unwrap();
    let prompt = h
        .backend
        .command(Command::Prompt {
            session: key.clone(),
            text: "held actual prompt".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    h.worker.settled_clock = Some(base + Duration::from_secs(6));
    h.worker.pump();
    assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
    assert!(h.worker.state.prompts.contains_key(&key.session));
    assert!(!h.reserved(&key));
    assert_eq!(
        h.trace
            .lock()
            .unwrap()
            .commands
            .iter()
            .filter(|(_, _, c)| c["type"] == "prompt")
            .count(),
        1
    );
    drop(guard);
    h.drive(base + Duration::from_secs(10));
    assert!(matches!(
        prompt.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Delivered(_)))
    ));
    assert!(!h.reserved(&key));
    assert_eq!(
        h.trace
            .lock()
            .unwrap()
            .commands
            .iter()
            .filter(|(_, _, c)| c["type"] == "prompt")
            .count(),
        2
    );

    let mut h = Harness::new();
    let created = h
        .backend
        .command(Command::CreateSession {
            workspace: h.stores.workspace.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(CommandResult::SessionCreated(key))) = created.try_poll().unwrap()
    else {
        panic!("create pending")
    };
    let catalog_jobs = std::mem::take(&mut *h.jobs.lock().unwrap());
    assert!(!catalog_jobs.is_empty());
    let prompt = h
        .backend
        .command(Command::Prompt {
            session: key.clone(),
            text: "held catalog prompt".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    let base = h.now;
    h.drive(base + Duration::from_secs(10));
    assert!(
        h.snapshot(&key).settings.catalog_loading,
        "the actual offline catalog remains pending before first prompt delivery"
    );
    assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(h.snapshot(&key).generation, None);
    assert!(h.trace.lock().unwrap().starts.is_empty());
    assert!(h.trace.lock().unwrap().stops.is_empty());
    for job in catalog_jobs {
        job();
    }
    h.drive(base + Duration::from_secs(11));
    assert!(matches!(
        prompt.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Delivered(_)))
    ));
    assert!(!h.snapshot(&key).settings.catalog_loading);
    h.drive(base + Duration::from_secs(20));
    assert!(!h.reserved(&key));
    assert_eq!(h.worker.state.runtime.generation(&key.session), Some(41));
    assert!(h.trace.lock().unwrap().stops.is_empty());
}

fn repair_history(h: &mut Harness, key: &SessionKey) {
    let record = crate::pi::protocol::decode_record(serde_json::json!({
        "type":"message_end",
        "message":{"role":"user","content":"retained history"}
    }));
    h.trace.lock().unwrap().events.push_back(RuntimeEvent {
        session_id: key.session.clone(),
        generation: 41,
        kind: RuntimeEventKind::Record(record),
    });
    h.drive(h.now);
    assert!(!h.snapshot(key).conversation.timeline.is_empty());
}

fn repair_due_status(status: RuntimeStatus) {
    let mut h = Harness::new();
    let key = h.attached();
    repair_history(&mut h, &key);
    let origin = h.now;
    h.settle(&key, origin);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let resource = std::ptr::from_ref(h.worker.state.sessions.get(&key.session).unwrap());
    let snapshot = h.snapshot(&key);
    let history = format!("{:?}", snapshot.conversation.timeline);
    let due = origin + Duration::from_secs(5);
    h.trace.lock().unwrap().status_override = Some(status);
    for _ in 0..12 {
        h.step(due);
        if h.trace.lock().unwrap().status_reads > 0 {
            break;
        }
    }
    assert!(h.trace.lock().unwrap().status_reads > 0);
    for _ in 0..3 {
        h.drive(due);
        assert!(!h.reserved(&key));
        assert!(
            h.worker
                .state
                .runtime
                .release_result(&key.session, 41)
                .is_none()
        );
        assert!(h.trace.lock().unwrap().stops.is_empty());
        assert_eq!(
            h.worker.state.runtime.lease(&key.session),
            Some(lease.clone())
        );
        assert_eq!(
            std::ptr::from_ref(h.worker.state.sessions.get(&key.session).unwrap()),
            resource
        );
        let retained = h.snapshot(&key);
        assert_eq!(retained.generation, Some(41));
        assert_eq!(retained.summary.id, snapshot.summary.id);
        assert_eq!(format!("{:?}", retained.conversation.timeline), history);
    }
    h.trace.lock().unwrap().status_override = None;
    for _ in 0..12 {
        h.step(due);
        if h.reserved(&key) {
            break;
        }
    }
    assert!(
        h.reserved(&key),
        "restored status uses the unchanged due origin"
    );
    assert_eq!(h.worker.state.runtime.lease(&key.session), Some(lease));
    assert!(h.trace.lock().unwrap().stops.is_empty());
    assert_eq!(h.snapshot(&key).generation, Some(41));
    h.drive(due);
    assert_eq!(h.snapshot(&key).generation, None);
    assert_eq!(h.trace.lock().unwrap().stops.len(), 1);
    assert_eq!(
        format!("{:?}", h.snapshot(&key).conversation.timeline),
        history
    );
}

#[test]
fn repair_actual_not_running_at_due_preserves_origin_and_authority() {
    repair_due_status(RuntimeStatus::NotRunning);
}

#[test]
fn retained_worker_keeps_settled_generation_for_days_and_explicit_release_still_drains() {
    let mut h = Harness::new();
    h.worker.retain_until_explicit_close();
    let key = h.attached();
    repair_history(&mut h, &key);
    let origin = h.now;
    h.settle(&key, origin);
    let original = h.snapshot(&key);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    drop(h.backend.snapshot_subscribe(vec![], None).unwrap());
    for elapsed in [6, 3600, 86400, 604800] {
        h.drive(origin + Duration::from_secs(elapsed));
        assert_eq!(
            h.worker.state.runtime.lease(&key.session),
            Some(lease.clone())
        );
        assert_eq!(h.snapshot(&key).generation, Some(41));
        assert!(!h.reserved(&key));
        assert!(h.trace.lock().unwrap().stops.is_empty());
    }
    let release = h
        .backend
        .command(Command::ReleaseSession {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(release.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(h.snapshot(&key).generation, Some(41));
    h.drive(origin + Duration::from_secs(604800));
    assert!(matches!(
        release.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Released { lease: released })) if released == lease
    ));
    assert_eq!(h.snapshot(&key).generation, None);
    assert_eq!(h.trace.lock().unwrap().starts.len(), 1);
    assert_eq!(h.trace.lock().unwrap().stops.len(), 1);
    assert_eq!(
        format!("{:?}", h.snapshot(&key).conversation.timeline),
        format!("{:?}", original.conversation.timeline)
    );
}

#[test]
fn repair_actual_stopping_at_due_preserves_origin_and_authority() {
    repair_due_status(RuntimeStatus::Stopping { generation: 41 });
}

#[test]
fn repair_actual_history_receipt_survives_real_settings_timeout_and_due_idle() {
    let mut h = Harness::new();
    let key = h.attached();
    repair_history(&mut h, &key);
    // Attachment now completes one correlated read chain before this test's
    // measured Refresh. Keep those observations visible in the trace, and
    // prove their receipts settled before holding the next history response.
    let initialization = h.trace.lock().unwrap().commands.clone();
    let initialization_reads: Vec<_> = initialization
        .iter()
        .filter(|(_, _, command)| {
            matches!(
                command["type"].as_str(),
                Some("get_state" | "get_available_thinking_levels" | "get_entries")
            )
        })
        .collect();
    assert_eq!(
        initialization_reads
            .iter()
            .map(|(_, _, command)| command["type"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["get_state", "get_available_thinking_levels", "get_entries"]
    );
    for (_, request, _) in &initialization_reads {
        assert!(
            h.worker
                .state
                .runtime
                .test_pending_command(&key.session, request)
                .is_none()
        );
    }
    assert!(!h.snapshot(&key).settings.pending);
    assert!(!h.worker.state.runtime.history_pending(&key.session));
    let initial_history_reads = initialization_reads
        .iter()
        .filter(|(_, _, command)| command["type"] == "get_entries")
        .count();
    let origin = h.now;
    h.settle(&key, origin);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let resource = std::ptr::from_ref(h.worker.state.sessions.get(&key.session).unwrap());
    let history = format!("{:?}", h.snapshot(&key).conversation.timeline);
    {
        let mut trace = h.trace.lock().unwrap();
        trace.hold_history = true;
        trace.history_reply = Some(serde_json::json!({
            "entries":[
                {"id":"repair-source","type":"message","message":{"role":"user","content":"retained history"}},
                {"id":"repair-marker","type":"thinking_level_change","thinkingLevel":"off","extra":{"keep":"late"}}
            ],
            "leafId":"repair-marker"
        }));
    }
    let request = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Refresh,
        })
        .unwrap();
    let request_id = request.id().clone();
    let started = Instant::now();
    h.worker.run_once();
    let operation_deadline = h.worker.state.sessions[&key.session]
        .settings
        .operation
        .as_ref()
        .unwrap()
        .deadline;
    h.drive(origin);
    let issued = h
        .trace
        .lock()
        .unwrap()
        .commands
        .iter()
        .rev() // the held Refresh receipt follows automatic attachment history
        .find(|(_, _, command)| command["type"] == "get_entries")
        .unwrap()
        .clone();
    let receipt = h
        .worker
        .state
        .runtime
        .test_pending_command(&key.session, &issued.1)
        .unwrap()
        .clone();
    assert_eq!(receipt.kind, "get_entries");
    assert_eq!(
        receipt.context,
        h.worker.state.sessions[&key.session].settings.context
    );
    assert!(!receipt.cursor);
    assert!(receipt.deadline >= operation_deadline);
    let original_outcome = format!("{:?}", request.try_poll().unwrap());
    assert!(matches!(
        request.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let observed = h
        .backend
        .query(Query::Session {
            session: key.clone(),
        })
        .unwrap();
    let observed_id = observed.id().clone();
    let due = origin + Duration::from_secs(6);
    h.settle(&key, origin + Duration::from_secs(1));
    for _ in 0..3 {
        h.drive(due);
        assert_eq!(
            h.worker
                .state
                .runtime
                .test_pending_command(&key.session, &issued.1),
            Some(&receipt)
        );
        assert_eq!(
            h.worker.state.sessions[&key.session]
                .settings
                .operation
                .as_ref()
                .unwrap()
                .deadline,
            operation_deadline
        );
        assert!(h.worker.state.runtime.history_pending(&key.session));
        assert!(!h.reserved(&key));
        assert!(h.trace.lock().unwrap().stops.is_empty());
    }
    let wait_until = receipt.deadline.max(operation_deadline) + Duration::from_millis(10);
    while Instant::now() < wait_until {
        std::thread::sleep(
            wait_until
                .saturating_duration_since(Instant::now())
                .min(Duration::from_millis(10)),
        );
    }
    assert!(started.elapsed() >= Duration::from_secs(30));
    h.drive(due);
    assert!(
        h.worker.state.sessions[&key.session]
            .settings
            .operation
            .is_none()
    );
    assert!(matches!(
        h.worker.state.sessions[&key.session]
            .settings
            .failure
            .as_ref()
            .unwrap()
            .kind,
        crate::sessions::SettingsFailureKind::Sync
    ));
    for _ in 0..3 {
        h.drive(due);
        assert_eq!(
            h.worker
                .state
                .runtime
                .test_pending_command(&key.session, &issued.1),
            Some(&receipt)
        );
        assert!(h.worker.state.runtime.history_pending(&key.session));
        assert_eq!(
            h.worker.state.runtime.lease(&key.session),
            Some(lease.clone())
        );
        assert_eq!(
            std::ptr::from_ref(h.worker.state.sessions.get(&key.session).unwrap()),
            resource
        );
        assert_eq!(
            format!("{:?}", h.snapshot(&key).conversation.timeline),
            history
        );
        assert!(!h.reserved(&key));
        assert!(
            h.worker
                .state
                .runtime
                .release_result(&key.session, 41)
                .is_none()
        );
        assert!(h.trace.lock().unwrap().stops.is_empty());
        assert_eq!(request.id(), &request_id);
        assert_eq!(observed.id(), &observed_id);
        assert_eq!(
            format!("{:?}", request.try_poll().unwrap()),
            original_outcome
        );
    }
    assert!(matches!(
        observed.try_poll().unwrap(),
        RequestPoll::Ready(Ok(QueryResult::Session(_)))
    ));
    assert_eq!(
        h.trace
            .lock()
            .unwrap()
            .commands
            .iter()
            .filter(|(_, _, command)| command["type"] == "get_entries")
            .count()
            - initial_history_reads,
        1
    );
    {
        let mut trace = h.trace.lock().unwrap();
        assert_eq!(trace.held_history.len(), 1);
        let reply = trace.held_history.pop_front().unwrap();
        assert_eq!(reply.generation, lease.generation);
        assert_eq!(reply.session_id, key.session);
        trace.hold_history = false;
        trace.events.push_back(reply);
    }
    h.drive(due);
    assert!(
        h.worker
            .state
            .runtime
            .test_pending_command(&key.session, &issued.1)
            .is_none()
    );
    assert!(!h.worker.state.runtime.history_pending(&key.session));
    let late = h.snapshot(&key);
    assert!(format!("{:?}", late.conversation.timeline).contains("retained history"));
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .history_entries[1]
            .raw["extra"],
        serde_json::json!({"keep":"late"})
    );
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .leaf_id
            .as_deref(),
        Some("repair-marker")
    );
    h.drive(due + Duration::from_secs(20));
    assert!(
        !h.reserved(&key),
        "late quiet history completion cannot rearm settlement"
    );
    assert_eq!(h.worker.state.runtime.lease(&key.session), Some(lease));
    assert!(h.trace.lock().unwrap().stops.is_empty());
    assert_eq!(
        h.trace
            .lock()
            .unwrap()
            .commands
            .iter()
            .filter(|(_, _, command)| command["type"] == "get_entries")
            .count()
            - initial_history_reads,
        1
    );
    let fresh = due + Duration::from_secs(21);
    h.settle(&key, fresh);
    h.drive(fresh + Duration::from_millis(4999));
    assert!(!h.reserved(&key));
    for _ in 0..12 {
        h.step(fresh + Duration::from_secs(5));
        if h.reserved(&key) {
            break;
        }
    }
    assert!(h.reserved(&key));
    assert!(h.trace.lock().unwrap().stops.is_empty());
    h.drive(fresh + Duration::from_secs(5));
    assert_eq!(h.snapshot(&key).generation, None);
    assert_eq!(h.trace.lock().unwrap().stops.len(), 1);
    assert_eq!(
        std::fs::read(h.stores.store.path()).unwrap(),
        h.stores.rollback
    );
}
