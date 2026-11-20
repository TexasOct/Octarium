use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

#[test]
fn nonrecursive_scope_never_enumerates_or_registers_collapsed_descendants() {
    let dir = tempfile::tempdir().unwrap();
    for ix in 0..100 {
        std::fs::create_dir_all(dir.path().join(format!("dependencies/{ix}/deep"))).unwrap();
    }
    std::fs::create_dir_all(dir.path().join("src/nested")).unwrap();
    let service = WorkspaceService::new(dir.path()).unwrap();
    let shared: Shared = Arc::new((Mutex::new(State::default()), Condvar::new()));
    let mut native = notify::recommended_watcher(|_| {}).unwrap();
    let mut watched = BTreeSet::new();
    let desired = BTreeSet::from([PathBuf::new(), "src".into()]);
    let added = register_scope(
        &service,
        &mut native,
        &mut watched,
        &desired,
        &shared,
        false,
    )
    .unwrap();
    assert_eq!(
        watched, desired,
        "not the hundreds of collapsed dependency directories"
    );
    assert_eq!(added, desired);
    let added = register_scope(
        &service,
        &mut native,
        &mut watched,
        &BTreeSet::from([PathBuf::new()]),
        &shared,
        false,
    )
    .unwrap();
    assert!(added.is_empty());
    assert_eq!(watched, BTreeSet::from([PathBuf::new()]));
}

#[cfg(unix)]
#[test]
fn contained_alias_interest_registers_its_real_target_once() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("real/nested")).unwrap();
    std::os::unix::fs::symlink("real", dir.path().join("alias")).unwrap();
    let service = WorkspaceService::new(dir.path()).unwrap();
    let shared: Shared = Arc::new((Mutex::new(State::default()), Condvar::new()));
    let mut native = notify::recommended_watcher(|_| {}).unwrap();
    let mut watched = BTreeSet::new();
    register_scope(
        &service,
        &mut native,
        &mut watched,
        &BTreeSet::from([PathBuf::new(), "alias".into(), "real".into()]),
        &shared,
        false,
    )
    .unwrap();
    assert_eq!(watched, BTreeSet::from([PathBuf::new(), "real".into()]));
}

#[test]
fn ordinary_file_replacement_does_not_invalidate_unrelated_expanded_branches() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src/deep")).unwrap();
    std::fs::create_dir_all(dir.path().join("unrelated")).unwrap();
    let file = dir.path().join("src/deep/old.txt");
    std::fs::write(&file, "old").unwrap();
    let mut watch = StructureWatch::new(WorkspaceService::new(dir.path()).unwrap()).unwrap();
    watch.set_directories(vec!["src".into(), "src/deep".into(), "unrelated".into()]);
    wait(&mut watch, |changes| changes.is_full());
    // Drain the optional scope-registration barrier before the operation.
    let until = Instant::now() + Duration::from_millis(150);
    while Instant::now() < until {
        watch.take_changes();
        thread::yield_now();
    }
    std::fs::rename(file, dir.path().join("src/deep/renamed.txt")).unwrap();
    let changes = wait(&mut watch, |changes| {
        changes
            .directories()
            .any(|path| path == Path::new("src/deep"))
    });
    assert!(
        !changes.is_full(),
        "a file rename must not refresh the entire cached tree"
    );
    assert!(
        !changes
            .directories()
            .any(|path| path == Path::new("unrelated"))
    );
}

#[test]
fn publication_wake_is_coalesced_and_registration_cannot_lose_ready_mail() {
    let shared: Shared = Arc::new((Mutex::new(State::default()), Condvar::new()));
    let dir = tempfile::tempdir().unwrap();
    let mut watch = StructureWatch {
        shared: shared.clone(),
        root: Arc::new(RootWatch {
            service: WorkspaceService::new(dir.path()).unwrap(),
            shared: Arc::default(),
        }),
    };
    let calls = Arc::new(AtomicUsize::new(0));
    publish(&shared, BTreeSet::new(), true, None);
    let count = calls.clone();
    watch.set_wake(Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    }));
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "publish before registration is not lost"
    );
    for _ in 0..100 {
        publish(&shared, BTreeSet::from(["src".into()]), false, None);
    }
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "one wake for one pending mailbox"
    );
    assert!(watch.take_changes().unwrap().is_full());
    publish(&shared, BTreeSet::from(["src".into()]), false, None);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    drop(watch);
    publish(&shared, BTreeSet::new(), true, None);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "Drop revokes later publication"
    );
}
