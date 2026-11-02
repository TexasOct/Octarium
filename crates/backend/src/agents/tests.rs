//! Two independent fake implementations through the real durable registry.
mod discovery_retention;
mod discovery_scope;
mod legacy_opening;
use std::{
    num::NonZeroUsize,
    sync::atomic::{AtomicUsize, Ordering},
};

use minipi_api::{Command, CommandResult, Query, QueryResult, RequestPoll};
use minipi_domain::{
    SessionSummary,
    session::history::HistoryBatch,
    workspace::{WorkspaceDefinition, WorkspaceId},
};

use super::*;
use crate::{
    app::{LocalBackendOwner, OwnerShutdownPoll, RuntimeDependencies, WorkspaceAcquirePoll},
    persistence::{DraftStore, SplitStorePaths, UiMetadataStore},
};

#[derive(Default)]
struct Trace {
    launches: Mutex<Vec<(String, AgentLaunchRequest)>>,
    validated: Mutex<Vec<(String, SessionId)>>,
    discoveries: Mutex<Vec<(String, PathBuf)>>,
    catalog_reads: AtomicUsize,
    native: Mutex<Option<NativeSessionIdentity>>,
    before_ready: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    stops: AtomicUsize,
}
struct Fake {
    key: &'static str,
    saved: Vec<SessionId>,
    trace: Arc<Trace>,
}
impl AgentProfile for Fake {
    fn identity(&self) -> AgentIdentity {
        AgentIdentity {
            key: AgentKey::new(self.key),
            display_name: self.key.into(),
            version: Default::default(),
        }
    }
    fn capabilities(&self) -> AgentCapabilities {
        AgentCapabilities::none()
            .with(Capability::SavedHistory)
            .with(Capability::OfflineModelCatalog)
    }
}
impl AgentFactory for Fake {
    fn host(&self) -> Box<dyn AgentRuntimeHost> {
        Box::new(Host {
            key: self.key,
            trace: self.trace.clone(),
            running: HashMap::new(),
        })
    }
}
impl AgentCatalog for Fake {
    fn source_identity(
        &self,
        prefix: &[u8],
    ) -> Result<minipi_agent_protocol::catalog::SavedSourceIdentity, AgentCatalogError> {
        if prefix != self.key.as_bytes() {
            return Err(AgentCatalogError::Unsupported);
        }
        Ok(minipi_agent_protocol::catalog::SavedSourceIdentity {
            session: SessionId::new("prefix"),
            workspace: PathBuf::from("/captured"),
            format_version: Some(1),
        })
    }
    fn source_identity_for(
        &self,
        expected: &SessionId,
        prefix: &[u8],
    ) -> Result<minipi_agent_protocol::catalog::SavedSourceIdentity, AgentCatalogError> {
        let mut decoded = self.source_identity(prefix)?;
        decoded.session = expected.clone();
        Ok(decoded)
    }
    fn storage_root(&self, root: &Path) -> Result<PathBuf, AgentCatalogError> {
        Ok(root.join(self.key))
    }
    fn saved_sessions(
        &self,
        root: &Path,
        storage: &Path,
    ) -> Result<Vec<SavedSession>, AgentCatalogError> {
        self.trace
            .discoveries
            .lock()
            .unwrap()
            .push((self.key.into(), storage.into()));
        Ok(self
            .saved
            .iter()
            .map(|id| SavedSession {
                summary: summary(id, root),
                native: NativeSessionRef::opaque(self.key, &id.0),
                binding: None,
            })
            .collect())
    }
    fn model_catalog(&self, _: &Path) -> Result<ModelCatalog, AgentCatalogError> {
        self.trace.catalog_reads.fetch_add(1, Ordering::SeqCst);
        Ok(ModelCatalog {
            models: vec![AvailableModel {
                provider: self.key.into(),
                id: format!("{}-model", self.key),
                name: self.key.into(),
                reasoning: false,
                metadata: Default::default(),
            }],
            capabilities: vec![],
            default: Default::default(),
        })
    }
    fn open_saved(
        &self,
        _: &Path,
        id: &SessionId,
        native: &NativeSessionRef,
    ) -> Result<SavedOpening, AgentCatalogError> {
        Ok(SavedOpening {
            session: id.clone(),
            native: native.clone(),
            binding: None,
            history: SavedHistory {
                batch: HistoryBatch {
                    entries: vec![],
                    leaf_id: None,
                    usage: None,
                    hooks: vec![],
                    hook_retention: None,
                },
                selection: Default::default(),
                observation: Default::default(),
            },
        })
    }
    fn read_captured(
        &self,
        _: &Path,
        _: &SessionId,
        _: &NativeSessionRef,
        _: &[u8],
    ) -> Result<CapturedHistory, AgentCatalogError> {
        Err(AgentCatalogError::Unsupported)
    }
}
struct Host {
    key: &'static str,
    trace: Arc<Trace>,
    running: HashMap<SessionId, u64>,
}
impl AgentRuntimeHost for Host {
    fn status(&self, id: &SessionId) -> AgentStatus {
        self.running
            .get(id)
            .map_or(AgentStatus::NotRunning, |generation| AgentStatus::Running {
                generation: *generation,
            })
    }
    fn start(
        &mut self,
        request: AgentLaunchRequest,
    ) -> Result<minipi_agent_protocol::AgentStartResult, AgentStartError> {
        let native = self
            .trace
            .native
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| crate::test_support::native_identity(&request));
        if let Some(before_ready) = self.trace.before_ready.lock().unwrap().take() {
            before_ready();
        }
        self.running.insert(request.session.clone(), 1);
        self.trace
            .launches
            .lock()
            .unwrap()
            .push((self.key.into(), request));
        Ok(minipi_agent_protocol::AgentStartResult::new(1, native))
    }
    fn send(&mut self, _: &SessionId, _: SessionIntent) -> Result<Receipt, AgentCommandError> {
        Ok(Receipt::new(self.key))
    }
    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: ExtensionReply,
    ) -> Result<(), AgentCommandError> {
        Ok(())
    }
    fn stop(&mut self, id: &SessionId, _: Duration) -> AgentStopOutcome {
        self.trace.stops.fetch_add(1, Ordering::SeqCst);
        self.running.remove(id);
        AgentStopOutcome::NotRunning {
            session_id: id.clone(),
        }
    }
    fn poll(&mut self) -> Vec<AgentEnvelope> {
        vec![]
    }
    fn subagents(&mut self) -> Option<&mut dyn SubagentObserver> {
        Some(self)
    }
}
impl SubagentObserver for Host {
    fn validate(&mut self, id: &SessionId, _: &SubagentAction) -> Result<(), AgentCommandError> {
        self.trace
            .validated
            .lock()
            .unwrap()
            .push((self.key.into(), id.clone()));
        Ok(())
    }
    fn discover(&mut self, _: &SessionId) -> Result<Receipt, AgentCommandError> {
        Ok(Receipt::new(self.key))
    }
    fn refresh(&mut self, _: &SessionId) -> Result<Receipt, AgentCommandError> {
        Ok(Receipt::new(self.key))
    }
    fn inspect(
        &mut self,
        _: &SessionId,
        _: minipi_domain::session::subagents::SubagentInspectionRequest,
    ) -> Result<Receipt, AgentCommandError> {
        Ok(Receipt::new(self.key))
    }
    fn steer(
        &mut self,
        _: &SessionId,
        _: minipi_domain::session::subagents::observation::ObservationSteerRequest,
    ) -> Result<Receipt, AgentCommandError> {
        Ok(Receipt::new(self.key))
    }
}
fn summary(id: &SessionId, root: &Path) -> SessionSummary {
    SessionSummary {
        id: id.clone(),
        session_file: None,
        workspace_root: root.into(),
        name: None,
        name_display: None,
        first_message: None,
        last_activity: 0,
        runtime_state: Default::default(),
        unread_activity: false,
    }
}
fn registry(trace: &Arc<Trace>, saves: [&[&str]; 2]) -> AgentRegistry {
    let mut registry = AgentRegistry::new();
    for (key, saved) in ["first", "second"].into_iter().zip(saves) {
        let fake = Arc::new(Fake {
            key,
            saved: saved.iter().map(|id| SessionId::new(*id)).collect(),
            trace: trace.clone(),
        });
        registry
            .register(AgentRegistration::new(fake.clone(), fake.clone()).with_catalog(fake))
            .unwrap();
    }
    registry
}
struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    registry: WorkspaceRegistryAdapter,
    workspace: WorkspaceKey,
    project: ProjectId,
    paths: SplitStorePaths,
    store: UiMetadataStore,
    drafts: DraftStore,
}
fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let store = UiMetadataStore::new(dir.path().join("metadata.json"));
    let drafts = DraftStore::for_metadata_path(store.path());
    let id = minipi_api::BackendId::parse("multi-agent").unwrap();
    let registry =
        WorkspaceRegistryAdapter::migrate_and_open(&store, &drafts, "agents", id.clone()).unwrap();
    let CommandResult::ProjectRegistered(project) = registry
        .register_project(root.clone(), "Project".into(), None)
        .unwrap()
    else {
        panic!("project")
    };
    let definition = WorkspaceDefinition {
        id: WorkspaceId::new(),
        project_id: project.id.clone(),
        name: "Workspace".into(),
        session_ids: vec![],
    };
    registry.register_workspace(definition.clone()).unwrap();
    let paths = SplitStorePaths::new(dir.path());
    Fixture {
        _dir: dir,
        root,
        registry,
        workspace: WorkspaceKey {
            backend: id,
            workspace: definition.id,
        },
        project: project.id,
        paths,
        store,
        drafts,
    }
}
#[test]
fn startup_adopts_native_once_and_refuses_deleted_or_changed_bindings() {
    for scenario in ["changed", "deleted"] {
        let f = fixture();
        let trace = Arc::new(Trace::default());
        let native = NativeSessionIdentity::new(
            SessionId::new("native-created-by-agent"),
            NativeSessionRef::opaque("first", "native-created-by-agent"),
        );
        *trace.native.lock().unwrap() = Some(native.clone());
        let directory = AgentDirectory::new(registry(&trace, [&[], &[]]), AgentKey::new("first"))
            .unwrap()
            .scoped(f.registry.clone(), f.workspace.clone());
        let local = SessionId::new("local-resource-only");
        directory.bind(&local).unwrap();
        let mut host = directory.host();
        let launch = || AgentLaunchRequest::new(local.clone(), f.root.clone());
        let started = host.start(launch()).unwrap();
        assert_eq!(started.native, native);
        let original = f.registry.session_binding(&local).unwrap();
        assert_eq!(original.native, native);
        assert_ne!(original.session_id, original.native.session_id);
        host.stop(&local, Duration::ZERO);
        if scenario == "changed" {
            *trace.native.lock().unwrap() = Some(NativeSessionIdentity::new(
                SessionId::new("changed-native"),
                NativeSessionRef::opaque("first", "changed-native"),
            ));
        } else {
            let registry = f.registry.clone();
            let workspace = f.workspace.workspace.clone();
            *trace.before_ready.lock().unwrap() = Some(Box::new(move || {
                let mut definition = registry
                    .snapshot()
                    .workspaces
                    .into_iter()
                    .find(|value| value.id == workspace)
                    .unwrap();
                definition.session_ids.clear();
                registry.update_workspace(definition).unwrap();
            }));
        }
        let stops = trace.stops.load(Ordering::SeqCst);
        assert!(host.start(launch()).is_err());
        assert_eq!(trace.stops.load(Ordering::SeqCst), stops + 1);
        assert_eq!(
            f.registry.session_binding(&local),
            (scenario == "changed").then_some(original)
        );
    }
}

#[test]
fn injected_directory_preserves_native_uniqueness_and_stable_admission() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let directory =
        AgentDirectory::new(registry(&trace, [&["shared"], &[]]), AgentKey::new("first")).unwrap();
    let catalog = directory.composite_catalog();
    let discovered_before_start = catalog.saved_sessions(&f.root, &f.root).unwrap();
    let native = NativeSessionIdentity::new(
        SessionId::new("shared"),
        NativeSessionRef::opaque("first", "shared"),
    );
    let local = SessionId::new("local-before-admission");
    directory
        .confirm_native(&local, &AgentKey::new("first"), native.clone(), None)
        .unwrap();
    assert!(
        directory
            .confirm_native(
                &SessionId::new("another-local"),
                &AgentKey::new("first"),
                native.clone(),
                None
            )
            .is_err()
    );
    assert!(catalog.admit_sessions(discovered_before_start).is_err());
    let accepted = catalog
        .admit_sessions(catalog.saved_sessions(&f.root, &f.root).unwrap())
        .unwrap();
    assert_eq!(accepted[0].summary.id, local);
    let before = directory.native_bindings.lock().unwrap().clone();
    assert!(
        catalog
            .admit_sessions(vec![accepted[0].clone(), accepted[0].clone()])
            .is_err()
    );
    assert_eq!(*directory.native_bindings.lock().unwrap(), before);
    let mut changed = accepted[0].clone();
    changed.native = NativeSessionRef::opaque("first", "changed-locator");
    changed.binding.as_mut().unwrap().native.locator = changed.native.clone();
    assert!(catalog.admit_sessions(vec![changed]).is_err());
    assert_eq!(*directory.native_bindings.lock().unwrap(), before);
    directory
        .confirm_native(
            &SessionId::new("second-agent-local"),
            &AgentKey::new("second"),
            native,
            None,
        )
        .unwrap();
}

#[test]
fn project_preference_survives_restart_without_rebinding_legacy_or_discovered_sessions() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let old = SessionId::new("legacy");
    f.registry
        .assign_session(&f.workspace.workspace, old.clone())
        .unwrap();
    let directory = AgentDirectory::new(
        registry(&trace, [&[], &["saved-second"]]),
        AgentKey::new("first"),
    )
    .unwrap()
    .scoped(f.registry.clone(), f.workspace.clone());
    directory
        .choose_project(&f.registry, &f.project, "second")
        .unwrap();
    assert_eq!(directory.key(&old).unwrap().as_str(), "first");
    assert_eq!(
        directory
            .bind(&SessionId::new("new-second"))
            .unwrap()
            .as_str(),
        "second"
    );
    let saved = directory
        .composite_catalog()
        .saved_sessions(&f.root, &f.root)
        .unwrap();
    assert_eq!(saved.len(), 1);
    directory
        .choose_project(&f.registry, &f.project, "first")
        .unwrap();
    let saved = directory.composite_catalog().admit_sessions(saved).unwrap();
    let saved_id = saved[0].summary.id.clone();
    assert_ne!(saved_id.0, "saved-second");
    assert_eq!(directory.bind(&saved_id).unwrap().as_str(), "second");
    let reopened = WorkspaceRegistryAdapter::open_published(
        f.paths.clone(),
        "agents",
        f.workspace.backend.clone(),
    )
    .unwrap();
    let after = AgentDirectory::new(registry(&trace, [&[], &[]]), AgentKey::new("first"))
        .unwrap()
        .scoped(reopened.clone(), f.workspace.clone());
    assert_eq!(
        reopened.project_agent(&f.project, "first").unwrap(),
        "first"
    );
    assert_eq!(after.key(&old).unwrap().as_str(), "first");
    assert_eq!(after.key(&saved_id).unwrap().as_str(), "second");
    assert_eq!(
        after.key(&SessionId::new("new-second")).unwrap().as_str(),
        "second"
    );
    assert!(after.bind_selected(&saved_id, Some("first")).is_err());
    assert!(
        after
            .choose_project(&reopened, &f.project, "missing")
            .is_err()
    );
    assert_eq!(
        after
            .project_settings(&reopened, &f.project, Some("second"))
            .unwrap()
            .settings
            .models[0]
            .identity
            .provider,
        "second"
    );
}
#[test]
fn duplicate_discovery_is_atomic_and_cannot_rebind_implicit_legacy_ownership() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let directory = AgentDirectory::new(
        registry(&trace, [&["duplicate", "duplicate"], &[]]),
        AgentKey::new("first"),
    )
    .unwrap()
    .scoped(f.registry.clone(), f.workspace.clone());
    assert!(
        directory
            .composite_catalog()
            .saved_sessions(&f.root, &f.root)
            .is_err()
    );
    assert!(directory.bindings.lock().unwrap().is_empty());
    f.registry
        .assign_session(&f.workspace.workspace, SessionId::new("legacy"))
        .unwrap();
    let directory =
        AgentDirectory::new(registry(&trace, [&[], &["legacy"]]), AgentKey::new("first"))
            .unwrap()
            .scoped(f.registry.clone(), f.workspace.clone());
    let candidates = directory
        .composite_catalog()
        .saved_sessions(&f.root, &f.root)
        .unwrap();
    assert_eq!(candidates.len(), 1);
    assert_ne!(candidates[0].summary.id.0, "legacy");
    assert_eq!(
        candidates[0].binding.as_ref().unwrap().native.session_id.0,
        "legacy"
    );
    assert_eq!(
        directory.key(&SessionId::new("legacy")).unwrap().as_str(),
        "first"
    );
    assert!(directory.bindings.lock().unwrap().is_empty());
    let accepted = directory
        .composite_catalog()
        .admit_sessions(candidates)
        .unwrap();
    assert_eq!(
        directory.key(&accepted[0].summary.id).unwrap().as_str(),
        "second"
    );
}
#[test]
fn dispatch_and_subagent_validation_use_exact_session_and_preserve_explicit_storage() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let directory = AgentDirectory::new(registry(&trace, [&[], &[]]), AgentKey::new("first"))
        .unwrap()
        .scoped(f.registry.clone(), f.workspace.clone())
        .with_storage_override(Some(f.root.join("override")));
    let a = SessionId::new("a");
    let b = SessionId::new("b");
    directory.bind_selected(&a, Some("first")).unwrap();
    directory.bind_selected(&b, Some("second")).unwrap();
    let mut host = directory.host();
    for id in [&a, &b] {
        let mut request = AgentLaunchRequest::new(id.clone(), &f.root);
        request.storage_root = Some(f.root.join("explicit"));
        host.start(request).unwrap();
    }
    assert_eq!(
        host.send(&b, SessionIntent::ReadSelection).unwrap().0,
        "second"
    );
    let catalog = directory.composite_catalog();
    assert!(catalog.source_identity_for(&a, b"first").is_ok());
    assert!(
        catalog.source_identity_for(&a, b"second").is_err(),
        "another adapter cannot interpret the owner's refused prefix"
    );
    assert!(catalog.source_identity_for(&b, b"second").is_ok());
    host.subagents()
        .unwrap()
        .validate(&b, &SubagentAction::Refresh)
        .unwrap();
    host.subagents()
        .unwrap()
        .validate(&a, &SubagentAction::Refresh)
        .unwrap();
    assert_eq!(
        *trace.validated.lock().unwrap(),
        [("second".into(), b), ("first".into(), a)]
    );
    assert!(
        trace
            .launches
            .lock()
            .unwrap()
            .iter()
            .all(|(_, request)| request.storage_root.as_ref() == Some(&f.root.join("explicit")))
    );
    directory
        .composite_catalog()
        .saved_sessions(&f.root, &f.root.join("override"))
        .unwrap();
    assert!(
        trace
            .discoveries
            .lock()
            .unwrap()
            .iter()
            .all(|(_, root)| root == &f.root.join("override"))
    );
}
#[test]
fn owner_creates_durable_agent_bound_sessions_without_constructing_runtime() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let dependencies =
        RuntimeDependencies::from_registry(registry(&trace, [&[], &[]]), AgentKey::new("first"))
            .unwrap();
    let mut owner = LocalBackendOwner::open(
        &f.store,
        &f.drafts,
        None,
        dependencies,
        NonZeroUsize::new(2).unwrap(),
    )
    .unwrap();
    let token = owner.acquire_workspace(f.workspace.clone()).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let handle = loop {
        match owner.poll_workspace(&token).unwrap() {
            WorkspaceAcquirePoll::Ready { handle, .. } => break handle,
            WorkspaceAcquirePoll::Pending => {
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(2));
            }
            WorkspaceAcquirePoll::Failed(error) => panic!("{error}"),
        }
    };
    let admit = |command: Command| {
        let until = std::time::Instant::now() + Duration::from_secs(3);
        loop {
            match handle.command(command.clone()) {
                Ok(request) => break request,
                Err(error) if error.code == ErrorCode::Busy => {
                    assert!(std::time::Instant::now() < until);
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(error) => panic!("{error}"),
            }
        }
    };
    let command = |command| match admit(command).wait_timeout(Duration::from_secs(3)).unwrap() {
        RequestPoll::Ready(Ok(result)) => result,
        result => panic!("{result:?}"),
    };
    let refused = minipi_api::SessionKey {
        workspace: f.workspace.clone(),
        session: SessionId::new("refused-source"),
    };
    let result = admit(Command::OpenSessionInitialized {
        session: refused.clone(),
        source: minipi_api::commands::SessionOpenSource::SavedFile(f.root.join("foreign-source")),
        workspace_root: f.root.clone(),
        initial: minipi_api::commands::SessionInitialState {
            agent: Some("second".into()),
            ..Default::default()
        },
    })
    .wait_timeout(Duration::from_secs(3))
    .unwrap();
    assert!(
        matches!(result, RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Unsupported)
    );
    assert!(
        owner
            .registry()
            .session_agent(&f.workspace.workspace, &refused.session, "first")
            .unwrap()
            .is_none(),
        "a refused source must not acquire durable ownership"
    );
    let CommandResult::SessionCreated(second) = command(Command::CreateSessionInitialized {
        workspace: f.workspace.clone(),
        initial: minipi_api::commands::SessionInitialState {
            agent: Some("second".into()),
            ..Default::default()
        },
    }) else {
        panic!("created")
    };
    command(Command::SetProjectAgent {
        project: f.project.clone(),
        agent: "first".into(),
    });
    let RequestPoll::Ready(Ok(QueryResult::Session(snapshot))) = handle
        .query(Query::Session {
            session: second.clone(),
        })
        .unwrap()
        .wait_timeout(Duration::from_secs(3))
        .unwrap()
    else {
        panic!("snapshot")
    };
    assert_eq!(snapshot.settings.agent.as_deref(), Some("second"));
    assert_eq!(snapshot.settings.project_agent.as_deref(), Some("first"));
    let read = owner.project_agent_settings_reader();
    assert_eq!(
        read(f.project.clone(), Some("second".into()))
            .unwrap()
            .settings
            .models[0]
            .identity
            .provider,
        "second"
    );
    assert_eq!(
        owner.project_settings_reader()(&f.root).unwrap().models[0].provider,
        "first",
        "catalog reads never mutate the project default"
    );
    owner.project_agent_selection()(f.project.clone(), "second".into()).unwrap();
    assert_eq!(
        owner.project_settings_reader()(&f.root).unwrap().models[0].provider,
        "second"
    );
    let persisted: crate::persistence::BackendStateV1 = serde_json::from_slice(
        &std::fs::read(owner.paths().backend_state_path(owner.generation())).unwrap(),
    )
    .unwrap();
    assert_eq!(
        persisted
            .session_agents
            .get(&second.session)
            .map(String::as_str),
        Some("second")
    );
    assert!(trace.launches.lock().unwrap().is_empty());
    owner.begin_shutdown(Duration::from_secs(3)).unwrap();
    loop {
        match owner.poll_shutdown().unwrap() {
            OwnerShutdownPoll::Complete => break,
            OwnerShutdownPoll::Pending => {
                assert!(std::time::Instant::now() < deadline + Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(2));
            }
            OwnerShutdownPoll::Failed(error) => panic!("{error}"),
        }
    }
}
