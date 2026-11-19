use super::*;

#[test]
fn coordinator_coalesces_and_writes_only_on_its_worker() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("metadata.json");
    let mut coordinator = PersistenceCoordinator::with_debounce(
        UiMetadataStore::new(&path).with_save_delay(Duration::from_millis(150)),
        Duration::from_millis(40),
    );
    // Queue all revisions before the real worker can debounce or write them.
    let resume = coordinator.pause_worker();
    let mut state = state_for(directory.path());
    coordinator.schedule(state.clone()).unwrap();
    state.theme_preset = ThemePreset::Blue;
    coordinator.schedule(state.clone()).unwrap();
    state.theme_preset = ThemePreset::Rose;
    let latest = coordinator.schedule(state.clone()).unwrap();

    assert!(
        !path.exists(),
        "schedule must not write on the caller thread"
    );
    assert!(coordinator.try_recv().is_none());
    resume.send(()).unwrap();
    assert_eq!(
        coordinator.wait_for_event(Duration::from_secs(5)).unwrap(),
        PersistenceEvent::Persisted {
            revision: latest,
            path: path.clone(),
        }
    );
    assert!(coordinator.try_recv().is_none());
    assert_eq!(UiMetadataStore::new(path).load().unwrap(), state);
}

#[test]
fn failed_write_is_retained_for_a_later_retry() {
    let directory = tempdir().unwrap();
    let blocked = directory.path().join("blocked");
    fs::write(&blocked, "not a directory").unwrap();
    let path = blocked.join("metadata.json");
    let mut coordinator = PersistenceCoordinator::with_debounce(
        UiMetadataStore::new(&path),
        Duration::from_millis(20),
    );
    let state = state_for(directory.path());
    let first = coordinator.schedule(state.clone()).unwrap();
    assert!(matches!(
        coordinator.wait_for_event(Duration::from_secs(5)).unwrap(),
        PersistenceEvent::Failed { revision, .. } if revision == first
    ));

    fs::remove_file(&blocked).unwrap();
    fs::create_dir(&blocked).unwrap();
    let second = coordinator.schedule(state.clone()).unwrap();
    assert_eq!(coordinator.flush(Duration::from_secs(2)).unwrap(), second);
    assert_eq!(UiMetadataStore::new(path).load().unwrap(), state);
}

#[test]
fn final_flush_bypasses_the_debounce() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("metadata.json");
    let mut coordinator =
        PersistenceCoordinator::with_debounce(UiMetadataStore::new(&path), Duration::from_secs(30));
    let revision = coordinator.schedule(state_for(directory.path())).unwrap();
    assert_eq!(coordinator.flush(Duration::from_secs(2)).unwrap(), revision);
    assert!(path.exists());
}

#[test]
fn drop_flushes_pending_state_before_the_debounce() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("metadata.json");
    let state = state_for(directory.path());
    {
        let mut coordinator = PersistenceCoordinator::with_debounce(
            UiMetadataStore::new(&path),
            Duration::from_secs(30),
        );
        coordinator.schedule(state.clone()).unwrap();
    }

    assert_eq!(UiMetadataStore::new(path).load().unwrap(), state);
}

#[test]
fn shutdown_reports_a_final_write_error_without_waiting_for_debounce() {
    let directory = tempdir().unwrap();
    let blocked = directory.path().join("blocked");
    fs::write(&blocked, "not a directory").unwrap();
    let mut coordinator = PersistenceCoordinator::with_debounce(
        UiMetadataStore::new(blocked.join("metadata.json")),
        Duration::from_secs(30),
    );
    let revision = coordinator.schedule(state_for(directory.path())).unwrap();
    let started = Instant::now();

    let error = coordinator.shutdown(Duration::from_secs(2)).unwrap_err();

    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(!error.is_empty());
    assert!(matches!(
        coordinator.try_recv(),
        Some(PersistenceEvent::Failed {
            revision: failed_revision,
            ..
        }) if failed_revision == revision
    ));
}

#[test]
fn timed_out_shutdown_can_be_awaited_again_without_detaching_the_worker() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("metadata.json");
    let state = state_for(directory.path());
    let store = UiMetadataStore::new(&path).with_save_delay(Duration::from_millis(75));
    let mut coordinator = PersistenceCoordinator::with_debounce(store, Duration::from_secs(30));
    let revision = coordinator.schedule(state.clone()).unwrap();

    assert_eq!(
        coordinator.shutdown(Duration::from_millis(5)),
        Err("timed out waiting for GUI metadata shutdown".to_owned())
    );
    assert_eq!(coordinator.shutdown(Duration::from_secs(2)), Ok(revision));
    assert_eq!(UiMetadataStore::new(path).load().unwrap(), state);
}

#[test]
fn consuming_finalize_persists_a_write_near_the_deadline() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("metadata.json");
    let state = state_for(directory.path());
    let store = UiMetadataStore::new(&path).with_save_delay(Duration::from_millis(40));
    let mut coordinator = PersistenceCoordinator::with_debounce(store, Duration::from_secs(30));
    let revision = coordinator.schedule(state.clone()).unwrap();
    let started = Instant::now();

    assert_eq!(
        coordinator.finalize(Duration::from_millis(100)),
        PersistenceFinalizeOutcome::Persisted { revision }
    );
    assert!(started.elapsed() < Duration::from_millis(100));
    assert_eq!(UiMetadataStore::new(path).load().unwrap(), state);
}

#[test]
fn consuming_finalize_returns_a_permanent_write_failure() {
    let directory = tempdir().unwrap();
    let blocked = directory.path().join("blocked");
    fs::write(&blocked, "not a directory").unwrap();
    let mut coordinator = PersistenceCoordinator::with_debounce(
        UiMetadataStore::new(blocked.join("metadata.json")),
        Duration::from_secs(30),
    );
    coordinator.schedule(state_for(directory.path())).unwrap();

    let outcome = coordinator.finalize(Duration::from_secs(1));

    assert!(matches!(
        outcome,
        PersistenceFinalizeOutcome::Failed { error }
            if error.contains("GUI metadata")
    ));
}

#[test]
fn consuming_finalize_times_out_once_without_a_drop_retry() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("metadata.json");
    let state = state_for(directory.path());
    let store = UiMetadataStore::new(&path).with_save_delay(Duration::from_millis(150));
    let mut coordinator = PersistenceCoordinator::with_debounce(store, Duration::from_secs(30));
    coordinator.schedule(state).unwrap();
    let started = Instant::now();

    assert_eq!(
        coordinator.finalize(Duration::from_millis(10)),
        PersistenceFinalizeOutcome::TimedOut
    );
    assert!(
        started.elapsed() < Duration::from_millis(100),
        "finalize must use one deadline instead of waiting again in Drop"
    );
}
