use octarium_domain::settings::file_tree::{
    FileTreePreferences, FileTreeSortDirection as Direction, FileTreeSortField as Field,
};

use super::*;

fn choice() -> FileTreePreferences {
    FileTreePreferences {
        field: Field::Type,
        direction: Direction::Descending,
        show_hidden: false,
    }
}

#[test]
fn file_tree_choices_wait_for_hydration_and_share_the_existing_preference_writer() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir.path().join("client-state-v4.json"));
    store.apply_file_tree(choice()).unwrap();
    let original = store.clone();
    let (entered, blocked) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    let worker = Preferences::start(move || {
        entered.send(()).unwrap();
        gate.recv().unwrap();
        Ok(original)
    })
    .unwrap();
    let local = worker.local_state();
    blocked.recv_timeout(Duration::from_secs(1)).unwrap();
    assert_eq!(local.file_tree(), None);
    assert!(
        local
            .save_file_tree(FileTreePreferences::default())
            .is_err()
    );
    assert_eq!(store.load_file_tree().unwrap(), choice());
    release.send(()).unwrap();
    let mut selection = Selection::default();
    selection.apply(next(&worker), Some(&worker));
    assert_eq!(local.file_tree(), Some(choice()));
    let expected = FileTreePreferences {
        field: Field::Modified,
        ..choice()
    };
    local.save_file_tree(expected).unwrap();
    assert_eq!(
        local.file_tree(),
        Some(expected),
        "admitted choice need not await writer"
    );
    selection.select(AppearancePreference::Light, Some(&worker));
    selection.apply(next(&worker), Some(&worker));
    let document = store.load_document().unwrap();
    assert_eq!(document.file_tree, expected);
    assert_eq!(document.appearance, AppearancePreference::Light);
    assert!(local.error().is_none());
    drop(worker);
    let reopened = Preferences::start(move || Ok(store)).unwrap();
    assert!(matches!(next(&reopened), Update::Loaded(_)));
    assert_eq!(reopened.local_state().file_tree(), Some(expected));
}

#[test]
fn backend_identity_failure_reaches_nonconsuming_file_tree_hydration() {
    let dir = tempfile::tempdir().unwrap();
    let available = Arc::new(AtomicBool::new(true));
    let current = available.clone();
    let store = ClientPreferenceStore::remote(
        dir.path().join("client-state-v4.json"),
        BackendId::parse("settings-fixture").unwrap(),
        None,
        move || {
            if current.load(Ordering::Acquire) {
                Ok(RegistrySnapshot::default())
            } else {
                Err("captured backend unavailable".into())
            }
        },
    )
    .unwrap();
    available.store(false, Ordering::Release);
    let worker = Preferences::start(move || Ok(store)).unwrap();
    let local = worker.local_state();
    assert!(matches!(next(&worker), Update::Error(_)));
    assert!(
        local
            .error()
            .unwrap()
            .contains("captured backend unavailable")
    );
    assert!(local.file_tree().is_none());
    assert!(local.document().is_none());
    assert!(local.save_file_tree(choice()).is_err());
}

#[test]
fn full_or_disconnected_file_tree_queue_never_changes_the_effective_choice() {
    let (commands, receiver) = mpsc::sync_channel(8);
    let local = LocalStateHandle {
        commands,
        state: Arc::new(Mutex::new(LocalState::default())),
    };
    assert!(local.save_file_tree(choice()).is_err());
    assert!(receiver.try_recv().is_err());
    local.state.lock().unwrap().file_tree = Some(FileTreePreferences::default());
    for _ in 0..8 {
        local.save_file_tree(choice()).unwrap();
    }
    assert!(
        local
            .save_file_tree(FileTreePreferences::default())
            .is_err()
    );
    assert_eq!(local.file_tree(), Some(choice()));
    for _ in 0..8 {
        assert!(
            matches!(receiver.try_recv().unwrap(), Command::SaveFileTree(value) if value == choice())
        );
    }
    drop(receiver);
    assert!(
        local
            .save_file_tree(FileTreePreferences::default())
            .is_err()
    );
    assert_eq!(local.file_tree(), Some(choice()));
}

#[test]
fn refused_file_tree_write_retains_choice_and_original_bytes_and_reports_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client-state-v4.json");
    let store = store(&path);
    let worker = Preferences::start(move || Ok(store)).unwrap();
    assert!(matches!(next(&worker), Update::Loaded(_)));
    let local = worker.local_state();
    std::fs::write(&path, b"corrupt input").unwrap();
    local.save_file_tree(choice()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while local.error().is_none() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(4));
    }
    assert_eq!(local.file_tree(), Some(choice()));
    assert_eq!(std::fs::read(&path).unwrap(), b"corrupt input");
    assert!(
        worker.take().is_none(),
        "Files failure is not a settings-category success or failure"
    );
}
