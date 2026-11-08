use octarium_client::{
    draft_delivery::{DraftDelivery, LocalDraftSource},
    files::LocalFileFactory,
};
use octarium_domain::workspace::{WorkspaceFileId, WorkspaceId};
use octarium_store::{
    files::LineEnding,
    persistence::{DraftSourceState, DraftStore, FileDraft},
};
use octarium_ui_files::client::*;

use super::fixture::ClientFixture;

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
    let fixture = ClientFixture::workspace(dir.path(), &workspace);
    let factory = LocalFileFactory {
        service: fixture.files(&workspace),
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
    let fixture = ClientFixture::workspace(dir.path(), &workspace);
    let factory = LocalFileFactory {
        service: fixture.files(&workspace),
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
    let fixture = ClientFixture::workspace(dir.path(), &workspace);
    let factory = LocalFileFactory {
        service: fixture.files(&workspace),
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

#[test]
fn logged_remote_policy_four_save_origins_preserve_adopted_identity_and_privacy() {
    for (origin, intent) in [
        ("explicit", FileIntent::Save),
        ("close_save", FileIntent::CloseSave),
        ("conflict_overwrite", FileIntent::ConflictOverwrite),
        ("recreate", FileIntent::Recreate),
    ] {
        let root = tempfile::tempdir().unwrap();
        let logs = tempfile::tempdir().unwrap();
        let workspace = WorkspaceId::new();
        let file = WorkspaceFileId::new("PRIVATE_FILE_SENTINEL.txt").unwrap();
        std::fs::write(root.path().join(file.as_path()), "initial").unwrap();
        let guard = octarium_logging::start(
            octarium_logging::LoggingOptions::new()
                .with_directory(logs.path())
                .unwrap()
                .with_filter("octarium=debug")
                .unwrap()
                .with_stderr(false),
        )
        .unwrap();
        let logger = guard.logger();
        let directory = logger.directory().unwrap().to_path_buf();
        let fixture = ClientFixture::workspace(root.path(), &workspace);
        let mut service = fixture.files(&workspace);
        let octarium_client::files::FileAccess::Daemon {
            logger: file_logger,
            ..
        } = &mut service;
        *file_logger = Some(logger.clone());
        let factory = LocalFileFactory {
            service,
            drafts: DraftStore::new(root.path().join("drafts")),
            delivery: DraftDelivery::default(),
        };
        let mut policy = factory.bind(&workspace, &file).unwrap();
        policy
            .command(FileIntent::Load, &mut || panic!("load lazy"))
            .unwrap();
        for job in policy.take_jobs() {
            job.run();
        }
        policy.poll_one(false).unwrap();
        policy.observe_dirty(true, 1);
        if origin == "close_save" {
            policy
                .command(FileIntent::RequestClose, &mut || panic!("close lazy"))
                .unwrap();
        }
        if origin == "conflict_overwrite" {
            std::fs::write(root.path().join(file.as_path()), "external changed").unwrap();
            policy
                .command(FileIntent::Stat, &mut || panic!("stat lazy"))
                .unwrap();
            for job in policy.take_jobs() {
                job.run();
            }
            policy.poll_one(false).unwrap();
            assert_eq!(policy.read().status, EditorStatus::Conflict);
        }
        if origin == "recreate" {
            std::fs::remove_file(root.path().join(file.as_path())).unwrap();
            policy
                .command(FileIntent::Stat, &mut || panic!("stat lazy"))
                .unwrap();
            for job in policy.take_jobs() {
                job.run();
            }
            policy.poll_one(false).unwrap();
            assert!(matches!(policy.read().status, EditorStatus::Deleted { .. }));
        }
        policy
            .command(intent, &mut || "PRIVATE_CONTENT_SENTINEL".into())
            .unwrap();
        assert_eq!(policy.admitted_io_count(), Some(1));
        for job in policy.take_jobs() {
            job.run();
        }
        policy.poll_one(false).unwrap();
        assert_eq!(policy.admitted_io_count(), Some(0));
        assert_eq!(
            std::fs::read_to_string(root.path().join(file.as_path())).unwrap(),
            "PRIVATE_CONTENT_SENTINEL"
        );
        assert_eq!(logger.health().invalid_fields(), 0);
        assert!(
            guard
                .shutdown(std::time::Duration::from_millis(500))
                .is_completed()
        );
        let mut records = Vec::new();
        for entry in std::fs::read_dir(directory).unwrap().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "jsonl" || e == "log") {
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(!text.contains("PRIVATE_"));
                if path.extension().unwrap() == "jsonl" {
                    records.extend(
                        text.lines()
                            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
                    );
                }
            }
        }
        // Physical writes belong to the daemon; this client logger observes
        // admission and adoption of its remote receipt, not a local write.
        let requested: Vec<_> = records
            .iter()
            .filter(|r| r["event"] == "files.save.requested")
            .collect();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0]["fields"]["origin"], origin);
        let adopted: Vec<_> = records
            .iter()
            .filter(|r| r["event"] == "files.save.adopted")
            .collect();
        assert_eq!(adopted.len(), 1);
        assert_eq!(adopted[0]["context"], requested[0]["context"]);
        assert_eq!(
            adopted[0]["fields"]["file_ref"],
            requested[0]["fields"]["file_ref"]
        );
        assert_eq!(adopted[0]["fields"]["changed_during_save"], false);
        assert_eq!(adopted[0]["fields"]["dirty_after_adoption"], false);
        assert!(!records.iter().any(|r| matches!(
            r["event"].as_str(),
            Some("files.save.failed" | "files.save.discarded")
        )));
    }
}
