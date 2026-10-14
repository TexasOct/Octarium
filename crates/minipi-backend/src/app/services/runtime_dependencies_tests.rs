use super::*;
use crate::domain::SessionId;
use crate::pi::history::saved::RecordedSelection;
use crate::pi::protocol::ExtensionUiResponse;
use crate::pi::runtime::{RuntimeCommandError, RuntimeEvent, RuntimeStatus, RuntimeStopOutcome};
use crate::sessions::RuntimeAdapter;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

struct ObservedRuntime;

impl RuntimeAdapter for ObservedRuntime {
    fn status(&self, _: &SessionId) -> RuntimeStatus {
        RuntimeStatus::NotRunning
    }
    fn start_selected(
        &mut self,
        _: SessionId,
        _: &Path,
        _: &Path,
        _: Option<&Path>,
        _: &RecordedSelection,
    ) -> anyhow::Result<u64> {
        panic!("construction control must not start a session")
    }
    fn send_command(
        &mut self,
        _: &SessionId,
        _: serde_json::Value,
    ) -> Result<String, RuntimeCommandError> {
        panic!("construction control must not deliver a command")
    }
    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: ExtensionUiResponse,
    ) -> Result<(), RuntimeCommandError> {
        panic!("construction control must not deliver an extension response")
    }
    fn stop(&mut self, _: &SessionId, _: Duration) -> RuntimeStopOutcome {
        panic!("construction control owns no runtime lease")
    }
    fn poll(&mut self) -> Vec<RuntimeEvent> {
        Vec::new()
    }
}

#[test]
fn services_keep_lazy_dependencies_and_forward_them_to_actual_scoped_host() {
    use crate::domain::workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId};
    use crate::persistence::UiStateV3;
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let project = ProjectId::from_persisted_path(&root).unwrap();
    let workspace = WorkspaceId::parse("services-injected").unwrap();
    let mut state = UiStateV3::default();
    state.project_order.push(project.clone());
    state.projects.insert(
        project.clone(),
        ProjectMetadata {
            id: project.clone(),
            display_name: "Injected".into(),
            description: None,
        },
    );
    state.workspace_order.push(workspace.clone());
    state.workspaces.insert(
        workspace.clone(),
        WorkspaceDefinition {
            id: workspace.clone(),
            project_id: project,
            name: "Injected".into(),
            session_ids: vec![],
        },
    );
    state.snapshots.insert(
        workspace.clone(),
        crate::workspaces::dock::WorkspaceSnapshot::for_workspace(workspace.clone(), &root),
    );
    let count = Arc::new(AtomicUsize::new(0));
    let called = Arc::clone(&count);
    let reader = Arc::new(AtomicUsize::new(0));
    let read = Arc::clone(&reader);
    let sessions = directory.path().join("captured/../sessions");
    let mut services = AppServices::from_config_with_runtime_dependencies(
        StartupConfig {
            session_root_override: Some(sessions.clone()),
            metadata_path: directory.path().join("metadata.json"),
        },
        RuntimeDependencies::new(
            move || {
                called.fetch_add(1, Ordering::SeqCst);
                Box::new(ObservedRuntime)
            },
            Arc::new(move |_| {
                read.fetch_add(1, Ordering::SeqCst);
                Err("isolated reader".into())
            }),
        ),
    );
    assert_eq!(count.load(Ordering::SeqCst), 0);
    services.metadata_store.save(&state).unwrap();
    let rollback = std::fs::read(services.metadata_store.path()).unwrap();
    let mut none = services.open_backend(None).unwrap();
    assert!(none.handle().is_none());
    assert_eq!(count.load(Ordering::SeqCst), 0);
    let key = minipi_api::WorkspaceKey {
        backend: none.backend_id().clone(),
        workspace,
    };
    none.shutdown(Duration::from_secs(2)).unwrap();
    let mut host = services.open_backend(Some(key.clone())).unwrap();
    assert_eq!(count.load(Ordering::SeqCst), 1);
    assert_eq!(host.workspace(), Some(&key));
    assert_eq!(
        host.handle().unwrap().identity(),
        host.service_id().unwrap()
    );
    let request = host
        .handle()
        .unwrap()
        .query(minipi_api::Query::DiscoverSessions { workspace: key })
        .unwrap();
    assert!(
        matches!(request.wait_timeout(Duration::from_secs(2)).unwrap(), minipi_api::RequestPoll::Ready(Ok(minipi_api::QueryResult::Sessions(records))) if records.is_empty())
    );
    assert_eq!(reader.load(Ordering::SeqCst), 0);
    assert_eq!(
        std::fs::read(services.metadata_store.path()).unwrap(),
        rollback
    );
    host.shutdown(Duration::from_secs(2)).unwrap();
    services
        .persistence
        .shutdown(Duration::from_secs(2))
        .unwrap();
}
