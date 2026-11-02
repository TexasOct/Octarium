//! Headless harness shared by the settled-idle and host-idle unit tests.
//!
//! [`Runtime`] is the deterministic [`RuntimeAdapter`] both trees drive and
//! [`stores`] builds the isolated split store they start from. Only fixtures
//! with two real unit-test consumers live here; each tree keeps its own harness
//! and cases.

use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

use minipi_api::WorkspaceKey;

use crate::{
    domain::{
        SessionId,
        workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId},
    },
    persistence::{DraftStore, UiMetadataStore, UiStateV3, paths_for_metadata_store},
    pi::{
        process::{RuntimeEvent, RuntimeEventKind},
        protocol::{DecodedRecord, PiEvent, RpcResponse},
    },
    runtime::{RuntimeCommandError, RuntimeStatus, RuntimeStopOutcome},
    sessions::RuntimeAdapter,
};

pub(crate) fn native_identity(
    request: &minipi_agent_protocol::AgentLaunchRequest,
) -> minipi_agent_protocol::NativeSessionIdentity {
    minipi_agent_protocol::NativeSessionIdentity::new(
        request.session.clone(),
        request.resume.clone().unwrap_or_else(|| {
            minipi_agent_protocol::NativeSessionRef::opaque("fixture", &request.session.0)
        }),
    )
}

#[derive(Default)]
pub(crate) struct Trace {
    pub(crate) events: VecDeque<RuntimeEvent>,
    pub(crate) commands: Vec<(SessionId, String, serde_json::Value)>,
    pub(crate) starts: Vec<(SessionId, PathBuf, PathBuf)>,
    pub(crate) stops: Vec<(SessionId, Duration)>,
    pub(crate) running: HashMap<SessionId, u64>,
    pub(crate) hold_commands: bool,
    pub(crate) stop_behavior: u8,
    pub(crate) hold_history: bool,
    pub(crate) held_history: VecDeque<RuntimeEvent>,
    pub(crate) history_reply: Option<serde_json::Value>,
    pub(crate) status_override: Option<RuntimeStatus>,
    pub(crate) status_reads: usize,
    pub(crate) next_generation: Option<u64>,
    pub(crate) native_file: Option<PathBuf>,
}

pub(crate) struct Runtime {
    pub(crate) trace: Arc<Mutex<Trace>>,
    pub(crate) stop_entered: Option<mpsc::SyncSender<SessionId>>,
    pub(crate) stop_gate: Option<mpsc::Receiver<()>>,
}

impl minipi_agent_protocol::QueueCustody for Runtime {
    fn reserve(&mut self, id: &SessionId, generation: u64) -> bool {
        // events/held_history are owned queues, not projections of running;
        // stop does not erase them and poll drains original frames unchanged.
        self.trace.lock().unwrap().running.get(id) == Some(&generation)
    }
    fn drained(&mut self, _: &SessionId, _: u64) -> bool {
        false // This fixture supplies no physical producer join/drain proof.
    }
    fn release(&mut self, _: &SessionId, _: u64) {}
}

impl RuntimeAdapter for Runtime {
    fn queue_custody(&mut self) -> Option<&mut dyn minipi_agent_protocol::QueueCustody> {
        Some(self)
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
    fn start(
        &mut self,
        request: minipi_agent_protocol::AgentLaunchRequest,
    ) -> Result<minipi_agent_protocol::AgentStartResult, minipi_agent_protocol::AgentStartError>
    {
        let mut native = native_identity(&request);
        if let Some(path) = &self.trace.lock().unwrap().native_file {
            native.locator = minipi_agent_protocol::NativeSessionRef::file(path);
        }
        let id = request.session;
        let root = request.workspace.as_path();
        let sessions = request
            .storage_root
            .as_deref()
            .expect("fixture storage authority");
        let mut trace = self.trace.lock().unwrap();
        trace
            .starts
            .push((id.clone(), root.to_owned(), sessions.to_owned()));
        let generation = trace.next_generation.take().unwrap_or(41);
        trace.running.insert(id, generation);
        Ok(minipi_agent_protocol::AgentStartResult::new(
            generation, native,
        ))
    }
    fn send(
        &mut self,
        id: &SessionId,
        command: minipi_agent_protocol::SessionIntent,
    ) -> Result<minipi_agent_protocol::Receipt, RuntimeCommandError> {
        let command = crate::pi::agent::commands::encode_intent(command)?;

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
                observation: minipi_agent_protocol::AgentObservation::synthetic(),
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
        Ok(minipi_agent_protocol::Receipt::new(request))
    }
    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: minipi_agent_protocol::ExtensionReply,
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
    fn poll(&mut self) -> Vec<crate::runtime::RuntimeEvent> {
        let events: Vec<crate::pi::process::RuntimeEvent> =
            self.trace.lock().unwrap().events.drain(..).collect();
        events.into_iter().map(Into::into).collect()
    }
}

pub(crate) fn event(id: &SessionId, generation: u64, kind: PiEvent) -> RuntimeEvent {
    RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
        session_id: id.clone(),
        generation,
        kind: RuntimeEventKind::Record(DecodedRecord::Event(Box::new(kind))),
    }
}

pub(crate) fn reader() -> minipi_agent_protocol::ModelCatalogReader {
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

/// Records dropped by the bounded, non-blocking log sink (lock contention or a
/// full queue), as opposed to records removed by a semantic filter.
pub(crate) fn log_sink_dropped(health: &serde_json::Value) -> u64 {
    let files = &health["files_json"];
    health["control_dropped"].as_u64().unwrap_or(0)
        + files["contention_dropped"].as_u64().unwrap_or(0)
        + files["queue_dropped"]
            .as_array()
            .map(|levels| levels.iter().filter_map(serde_json::Value::as_u64).sum())
            .unwrap_or(0)
}

/// Semantic settings fixtures; Pi decoding stays behind the implementation.
pub(crate) fn decode_agent_model(
    value: serde_json::Value,
) -> Result<minipi_agent_protocol::AvailableModel, String> {
    crate::pi::protocol::decode_model(value).map(Into::into)
}
pub(crate) fn decode_agent_selection(
    value: serde_json::Value,
) -> Result<minipi_agent_protocol::SessionSelection, String> {
    crate::pi::protocol::decode_selection(value).map(Into::into)
}

// Deliberate Pi-backed adapter fixtures; never compiled into Backend production.
impl Default for crate::app::RuntimeDependencies {
    fn default() -> Self {
        Self::from_registration(minipi_pi::agent::registration()).unwrap()
    }
}
impl crate::app::RuntimeDependencies {
    pub(crate) fn new<F>(factory: F, reader: minipi_agent_protocol::ModelCatalogReader) -> Self
    where
        F: Fn() -> Box<dyn crate::sessions::RuntimeAdapter> + Send + Sync + 'static,
    {
        Self::from_catalog(
            factory,
            Arc::new(minipi_pi::agent::catalog::PiCatalog::with_model_reader(
                reader,
            )),
        )
        .with_profile(Arc::new(minipi_pi::agent::PiAgent))
    }
}
impl<A: crate::sessions::RuntimeAdapter + 'static> crate::sessions::RuntimeService<A> {
    pub(crate) fn with_runtime(
        service: minipi_api::ServiceId,
        runtime: A,
        workers: crate::sessions::WorkerSpawner,
        root: PathBuf,
    ) -> Self {
        Self::with_catalog_runtime(
            service,
            runtime,
            workers,
            root,
            Arc::new(minipi_pi::agent::catalog::PiCatalog::default()),
        )
        .with_agent_profile(Some(Arc::new(minipi_pi::agent::PiAgent)))
    }
}
