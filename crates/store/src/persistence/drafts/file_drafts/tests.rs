use octarium_api::{BackendId, WorkspaceKey, identity::FileKey};

use super::*;
use crate::{
    files::LineEnding,
    persistence::{ClientPreferenceStore, DraftSourceState},
};

#[test]
fn detached_client_drafts_restore_in_the_same_scoped_namespace_and_reject_foreign_workspace() {
    let directory = tempfile::tempdir().unwrap();
    let backend = BackendId::parse("editor-store").unwrap();
    let workspace = WorkspaceKey {
        backend: backend.clone(),
        workspace: WorkspaceId::new(),
    };
    let preferences = ClientPreferenceStore::remote(
        directory.path().join("client-state-v4.json"),
        backend.clone(),
        None,
        || {
            Ok(octarium_api::snapshots::RegistrySnapshot {
                version: None,
                archived_projects: Default::default(),
                host_name: None,
                projects: vec![],
                workspaces: vec![],
                workspace_naming: Default::default(),
            })
        },
    )
    .unwrap();
    let file = WorkspaceFileId::new("deleted.rs").unwrap();
    let key = FileKey {
        workspace: workspace.clone(),
        file: file.clone(),
    };
    let draft = FileDraft {
        workspace_id: workspace.workspace.clone(),
        file_id: file,
        revision: 7,
        text: "retained 中文".into(),
        baseline_text: None,
        baseline_fingerprint: None,
        line_ending: LineEnding::CrLf,
        source_state: DraftSourceState::Deleted,
    };
    let adapter = preferences.file_drafts(DraftScope::new(
        backend.clone(),
        workspace.workspace.clone(),
    ));
    adapter.store_file(&key, draft).unwrap();
    let fresh_adapter =
        preferences.file_drafts(DraftScope::new(backend, workspace.workspace.clone()));
    let (restored, warnings) = fresh_adapter.load_workspace(&workspace).unwrap();
    assert!(warnings.is_empty());
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].text, "retained 中文");
    let mut foreign = workspace;
    foreign.workspace = WorkspaceId::new();
    assert!(matches!(
        fresh_adapter.load_workspace(&foreign),
        Err(DraftAdapterError::WrongWorkspace)
    ));
    fresh_adapter.remove_file(&key, 6).unwrap();
    assert!(fresh_adapter.load_file(&key).unwrap().is_some());
    fresh_adapter.remove_file(&key, 7).unwrap();
    assert!(fresh_adapter.load_file(&key).unwrap().is_none());
}
