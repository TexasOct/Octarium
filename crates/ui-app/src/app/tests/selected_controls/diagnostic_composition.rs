//! Consumer-local real Backend/writer/file composition; only runtime and terminal time are
//! controlled.
use std::{
    collections::{HashMap, VecDeque},
    time::Duration,
};

use octarium_agent_protocol as agent;
use octarium_service::{LocalBackend, LocalBackendConfig};
use octarium_sessions::service::{RuntimeAdapter, RuntimeService, WorkerJob, WorkerSpawner};
use octarium_store::{
    files::{
        FileIoExecutor, FileIoOutcome, FileIoRequest, FileResource, FileResourceCommand,
        FileResourceState, WorkspaceService,
    },
    persistence::{
        ClientPreferenceCoordinator, ClientPreferenceStore, ClientPreferences, DraftStore,
        UiMetadataStore,
    },
    workspaces::WorkspaceRegistryAdapter,
};
use octarium_ui_files::client::{Wake, *};

use super::*;
mod verifier;

#[derive(Default)]
struct DiagnosticRuntime {
    running: HashMap<octarium_domain::SessionId, u64>,
    next: u64,
    admitted_commands: Arc<std::sync::atomic::AtomicU64>,
}
impl RuntimeAdapter for DiagnosticRuntime {
    fn status(&self, id: &octarium_domain::SessionId) -> agent::AgentStatus {
        self.running
            .get(id)
            .map(|generation| agent::AgentStatus::Running {
                generation: *generation,
            })
            .unwrap_or(agent::AgentStatus::NotRunning)
    }
    fn start(
        &mut self,
        request: octarium_agent_protocol::AgentLaunchRequest,
    ) -> Result<octarium_agent_protocol::AgentStartResult, agent::AgentStartError> {
        let native = octarium_agent_protocol::NativeSessionIdentity::new(
            request.session.clone(),
            request.resume.unwrap_or_else(|| {
                octarium_agent_protocol::NativeSessionRef::opaque(
                    "fixture",
                    request.session.0.clone(),
                )
            }),
        );
        let id = request.session;
        self.running.insert(id, 1);
        Ok(octarium_agent_protocol::AgentStartResult::new(1, native))
    }
    fn send(
        &mut self,
        _: &octarium_domain::SessionId,
        _: agent::SessionIntent,
    ) -> Result<octarium_agent_protocol::Receipt, agent::AgentCommandError> {
        self.next += 1;
        self.admitted_commands
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(octarium_agent_protocol::Receipt::new(format!(
            "fixture-{}",
            self.next
        )))
    }
    fn extension_response_typed(
        &mut self,
        _: &octarium_domain::SessionId,
        _: agent::ExtensionReply,
    ) -> Result<(), agent::AgentCommandError> {
        Ok(())
    }
    fn stop(&mut self, id: &octarium_domain::SessionId, _: Duration) -> agent::AgentStopOutcome {
        self.running.remove(id);
        agent::AgentStopOutcome::Stopped {
            session_id: id.clone(),
            generation: 1,
            code: Some(0),
        }
    }
    fn poll(&mut self) -> Vec<agent::AgentEnvelope> {
        vec![]
    }
}

struct BackendFileFactory(WorkspaceService);
struct ResolveBackendFile(octarium_domain::workspace::WorkspaceFileId);
impl ResolveFileJob for ResolveBackendFile {
    fn run(self: Box<Self>) -> Result<octarium_domain::workspace::WorkspaceFileId, String> {
        Ok(self.0)
    }
}
impl FilePolicyFactory for BackendFileFactory {
    fn resolve(
        &self,
        _: &octarium_domain::workspace::WorkspaceId,
        file: &octarium_domain::workspace::WorkspaceFileId,
    ) -> Result<Box<dyn ResolveFileJob>, String> {
        Ok(Box::new(ResolveBackendFile(file.clone())))
    }
    fn bind(
        &self,
        workspace: &octarium_domain::workspace::WorkspaceId,
        file: &octarium_domain::workspace::WorkspaceFileId,
    ) -> Result<Box<dyn FilePolicy>, String> {
        let (send, receive) = std::sync::mpsc::channel();
        Ok(Box::new(BackendFilePolicy {
            model: FileResource::new(workspace.clone(), file.clone()),
            executor: FileIoExecutor::new(self.0.clone()),
            jobs: vec![],
            send,
            receive,
            pending: 0,
            wake: Arc::new(|| {}),
        }))
    }
}
struct BackendFileJob {
    executor: FileIoExecutor,
    request: FileIoRequest,
    send: std::sync::mpsc::Sender<FileIoOutcome>,
    wake: Wake,
}
impl FileJob for BackendFileJob {
    fn run(self: Box<Self>) {
        let _ = self.send.send(self.executor.run(self.request));
        (self.wake)();
    }
}
struct BackendFilePolicy {
    model: FileResource,
    executor: FileIoExecutor,
    jobs: Vec<Box<dyn FileJob>>,
    send: std::sync::mpsc::Sender<FileIoOutcome>,
    receive: std::sync::mpsc::Receiver<FileIoOutcome>,
    pending: u64,
    wake: Wake,
}
impl FilePolicy for BackendFilePolicy {
    fn admitted_io_count(&self) -> Option<u64> {
        Some(self.pending)
    }
    fn read(&self) -> EditorRead {
        EditorRead {
            status: if matches!(self.model.state(), FileResourceState::Loading { .. }) {
                EditorStatus::Loading
            } else {
                EditorStatus::Clean
            },
            dirty: self.model.is_dirty(),
            draft_revision: None,
            baseline: self.model.baseline().map(|b| b.text.clone()),
            pending_save: None,
        }
    }
    fn set_wake(&mut self, wake: Wake) {
        self.wake = wake;
    }
    fn observe_dirty(&mut self, dirty: bool, _: u64) {
        self.model.observe_dirty(dirty);
    }
    fn command(
        &mut self,
        intent: FileIntent,
        _: &mut dyn FnMut() -> String,
    ) -> Result<Vec<EditorEffect>, String> {
        if intent != FileIntent::Load {
            return Err("diagnostic composition only admits its exercised load route".into());
        }
        if intent == FileIntent::Load {
            let request = self.model.begin_load().map_err(|e| format!("{e:?}"))?;
            self.pending += 1;
            self.jobs.push(Box::new(BackendFileJob {
                executor: self.executor.clone(),
                request: FileIoRequest::Load(request),
                send: self.send.clone(),
                wake: self.wake.clone(),
            }));
        }
        Ok(vec![EditorEffect::Changed])
    }
    fn take_jobs(&mut self) -> Vec<Box<dyn FileJob>> {
        std::mem::take(&mut self.jobs)
    }
    fn poll_one(&mut self, _: bool) -> Option<Vec<EditorEffect>> {
        let FileIoOutcome::Loaded {
            generation, result, ..
        } = self.receive.try_recv().ok()?
        else {
            return None;
        };
        self.pending -= 1;
        Some(match self.model.finish_load(generation, result) {
            FileResourceCommand::ReplaceText(text) => vec![EditorEffect::ReplaceText(text)],
            _ => vec![EditorEffect::Changed],
        })
    }
    fn capture(
        &self,
        _: u64,
        _: &mut dyn FnMut() -> String,
    ) -> Result<Option<Box<dyn DraftCapture>>, String> {
        Ok(None)
    }
}

#[gpui_kit::test]
fn ordinary_diagnosis_composes_nonzero_file_writer_terminal_and_real_backend_queue(
    cx: &mut TestAppContext,
) {
    for attempt in 0..3 {
        if composition_attempt(cx, attempt) {
            return;
        }
    }
    panic!("three complete composition routes failed admission");
}
fn composition_attempt(cx: &mut TestAppContext, attempt: usize) -> bool {
    let root_dir = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    std::fs::write(
        root_dir.path().join("PRIVATE_FILE_SENTINEL.txt"),
        "PRIVATE_CONTENT_SENTINEL",
    )
    .unwrap();
    let metadata = UiMetadataStore::new(root_dir.path().join("metadata.json"));
    let drafts = DraftStore::for_metadata_path(metadata.path());
    let registry = WorkspaceRegistryAdapter::migrate_and_open(
        &metadata,
        &drafts,
        "composed",
        BackendId::parse("composed").unwrap(),
    )
    .unwrap();
    let CommandResult::ProjectRegistered(project) = registry
        .register_project(root_dir.path().into(), "Isolated".into(), None)
        .unwrap()
    else {
        unreachable!()
    };
    let workspace_id = octarium_domain::workspace::WorkspaceId::new();
    registry
        .register_workspace(octarium_domain::workspace::WorkspaceDefinition {
            id: workspace_id.clone(),
            project_id: project.id.clone(),
            name: "Default".into(),
            session_ids: vec![],
        })
        .unwrap();
    let workspace = WorkspaceKey {
        backend: BackendId::parse("composed").unwrap(),
        workspace: workspace_id,
    };
    let jobs = Arc::new(Mutex::new(VecDeque::<WorkerJob>::new()));
    let queued = jobs.clone();
    let logger_guard = octarium_logging::start(
        octarium_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = logger_guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    let before_health = serde_json::to_value(logger.health()).unwrap();
    let service = ServiceId {
        backend: workspace.backend.clone(),
        epoch: 17,
    };
    let admitted_first = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let runtime = RuntimeService::with_catalog_runtime(
        service.clone(),
        DiagnosticRuntime {
            admitted_commands: admitted_first.clone(),
            ..Default::default()
        },
        WorkerSpawner::new(move |job| queued.lock().unwrap().push_back(job)),
        root_dir.path().join("sessions"),
        std::sync::Arc::new(octarium_pi::agent::catalog::PiCatalog::default()),
    )
    .with_logger(Some(logger.clone()));
    let config = LocalBackendConfig {
        backend_id: workspace.backend.clone(),
        workspace: workspace.clone(),
        capabilities: octarium_service::capabilities::desktop(),
        offline_reader: Arc::new(|_| {
            Ok(octarium_agent_protocol::ModelCatalog {
                models: vec![],
                capabilities: vec![],
                default: octarium_agent_protocol::ModelDefaults {
                    model: None,
                    thinking: None,
                },
            })
        }),
    };
    let file_service =
        WorkspaceService::for_workspace(project.id.as_path(), workspace.workspace.clone()).unwrap();
    let (api, mut worker) = LocalBackend::new(
        config,
        runtime,
        octarium_store::files::FileServiceAdapter::new(file_service.clone(), workspace.clone()),
        registry,
    );
    let session = SessionKey {
        workspace: workspace.clone(),
        session: octarium_domain::SessionId::new("anchor"),
    };
    let open = api
        .handle()
        .command(Command::OpenSession {
            session: session.clone(),
        })
        .unwrap();
    for _ in 0..16 {
        worker.run_once();
        while let Some(job) = { jobs.lock().unwrap().pop_front() } {
            job();
        }
        worker.pump();
        if matches!(open.try_poll().unwrap(), RequestPoll::Ready(_)) {
            break;
        }
    }
    assert!(matches!(
        open.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let ensure = api
        .handle()
        .command(Command::EnsureSessionRuntime {
            session: session.clone(),
        })
        .unwrap();
    for _ in 0..16 {
        worker.run_once();
        while let Some(job) = { jobs.lock().unwrap().pop_front() } {
            job();
        }
        worker.pump();
        if matches!(ensure.try_poll().unwrap(), RequestPoll::Ready(_)) {
            break;
        }
    }
    assert!(matches!(
        ensure.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::RuntimeAttached { .. }))
    ));
    let writer = Arc::new(Mutex::new(ClientPreferenceCoordinator::with_debounce(
        ClientPreferenceStore::new(
            octarium_store::persistence::paths_for_metadata_store(&metadata),
            "composed",
        ),
        Duration::from_secs(30),
    )));
    writer.lock().unwrap().set_logger(Some(logger.clone()));
    let revision = writer
        .lock()
        .unwrap()
        .schedule(ClientPreferences::new(
            Default::default(),
            Default::default(),
            None,
        ))
        .unwrap();
    writer
        .lock()
        .unwrap()
        .flush(Duration::from_secs(2))
        .unwrap();
    let mut fake = ClosingBackend::new(false);
    Arc::get_mut(&mut fake).unwrap().workspace = workspace.clone();
    let terminal = terminal_runtime();
    let (root, _host, _spy, mut visual) = mounted_native_app_composed(
        cx,
        fake,
        Some(terminal.clone()),
        Some(Arc::new(BackendFileFactory(file_service))),
        None,
        Some(logger.clone()),
        Some(api.handle()),
        Some(writer.clone()),
    );
    root.update_in(&mut visual, |root, window, cx| {
        root.selected.as_ref().unwrap().files.open(
            octarium_domain::workspace::WorkspaceFileId::new("PRIVATE_FILE_SENTINEL.txt").unwrap(),
            window,
            cx,
        )
    });
    visual.run_until_parked();
    mount_test_terminal(
        &root,
        &octarium_domain::workspace::WorkspaceTerminalId::new(),
        &mut visual,
    );
    let admitted_second = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let mut other_service = RuntimeService::with_catalog_runtime(
        ServiceId {
            backend: workspace.backend.clone(),
            epoch: 18,
        },
        DiagnosticRuntime {
            admitted_commands: admitted_second.clone(),
            ..Default::default()
        },
        WorkerSpawner::new(|job| job()),
        root_dir.path().join("other-sessions"),
        std::sync::Arc::new(octarium_pi::agent::catalog::PiCatalog::default()),
    )
    .with_logger(Some(logger.clone()));
    let original = api
        .handle()
        .snapshot_subscribe(vec![], None)
        .unwrap()
        .snapshot
        .sessions[0]
        .summary
        .clone();
    other_service.open(workspace.clone(), original).unwrap();
    other_service
        .ensure_runtime(&session.session, Default::default())
        .unwrap();
    other_service.drain(Duration::from_millis(10));
    other_service
        .send_command(&session.session, agent::SessionIntent::ReadSelection)
        .unwrap();
    let initial_snapshot = api
        .handle()
        .snapshot_subscribe(vec![], None)
        .unwrap()
        .snapshot;
    let authoritative = &initial_snapshot.sessions[0];
    let session_generation = authoritative.generation;
    let session_state = crate::instrumentation::state_label(&authoritative.summary.runtime_state);
    // This controlled adapter never returns responses. Successful original sends
    // therefore remain pending at the diagnostic boundary; no capture is consulted.
    let pending_first = admitted_first.load(std::sync::atomic::Ordering::SeqCst);
    let pending_second = admitted_second.load(std::sync::atomic::Ordering::SeqCst);
    assert!(pending_first > 0 && pending_second > 0);
    let ui_state = root.read_with(&visual, |root, _| {
        (
            root.dependencies_known,
            root.startup_phase,
            root.residents.len(),
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .read()
                .open_ids()
                .len(),
        )
    });
    root.update(&mut visual, |root, _| {
        root.start_logging_diagnostic(
            octarium_logging::DiagnosticOptions::new(&[
                octarium_logging::DiagnosticScope::Workspace,
                octarium_logging::DiagnosticScope::Sessions,
                octarium_logging::DiagnosticScope::FilesAndTerminal,
            ])
            .unwrap(),
        )
        .unwrap()
    });
    root.update(&mut visual, |root, cx| root.poll_diagnostic_capture(cx));
    worker.pump();
    other_service.drain(Duration::from_millis(10));
    let observed = logger.diagnostic_observation();
    root.update(&mut visual, |root, _| {
        root.start_logging_diagnostic(
            octarium_logging::DiagnosticOptions::new(&[
                octarium_logging::DiagnosticScope::Workspace,
                octarium_logging::DiagnosticScope::Sessions,
                octarium_logging::DiagnosticScope::FilesAndTerminal,
            ])
            .unwrap(),
        )
        .unwrap()
    });
    assert_eq!(
        observed.generation(),
        logger.diagnostic_observation().generation()
    );
    for _ in 0..4 {
        root.update(&mut visual, |root, cx| root.poll_diagnostic_capture(cx));
        worker.pump();
        other_service.drain(Duration::from_millis(10));
    }
    logger.renew_diagnostic(Duration::from_secs(60)).unwrap();
    root.update(&mut visual, |root, cx| root.poll_diagnostic_capture(cx));
    worker.pump();
    let settlement = root.read_with(&visual, |root, cx| {
        root.terminals.settlements(cx).pop().unwrap()
    });
    settlement.request_close();
    logger.end_diagnostic();
    root.update(&mut visual, |root, _| {
        root.start_logging_diagnostic(
            octarium_logging::DiagnosticOptions::new(&[
                octarium_logging::DiagnosticScope::FilesAndTerminal,
            ])
            .unwrap(),
        )
        .unwrap()
    });
    root.update(&mut visual, |root, cx| root.poll_diagnostic_capture(cx));
    let closing_generation = logger.diagnostic_observation().generation();
    let closing_operation = serde_json::to_value(logger.diagnostic_observation().context())
        .unwrap()["operation_id"]
        .clone();
    terminal
        .reaped
        .store(true, std::sync::atomic::Ordering::SeqCst);
    terminal
        .exited
        .store(true, std::sync::atomic::Ordering::SeqCst);
    logger.end_diagnostic();
    root.update(&mut visual, |root, _| {
        root.start_logging_diagnostic(
            octarium_logging::DiagnosticOptions::new(&[
                octarium_logging::DiagnosticScope::FilesAndTerminal,
            ])
            .unwrap()
            .with_duration(Duration::from_secs(1))
            .unwrap(),
        )
        .unwrap()
    });
    root.update(&mut visual, |root, cx| root.poll_diagnostic_capture(cx));
    let cleaned_operation = serde_json::to_value(logger.diagnostic_observation().context())
        .unwrap()["operation_id"]
        .clone();
    let cleaned_generation = logger.diagnostic_observation().generation();
    assert_ne!(observed.generation(), closing_generation);
    assert_ne!(closing_generation, cleaned_generation);
    let initial_operation =
        serde_json::to_value(observed.context()).unwrap()["operation_id"].clone();
    assert_ne!(initial_operation, closing_operation);
    assert_ne!(initial_operation, cleaned_operation);
    assert_ne!(closing_operation, cleaned_operation);
    // Three explicit diagnostic lifecycles on the same retained terminal. Common
    // operation joins owners within each generation, not across end/start.
    std::thread::sleep(Duration::from_millis(1010));
    root.update(&mut visual, |root, cx| root.poll_diagnostic_capture(cx));
    worker.pump();
    other_service.drain(Duration::from_millis(10));
    assert_eq!(logger.health().invalid_fields(), 0);
    writer
        .lock()
        .unwrap()
        .shutdown(Duration::from_secs(2))
        .unwrap();
    let shutdown = logger_guard.shutdown(Duration::from_millis(500));
    assert!(shutdown.is_completed());
    let final_health = serde_json::to_value(shutdown.health()).unwrap();
    let receipts = root.read_with(&visual, |root, _| root.feature_receipts.borrow().clone());
    let receipt_evidence:Vec<_>=receipts.iter().map(|(context,outcome)|serde_json::json!({"context":context,"outcome":format!("{outcome:?}")})).collect();
    super::super::capture_verifier::save_attempt(
        &directory,
        logger.run_id(),
        "composition",
        attempt,
        &before_health,
        &final_health,
        &serde_json::json!({"generation":observed.generation(),"featureReceipts":receipt_evidence}),
    );
    super::super::capture_verifier::final_health(&final_health);
    let mut records = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        if entry
            .path()
            .extension()
            .is_some_and(|e| e == "jsonl" || e == "log")
        {
            let text = std::fs::read_to_string(entry.path()).unwrap();
            assert!(!text.contains("PRIVATE_"));
            if entry.path().extension().unwrap() == "jsonl" {
                records.extend(
                    text.lines()
                        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
                );
            }
        }
    }
    let operation = serde_json::to_value(observed.context()).unwrap()["operation_id"].clone();
    let expected_service = logger
        .reference(
            octarium_logging::IdentityKind::Service,
            None,
            &format!(
                "{}:{}:{}",
                service.backend.as_str().len(),
                service.backend.as_str(),
                service.epoch
            ),
        )
        .unwrap();
    let second_service = logger
        .reference(
            octarium_logging::IdentityKind::Service,
            None,
            "8:composed:18",
        )
        .unwrap();
    let expected_owner = logger
        .reference(
            octarium_logging::IdentityKind::Workspace,
            Some(&expected_service),
            workspace.workspace.as_str(),
        )
        .unwrap();
    let mut expected = Vec::new();
    let mut add = |event, target, context, fields| {
        expected.push(verifier::ExpectedRecord {
            event,
            target,
            context,
            fields,
        })
    };
    for (op, running, closing, cleanup) in [
        (&operation, 1, 0, 0),
        (&closing_operation, 1, 1, 1),
        (&cleaned_operation, 0, 1, 0),
    ] {
        add(
            "diagnostic.features.snapshot",
            "octarium::files",
            serde_json::json!({"operation_id":op}),
            serde_json::json!({"file_count":1,"files_known":true,"terminals_known":true,"admitted_io_known":true,"admitted_io_count":0,"terminal_count":1,"terminal_running_count":running,"terminal_closing_count":closing,"terminal_cleanup_pending_count":cleanup}),
        );
    }
    add(
        "diagnostic.writer.snapshot",
        "octarium::persistence",
        serde_json::to_value(observed.context()).unwrap(),
        serde_json::json!({"admitted_revision":revision,"persisted_revision":revision,"pending":false,"retirement_phase":"active"}),
    );
    let ui_session_ref = logger
        .reference(
            octarium_logging::IdentityKind::Session,
            Some(&expected_owner),
            &session.session.0,
        )
        .unwrap();
    let mut session_context = observed
        .context()
        .with_reference(
            octarium_logging::IdentityKind::Service,
            expected_service.clone(),
        )
        .with_reference(
            octarium_logging::IdentityKind::Workspace,
            expected_owner.clone(),
        )
        .with_reference(octarium_logging::IdentityKind::Session, ui_session_ref);
    if let Some(generation) = session_generation {
        session_context = session_context.with_generation(generation);
    }
    add(
        "diagnostic.session.snapshot",
        "octarium::runtime",
        serde_json::to_value(session_context).unwrap(),
        serde_json::json!({"state":session_state,"generation_known":session_generation.is_some(),"backend_pending_known":false}),
    );
    for (service_ref, pending) in [
        (&expected_service, pending_first),
        (&second_service, pending_second),
    ] {
        let context =
            serde_json::json!({"operation_id":operation,"service_ref":service_ref.as_str()});
        add(
            "diagnostic.runtime_owner.snapshot",
            "octarium::runtime",
            context.clone(),
            serde_json::json!({"session_count":1,"pending_start_count":0,"pending_stop_count":0,"pending_command_count":pending,"capture_boundary":"next_owner_pump_before_routing"}),
        );
        let session_ref = logger
            .reference(
                octarium_logging::IdentityKind::Session,
                None,
                &session.session.0,
            )
            .unwrap();
        add(
            "diagnostic.runtime_queue.snapshot",
            "octarium::runtime",
            context,
            serde_json::json!({"session_ref":session_ref.as_str(),"generation":1,"pending_command_count":pending,"queue_phase":"idle"}),
        );
    }
    add(
        "diagnostic.workspace.snapshot",
        "octarium::workspace",
        serde_json::to_value(observed.context()).unwrap(),
        serde_json::json!({"scope":"workspace","selected_present":true,"selected_owner_ref":expected_owner.as_str(),"startup_phase":ui_state.1,"dependencies_known":ui_state.0,"owner_resources_known":true,"closing":false,"switching":false,"counts_known":true,"resident_count":ui_state.2,"session_count":ui_state.3}),
    );
    assert_eq!(receipts.len(), 3);
    if !verifier::verify(
        &records,
        &expected,
        logger.run_id(),
        &receipts,
        &before_health,
        &final_health,
    ) {
        return false;
    }
    for name in [
        "diagnostic.features.snapshot",
        "diagnostic.writer.snapshot",
        "diagnostic.runtime_owner.snapshot",
        "diagnostic.runtime_queue.snapshot",
        "diagnostic.session.snapshot",
    ] {
        assert!(
            records
                .iter()
                .any(|r| r["event"] == name && r["context"]["operation_id"] == operation),
            "missing actual {name}"
        );
    }
    let features: Vec<_> = records
        .iter()
        .filter(|r| {
            r["event"] == "diagnostic.features.snapshot"
                && r["context"]["operation_id"] == operation
        })
        .collect();
    assert_eq!(features.len(), 1);
    assert_eq!(features[0]["fields"]["file_count"], 1);
    assert_eq!(features[0]["fields"]["terminal_running_count"], 1);
    assert_eq!(features[0]["fields"]["terminal_cleanup_pending_count"], 0);
    assert_eq!(features[0]["fields"]["files_known"], true);
    assert_eq!(features[0]["fields"]["terminals_known"], true);
    assert_eq!(features[0]["fields"]["admitted_io_known"], true);
    assert_eq!(features[0]["fields"]["admitted_io_count"], 0);
    let receipt = records
        .iter()
        .find(|r| r["event"] == "diagnostic.writer.snapshot")
        .unwrap();
    assert_eq!(receipt["fields"]["admitted_revision"], revision);
    assert_eq!(receipt["fields"]["persisted_revision"], revision);
    assert_eq!(receipt["fields"]["pending"], false);
    let expected_service = logger
        .reference(
            octarium_logging::IdentityKind::Service,
            None,
            &format!(
                "{}:{}:{}",
                service.backend.as_str().len(),
                service.backend.as_str(),
                service.epoch
            ),
        )
        .unwrap();
    let owner = records
        .iter()
        .find(|r| {
            r["event"] == "diagnostic.runtime_owner.snapshot"
                && r["context"]["service_ref"] == expected_service.as_str()
        })
        .unwrap();
    let queue = records
        .iter()
        .find(|r| {
            r["event"] == "diagnostic.runtime_queue.snapshot"
                && r["context"]["service_ref"] == expected_service.as_str()
        })
        .unwrap();
    assert_eq!(owner["fields"]["session_count"], 1);
    assert!(queue["fields"]["pending_command_count"].as_u64().unwrap() > 0);
    assert_eq!(queue["fields"]["queue_phase"], "idle");
    let scope = records
        .iter()
        .find(|r| r["event"] == "diagnostic.workspace.snapshot")
        .unwrap();
    assert!(scope["fields"]["selected_owner_ref"].is_string());
    let ui = records
        .iter()
        .find(|r| r["event"] == "diagnostic.session.snapshot")
        .unwrap();
    assert_eq!(
        owner["context"]["service_ref"],
        ui["context"]["service_ref"]
    );
    assert_eq!(
        owner["context"]["service_ref"],
        queue["context"]["service_ref"]
    );
    let expected_service = logger
        .reference(
            octarium_logging::IdentityKind::Service,
            None,
            &format!(
                "{}:{}:{}",
                service.backend.as_str().len(),
                service.backend.as_str(),
                service.epoch
            ),
        )
        .unwrap();
    assert_eq!(owner["context"]["service_ref"], expected_service.as_str());
    let expected_owner = logger
        .reference(
            octarium_logging::IdentityKind::Workspace,
            Some(&expected_service),
            workspace.workspace.as_str(),
        )
        .unwrap();
    assert_eq!(
        scope["fields"]["selected_owner_ref"],
        expected_owner.as_str()
    );
    let other = logger
        .reference(
            octarium_logging::IdentityKind::Service,
            None,
            "8:composed:18",
        )
        .unwrap();
    assert_ne!(owner["context"]["service_ref"], other.as_str());
    let allowners: Vec<_> = records
        .iter()
        .filter(|r| {
            r["event"] == "diagnostic.runtime_owner.snapshot"
                && r["context"]["operation_id"] == operation
        })
        .collect();
    assert_eq!(allowners.len(), 2);
    assert_ne!(
        allowners[0]["context"]["service_ref"],
        allowners[1]["context"]["service_ref"]
    );
    for owner in allowners {
        assert_eq!(owner["fields"]["session_count"], 1);
        assert!(owner["fields"]["pending_command_count"].as_u64().unwrap() > 0);
    }
    let closing = records
        .iter()
        .find(|r| {
            r["event"] == "diagnostic.features.snapshot"
                && r["context"]["operation_id"] == closing_operation
        })
        .unwrap();
    assert_eq!(closing["fields"]["terminal_closing_count"], 1);
    assert_eq!(closing["fields"]["terminal_cleanup_pending_count"], 1);
    let cleaned: Vec<_> = records
        .iter()
        .filter(|r| {
            r["event"] == "diagnostic.features.snapshot"
                && r["context"]["operation_id"] == cleaned_operation
        })
        .collect();
    assert_eq!(cleaned.len(), 1);
    assert_eq!(cleaned[0]["fields"]["terminal_cleanup_pending_count"], 0);
    assert_eq!(cleaned[0]["fields"]["terminal_running_count"], 0);
    true
}
