use std::time::Duration;

use super::super::{AppServices, StartupConfig};
use crate::persistence::UiStateV3;

#[test]
fn captured_session_override_reaches_actual_host_discovery() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let sessions = dir.path().join("configured-sessions");
    std::fs::create_dir(&sessions).unwrap();
    let services = AppServices::from_config(
        StartupConfig {
            session_root_override: Some(sessions.clone()),
            metadata_path: dir.path().join("metadata.json"),
        },
        crate::RuntimeDependencies::default(),
    );
    let project = crate::domain::workspace::ProjectId::from_persisted_path(&root).unwrap();
    let workspace = crate::domain::workspace::WorkspaceId::parse("config-workset").unwrap();
    let mut state = UiStateV3::default();
    state.projects.insert(
        project.clone(),
        crate::domain::workspace::ProjectMetadata {
            id: project.clone(),
            display_name: "Config".into(),
            description: None,
        },
    );
    state.project_order.push(project.clone());
    state.workspaces.insert(
        workspace.clone(),
        crate::domain::workspace::WorkspaceDefinition {
            id: workspace.clone(),
            project_id: project,
            checkout: None,
            name: "Config".into(),
            session_ids: vec![],
        },
    );
    state.workspace_order.push(workspace.clone());
    state.snapshots.insert(
        workspace.clone(),
        crate::workspaces::dock::WorkspaceSnapshot::for_workspace(workspace.clone(), &root),
    );
    services.metadata_store.save(&state).unwrap();
    let mut unselected = services.open_backend(None).unwrap();
    assert!(unselected.handle().is_none());
    let key = octarium_api::WorkspaceKey {
        backend: unselected.backend_id().clone(),
        workspace,
    };
    unselected.shutdown(Duration::from_secs(2)).unwrap();
    let bytes = format!(
        "{{\"type\":\"session\",\"version\":3,\"id\":\"configured-service\",\"cwd\":{}}}\n",
        serde_json::to_string(&root).unwrap()
    );
    let file = sessions.join("unrelated-name.jsonl");
    std::fs::write(&file, &bytes).unwrap();
    let mut host = services.open_backend(Some(key.clone())).unwrap();
    let request = host
        .handle()
        .unwrap()
        .query(octarium_api::Query::DiscoverSessions {
            workspace: key.clone(),
        })
        .unwrap();
    let octarium_api::RequestPoll::Ready(Ok(octarium_api::QueryResult::Sessions(records))) =
        request.wait_timeout(Duration::from_secs(2)).unwrap()
    else {
        panic!("configured discovery did not finish");
    };
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].key.workspace, key);
    assert_eq!(records[0].summary.id.0, "configured-service");
    assert_eq!(records[0].summary.session_file.as_ref(), Some(&file));
    assert_eq!(std::fs::read(file).unwrap(), bytes.as_bytes());
    host.shutdown(Duration::from_secs(2)).unwrap();
}
