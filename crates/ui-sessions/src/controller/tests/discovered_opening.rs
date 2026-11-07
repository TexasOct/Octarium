//! Unbound opaque catalog selection through the actual retained controller.
use std::{
    num::NonZeroUsize,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use octarium_agent_protocol::*;
use octarium_api::{CommandResult, WorkspaceKey};
use octarium_domain::{
    SessionId,
    session::{
        history::{EntryMeta, HistoryBatch, SessionEntry, SessionEntryKind},
        message::{ContentBlock, MessageRole, NormalizedMessage},
    },
    workspace::{WorkspaceDefinition, WorkspaceId},
};
use octarium_host::{
    LocalBackendOwner, OwnerShutdownPoll, RuntimeDependencies, WorkspaceAcquirePoll,
};
use octarium_store::{
    persistence::{DraftStore, UiMetadataStore},
    workspaces::WorkspaceRegistryAdapter,
};

use super::{TestAppContext, probe_with_backend, resource_entity};

struct OpaqueCatalog;
impl AgentCatalog for OpaqueCatalog {
    fn storage_root(&self, root: &Path) -> Result<PathBuf, AgentCatalogError> {
        Ok(root.join("opaque"))
    }
    fn saved_sessions(
        &self,
        root: &Path,
        _: &Path,
    ) -> Result<Vec<SavedSession>, AgentCatalogError> {
        let mut summary = super::summary("opaque-native");
        summary.workspace_root = root.into();
        summary.name = Some("  Opaque title  ".into());
        summary.name_display = None;
        Ok(vec![SavedSession {
            summary,
            native: NativeSessionRef::opaque("history", "opaque-native"),
            binding: None,
        }])
    }
    fn open_saved(
        &self,
        _: &Path,
        id: &SessionId,
        native: &NativeSessionRef,
    ) -> Result<SavedOpening, AgentCatalogError> {
        let batch = HistoryBatch {
            entries: vec![SessionEntry {
                meta: EntryMeta::new(
                    Some("historical-row".into()),
                    None,
                    None,
                    serde_json::json!({"saved":"opaque"}),
                ),
                kind: SessionEntryKind::Message(NormalizedMessage::new(
                    MessageRole::User,
                    vec![ContentBlock::Text("Historical opaque content".into())],
                    serde_json::json!({"saved":"opaque"}),
                )),
            }],
            leaf_id: Some("historical-row".into()),
            usage: None,
            hooks: vec![],
            hook_retention: None,
        };
        Ok(SavedOpening {
            session: id.clone(),
            native: native.clone(),
            binding: None,
            history: SavedHistory {
                batch,
                selection: Default::default(),
                observation: Default::default(),
            },
        })
    }
    fn model_catalog(&self, _: &Path) -> Result<ModelCatalog, AgentCatalogError> {
        Ok(ModelCatalog::default())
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
struct HistoryAgent;
impl AgentProfile for HistoryAgent {
    fn identity(&self) -> AgentIdentity {
        AgentIdentity {
            key: AgentKey::new("history"),
            display_name: "History".into(),
            version: Default::default(),
        }
    }
    fn capabilities(&self) -> AgentCapabilities {
        AgentCapabilities::none()
            .with(Capability::SavedHistory)
            .with(Capability::OfflineModelCatalog)
    }
}
impl AgentFactory for HistoryAgent {
    fn host(&self) -> Box<dyn AgentRuntimeHost> {
        panic!("history opening must not create a runtime host")
    }
}
fn retry<T>(mut f: impl FnMut() -> Result<T, octarium_api::BackendError>) -> T {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match f() {
            Ok(v) => return v,
            Err(e) if e.code == octarium_api::ErrorCode::Busy => {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(e) => panic!("{e}"),
        }
    }
}

#[gpui_kit::test]
fn discovered_opaque_candidate_controller_retains_history_with_and_without_initial_state(
    cx: &mut TestAppContext,
) {
    for (initialized, explicit_fresh) in [(false, false), (true, false), (false, true)] {
        let dir = tempfile::tempdir().unwrap();
        let metadata = UiMetadataStore::new(dir.path().join("metadata.json"));
        let drafts = DraftStore::for_metadata_path(metadata.path());
        let backend_id = octarium_api::BackendId::parse("discovered-controller").unwrap();
        let registry = WorkspaceRegistryAdapter::migrate_and_open(
            &metadata,
            &drafts,
            "discovery",
            backend_id.clone(),
        )
        .unwrap();
        let CommandResult::ProjectRegistered(project) = registry
            .register_project(dir.path().to_path_buf(), "Project".into(), None)
            .unwrap()
        else {
            panic!("project")
        };
        let workspace = WorkspaceKey {
            backend: backend_id,
            workspace: WorkspaceId::new(),
        };
        registry
            .register_workspace(WorkspaceDefinition {
                id: workspace.workspace.clone(),
                project_id: project.id,
                name: "Workspace".into(),
                session_ids: vec![],
            })
            .unwrap();
        let mut agents = AgentRegistry::new();
        agents
            .register(
                octarium_pi::test_support::registration().with_catalog(Arc::new(
                    octarium_pi::agent::catalog::PiCatalog::with_model_reader(Arc::new(|_| {
                        Ok(ModelCatalog::default())
                    })),
                )),
            )
            .unwrap();
        let agent = Arc::new(HistoryAgent);
        agents
            .register(
                AgentRegistration::new(agent.clone(), agent).with_catalog(Arc::new(OpaqueCatalog)),
            )
            .unwrap();
        let mut owner = LocalBackendOwner::open(
            &metadata,
            &drafts,
            None,
            RuntimeDependencies::from_registry(agents, AgentKey::new("pi")).unwrap(),
            NonZeroUsize::new(2).unwrap(),
        )
        .unwrap();
        let token = owner.acquire_workspace(workspace.clone()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let handle = loop {
            match owner.poll_workspace(&token).unwrap() {
                WorkspaceAcquirePoll::Ready { handle, .. } => break handle,
                WorkspaceAcquirePoll::Pending => {
                    assert!(Instant::now() < deadline);
                    std::thread::sleep(Duration::from_millis(1));
                }
                WorkspaceAcquirePoll::Failed(e) => panic!("{e}"),
            }
        };
        let state_path = owner.paths().backend_state_path("discovery");
        let before = std::fs::read(&state_path).unwrap();
        let (probe, cx) = probe_with_backend(cx, handle.clone(), workspace.clone());
        retry(|| probe.controller.borrow_mut().discover_typed_catalog(1));
        let records = loop {
            probe.controller.borrow_mut().adopt(cx);
            if let Some(outcome) = probe.controller.borrow_mut().poll_typed_catalog() {
                break outcome.result.unwrap();
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(
            std::fs::read(&state_path).unwrap(),
            before,
            "discovery is not ownership"
        );
        assert_eq!(records.len(), 1);
        let record = &records[0];
        assert!(record.summary.session_file.is_none());
        let initial = initialized.then(|| octarium_api::commands::SessionInitialState {
            agent: Some("history".into()),
            name: Some("Cached history".into()),
            ..Default::default()
        });
        if explicit_fresh {
            let result = retry(|| {
                handle.command(octarium_api::Command::OpenSessionAt {
                    session: record.key.clone(),
                    source: octarium_api::commands::SessionOpenSource::Pathless,
                    workspace_root: record.summary.workspace_root.clone(),
                })
            })
            .wait_timeout(Duration::from_secs(5))
            .unwrap();
            assert!(matches!(
                result,
                octarium_api::RequestPoll::Ready(Ok(CommandResult::SessionOpened(_)))
            ));
        } else {
            probe.root.update_in(cx, |_, window, cx| {
                probe.controller.borrow_mut().open_retained_initialized(
                    record.summary.clone(),
                    initial,
                    window,
                    cx,
                );
            });
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        let snapshot = loop {
            probe.controller.borrow_mut().adopt(cx);
            let snapshot = retry(|| handle.snapshot_subscribe(vec![], None)).snapshot;
            if let Some(session) = snapshot.sessions.into_iter().next()
                && session.opening.as_ref().is_some_and(|o| !o.history_loading)
            {
                break session;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(
            snapshot.settings.agent.as_deref(),
            Some(if explicit_fresh { "pi" } else { "history" })
        );
        assert!(snapshot.generation.is_none());
        if initialized {
            assert_eq!(snapshot.summary.name.as_deref(), Some("Opaque title"));
        }
        assert!(snapshot.opening.as_ref().unwrap().history_error.is_none());
        assert_eq!(
            snapshot.conversation.history_entries.len(),
            usize::from(!explicit_fresh),
            "discovered history and explicit fresh intent remain distinct"
        );
        if !explicit_fresh {
            assert_eq!(
                snapshot.conversation.history_entries[0].id.as_deref(),
                Some("historical-row")
            );
        }
        let state: octarium_store::persistence::BackendStateV1 =
            serde_json::from_slice(&std::fs::read(state_path).unwrap()).unwrap();
        assert_eq!(state.session_bindings.len(), usize::from(!explicit_fresh));
        assert_eq!(
            state.workspaces[&workspace.workspace].session_ids,
            vec![record.key.session.clone()]
        );
        if !explicit_fresh {
            assert_eq!(
                state.session_bindings[&record.key.session].agent.as_str(),
                "history"
            );
            assert_eq!(
                state.session_bindings[&record.key.session].native.locator,
                NativeSessionRef::opaque("history", "opaque-native")
            );
            probe.controller.borrow_mut().adopt(cx);
            resource_entity(&probe, &record.key.session).read_with(cx, |resource, _| {
                let conversation = resource.conversation().unwrap();
                assert_eq!(conversation.history_entries.len(), 1);
                assert_eq!(conversation.timeline.len(), 1);
                assert_eq!(
                    conversation.history_entries[0].id.as_deref(),
                    Some("historical-row")
                );
                assert_eq!(
                    resource.settings().unwrap().agent.as_deref(),
                    Some("history")
                );
            });
        }
        owner.begin_shutdown(Duration::from_secs(3)).unwrap();
        loop {
            match owner.poll_shutdown().unwrap() {
                OwnerShutdownPoll::Complete => break,
                OwnerShutdownPoll::Pending => std::thread::sleep(Duration::from_millis(1)),
                OwnerShutdownPoll::Failed(e) => panic!("{e}"),
            }
        }
    }
}
