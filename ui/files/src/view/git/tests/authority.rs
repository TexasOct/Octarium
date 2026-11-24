use super::*;

#[test]
fn immutable_history_and_file_authority_fences_reject_replacements() {
    let mut m = model();
    let snapshot = Arc::make_mut(m.git.snapshot.as_mut().unwrap());
    let commit = GitCommit {
        oid: "a".repeat(40),
        parents: vec![],
        author: "author".into(),
        committed_at: 0,
        subject: "subject".into(),
    };
    snapshot.value.log.push(commit.clone());
    let target = GitCommitTarget {
        workspace: snapshot.workspace.clone(),
        service: snapshot.service.clone(),
        repository: snapshot.repository.clone(),
        commit: commit.clone(),
    };
    let identity = HistoryIdentity(m.git.scope.clone().unwrap(), target.clone());
    assert!(history_available(&m.git, &identity));
    let file = GitCommitFile {
        path: GitPath::new(b"src/file.rs".to_vec()).unwrap(),
        original_path: None,
        change: GitChange::Modified,
        old_mode: "100644".into(),
        new_mode: "100644".into(),
        old_oid: "b".repeat(40),
        new_oid: "c".repeat(40),
    };
    m.git.target = Some(target);
    m.git.changes = Some(Arc::new(GitCommitChanges {
        commit,
        base: None,
        files: vec![file.clone()],
    }));
    let file_identity = FileIdentity(identity.clone(), file);
    assert!(file_available(&m.git, &file_identity));
    m.git.loading = true;
    assert!(!history_available(&m.git, &identity));
    assert!(!file_available(&m.git, &file_identity));
    m.git.loading = false;
    Arc::make_mut(m.git.changes.as_mut().unwrap()).files.clear();
    assert!(!file_available(&m.git, &file_identity));
    Arc::make_mut(m.git.snapshot.as_mut().unwrap())
        .service
        .epoch += 1;
    assert!(!history_available(&m.git, &identity));
}

#[test]
fn byte_paths_remain_distinct_even_when_display_is_lossy() {
    let make = |byte| GitPathStatus {
        path: GitPath::new(vec![b's', b'/', byte]).unwrap(),
        original_path: None,
        index: GitChange::Unchanged,
        worktree: GitChange::Untracked,
        conflicted: false,
        submodule: None,
    };
    let rows = status::rows(&[make(0xff), make(0xfe)], status::Group::Unstaged);
    assert_eq!(rows.len(), 2);
    assert_eq!(
        status::path_parts(&rows[0].path),
        status::path_parts(&rows[1].path)
    );
    assert_ne!(rows[0].path.as_bytes(), rows[1].path.as_bytes());
}

#[test]
fn absence_is_a_pane_state_and_only_failures_interrupt_the_window() {
    let mut ui = Mounted::new();
    // A project folder without `.git` is ordinary: the pane explains it and the
    // window shows no error.
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.snapshot = None;
                m.git.presence = GitPresence::Absent;
            })
        })
    });
    assert!(
        FEEDBACK.with(|slot| slot.borrow().is_empty()),
        "absence must not reach window feedback"
    );
    assert!(ui.has("This folder is not a Git repository"));
    assert!(!ui.has("Commit"));

    // A real failure keeps its detail, and only that interrupts the window.
    FEEDBACK.with(|slot| slot.borrow_mut().clear());
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.snapshot = None;
                m.git.presence = GitPresence::Failed;
                m.git.diagnostic = Some("Workspace root is unavailable".into());
            })
        })
    });
    FEEDBACK.with(|slot| {
        assert!(
            slot.borrow()
                .contains(&octarium_i18n::message::UiText::verbatim(
                    "Workspace root is unavailable"
                ))
        )
    });
    ui.update(|| {
        let copy = COPY.with(|slot| slot.borrow().unwrap().read_only());
        assert!(
            presentation::diff_text(
                &GitDiffContent::TooLarge {
                    actual_bytes: 1024,
                    limit: 512
                },
                copy
            )
            .contains("512")
        );
        for content in [
            GitDiffContent::Binary {
                before_bytes: 1,
                after_bytes: 2,
            },
            GitDiffContent::UnsupportedEncoding,
            GitDiffContent::Submodule,
            GitDiffContent::MetadataOnly,
        ] {
            assert!(!presentation::diff_text(&content, copy).is_empty());
        }
        assert_eq!(
            presentation::diff_text(&GitDiffContent::Text("exact patch".into()), copy),
            "exact patch"
        );
    });
}
