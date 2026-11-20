mod scoped;

use std::time::Instant;

use super::*;
fn wait(
    watch: &mut StructureWatch,
    predicate: impl Fn(&StructureChanges) -> bool,
) -> StructureChanges {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if let Some(changes) = watch.take_changes()
            && predicate(&changes)
        {
            return changes;
        }
        assert!(
            Instant::now() < deadline,
            "native structure event not delivered"
        );
        thread::yield_now();
    }
}
#[test]
fn actual_create_delete_rename_and_deep_directory_events() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src/deep")).unwrap();
    let service = WorkspaceService::new(dir.path()).unwrap();
    let mut watch = StructureWatch::new(service).unwrap();
    watch.set_directories(vec!["src".into(), "src/deep".into()]);
    let initial = wait(&mut watch, |changes| changes.is_full());
    assert_eq!(initial.failure(), None);
    for action in 0..3 {
        let a = dir.path().join("src/deep/a.txt");
        let b = dir.path().join("src/deep/b.txt");
        match action {
            0 => std::fs::write(&a, "new").unwrap(),
            1 => std::fs::rename(a, &b).unwrap(),
            _ => std::fs::remove_file(b).unwrap(),
        }
        wait(&mut watch, |changes| {
            changes.is_full()
                || changes
                    .directories()
                    .any(|path| path == Path::new("src/deep"))
        });
    }
    std::fs::create_dir_all(dir.path().join("new/very/deep")).unwrap();
    wait(&mut watch, |changes| {
        changes.is_full() || changes.directories().any(|path| path == Path::new(""))
    });
    watch.set_directories(vec![
        "new".into(),
        "new/very".into(),
        "new/very/deep".into(),
    ]);
    wait(&mut watch, |_| true);
    std::fs::write(dir.path().join("new/very/deep/child"), "new").unwrap();
    wait(&mut watch, |changes| {
        changes.is_full()
            || changes
                .directories()
                .any(|path| path == Path::new("new/very/deep"))
    });
    std::fs::rename(dir.path().join("new"), dir.path().join("renamed")).unwrap();
    wait(&mut watch, |changes| {
        changes.is_full() || changes.directories().any(|path| path == Path::new(""))
    });
    watch.set_directories(vec![
        "renamed".into(),
        "renamed/very".into(),
        "renamed/very/deep".into(),
    ]);
    wait(&mut watch, |_| true);
    std::fs::write(dir.path().join("renamed/very/deep/next"), "new").unwrap();
    wait(&mut watch, |changes| {
        changes.is_full()
            || changes
                .directories()
                .any(|path| path == Path::new("renamed/very/deep"))
    });
    std::fs::remove_dir_all(dir.path().join("renamed")).unwrap();
    wait(&mut watch, |changes| {
        changes.is_full() || changes.directories().any(|path| path == Path::new(""))
    });
    let shared = watch.shared.clone();
    drop(watch);
    assert!(stopped(&shared));
}
#[test]
fn bursts_are_bounded_access_is_ignored_and_drop_revokes_callbacks() {
    let shared: Shared = Arc::new((Mutex::new(State::default()), Condvar::new()));
    signal(
        &shared,
        Path::new("/root"),
        Ok(Event::new(EventKind::Access(
            notify::event::AccessKind::Any,
        ))),
    );
    assert!(!shared.0.lock().unwrap().pending);
    for ix in 0..10_000 {
        signal(
            &shared,
            Path::new("/root"),
            Ok(
                Event::new(EventKind::Create(notify::event::CreateKind::File))
                    .add_path(format!("/root/{ix}/child").into()),
            ),
        );
    }
    let state = shared.0.lock().unwrap();
    assert!(state.all);
    assert!(state.paths.is_empty());
    drop(state);
    stop(&shared);
    signal(
        &shared,
        Path::new("/root"),
        Err(notify::Error::generic("late")),
    );
    assert!(shared.0.lock().unwrap().error.is_none());
}
#[test]
fn missing_root_has_bounded_recovery_and_visible_diagnosis() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    std::fs::create_dir(&root).unwrap();
    let service = WorkspaceService::new(&root).unwrap();
    std::fs::remove_dir(&root).unwrap();
    let mut watch = StructureWatch::new(service).unwrap();
    let changes = wait(&mut watch, |changes| {
        changes
            .failure()
            .is_some_and(|error| error.contains("switch workspace"))
    });
    assert!(changes.failure().unwrap().len() < 700);
}
#[cfg(unix)]
#[test]
fn recursive_registration_does_not_follow_symlinks_outside_the_root() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("escape")).unwrap();
    let service = WorkspaceService::new(dir.path()).unwrap();
    let shared: Shared = Arc::new((Mutex::new(State::default()), Condvar::new()));
    let mut native = notify::recommended_watcher(|_| {}).unwrap();
    let mut watched = BTreeSet::new();
    register_scope(
        &service,
        &mut native,
        &mut watched,
        &BTreeSet::from([PathBuf::new(), PathBuf::from("escape")]),
        &shared,
        false,
    )
    .unwrap();
    assert_eq!(watched, BTreeSet::from([PathBuf::new()]));
}

#[test]
fn drop_eventually_stops_native_worker_without_a_ui_join() {
    let dir = tempfile::tempdir().unwrap();
    let service = WorkspaceService::new(dir.path()).unwrap();
    let mut watch = StructureWatch::new(service).unwrap();
    wait(&mut watch, |changes| changes.is_full());
    let shared = watch.root.shared.clone();
    drop(watch);
    let deadline = Instant::now() + Duration::from_secs(3);
    while !shared.0.lock().unwrap().exited {
        assert!(Instant::now() < deadline, "native watcher worker leaked");
        thread::yield_now();
    }
}

#[test]
fn same_root_subscribers_receive_independent_mail_and_release_the_last_watch() {
    let dir = tempfile::tempdir().unwrap();
    let another = tempfile::tempdir().unwrap();
    let pool = StructureWatchPool::default();
    let mut first = pool
        .subscribe(WorkspaceService::new(dir.path()).unwrap(), false)
        .unwrap();
    let mut second = pool
        .subscribe(WorkspaceService::new(dir.path()).unwrap(), true)
        .unwrap();
    let unrelated = pool
        .subscribe(WorkspaceService::new(another.path()).unwrap(), false)
        .unwrap();
    assert!(Arc::ptr_eq(&first.root, &second.root));
    assert!(!Arc::ptr_eq(&first.root, &unrelated.root));
    wait(&mut first, |changes| changes.is_full());
    wait(&mut second, |changes| changes.is_full());

    let sees_root = |changes: &StructureChanges| {
        changes.is_full() || changes.directories().any(|path| path == Path::new(""))
    };
    std::fs::write(dir.path().join("shared.txt"), "new").unwrap();
    wait(&mut first, sees_root);
    wait(&mut second, sees_root);

    let root = Arc::downgrade(&first.root);
    drop(first);
    assert!(root.upgrade().is_some());
    std::fs::write(dir.path().join("remaining.txt"), "new").unwrap();
    wait(&mut second, sees_root);
    drop(second);
    assert!(root.upgrade().is_none());
}

#[test]
fn root_replacement_is_diagnosed_instead_of_reading_the_new_inode() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    std::fs::create_dir(&root).unwrap();
    let service = WorkspaceService::new(&root).unwrap();
    let mut watch = StructureWatch::new(service.clone()).unwrap();
    wait(&mut watch, |changes| changes.is_full());
    std::fs::rename(&root, dir.path().join("old-root")).unwrap();
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("replacement"), "denied").unwrap();
    assert!(service.list_dir("").is_err());
    wait(&mut watch, |changes| changes.failure().is_some());
}
