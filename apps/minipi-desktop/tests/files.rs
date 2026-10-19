use minipi_backend::{
    files::{LineEnding, WorkspaceService},
    persistence::{DraftSourceState, DraftStore, FileDraft},
};
use minipi_desktop::{
    draft_delivery::{DraftDelivery, LocalDraftSource},
    files::LocalFileFactory,
};
use minipi_domain::workspace::{WorkspaceFileId, WorkspaceId};
use minipi_files_ui::client::*;

#[test]
fn original_deleted_draft_restores_same_policy_and_refuses_live_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = WorkspaceId::parse("restore").unwrap();
    let file = WorkspaceFileId::new("deleted.txt").unwrap();
    let store = DraftStore::new(dir.path().join("drafts"));
    store
        .save(&FileDraft {
            workspace_id: workspace.clone(),
            file_id: file.clone(),
            revision: 9,
            text: "unsaved\n".into(),
            baseline_text: None,
            baseline_fingerprint: None,
            line_ending: LineEnding::None,
            source_state: DraftSourceState::Deleted,
        })
        .unwrap();
    let delivery = DraftDelivery::default();
    let factory = LocalFileFactory {
        service: WorkspaceService::for_workspace(dir.path(), workspace.clone()).unwrap(),
        drafts: store.clone(),
        delivery: delivery.clone(),
    };
    let source = LocalDraftSource { store, delivery };
    let mut load = source.load_workspace(&workspace).unwrap().run().unwrap();
    let mut policy = factory.bind(&workspace, &file).unwrap();
    let restored = policy.restore(load.drafts.pop().unwrap(), 17).unwrap();
    assert_eq!(restored.text, "unsaved\n");
    assert_eq!(restored.edit_revision, 9);
    assert_eq!(policy.read().draft_revision, Some(9));
    assert_eq!(policy.read().status, EditorStatus::Deleted { dirty: true });
    let mut another = source.load_workspace(&workspace).unwrap().run().unwrap();
    assert!(policy.restore(another.drafts.pop().unwrap(), 17).is_err());
    let metadata = DraftPersisted {
        workspace: workspace.clone(),
        file: file.clone(),
        edit_revision: 9,
    };
    assert!(policy.acknowledge_capture(&metadata, 9).is_err());
    let capture = policy
        .capture(9, &mut || "unsaved\n".into())
        .unwrap()
        .unwrap();
    let newer = policy
        .capture(9, &mut || "unsaved\n".into())
        .unwrap()
        .unwrap();
    let stale = capture.persist().unwrap();
    assert!(policy.acknowledge_capture(&stale, 9).is_err());
    assert!(policy.acknowledge_capture(&metadata, 9).is_err());
    let actual = newer.persist().unwrap();
    assert!(policy.acknowledge_capture(&actual, 10).is_err());
    policy.acknowledge_capture(&actual, 9).unwrap();
    assert!(policy.acknowledge_capture(&actual, 9).is_err());
    policy
        .command(FileIntent::Recreate, &mut || "unsaved\n".into())
        .unwrap();
    policy.observe_dirty(false, 10); // Edit then undo to pending text still advances revision.
    for job in policy.take_jobs() {
        job.run();
    }
    policy.poll_one(false).unwrap();
    assert_eq!(policy.read().draft_revision, Some(9));
    assert!(policy.take_jobs().is_empty());
    assert!(factory.drafts.load(&workspace, &file).unwrap().is_some());
    let effects = policy
        .command(FileIntent::CloseDiscard, &mut || {
            panic!("discard must stay lazy")
        })
        .unwrap();
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, EditorEffect::Close(CloseState::Deferred)))
    );
    policy
        .command(FileIntent::CloseDiscard, &mut || unreachable!())
        .unwrap();
    let jobs = policy.take_jobs();
    assert_eq!(jobs.len(), 1); // Repeated close reuses the admitted retirement.
    assert!(policy.poll_one(false).is_none());
    for job in jobs {
        job.run();
    }
    let effects = policy.poll_one(false).unwrap();
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, EditorEffect::Close(CloseState::Ready)))
    );
    assert!(factory.drafts.load(&workspace, &file).unwrap().is_none());
    policy.observe_dirty(true, 11);
    let actual = policy
        .capture(11, &mut || "next\n".into())
        .unwrap()
        .unwrap()
        .persist()
        .unwrap();
    policy.acknowledge_capture(&actual, 11).unwrap();
    policy
        .command(FileIntent::Save, &mut || "next\n".into())
        .unwrap();
    for job in policy.take_jobs() {
        job.run();
    }
    policy.poll_one(false).unwrap();
    let jobs = policy.take_jobs();
    assert_eq!(jobs.len(), 1);
    policy.observe_dirty(true, 12);
    for job in jobs {
        job.run();
    }
    let effects = policy.poll_one(false).unwrap();
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, EditorEffect::Close(_)))
    );
    assert!(policy.read().dirty);
    // Cancel withdraws close intent while retaining the physical retirement.
    policy
        .command(FileIntent::CloseDiscard, &mut || unreachable!())
        .unwrap();
    let jobs = policy.take_jobs();
    assert_eq!(jobs.len(), 1);
    policy
        .command(FileIntent::CloseCancel, &mut || unreachable!())
        .unwrap();
    assert!(policy.poll_one(false).is_none());
    for job in jobs {
        job.run();
    }
    let effects = policy.poll_one(false).unwrap();
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, EditorEffect::Close(_)))
    );
}

#[test]
fn admitted_save_keeps_pending_arc_and_later_edit_dirty() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("file.txt"), "old\r\n").unwrap();
    let workspace = WorkspaceId::parse("save").unwrap();
    let file = WorkspaceFileId::new("file.txt").unwrap();
    let factory = LocalFileFactory {
        service: WorkspaceService::for_workspace(dir.path(), workspace.clone()).unwrap(),
        drafts: DraftStore::new(dir.path().join("drafts")),
        delivery: DraftDelivery::default(),
    };
    let canonical = factory.resolve(&workspace, &file).unwrap().run().unwrap();
    let mut policy = factory.bind(&workspace, &canonical).unwrap();
    policy
        .command(FileIntent::Load, &mut || unreachable!())
        .unwrap();
    for job in policy.take_jobs() {
        job.run();
    }
    assert!(
        policy
            .poll_one(false)
            .unwrap()
            .iter()
            .any(|effect| matches!(effect, EditorEffect::ReplaceText(text) if text == "old\r\n"))
    );
    policy.observe_dirty(true, 1);
    policy
        .command(FileIntent::Save, &mut || "saved\n".into())
        .unwrap();
    let pending = policy.read().pending_save.unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &pending,
        &policy.read().pending_save.unwrap()
    ));
    assert!(policy.capture(1, &mut || unreachable!()).is_err());
    policy.observe_dirty(true, 2);
    for job in policy.take_jobs() {
        job.run();
    }
    policy.poll_one(true).unwrap();
    assert!(policy.read().dirty);
    assert!(policy.read().pending_save.is_none());
    assert_eq!(
        std::fs::read(dir.path().join("file.txt")).unwrap(),
        b"saved\r\n"
    );
    let actual = policy
        .capture(2, &mut || "later".into())
        .unwrap()
        .unwrap()
        .persist()
        .unwrap();
    policy.acknowledge_capture(&actual, 2).unwrap();
    std::fs::write(dir.path().join("file.txt"), "external").unwrap();
    policy
        .command(FileIntent::Stat, &mut || unreachable!())
        .unwrap();
    for job in policy.take_jobs() {
        job.run();
    }
    policy.poll_one(false).unwrap();
    assert_eq!(policy.read().status, EditorStatus::Conflict);
    policy
        .command(FileIntent::RequestClose, &mut || unreachable!())
        .unwrap();
    policy
        .command(FileIntent::ConflictReload, &mut || unreachable!())
        .unwrap();
    for job in policy.take_jobs() {
        job.run();
    }
    let effects = policy.poll_one(false).unwrap();
    assert!(matches!(&effects[0], EditorEffect::ReplaceText(text) if text == "external"));
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, EditorEffect::Close(CloseState::Deferred)))
    );
    assert!(!effects.iter().any(|effect| matches!(
        effect,
        EditorEffect::ReplaceTextAndClose(_) | EditorEffect::Close(CloseState::Ready)
    )));
    let jobs = policy.take_jobs();
    assert_eq!(jobs.len(), 1);
    assert!(policy.poll_one(false).is_none());
    for job in jobs {
        job.run();
    }
    assert!(
        policy
            .poll_one(false)
            .unwrap()
            .iter()
            .any(|effect| matches!(effect, EditorEffect::Close(CloseState::Ready)))
    );
}

#[test]
fn edits_during_discard_retirement_reopen_decision_and_failed_removal_keeps_draft() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = WorkspaceId::parse("retirement").unwrap();
    let file = WorkspaceFileId::new("file.txt").unwrap();
    let store = DraftStore::new(dir.path().join("drafts"));
    store
        .save(&FileDraft {
            workspace_id: workspace.clone(),
            file_id: file.clone(),
            revision: 9,
            text: "unsaved".into(),
            baseline_text: None,
            baseline_fingerprint: None,
            line_ending: LineEnding::None,
            source_state: DraftSourceState::Deleted,
        })
        .unwrap();
    let delivery = DraftDelivery::default();
    let factory = LocalFileFactory {
        service: WorkspaceService::for_workspace(dir.path(), workspace.clone()).unwrap(),
        drafts: store.clone(),
        delivery: delivery.clone(),
    };
    let source = LocalDraftSource {
        store: store.clone(),
        delivery,
    };
    let mut policy = factory.bind(&workspace, &file).unwrap();
    let mut loaded = source.load_workspace(&workspace).unwrap().run().unwrap();
    policy.restore(loaded.drafts.pop().unwrap(), 1).unwrap();
    policy
        .command(FileIntent::CloseDiscard, &mut || unreachable!())
        .unwrap();
    policy.observe_dirty(true, 10);
    for job in policy.take_jobs() {
        job.run();
    }
    let effects = policy.poll_one(false).unwrap();
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, EditorEffect::Close(CloseState::Ready)))
    );
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, EditorEffect::Close(CloseState::DecisionRequired)))
    );
    assert!(policy.read().dirty);
    // Make the original draft namespace unavailable after accepting Discard.
    std::fs::rename(store.root(), dir.path().join("retained-drafts")).unwrap();
    std::fs::write(store.root(), "not a directory").unwrap();
    let capture = policy
        .capture(10, &mut || "later edit".into())
        .unwrap()
        .unwrap();
    assert!(capture.persist().is_err());
    let metadata = DraftPersisted {
        workspace: workspace.clone(),
        file: file.clone(),
        edit_revision: 10,
    };
    assert!(policy.acknowledge_capture(&metadata, 10).is_err());
    policy
        .command(FileIntent::CloseDiscard, &mut || unreachable!())
        .unwrap();
    for job in policy.take_jobs() {
        job.run();
    }
    let effects = policy.poll_one(false).unwrap();
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, EditorEffect::Error(_)))
    );
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, EditorEffect::Close(CloseState::DecisionRequired)))
    );
    assert_eq!(policy.read().draft_revision, Some(9));
    assert!(policy.read().dirty);
}
