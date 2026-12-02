use octarium_api::{BackendId, WorkspaceKey, identity::FileKey};
use octarium_domain::SessionId;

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
    let session = SessionId::new("sess-1");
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
        session_id: Some(session.clone()),
        file_id: file,
        revision: 7,
        text: "retained 中文".into(),
        baseline_text: None,
        baseline_fingerprint: None,
        line_ending: LineEnding::CrLf,
        source_state: DraftSourceState::Deleted,
    };
    let adapter = preferences.file_drafts(DraftScope::for_session(
        backend.clone(),
        workspace.workspace.clone(),
        session.clone(),
    ));
    adapter.store_file(&key, draft).unwrap();
    let fresh_adapter = preferences.file_drafts(DraftScope::for_session(
        backend.clone(),
        workspace.workspace.clone(),
        session.clone(),
    ));
    let (restored, warnings) = fresh_adapter.load_workspace(&workspace).unwrap();
    assert!(warnings.is_empty());
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].text, "retained 中文");
    assert_eq!(restored[0].session_id.as_ref(), Some(&session));
    // A second session in the same workspace is isolated from the first session.
    let other_session = preferences.file_drafts(DraftScope::for_session(
        backend,
        workspace.workspace.clone(),
        SessionId::new("sess-2"),
    ));
    assert!(other_session.load_file(&key).unwrap().is_none());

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

#[test]
fn legacy_workspace_drafts_migrate_to_active_session_or_stay_read_only_without_session() {
    let directory = tempfile::tempdir().unwrap();
    let paths = SplitStorePaths::new(directory.path());
    let backend = BackendId::parse("editor-store").unwrap();
    let workspace = WorkspaceKey {
        backend: backend.clone(),
        workspace: WorkspaceId::new(),
    };
    let file = WorkspaceFileId::new("legacy.rs").unwrap();
    let key = FileKey {
        workspace: workspace.clone(),
        file: file.clone(),
    };
    let legacy_draft = FileDraft {
        workspace_id: workspace.workspace.clone(),
        session_id: None,
        file_id: file.clone(),
        revision: 3,
        text: "legacy unsaved".into(),
        baseline_text: None,
        baseline_fingerprint: None,
        line_ending: LineEnding::Lf,
        source_state: DraftSourceState::Dirty,
    };

    // Write a legacy workspace-scoped record directly into `<workspace>/drafts.redb`.
    let legacy_adapter = GenerationDraftStore::new(
        paths.clone(),
        "gen-legacy",
        DraftScope::new(backend.clone(), workspace.workspace.clone()),
    );
    legacy_adapter.import_draft(&legacy_draft).unwrap();

    // Unattributed reads (no owning session) surface a read-only diagnostic and reject writes.
    let (read_only, warnings) = legacy_adapter.load_workspace(&workspace).unwrap();
    assert_eq!(read_only.len(), 1);
    assert_eq!(read_only[0].text, "legacy unsaved");
    assert!(warnings.iter().any(|w| w.contains("read-only")));
    assert!(
        legacy_adapter
            .store_file(&key, legacy_draft.clone())
            .is_err()
    );

    // Binding a session attributes the legacy workspace drafts once, preserving legacy intact.
    let sess_1 = SessionId::new("sess-1");
    let s1_adapter = GenerationDraftStore::new(
        paths.clone(),
        "gen-legacy",
        DraftScope::for_session(backend.clone(), workspace.workspace.clone(), sess_1.clone()),
    );
    let (migrated, mig_warnings) = s1_adapter.load_workspace(&workspace).unwrap();
    assert!(mig_warnings.is_empty());
    assert_eq!(migrated.len(), 1);
    assert_eq!(migrated[0].text, "legacy unsaved");
    assert_eq!(migrated[0].session_id.as_ref(), Some(&sess_1));

    // A later second session does not re-claim already migrated legacy drafts.
    let s2_adapter = GenerationDraftStore::new(
        paths,
        "gen-legacy",
        DraftScope::for_session(
            backend,
            workspace.workspace.clone(),
            SessionId::new("sess-2"),
        ),
    );
    let (s2_loaded, _) = s2_adapter.load_workspace(&workspace).unwrap();
    assert!(s2_loaded.is_empty());
}
