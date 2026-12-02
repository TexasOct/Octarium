use octarium_domain::workspace::{WorkspaceFileId, WorkspaceId};

use super::{DraftSourceState, DraftStore, FileDraft};
use crate::files::service::LineEnding;

#[test]
fn invalid_and_unwritable_records_do_not_replace_a_saved_draft() {
    let dir = tempfile::tempdir().unwrap();
    let store = DraftStore::new(dir.path().join("drafts"));
    let workspace = WorkspaceId::new();
    let file = WorkspaceFileId::new("src/main.rs").unwrap();
    let mut draft = FileDraft {
        workspace_id: workspace.clone(),
        session_id: None,
        file_id: file.clone(),
        revision: 1,
        text: "retained".into(),
        baseline_text: None,
        baseline_fingerprint: None,
        line_ending: LineEnding::Lf,
        source_state: DraftSourceState::Dirty,
    };
    store.save(&draft).unwrap();
    draft.text = "\n".repeat(crate::files::service::MAX_EDITABLE_LOGICAL_LINES);
    assert!(store.save(&draft).is_err());
    assert_eq!(
        store.load(&workspace, &file).unwrap().unwrap().text,
        "retained"
    );
    let blocked = dir.path().join("not-a-directory");
    std::fs::write(&blocked, "occupied").unwrap();
    assert!(
        DraftStore::new(blocked)
            .save(&draft_with_text(draft, "valid"))
            .is_err()
    );
}

fn draft_with_text(mut draft: FileDraft, text: &str) -> FileDraft {
    draft.text = text.into();
    draft
}

#[test]
fn isolated_round_trip_and_revision_cleanup() {
    let dir = tempfile::tempdir().unwrap();
    let store = DraftStore::new(dir.path());
    let a = WorkspaceId::new();
    let b = WorkspaceId::new();
    let file = WorkspaceFileId::new("src/main.rs").unwrap();
    let draft = |workspace_id, text: &str| FileDraft {
        workspace_id,
        session_id: None,
        file_id: file.clone(),
        revision: 4,
        text: text.into(),
        baseline_text: None,
        baseline_fingerprint: None,
        line_ending: LineEnding::Lf,
        source_state: DraftSourceState::Dirty,
    };
    store.save(&draft(a.clone(), "A")).unwrap();
    store.save(&draft(b.clone(), "B")).unwrap();
    store.remove_through_revision(&a, &file, 3).unwrap();
    assert_eq!(store.load(&a, &file).unwrap().unwrap().text, "A");
    store.remove_through_revision(&a, &file, 4).unwrap();
    assert!(store.load(&a, &file).unwrap().is_none());
    assert_eq!(store.load_workspace(&b).0[0].text, "B");
    // Saving edits made after restoration must clear the older snapshot.
    store.save(&draft(a.clone(), "older snapshot")).unwrap();
    store.remove_through_revision(&a, &file, 5).unwrap();
    assert!(store.load(&a, &file).unwrap().is_none());
    // A later capture must survive an earlier save's delayed cleanup.
    let mut newer = draft(a.clone(), "newer snapshot");
    newer.revision = 7;
    store.save(&newer).unwrap();
    store.remove_through_revision(&a, &file, 5).unwrap();
    assert_eq!(
        store.load(&a, &file).unwrap().unwrap().text,
        "newer snapshot"
    );
}
