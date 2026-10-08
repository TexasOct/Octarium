//! Headless integration tests for the composed [`LocalBackend`].
//!
//! These drive the real production composition: a [`RuntimeService`] over a
//! deterministic runtime adapter (so no Pi process is spawned), the real
//! contained [`FileServiceAdapter`] and the durable [`WorkspaceRegistryAdapter`]
//! built over an isolated metadata store, and the production [`EventHub`]. The
//! assertions cover the API contracts the desktop will rely on: bounded
//! admission, nonblocking completion, cancellation phases, atomic
//! snapshot+subscription bootstrap, scoped identity and retained outcomes.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tempfile::tempdir;

use super::{LocalBackend, LocalBackendConfig, LocalBackendWorker, REQUEST_CAPACITY};
use crate::domain::SessionId;
use crate::files::WorkspaceService;
use crate::files::api::FileServiceAdapter;
use crate::persistence::{DraftStore, UiMetadataStore};
use crate::pi::history::saved::RecordedSelection;
use crate::pi::runtime::{
    EventReadyWake, RuntimeCommandError, RuntimeEvent, RuntimeStatus, RuntimeStopOutcome,
};
use crate::sessions::service::{RuntimeAdapter, RuntimeService, WorkerJob, WorkerSpawner};
use crate::workspaces::api::WorkspaceRegistryAdapter;
use minipi_api::commands::Command;
use minipi_api::identity::{BackendId, WorkspaceKey};
use minipi_api::queries::Query;
use minipi_api::requests::{Cancellation, RequestPoll};
use minipi_api::{Backend, ErrorCode};
use minipi_domain::workspace::{WorkspaceDefinition, WorkspaceFileId, WorkspaceId};

type JobQueue = Arc<Mutex<VecDeque<WorkerJob>>>;

/// A deterministic empty offline catalog for the harness's settings reads.
fn read_test_offline_settings() -> crate::pi::offline::OfflineSettings {
    crate::pi::offline::OfflineSettings {
        models: Vec::new(),
        capabilities: Vec::new(),
        default: crate::pi::offline::OfflineDefault {
            model: None,
            thinking: None,
        },
    }
}

/// Deterministic runtime that records starts/stops and returns canned results.
#[derive(Default)]
struct FakeRuntime {
    running: HashMap<SessionId, u64>,
    next_generation: u64,
    start_calls: usize,
    stop_calls: Vec<(SessionId, u64)>,
    send_error: Option<RuntimeCommandError>,
    event_ready_wake: Option<EventReadyWake>,
}

impl RuntimeAdapter for FakeRuntime {
    fn set_event_ready_wake(&mut self, wake: Option<EventReadyWake>) {
        self.event_ready_wake = wake;
    }

    fn status(&self, session_id: &SessionId) -> RuntimeStatus {
        match self.running.get(session_id) {
            Some(generation) => RuntimeStatus::Running {
                generation: *generation,
            },
            None => RuntimeStatus::NotRunning,
        }
    }

    fn start_selected(
        &mut self,
        session_id: SessionId,
        _workspace: &Path,
        _session_root: &Path,
        _session_file: Option<&Path>,
        _selection: &RecordedSelection,
    ) -> anyhow::Result<u64> {
        self.start_calls += 1;
        self.next_generation += 1;
        self.running.insert(session_id, self.next_generation);
        Ok(self.next_generation)
    }

    fn send_command(
        &mut self,
        _session_id: &SessionId,
        _command: serde_json::Value,
    ) -> Result<String, RuntimeCommandError> {
        if let Some(error) = self.send_error.clone() {
            return Err(error);
        }
        Ok("fake-request".to_owned())
    }

    fn stop(&mut self, session_id: &SessionId, _timeout: Duration) -> RuntimeStopOutcome {
        let generation = self.running.remove(session_id).unwrap_or(0);
        self.stop_calls.push((session_id.clone(), generation));
        RuntimeStopOutcome::Stopped {
            session_id: session_id.clone(),
            generation,
            code: None,
        }
    }

    fn poll(&mut self) -> Vec<RuntimeEvent> {
        Vec::new()
    }
}

/// All the moving parts a test needs to drive the backend and inspect it.
struct Harness {
    /// Keeps the isolated metadata/draft store and project root alive.
    _dir: tempfile::TempDir,
    backend: LocalBackend,
    worker: LocalBackendWorker<FakeRuntime>,
    workspace: WorkspaceKey,
    project_root: PathBuf,
    /// The queued worker jobs, so a test can run the off-thread start/stop/poll
    /// work deterministically instead of spawning a real thread.
    jobs: JobQueue,
}

fn harness() -> Harness {
    let dir = tempdir().unwrap();
    let project_root = dir.path().join("project");
    fs::create_dir_all(&project_root).unwrap();
    let session_root = dir.path().join("sessions");
    fs::create_dir_all(&session_root).unwrap();

    let metadata_path = dir.path().join("ui-metadata.json");
    let metadata = UiMetadataStore::new(&metadata_path);
    let drafts = DraftStore::for_metadata_path(&metadata_path);
    let backend_id = BackendId::parse("local-test").unwrap();

    // Real durable registry; register one project + workspace through the
    // production adapter so the backend resolves a genuine workspace root.
    let registry = WorkspaceRegistryAdapter::migrate_and_open(
        &metadata,
        &drafts,
        "gen-one",
        backend_id.clone(),
    )
    .unwrap();
    let minipi_api::commands::CommandResult::ProjectRegistered(project) = registry
        .register_project(project_root.clone(), "Project".into(), None)
        .unwrap()
    else {
        panic!("expected a registered project");
    };
    let workspace_id = WorkspaceId::parse("ws-main").unwrap();
    registry
        .register_workspace(WorkspaceDefinition {
            id: workspace_id.clone(),
            project_id: project.id.clone(),
            name: "Main".into(),
            session_ids: vec![],
        })
        .unwrap();

    let workspace = WorkspaceKey {
        backend: backend_id.clone(),
        workspace: workspace_id,
    };
    let service = super::allocate_service_id(backend_id.clone());
    let jobs: JobQueue = Arc::new(Mutex::new(VecDeque::new()));
    let runtime = RuntimeService::with_runtime(
        service,
        FakeRuntime::default(),
        WorkerSpawner::queued(Arc::clone(&jobs)),
        session_root.clone(),
    );

    let files = FileServiceAdapter::new(
        WorkspaceService::for_workspace(project.id.as_path(), workspace.workspace.clone())
            .expect("workspace service"),
        workspace.clone(),
    );

    let config = LocalBackendConfig {
        backend_id: workspace.backend.clone(),
        workspace: workspace.clone(),
        offline_reader: std::sync::Arc::new(|root: &Path| {
            // Deterministic test catalog: one model with two levels, no
            // virtual routing. It never consults a developer SDK store.
            let _ = root;
            Ok(read_test_offline_settings())
        }),
        capabilities: minipi_api::Capabilities {
            sessions: true,
            settings: true,
            extensions: true,
            files: true,
            file_save: true,
            workspace_registry: true,
            request_capacity: std::num::NonZeroUsize::new(REQUEST_CAPACITY).unwrap(),
            subscription_capacity: std::num::NonZeroUsize::new(256).unwrap(),
            lifetime: minipi_api::LocalLifetimePolicy::desktop(),
        },
    };
    let (backend, worker) = LocalBackend::new(config, runtime, files, registry);
    Harness {
        _dir: dir,
        backend,
        worker,
        workspace,
        project_root,
        jobs,
    }
}

impl Harness {
    fn session_key(&self, id: &str) -> minipi_api::identity::SessionKey {
        minipi_api::identity::SessionKey {
            workspace: self.workspace.clone(),
            session: SessionId::new(id),
        }
    }

    /// Runs every currently-queued worker job to completion. Production spawns
    /// one OS thread per job; tests run them inline so the start/stop/poll path
    /// is deterministic.
    fn run_jobs(&self) {
        loop {
            let job = self.jobs.lock().expect("job queue").pop_front();
            match job {
                Some(job) => job(),
                None => break,
            }
        }
    }

    /// Drives the backend until the runtime attaches a generation for `id`: run
    /// queued start jobs, then pump the service so the start outcome attaches.
    fn settle_start(&mut self, id: &SessionId) {
        let key = self.session_key(&id.0);
        for _ in 0..8 {
            self.run_jobs();
            self.worker.pump();
            if self.worker.attached_generation(&key).is_some() {
                return;
            }
        }
    }

    /// Replaces the offline catalog reader for the failure path.
    fn set_offline_reader(&mut self, reader: crate::pi::offline::OfflineReader) {
        self.worker.set_offline_reader(reader);
    }
}

#[test]
fn open_session_admits_completes_and_retains_its_outcome() {
    let mut h = harness();
    let key = h.session_key("sess-1");
    let handle = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();

    // Admission returns before the worker has executed: the request is pending.
    assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));

    h.worker.run_once();

    let RequestPoll::Ready(result) = handle.try_poll().unwrap() else {
        panic!("expected a completed command");
    };
    let minipi_api::CommandResult::SessionOpened(opened) = result.unwrap() else {
        panic!("expected a session-opened receipt");
    };
    assert_eq!(opened, key);

    // The outcome is retained for later lookup by identity, independent of the
    // event stream.
    let outcome = h
        .backend
        .query(Query::RequestOutcome {
            request: handle.id().clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(outcome) = outcome.try_poll().unwrap() else {
        panic!("expected an outcome");
    };
    let minipi_api::QueryResult::RequestOutcome(retained) = outcome.unwrap() else {
        panic!("expected a retained outcome");
    };
    assert!(matches!(
        retained,
        minipi_api::requests::RetainedOutcome::Command(Ok(_))
    ));

    // The real runtime service retained the identity as a dormant open session.
    assert!(h.worker.is_session_open(&h.session_key("sess-1")));
}

#[test]
fn a_full_admission_queue_is_a_structured_refusal() {
    let h = harness();
    // Never run the worker: admission fills the bounded queue exactly once.
    let mut rejected = None;
    for i in 0..(REQUEST_CAPACITY + 5) {
        let cmd = Command::OpenSession {
            session: h.session_key(&format!("sess-{i}")),
        };
        if let Err(error) = h.backend.command(cmd) {
            rejected = Some(error);
            break;
        }
    }
    let error = rejected.expect("the bounded queue must eventually refuse");
    assert_eq!(error.code, ErrorCode::QueueFull);
}

#[test]
fn cancellation_before_execution_prevents_effects() {
    let h = harness();
    let handle = h
        .backend
        .command(Command::OpenSession {
            session: h.session_key("sess-cancel"),
        })
        .unwrap();
    // Not yet executed: cancellation prevents the effect and is reported.
    let cancellation = h.backend.cancel(handle.id()).unwrap();
    assert_eq!(cancellation, Cancellation::CancelledBeforeExecution);

    let RequestPoll::Ready(result) = handle.try_poll().unwrap() else {
        panic!("expected a terminal outcome");
    };
    assert_eq!(result.unwrap_err().code, ErrorCode::Cancelled);

    // A second cancellation observes the write-once completion.
    assert_eq!(
        h.backend.cancel(handle.id()).unwrap(),
        Cancellation::AlreadyCompleted
    );
}

#[test]
fn cancellation_after_completion_is_not_replayed() {
    let mut h = harness();
    let handle = h
        .backend
        .command(Command::OpenSession {
            session: h.session_key("sess-done"),
        })
        .unwrap();
    h.worker.run_once();
    // The operation already completed; cancelling cannot undo it.
    assert_eq!(
        h.backend.cancel(handle.id()).unwrap(),
        Cancellation::AlreadyCompleted
    );
}

#[test]
fn snapshot_and_subscription_share_one_revision_barrier() {
    let h = harness();
    let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
    // The initial snapshot already carries the durable registry adopted at
    // composition, under the same cursor the subscription observes.
    assert_eq!(
        bootstrap.snapshot.cursor.service,
        h.backend.identity(),
        "snapshot cursor is scoped to this service epoch"
    );
    assert_eq!(bootstrap.snapshot.registry.workspaces.len(), 2);
    assert_eq!(bootstrap.snapshot.registry.projects.len(), 1);
}

#[test]
fn querying_the_registry_reads_the_durable_adapter() {
    let mut h = harness();
    let handle = h.backend.query(Query::Registry).unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(result) = handle.try_poll().unwrap() else {
        panic!("expected a registry result");
    };
    let minipi_api::QueryResult::Registry(snapshot) = result.unwrap() else {
        panic!("expected a registry snapshot");
    };
    assert_eq!(snapshot.workspaces.len(), 2);
    assert_eq!(snapshot.projects.len(), 1);
}

#[test]
fn a_foreign_workspace_scope_is_refused_before_any_effect() {
    let mut h = harness();
    let foreign = WorkspaceKey {
        backend: BackendId::parse("other-backend").unwrap(),
        workspace: WorkspaceId::parse("ws-other").unwrap(),
    };
    let handle = h
        .backend
        .command(Command::OpenSession {
            session: minipi_api::identity::SessionKey {
                workspace: foreign,
                session: SessionId::new("sess-foreign"),
            },
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(result) = handle.try_poll().unwrap() else {
        panic!("expected a terminal outcome");
    };
    assert_eq!(result.unwrap_err().code, ErrorCode::WrongBackend);
}

#[test]
fn a_stale_service_epoch_cannot_cancel_a_live_request() {
    let h = harness();
    let handle = h
        .backend
        .command(Command::OpenSession {
            session: h.session_key("sess-epoch"),
        })
        .unwrap();
    let mut stale = handle.id().clone();
    stale.service.epoch = stale.service.epoch.wrapping_add(1);
    let error = h.backend.cancel(&stale).unwrap_err();
    assert_eq!(error.code, ErrorCode::StaleService);
}

#[test]
fn file_queries_drive_the_contained_service() {
    let mut h = harness();
    fs::write(h.project_root.join("readme.txt"), "hello").unwrap();

    // Resolve a lexical id to its live canonical identity.
    let resolve = h
        .backend
        .query(Query::ResolveFile {
            workspace: h.workspace.clone(),
            path: WorkspaceFileId::new("readme.txt").unwrap(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::FileResolved(key))) =
        resolve.try_poll().unwrap()
    else {
        panic!("expected a resolved file key");
    };
    assert_eq!(key.workspace, h.workspace);

    // Load it under the current (zero) generation.
    let load = h
        .backend
        .query(Query::LoadFile {
            file: key.clone(),
            generation: 0,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::FileLoaded { text, .. })) =
        load.try_poll().unwrap()
    else {
        panic!("expected loaded text");
    };
    assert_eq!(text.text, "hello");
}

#[test]
fn handle_drop_does_not_cancel_or_replay_an_admitted_operation() {
    let mut h = harness();
    let handle = h
        .backend
        .command(Command::OpenSession {
            session: h.session_key("sess-drop"),
        })
        .unwrap();
    let id = handle.id().clone();
    drop(handle);
    // The admitted operation still executes exactly once.
    h.worker.run_once();
    let outcome = h
        .backend
        .query(Query::RequestOutcome { request: id })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::RequestOutcome(retained))) =
        outcome.try_poll().unwrap()
    else {
        panic!("expected retained outcome");
    };
    assert!(matches!(
        retained,
        minipi_api::requests::RetainedOutcome::Command(Ok(_))
    ));
    assert!(h.worker.is_session_open(&h.session_key("sess-drop")));
}

/// One more composition invariant: the OpenSession command captures the
/// registered workspace root from the durable registry rather than the process
/// working directory.
#[test]
fn open_session_uses_the_registered_root_not_the_process_cwd() {
    let mut h = harness();
    let key = h.session_key("sess-root");
    let handle = h
        .backend
        .command(Command::OpenSession { session: key })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = handle.try_poll().unwrap() else {
        panic!("expected acceptance");
    };
    assert_eq!(
        h.worker.session_root_of(&h.session_key("sess-root")),
        Some(h.project_root.clone())
    );
    assert_ne!(h.project_root, std::env::current_dir().unwrap());
}

#[test]
fn registering_a_project_persists_and_publishes_to_observers() {
    let mut h = harness();
    use minipi_api::events::{BackendEvent, SubscriptionPoll};
    // Subscribe before the mutation so the event is observable under the hub's
    // single revision barrier.
    let bootstrap = h.backend.snapshot_subscribe(vec![], None).unwrap();
    let second_root = h.project_root.join("second");
    fs::create_dir_all(&second_root).unwrap();

    let handle = h
        .backend
        .command(Command::RegisterProject {
            root: second_root.clone(),
            display_name: "Second".into(),
            description: Some("a second project".into()),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(result) = handle.try_poll().unwrap() else {
        panic!("expected a registered project");
    };
    let minipi_api::CommandResult::ProjectRegistered(project) = result.unwrap() else {
        panic!("expected a project receipt");
    };
    assert_eq!(project.display_name, "Second");

    // The durable registry now carries the new project, and the observer saw a
    // registry change published under the same revision barrier.
    let mut seen_registry_change = false;
    while let SubscriptionPoll::Event(event) = bootstrap.subscription.try_poll().unwrap() {
        if let BackendEvent::RegistryChanged(snapshot) = event.value {
            assert!(snapshot.projects.iter().any(|p| p.id == project.id));
            seen_registry_change = true;
        }
    }
    assert!(seen_registry_change, "a registry change must be published");

    // A fresh snapshot also reports the new project count.
    let snapshot = h.backend.snapshot_subscribe(vec![], None).unwrap().snapshot;
    assert_eq!(snapshot.registry.projects.len(), 2);
}

#[test]
fn a_rejected_registry_mutation_leaves_the_snapshot_unchanged() {
    let mut h = harness();
    // Removing the project that still owns the registered workspace is refused.
    let projects = h.backend.query(Query::Registry).unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Registry(snapshot))) =
        projects.try_poll().unwrap()
    else {
        panic!("expected a registry snapshot");
    };
    let project = snapshot.projects[0].id.clone();

    let remove = h
        .backend
        .command(Command::RemoveProject {
            project: project.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(result) = remove.try_poll().unwrap() else {
        panic!("expected a terminal outcome");
    };
    assert!(
        result.is_err(),
        "a project that owns a workspace cannot be removed"
    );

    // The refused mutation did not publish a change: a fresh snapshot still
    // carries the original registry.
    let after = h.backend.snapshot_subscribe(vec![], None).unwrap().snapshot;
    assert_eq!(after.registry.projects.len(), 1);
    assert_eq!(after.registry.workspaces.len(), 2);
}

#[test]
fn saving_a_file_writes_through_the_contained_service_and_advances_generation() {
    let mut h = harness();
    fs::write(h.project_root.join("notes.txt"), "original").unwrap();

    let resolve = h
        .backend
        .query(Query::ResolveFile {
            workspace: h.workspace.clone(),
            path: WorkspaceFileId::new("notes.txt").unwrap(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::FileResolved(key))) =
        resolve.try_poll().unwrap()
    else {
        panic!("expected a resolved file key");
    };

    // Read the current fingerprint under the initial generation.
    let stat = h
        .backend
        .query(Query::StatFile {
            file: key.clone(),
            generation: 0,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::FileStat { fingerprint, .. })) =
        stat.try_poll().unwrap()
    else {
        panic!("expected a stat fingerprint");
    };

    let save = h
        .backend
        .command(Command::SaveFile {
            file: key.clone(),
            generation: 0,
            text: Arc::new("edited".to_owned()),
            line_ending: minipi_api::files::LineEnding::Lf,
            target: minipi_api::files::SaveTarget::Existing {
                expected: fingerprint,
            },
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(result) = save.try_poll().unwrap() else {
        panic!("expected a terminal outcome");
    };
    let minipi_api::CommandResult::FileSaved { generation, .. } = result.unwrap() else {
        panic!("expected a file-saved receipt");
    };
    assert_eq!(generation, 1, "a successful save advances the generation");
    assert_eq!(
        fs::read_to_string(h.project_root.join("notes.txt")).unwrap(),
        "edited"
    );

    // A save against the stale generation is now refused rather than silently
    // rewriting the freshly saved disk state.
    let stale = h
        .backend
        .command(Command::SaveFile {
            file: key,
            generation: 0,
            text: Arc::new("stale".to_owned()),
            line_ending: minipi_api::files::LineEnding::Lf,
            target: minipi_api::files::SaveTarget::RecreateConfirmed,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(result) = stale.try_poll().unwrap() else {
        panic!("expected a terminal outcome");
    };
    assert_eq!(result.unwrap_err().code, ErrorCode::StaleRevision);
    assert_eq!(
        fs::read_to_string(h.project_root.join("notes.txt")).unwrap(),
        "edited"
    );
}

// ---- B2-L1 session execution, close and release arms ----------------------

/// Opens a session through the API and attaches a runtime by delivering one
/// first prompt. Opening alone is dormant; the first prompt captures the argv
/// and triggers the start, which the queued worker then attaches.
fn open_and_attach(h: &mut Harness, id: &str) -> minipi_api::identity::SessionKey {
    let key = h.session_key(id);
    let handle = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionOpened(opened))) =
        handle.try_poll().unwrap()
    else {
        panic!("expected a session-opened receipt");
    };
    assert_eq!(opened, key);

    // The first prompt is the start trigger; it defers while the start is in
    // flight and is flushed exactly once on attachment.
    let prompt = h
        .backend
        .command(Command::Prompt {
            session: key.clone(),
            text: "first prompt".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(receipt))) =
        prompt.try_poll().unwrap()
    else {
        panic!("expected a deferred delivery receipt");
    };
    assert!(receipt.prompt_version.is_some());

    h.settle_start(&key.session);
    key
}

#[test]
fn create_session_and_discover_reports_the_new_identity() {
    let mut h = harness();

    let create = h
        .backend
        .command(Command::CreateSession {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionCreated(created))) =
        create.try_poll().unwrap()
    else {
        panic!("expected a created session");
    };
    assert_eq!(created.workspace, h.workspace);

    let discover = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Sessions(records))) =
        discover.try_poll().unwrap()
    else {
        panic!("expected session records");
    };
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].summary.id, created.session);
    // The dormant identity captured the registered root, not the cwd.
    assert_eq!(records[0].summary.workspace_root, h.project_root);
    assert_eq!(
        records[0].summary.runtime_state,
        crate::domain::RuntimeState::Dormant
    );
}

#[test]
fn opening_a_session_reads_history_without_starting_pi() {
    let mut h = harness();
    let key = h.session_key("dormant-1");
    let handle = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = handle.try_poll().unwrap() else {
        panic!("expected acceptance");
    };

    // The identity is retained but no generation is attached: opening is
    // dormant and never starts Pi.
    assert!(h.worker.is_session_open(&key));
    assert_eq!(h.worker.attached_generation(&key), None);
    assert_eq!(h.worker.session_root_of(&key), Some(h.project_root.clone()));

    // Only the read-only catalog discovery ran; no start job was queued.
    assert!(h.jobs.lock().unwrap().is_empty());
}

#[test]
fn a_first_prompt_on_a_dormant_session_defers_with_a_version() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "prompt-dormant");

    // Re-open the same identity is idempotent, and the first prompt attaches.
    let prompt = h
        .backend
        .command(Command::Prompt {
            session: key.clone(),
            text: "hello".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(receipt))) =
        prompt.try_poll().unwrap()
    else {
        panic!("expected a delivery receipt");
    };
    // A delivered first prompt reports the exact attached generation lease.
    assert_eq!(
        receipt.lease.generation,
        h.worker.attached_generation(&key).unwrap()
    );
    assert_eq!(receipt.lease.session, key);
}

#[test]
fn a_prompt_before_attachment_defers_and_records_a_version() {
    let mut h = harness();
    // Open only: no worker job run, so no generation is attached.
    let key = h.session_key("prompt-deferred");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = open.try_poll().unwrap() else {
        panic!("expected acceptance");
    };

    let prompt = h
        .backend
        .command(Command::Prompt {
            session: key.clone(),
            text: "first-turn".into(),
            mode: minipi_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(receipt))) =
        prompt.try_poll().unwrap()
    else {
        panic!("expected a deferred delivery receipt");
    };
    // The start is in flight and the prompt is held with a version; it is not
    // silently dropped and not replayed.
    assert!(receipt.prompt_version.is_some());
    assert_eq!(
        h.worker.deferred_prompt_version(&key),
        receipt.prompt_version
    );

    // Running the start job attaches the generation; the deferred prompt then
    // flushes exactly once and no longer has a pending version.
    h.settle_start(&key.session);
    assert!(h.worker.attached_generation(&key).is_some());
    assert_eq!(h.worker.deferred_prompt_version(&key), None);
}

#[test]
fn rename_and_settings_setters_require_a_live_generation() {
    let mut h = harness();
    let key = h.session_key("setters");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = open.try_poll().unwrap() else {
        panic!("expected acceptance");
    };

    // Before a generation attaches, a model setter is a typed Starting refusal.
    let model = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Model(
                minipi_api::commands::ModelChoice {
                    provider: "anthropic".into(),
                    id: "claude".into(),
                },
            ),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = model.try_poll().unwrap() else {
        panic!("expected a typed refusal");
    };
    assert_eq!(error.code, ErrorCode::Starting);

    // After attachment the setter is delivered.
    h.settle_start(&key.session);
    let model = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Model(
                minipi_api::commands::ModelChoice {
                    provider: "anthropic".into(),
                    id: "claude".into(),
                },
            ),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. })) =
        model.try_poll().unwrap()
    else {
        panic!("expected an applied setting");
    };

    // A second setter is single-flight while the first is unsettled: it is a
    // typed Busy refusal rather than an accepted duplicate.
    let busy = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Refresh,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = busy.try_poll().unwrap() else {
        panic!("expected a busy refusal");
    };
    assert_eq!(error.code, ErrorCode::Busy);
}

#[test]
fn clear_queue_stop_work_and_release_use_the_exact_lease() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "lifecycle");
    let generation = h.worker.attached_generation(&key).unwrap();
    let lease = minipi_api::identity::RuntimeLease {
        service: h.backend.identity(),
        session: key.clone(),
        generation,
    };

    let clear = h
        .backend
        .command(Command::ClearQueue {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. })) =
        clear.try_poll().unwrap()
    else {
        panic!("expected a clear acknowledgement");
    };

    let stop = h
        .backend
        .command(Command::StopWork {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. })) =
        stop.try_poll().unwrap()
    else {
        panic!("expected a stop acknowledgement");
    };
    // Stop does not release the process: the generation is still attached.
    assert_eq!(h.worker.attached_generation(&key), Some(generation));

    // A stale service epoch cannot release this generation.
    let mut stale = lease.clone();
    stale.service.epoch = stale.service.epoch.wrapping_add(1);
    let refused = h
        .backend
        .command(Command::ReleaseSession { lease: stale })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = refused.try_poll().unwrap() else {
        panic!("expected a stale refusal");
    };
    assert_eq!(error.code, ErrorCode::StaleService);

    // Release schedules the exact-generation stop and reports the lease.
    let release = h
        .backend
        .command(Command::ReleaseSession {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Released { lease: released })) =
        release.try_poll().unwrap()
    else {
        panic!("expected a release receipt");
    };
    assert_eq!(released, lease);
}

#[test]
fn session_close_prepare_cancel_and_commit_are_staged() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "close-1");
    let generation = h.worker.attached_generation(&key).unwrap();

    // Prepare captures the generation without releasing anything.
    let prepare = h
        .backend
        .command(Command::PrepareSessionClose {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionClosePrepared {
        token,
        session: prepared_session,
        lease,
    })) = prepare.try_poll().unwrap()
    else {
        panic!("expected a close preparation");
    };
    assert_eq!(prepared_session, key);
    assert_eq!(lease.unwrap().generation, generation);
    assert_eq!(h.worker.attached_generation(&key), Some(generation));

    // Cancel restores the open phase and releases nothing.
    let cancel = h
        .backend
        .command(Command::CancelSessionClose {
            token: token.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. })) =
        cancel.try_poll().unwrap()
    else {
        panic!("expected cancel acceptance");
    };
    assert_eq!(h.worker.attached_generation(&key), Some(generation));

    // A second prepare then commits the captured generation.
    let prepare = h
        .backend
        .command(Command::PrepareSessionClose {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::SessionClosePrepared { token, .. })) =
        prepare.try_poll().unwrap()
    else {
        panic!("expected a second close preparation");
    };
    let commit = h
        .backend
        .command(Command::CommitSessionClose {
            token: token.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Released { lease })) =
        commit.try_poll().unwrap()
    else {
        panic!("expected a commit release");
    };
    assert_eq!(lease.generation, generation);
    // The committed token cannot be reused.
    let reuse = h
        .backend
        .command(Command::CommitSessionClose { token })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = reuse.try_poll().unwrap() else {
        panic!("expected a not-found refusal");
    };
    assert_eq!(error.code, ErrorCode::NotFound);
}

#[test]
fn archive_and_restore_move_the_identity_between_orders() {
    let mut h = harness();
    let key = h.session_key("archive-1");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = open.try_poll().unwrap() else {
        panic!("expected acceptance");
    };

    let archive = h
        .backend
        .command(Command::ArchiveSession {
            session: key.clone(),
            archived_at: 42,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. })) =
        archive.try_poll().unwrap()
    else {
        panic!("expected an archive acknowledgement");
    };

    let discover = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Sessions(records))) =
        discover.try_poll().unwrap()
    else {
        panic!("expected records");
    };
    assert!(
        records.is_empty(),
        "an archived session leaves the active order"
    );

    let restore = h
        .backend
        .command(Command::RestoreSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. })) =
        restore.try_poll().unwrap()
    else {
        panic!("expected a restore acknowledgement");
    };

    let discover = h
        .backend
        .query(Query::DiscoverSessions {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Sessions(records))) =
        discover.try_poll().unwrap()
    else {
        panic!("expected records");
    };
    assert_eq!(records.len(), 1);
    // Restoring a non-archived identity is a typed not-found refusal.
    let again = h
        .backend
        .command(Command::RestoreSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = again.try_poll().unwrap() else {
        panic!("expected a not-found refusal");
    };
    assert_eq!(error.code, ErrorCode::NotFound);
}

#[test]
fn respond_to_extension_requires_a_current_lease() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "ext-1");
    let generation = h.worker.attached_generation(&key).unwrap();
    let lease = minipi_api::identity::RuntimeLease {
        service: h.backend.identity(),
        session: key.clone(),
        generation,
    };

    let respond = h
        .backend
        .command(Command::RespondToExtension {
            lease: lease.clone(),
            request: "ext-req-1".into(),
            answer: minipi_api::commands::ExtensionAnswer::Confirm(true),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. })) =
        respond.try_poll().unwrap()
    else {
        panic!("expected an extension acknowledgement");
    };

    // A wrong generation cannot answer the extension.
    let mut wrong = lease;
    wrong.generation = wrong.generation.wrapping_add(3);
    let refused = h
        .backend
        .command(Command::RespondToExtension {
            lease: wrong,
            request: "ext-req-1".into(),
            answer: minipi_api::commands::ExtensionAnswer::Cancel,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = refused.try_poll().unwrap() else {
        panic!("expected a stale refusal");
    };
    assert_eq!(error.code, ErrorCode::StaleGeneration);
}

#[test]
fn workspace_release_is_a_two_phase_capture() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "release-1");
    let generation = h.worker.attached_generation(&key).unwrap();

    let prepare = h
        .backend
        .command(Command::PrepareWorkspaceRelease {
            workspace: h.workspace.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Prepared(preparation))) =
        prepare.try_poll().unwrap()
    else {
        panic!("expected a prepared release");
    };
    assert_eq!(preparation.leases.len(), 1);
    assert_eq!(preparation.leases[0].generation, generation);

    // Validation confirms the exact captured generation.
    let validate = h
        .backend
        .query(Query::ValidateWorkspaceRelease {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::ReleaseValidated(validated))) =
        validate.try_poll().unwrap()
    else {
        panic!("expected a validated release");
    };
    assert_eq!(validated.leases, preparation.leases);

    // Approval must match the prepared leases exactly.
    let mismatched = h
        .backend
        .command(Command::ApproveWorkspaceRelease {
            token: preparation.token.clone(),
            leases: vec![],
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = mismatched.try_poll().unwrap() else {
        panic!("expected a stale refusal");
    };
    assert_eq!(error.code, ErrorCode::StaleGeneration);

    let approve = h
        .backend
        .command(Command::ApproveWorkspaceRelease {
            token: preparation.token.clone(),
            leases: preparation.leases.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = approve.try_poll().unwrap() else {
        panic!("expected an approval");
    };

    // Progress reports the captured generation as still pending until commit.
    let progress = h
        .backend
        .query(Query::WorkspaceReleaseProgress {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::ReleaseProgress(progress))) =
        progress.try_poll().unwrap()
    else {
        panic!("expected progress");
    };
    assert_eq!(progress.pending.len(), 1);
    assert!(progress.released.is_empty());

    // Commit schedules the exact-generation stop.
    let commit = h
        .backend
        .command(Command::CommitWorkspaceRelease {
            token: preparation.token.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. })) =
        commit.try_poll().unwrap()
    else {
        panic!("expected a committed release");
    };

    // Cancel of an unknown token is a typed not-found refusal.
    let cancel = h
        .backend
        .command(Command::CancelWorkspaceRelease {
            token: preparation.token,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = cancel.try_poll().unwrap() else {
        panic!("expected a not-found refusal");
    };
    assert_eq!(error.code, ErrorCode::NotFound);
}

#[test]
fn flush_persistence_reports_a_durable_revision() {
    let mut h = harness();
    let flush = h.backend.command(Command::FlushPersistence).unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::PersistenceFlushed { revision })) =
        flush.try_poll().unwrap()
    else {
        panic!("expected a persistence flush");
    };
    // The registry already persisted both registrations at composition, so the
    // durable revision is nonzero and stable across the flush.
    assert!(revision >= 1);

    // A registry mutation advances the durable revision reported by flush.
    let project_root = h.project_root.join("flush-project");
    fs::create_dir_all(&project_root).unwrap();
    let register = h
        .backend
        .command(Command::RegisterProject {
            root: project_root,
            display_name: "Flush".into(),
            description: None,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = register.try_poll().unwrap() else {
        panic!("expected a registered project");
    };
    let flush = h.backend.command(Command::FlushPersistence).unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::PersistenceFlushed { revision: later })) =
        flush.try_poll().unwrap()
    else {
        panic!("expected a persistence flush");
    };
    assert!(later > revision);
}

#[test]
fn query_session_and_settings_project_the_retained_resource() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "project-1");

    let session = h
        .backend
        .query(Query::Session {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Session(snapshot))) =
        session.try_poll().unwrap()
    else {
        panic!("expected a session snapshot");
    };
    assert_eq!(snapshot.key, key);
    assert_eq!(snapshot.generation, h.worker.attached_generation(&key));

    let settings = h
        .backend
        .query(Query::Settings {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Settings(_))) = settings.try_poll().unwrap()
    else {
        panic!("expected settings");
    };
}

#[test]
fn history_query_returns_an_empty_batch_for_a_dormant_identity() {
    let mut h = harness();
    let key = h.session_key("history-1");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = open.try_poll().unwrap() else {
        panic!("expected acceptance");
    };

    let history = h
        .backend
        .query(Query::History {
            session: key.clone(),
            since: None,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::History(batch))) =
        history.try_poll().unwrap()
    else {
        panic!("expected a history batch");
    };
    // No session file: the identity has no history, and the batch is empty
    // rather than fabricated.
    assert!(batch.entries.is_empty());

    // History for an identity that was never opened is a typed refusal.
    let missing = h
        .backend
        .query(Query::History {
            session: h.session_key("never-opened"),
            since: None,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = missing.try_poll().unwrap() else {
        panic!("expected a not-open refusal");
    };
    assert_eq!(error.code, ErrorCode::NotOpen);
}

#[test]
fn settings_refresh_reads_the_offline_catalog_without_starting_pi() {
    let mut h = harness();
    // Open but do not attach: a refresh must not start Pi.
    let key = h.session_key("refresh-1");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = open.try_poll().unwrap() else {
        panic!("expected acceptance");
    };

    let refresh = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Refresh,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::CommandResult::Applied { .. })) =
        refresh.try_poll().unwrap()
    else {
        panic!("expected a catalog refresh");
    };
    // The refresh performed a real read and never started a runtime.
    assert_eq!(h.worker.attached_generation(&key), None);

    // The settings snapshot reflects the completed catalog read.
    let settings = h
        .backend
        .query(Query::Settings {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(minipi_api::QueryResult::Settings(snapshot))) =
        settings.try_poll().unwrap()
    else {
        panic!("expected settings");
    };
    assert!(!snapshot.pending, "the read completed and is not pending");
}

#[test]
fn a_failing_catalog_read_is_a_typed_error() {
    let mut h = harness();
    // Swap in a reader that fails; the same service must report a typed error.
    h.set_offline_reader(Arc::new(|_: &Path| Err("catalog is unreadable".to_owned())));
    let key = h.session_key("refresh-fail");
    let open = h
        .backend
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Ok(_)) = open.try_poll().unwrap() else {
        panic!("expected acceptance");
    };

    let refresh = h
        .backend
        .command(Command::Settings {
            session: key.clone(),
            intent: minipi_api::commands::SettingsIntent::Retry,
        })
        .unwrap();
    h.worker.run_once();
    let RequestPoll::Ready(Err(error)) = refresh.try_poll().unwrap() else {
        panic!("expected a typed read failure");
    };
    assert_eq!(error.code, ErrorCode::ReadFailed);
}
