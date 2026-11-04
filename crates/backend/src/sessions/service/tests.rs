//! Headless lifecycle tests for the backend-owned runtime service.
//!
//! These drive the same scheduling seam the desktop controller used to own, but
//! without a GPUI window. A deterministic runtime stands in for
//! [`RuntimeSupervisor`]; workers run on an explicit queue so each scheduling
//! decision is asserted in order.

use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use minipi_agent_protocol::RecordedSelection;
use minipi_api::identity::{BackendId, RuntimeLease, ServiceId, WorkspaceKey};
use minipi_domain::workspace::WorkspaceId;

use super::{
    ExecutionFeedback, ExecutionReady, RetiringStart, RoutedExecutionEvent, RuntimeService,
    StartOutcome,
    adapter::{WorkerJob, WorkerSpawner},
};
use crate::{
    domain::{RuntimeState, SessionId, SessionSummary},
    pi::process::{RuntimeEvent, RuntimeEventKind},
    runtime::{EventReadyWake, RuntimeCommandError, RuntimeStatus, RuntimeStopOutcome},
};

type JobQueue = Arc<Mutex<VecDeque<WorkerJob>>>;

mod capabilities;
mod controller_polling;
mod controller_wake;
mod dispatch_gate;
mod exact_stop;
mod extension_transport;
mod generation_lifecycle;
mod intake_budget;
mod logging;
mod native_source;
mod queue_control_transport;
mod queue_custody;
mod readiness;
mod start_reservation;

fn typed_extension_reply() -> crate::pi::protocol::ExtensionUiResponse {
    crate::pi::protocol::ExtensionUiResponse::new(
        "dialog",
        crate::pi::protocol::ExtensionUiResponsePayload::Confirm { confirmed: true },
    )
}

/// Deterministic stand-in for `RuntimeSupervisor`.
///
/// It records start/stop calls and hands back canned poll batches so the worker
/// path is assertable without spawning Pi.
#[derive(Default)]
struct FakeRuntime {
    running: HashMap<SessionId, u64>,
    reserved: HashMap<SessionId, u64>,
    next_generation: u64,
    start_calls: usize,
    startup_selections: Vec<(SessionId, RecordedSelection)>,
    launches: Vec<minipi_agent_protocol::AgentLaunchRequest>,
    start_error: Option<String>,
    native_file: Option<std::path::PathBuf>,
    stop_outcome: Option<RuntimeStopOutcome>,
    stop_calls: Vec<(SessionId, u64)>,
    poll_batches: VecDeque<VecDeque<RuntimeEvent>>,
    event_ready_wake: Option<EventReadyWake>,
    send_error: Option<RuntimeCommandError>,
    extension_responses: Vec<(SessionId, crate::pi::protocol::ExtensionUiResponse)>,
    extension_status_delay: Duration,
    distinct_command_ids: bool,
    ordinary_commands: Vec<serde_json::Value>,
    semantic_prompt_texts: Vec<String>,
    custody_unavailable: bool,
    custody_refused: bool,
    custody_releases: Vec<(SessionId, u64)>,
    host_managed_queue: bool,
    refuse_dispatch_hold: bool,
    dispatch_holds: Arc<std::sync::atomic::AtomicUsize>,
    send_dispatch_holds: Vec<(&'static str, usize)>,
    dispatch_gate: minipi_agent_protocol::QueueDispatchGate,
}

impl FakeRuntime {
    fn queue_poll(&mut self, events: Vec<RuntimeEvent>) {
        self.poll_batches.push_back(events.into());
    }

    fn trigger_event_ready(&self) {
        if let Some(wake) = &self.event_ready_wake {
            wake();
        }
    }
}

impl minipi_agent_protocol::QueueCustody for FakeRuntime {
    fn dispatch_policy(
        &mut self,
        _: &SessionId,
        _: u64,
    ) -> minipi_agent_protocol::QueueDispatchPolicy {
        if self.host_managed_queue {
            minipi_agent_protocol::QueueDispatchPolicy::HostManaged
        } else {
            minipi_agent_protocol::QueueDispatchPolicy::Remote
        }
    }
    fn hold_dispatch(
        &mut self,
        id: &SessionId,
        generation: u64,
    ) -> Option<minipi_agent_protocol::QueueDispatchHold> {
        use std::sync::atomic::Ordering;
        if self.refuse_dispatch_hold || self.running.get(id) != Some(&generation) {
            return None;
        }
        let held = self.dispatch_holds.clone();
        held.fetch_add(1, Ordering::SeqCst);
        Some(minipi_agent_protocol::QueueDispatchHold::new(move || {
            held.fetch_sub(1, Ordering::SeqCst);
        }))
    }
    fn dispatch_gate(
        &mut self,
        id: &SessionId,
        generation: u64,
    ) -> Option<minipi_agent_protocol::QueueDispatchGate> {
        (self.host_managed_queue && self.running.get(id) == Some(&generation))
            .then(|| self.dispatch_gate.clone())
    }
    fn replay(
        &mut self,
        id: &SessionId,
        generation: u64,
        _: &minipi_agent_protocol::Receipt,
        intent: minipi_agent_protocol::SessionIntent,
    ) -> Result<minipi_agent_protocol::Receipt, RuntimeCommandError> {
        if self.running.get(id) != Some(&generation) {
            return Err(RuntimeCommandError::NotRunning {
                session_id: id.clone(),
            });
        }
        super::RuntimeAdapter::send(self, id, intent)
    }
    fn reserve(&mut self, id: &SessionId, generation: u64) -> bool {
        // poll_batches is retained independently of running/reserved maps and
        // is delivered unchanged after stop. This opt-in supplies no barrier.
        !self.custody_refused && self.running.get(id) == Some(&generation)
    }
    fn drained(&mut self, _: &SessionId, _: u64) -> bool {
        false // This fixture supplies no physical producer join/drain proof.
    }
    fn release(&mut self, id: &SessionId, generation: u64) {
        self.custody_releases.push((id.clone(), generation));
    }
}

impl super::RuntimeAdapter for FakeRuntime {
    fn queue_custody(&mut self) -> Option<&mut dyn minipi_agent_protocol::QueueCustody> {
        if self.custody_unavailable {
            None
        } else {
            Some(self)
        }
    }
    fn set_event_ready_wake(&mut self, wake: Option<EventReadyWake>) {
        self.event_ready_wake = wake;
    }

    fn status(&self, session_id: &SessionId) -> RuntimeStatus {
        if !self.extension_status_delay.is_zero() {
            std::thread::sleep(self.extension_status_delay);
        }
        if let Some(generation) = self.reserved.get(session_id) {
            return RuntimeStatus::Stopping {
                generation: *generation,
            };
        }
        match self.running.get(session_id) {
            Some(generation) => RuntimeStatus::Running {
                generation: *generation,
            },
            None => RuntimeStatus::NotRunning,
        }
    }

    fn start(
        &mut self,
        request: minipi_agent_protocol::AgentLaunchRequest,
    ) -> Result<minipi_agent_protocol::AgentStartResult, minipi_agent_protocol::AgentStartError>
    {
        let mut native = crate::test_support::native_identity(&request);
        if let Some(path) = &self.native_file {
            native.locator = minipi_agent_protocol::NativeSessionRef::file(path);
        }
        self.launches.push(request.clone());
        let session_id = request.session;
        let selection = &request.selection;
        (|| -> anyhow::Result<u64> {
            self.start_calls += 1;
            self.startup_selections
                .push((session_id.clone(), selection.clone()));
            if let Some(error) = &self.start_error {
                return Err(anyhow::anyhow!(error.clone()));
            }
            if let Some(generation) = self.reserved.get(&session_id) {
                return Err(anyhow::anyhow!(
                    "session {session_id} is still stopping generation {generation}"
                ));
            }
            if let Some(generation) = self.running.get(&session_id) {
                return Ok(*generation);
            }
            self.next_generation += 1;
            self.running.insert(session_id, self.next_generation);
            Ok(self.next_generation)
        })()
        .map(|generation| minipi_agent_protocol::AgentStartResult::new(generation, native))
        .map_err(|error| minipi_agent_protocol::AgentStartError::Transport {
            detail: error.to_string(),
            phase: "unknown",
            reason: "unknown",
        })
    }

    fn send(
        &mut self,
        _session_id: &SessionId,
        command: minipi_agent_protocol::SessionIntent,
    ) -> Result<minipi_agent_protocol::Receipt, RuntimeCommandError> {
        self.send_dispatch_holds.push((
            command.name(),
            self.dispatch_holds
                .load(std::sync::atomic::Ordering::SeqCst),
        ));
        if let minipi_agent_protocol::SessionIntent::Prompt { text, .. } = &command {
            self.semantic_prompt_texts.push(text.clone());
        }
        let command = crate::pi::agent::commands::encode_intent(command)?;

        if let Some(error) = self.send_error.clone() {
            return Err(error);
        }
        self.ordinary_commands.push(command);
        if self.distinct_command_ids {
            Ok(minipi_agent_protocol::Receipt::new(format!(
                "extension-control-{}",
                self.ordinary_commands.len()
            )))
        } else {
            Ok(minipi_agent_protocol::Receipt::new(
                "fake-request".to_owned(),
            ))
        }
    }

    fn stop(&mut self, session_id: &SessionId, _timeout: Duration) -> RuntimeStopOutcome {
        let generation = self
            .running
            .get(session_id)
            .or_else(|| self.reserved.get(session_id))
            .copied()
            .unwrap_or(0);
        self.stop_calls.push((session_id.clone(), generation));
        if let Some(outcome) = self.stop_outcome.clone() {
            return outcome;
        }
        self.running.remove(session_id);
        self.reserved.remove(session_id);
        RuntimeStopOutcome::Stopped {
            session_id: session_id.clone(),
            generation,
            code: Some(0),
        }
    }

    fn extension_response_typed(
        &mut self,
        session_id: &SessionId,
        response: minipi_agent_protocol::ExtensionReply,
    ) -> Result<(), RuntimeCommandError> {
        let response: crate::pi::protocol::ExtensionUiResponse = response.into();

        if let Some(error) = self.send_error.clone() {
            return Err(error);
        }
        self.extension_responses
            .push((session_id.clone(), response));
        Ok(())
    }

    fn poll(&mut self) -> Vec<crate::runtime::RuntimeEvent> {
        let events: Vec<crate::pi::process::RuntimeEvent> = {
            self.poll_batches
                .pop_front()
                .map(|batch| batch.into_iter().collect())
                .unwrap_or_default()
        };
        events.into_iter().map(Into::into).collect()
    }
}

struct Harness {
    service: RuntimeService<FakeRuntime>,
    jobs: JobQueue,
    request_sequence: minipi_api::requests::RequestSequence,
    /// Owned session root so the start worker's directory creation succeeds.
    _root: tempfile::TempDir,
}

/// Service transport tests now register the actual ID of an admitted observer,
/// matching production's pre-effect owner registration without inventing IDs.
fn admitted_queue_owner(
    h: &mut Harness,
    lease: &RuntimeLease,
    deadline: Instant,
) -> minipi_api::requests::RequestHandle<()> {
    let (queue, _receiver) = minipi_api::requests::RequestQueue::<(), ()>::bounded_with_sequence(
        h.request_sequence.clone(),
        std::num::NonZeroUsize::new(1).unwrap(),
    );
    let (handle, _completion) = queue.admit(()).unwrap();
    h.service
        .own_queue_control(handle.id().clone(), lease.clone(), deadline);
    handle
}

impl Harness {
    fn new() -> Self {
        let jobs: JobQueue = Arc::new(Mutex::new(VecDeque::new()));
        let root = tempfile::tempdir().expect("session root");
        let service = RuntimeService::with_runtime(
            service_id(),
            FakeRuntime::default(),
            WorkerSpawner::queued(Arc::clone(&jobs)),
            root.path().to_path_buf(),
        );
        Self {
            service,
            jobs,
            request_sequence: minipi_api::requests::RequestSequence::new(service_id()),
            _root: root,
        }
    }

    fn open(&mut self, id: &str) {
        self.service.open(workspace_key(), summary(id)).unwrap();
    }

    /// Requests a start and runs queued worker jobs until a generation attaches.
    fn run_start(&mut self, id: &SessionId) -> u64 {
        self.service
            .ensure_runtime(id, RecordedSelection::default())
            .expect("start requested");
        let mut scheduled = 0;
        while self.service.generation(id).is_none() && scheduled < 8 {
            if !self.run_next_job() {
                let drained = self.service.drain(Duration::from_millis(20));
                if !drained.needs_frame {
                    break;
                }
            }
            scheduled += 1;
        }
        self.service.generation(id).expect("a generation attached")
    }

    fn run_next_job(&self) -> bool {
        let job = self.jobs.lock().expect("worker job queue").pop_front();
        match job {
            Some(job) => {
                job();
                true
            }
            None => false,
        }
    }

    fn run_jobs(&self) -> usize {
        let mut count = 0;
        while self.run_next_job() {
            count += 1;
        }
        count
    }
}

fn service_id() -> ServiceId {
    ServiceId {
        backend: BackendId::parse("local-test").expect("valid backend id"),
        epoch: 7,
    }
}

fn workspace_key() -> WorkspaceKey {
    WorkspaceKey {
        backend: BackendId::parse("local-test").expect("valid backend id"),
        workspace: WorkspaceId::parse("ws").expect("valid workspace id"),
    }
}

fn summary(id: &str) -> SessionSummary {
    SessionSummary {
        id: SessionId::new(id),
        session_file: None,
        workspace_root: PathBuf::from("/tmp/workspace"),
        name: None,
        name_display: None,
        first_message: None,
        last_activity: 0,
        runtime_state: RuntimeState::Idle,
        unread_activity: false,
    }
}

fn exited(id: &SessionId, generation: u64) -> RuntimeEvent {
    RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
        session_id: id.clone(),
        generation,
        kind: RuntimeEventKind::Exited { code: Some(0) },
    }
}

fn response(id: &SessionId, generation: u64, request: &str) -> RuntimeEvent {
    // Build the event through the production decoder rather than constructing a
    // response struct by hand, so the test drives the real decode path.
    let raw = serde_json::json!({"type": "response", "id": request, "success": true});
    let decoded = crate::pi::protocol::decode_record(raw);
    RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
        session_id: id.clone(),
        generation,
        kind: RuntimeEventKind::Record(decoded),
    }
}

impl<A: super::RuntimeAdapter + 'static> RuntimeService<A> {
    fn runtime_for_test(&self) -> &Arc<Mutex<A>> {
        &self.runtime
    }

    fn retiring_for_test(&self, id: &SessionId) -> Option<RetiringStart> {
        self.retiring_starts.get(id).copied()
    }
}

mod unsubmitted_exact_stop {
    use std::time::Instant;

    use minipi_api::ErrorCode;

    use super::{Arc, Duration, Harness, SessionId};

    fn attached() -> (Harness, SessionId, u64) {
        let mut h = Harness::new();
        let id = SessionId::new("held-stop-accounting");
        h.open(&id.0);
        let generation = h.run_start(&id);
        h.run_jobs();
        h.service.receive_poll_batch();
        h.service.receive_lifecycle(Duration::from_millis(20));
        let state = h.service.producers.lock().unwrap();
        assert!(state.running.is_empty() && state.unclaimed.is_empty());
        drop(state);
        (h, id, generation)
    }

    #[test]
    fn actual_release_observers_wait_for_stop_registration() {
        use minipi_api::{Backend as _, Command, CommandResult, RequestPoll};

        use crate::{
            backend::{LocalBackend, LocalBackendConfig},
            files::{WorkspaceService, api::FileServiceAdapter},
            persistence::{DraftStore, UiMetadataStore},
            workspaces::api::WorkspaceRegistryAdapter,
        };
        let (mut h, id, generation) = attached();
        let workspace = super::workspace_key();
        let root = h._root.path().to_path_buf();
        let metadata = UiMetadataStore::new(root.join("metadata.json"));
        let drafts = DraftStore::for_metadata_path(metadata.path());
        let registry = WorkspaceRegistryAdapter::migrate_and_open(
            &metadata,
            &drafts,
            "release-ledger",
            workspace.backend.clone(),
        )
        .unwrap();
        let CommandResult::ProjectRegistered(project) = registry
            .register_project(root.clone(), "Isolated".into(), None)
            .unwrap()
        else {
            panic!("project registration");
        };
        registry
            .register_workspace(crate::domain::workspace::WorkspaceDefinition {
                id: workspace.workspace.clone(),
                project_id: project.id,
                name: "Isolated".into(),
                session_ids: vec![id.clone()],
            })
            .unwrap();
        h.service.sessions.get_mut(&id).unwrap().workspace_root = root.clone();
        let ledger = Arc::clone(&h.service.producers);
        let runtime = Arc::clone(&h.service.runtime);
        let jobs = Arc::clone(&h.jobs);
        let run_jobs = || {
            while let Some(job) = { jobs.lock().unwrap().pop_front() } {
                job();
            }
        };
        let files = FileServiceAdapter::new(
            WorkspaceService::for_workspace(&root, workspace.workspace.clone()).unwrap(),
            workspace.clone(),
        );
        let (backend, mut worker) = LocalBackend::new(
            LocalBackendConfig {
                backend_id: workspace.backend.clone(),
                workspace: workspace.clone(),
                capabilities: crate::app::desktop_capabilities(),
                offline_reader: Arc::new(|_| {
                    Ok(minipi_agent_protocol::ModelCatalog {
                        models: vec![],
                        capabilities: vec![],
                        default: minipi_agent_protocol::ModelDefaults {
                            model: None,
                            thinking: None,
                        },
                    })
                }),
            },
            h.service,
            files,
            registry,
        );
        let step = |worker: &mut crate::backend::LocalBackendWorker<super::FakeRuntime>| {
            worker.run_once();
            worker.pump();
        };
        let session = minipi_api::SessionKey {
            workspace: workspace.clone(),
            session: id.clone(),
        };
        let open = backend.command(Command::OpenSession { session }).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            step(&mut worker);
            run_jobs();
            if let RequestPoll::Ready(result) = open.try_poll().unwrap() {
                result.unwrap();
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        let prepare = backend
            .command(Command::PrepareWorkspaceRelease { workspace })
            .unwrap();
        step(&mut worker);
        let RequestPoll::Ready(Ok(CommandResult::Prepared(preparation))) =
            prepare.try_poll().unwrap()
        else {
            panic!("actual preparation");
        };
        assert_eq!(preparation.leases.len(), 1);
        assert_eq!(preparation.leases[0].generation, generation);
        let approve = backend
            .command(Command::ApproveWorkspaceRelease {
                token: preparation.token.clone(),
                leases: preparation.leases,
            })
            .unwrap();
        step(&mut worker);
        assert!(matches!(
            approve.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        run_jobs();
        step(&mut worker);
        assert!(jobs.lock().unwrap().is_empty());
        let guard = ledger.lock().unwrap();
        let sequence = guard.next;
        assert!(guard.running.is_empty() && guard.unclaimed.is_empty());
        let original = backend
            .command(Command::CommitWorkspaceRelease {
                token: preparation.token.clone(),
            })
            .unwrap();
        let request_id = original.id().clone();
        step(&mut worker);
        assert!(matches!(original.try_poll().unwrap(), RequestPoll::Pending));
        let duplicate = backend
            .command(Command::CommitWorkspaceRelease {
                token: preparation.token,
            })
            .unwrap();
        step(&mut worker);
        assert!(matches!(original.try_poll().unwrap(), RequestPoll::Pending));
        assert!(matches!(
            duplicate.try_poll().unwrap(),
            RequestPoll::Pending
        ));
        assert_eq!(guard.next, sequence);
        assert!(jobs.lock().unwrap().is_empty());
        assert!(runtime.lock().unwrap().stop_calls.is_empty());
        drop(guard);
        step(&mut worker);
        run_jobs();
        step(&mut worker);
        assert!(matches!(
            original.try_poll().unwrap(),
            RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
        ));
        assert!(matches!(
            duplicate.try_poll().unwrap(),
            RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
        ));
        assert_eq!(original.id(), &request_id);
        assert_eq!(runtime.lock().unwrap().stop_calls, vec![(id, generation)]);
    }

    #[test]
    fn ledger_contention_retains_original_pending_stop_and_dispatches_once_after_unlock() {
        let (mut h, id, generation) = attached();
        let ledger = Arc::clone(&h.service.producers);
        let guard = ledger.lock().unwrap();
        let producer_sequence = guard.next;
        let deadline = Instant::now() + Duration::from_secs(30);
        h.service
            .stop_generation_until(id.clone(), generation, deadline);
        assert!(h.service.release_result(&id, generation).is_none());
        assert_eq!(
            h.service.stops[&(id.clone(), generation)].deadline,
            deadline
        );
        assert!(h.jobs.lock().unwrap().is_empty());
        assert_eq!(guard.next, producer_sequence);
        assert!(guard.running.is_empty() && guard.unclaimed.is_empty());
        assert!(h.service.runtime.lock().unwrap().stop_calls.is_empty());
        for _ in 0..4 {
            h.service.stop_generation_until(
                id.clone(),
                generation,
                deadline + Duration::from_secs(30),
            );
            h.service.receive_lifecycle(Duration::from_millis(20));
            assert!(h.service.release_result(&id, generation).is_none());
            assert!(h.jobs.lock().unwrap().is_empty());
        }
        drop(guard);
        assert!(!h.service.retirement_ready().unwrap());
        for _ in 0..4 {
            h.service.receive_lifecycle(Duration::from_millis(20));
        }
        assert_eq!(h.jobs.lock().unwrap().len(), 1);
        assert!(h.service.release_result(&id, generation).is_none());
        assert_eq!(
            h.service.stops[&(id.clone(), generation)].deadline,
            deadline
        );
        let state = ledger.lock().unwrap();
        assert_eq!(state.next, producer_sequence + 1);
        assert_eq!(state.running.len(), 1);
        assert_eq!(state.unclaimed.len(), 1);
        drop(state);
        assert_eq!(h.run_jobs(), 1);
        // Physical producer completion alone is distinct from semantic intake.
        let state = ledger.lock().unwrap();
        assert!(state.running.is_empty());
        assert_eq!(state.unclaimed.len(), 1);
        drop(state);
        assert!(h.service.release_result(&id, generation).is_none());
        h.service.receive_lifecycle(Duration::from_millis(20));
        assert!(matches!(
            h.service.release_result(&id, generation),
            Some(Ok(()))
        ));
        for _ in 0..4 {
            h.service.stop_generation_until(
                id.clone(),
                generation,
                deadline + Duration::from_secs(60),
            );
            h.service.receive_lifecycle(Duration::from_millis(20));
        }
        assert!(h.jobs.lock().unwrap().is_empty());
        assert_eq!(
            h.service.runtime.lock().unwrap().stop_calls,
            vec![(id.clone(), generation)]
        );
        assert_eq!(h.service.generation(&id), None);
        assert!(h.service.retirement_ready().unwrap());
    }

    #[test]
    fn original_deadline_expires_while_unsubmitted_and_late_unlock_cannot_dispatch() {
        let (mut h, id, generation) = attached();
        let ledger = Arc::clone(&h.service.producers);
        let guard = ledger.lock().unwrap();
        let sequence = guard.next;
        let deadline = Instant::now() + Duration::from_secs(30);
        h.service
            .stop_generation_until(id.clone(), generation, deadline);
        assert!(h.service.release_result(&id, generation).is_none());
        h.service
            .stop_generation_until(id.clone(), generation, deadline + Duration::from_secs(30));
        h.service.tick_releases(deadline);
        assert_eq!(
            h.service
                .release_result(&id, generation)
                .unwrap()
                .unwrap_err()
                .code,
            ErrorCode::DeadlineExceeded
        );
        drop(guard);
        for _ in 0..4 {
            h.service.receive_lifecycle(Duration::from_millis(20));
        }
        assert!(h.jobs.lock().unwrap().is_empty());
        assert_eq!(ledger.lock().unwrap().next, sequence);
        assert!(h.service.runtime.lock().unwrap().stop_calls.is_empty());
        assert_eq!(h.service.generation(&id), Some(generation));
        assert_eq!(
            h.service.stops[&(id.clone(), generation)].deadline,
            deadline
        );
        assert_eq!(
            h.service
                .release_result(&id, generation)
                .unwrap()
                .unwrap_err()
                .code,
            ErrorCode::DeadlineExceeded
        );
    }

    #[test]
    fn worker_rechecks_original_deadline_after_status_before_stop_effect() {
        let (mut h, id, generation) = attached();
        h.service.runtime.lock().unwrap().extension_status_delay = Duration::from_millis(100);
        h.service.stop_generation_until(
            id.clone(),
            generation,
            Instant::now() + Duration::from_millis(50),
        );
        assert_eq!(h.run_jobs(), 1);
        assert!(h.service.runtime.lock().unwrap().stop_calls.is_empty());
        h.service.receive_lifecycle(Duration::from_millis(20));
        assert_eq!(
            h.service
                .release_result(&id, generation)
                .unwrap()
                .unwrap_err()
                .code,
            ErrorCode::DeadlineExceeded
        );
        assert_eq!(h.service.generation(&id), Some(generation));
    }

    #[test]
    fn poisoned_and_exhausted_producer_accounting_stay_terminal_without_dispatch() {
        for poisoned in [false, true] {
            let (mut h, id, generation) = attached();
            if poisoned {
                let ledger = Arc::clone(&h.service.producers);
                assert!(
                    std::thread::spawn(move || {
                        let _guard = ledger.lock().unwrap();
                        panic!("isolated producer poison");
                    })
                    .join()
                    .is_err()
                );
            } else {
                h.service.test_producer_sequence(u64::MAX);
            }
            h.service.stop_generation_until(
                id.clone(),
                generation,
                Instant::now() + Duration::from_secs(30),
            );
            let error = h
                .service
                .release_result(&id, generation)
                .unwrap()
                .unwrap_err();
            assert_eq!(
                error.code,
                if poisoned {
                    ErrorCode::WorkerFailed
                } else {
                    ErrorCode::Closed
                }
            );
            for _ in 0..4 {
                h.service.receive_lifecycle(Duration::from_millis(20));
            }
            assert_eq!(
                h.service
                    .release_result(&id, generation)
                    .unwrap()
                    .unwrap_err(),
                error
            );
            assert!(h.jobs.lock().unwrap().is_empty());
            assert!(h.service.runtime.lock().unwrap().stop_calls.is_empty());
        }
    }

    #[test]
    fn deferred_registration_preserves_replacement_generation_and_foreign_completion_guards() {
        for replacement in [false, true] {
            let (mut h, id, generation) = attached();
            let ledger = Arc::clone(&h.service.producers);
            let guard = ledger.lock().unwrap();
            h.service.stop_generation_until(
                id.clone(),
                generation,
                Instant::now() + Duration::from_secs(30),
            );
            if replacement {
                h.service
                    .runtime
                    .lock()
                    .unwrap()
                    .running
                    .insert(id.clone(), generation + 1);
                h.service.sessions.get_mut(&id).unwrap().generation = Some(generation + 1);
            } else {
                h.service.runtime.lock().unwrap().stop_outcome =
                    Some(crate::runtime::RuntimeStopOutcome::Stopped {
                        session_id: SessionId::new("foreign-completion"),
                        generation,
                        code: Some(0),
                    });
            }
            drop(guard);
            h.service.receive_lifecycle(Duration::from_millis(20));
            assert_eq!(h.run_jobs(), 1);
            h.service.receive_lifecycle(Duration::from_millis(20));
            assert_eq!(
                h.service
                    .release_result(&id, generation)
                    .unwrap()
                    .unwrap_err()
                    .code,
                if replacement {
                    ErrorCode::StaleGeneration
                } else {
                    ErrorCode::UnknownOutcome
                }
            );
            assert_eq!(
                h.service.generation(&id),
                Some(if replacement {
                    generation + 1
                } else {
                    generation
                })
            );
            assert_eq!(
                h.service.runtime.lock().unwrap().stop_calls.len(),
                usize::from(!replacement)
            );
        }
    }
}
