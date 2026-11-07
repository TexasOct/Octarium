use std::time::{Duration, Instant};

use octarium_client::startup::{LocalStartup, LocalStartupRecovery};
use octarium_host::{AppServices, StartupConfig};
use octarium_store::persistence::*;
use octarium_ui_app::ports::{StartupPort, StartupRecovery};

#[test]
fn no_repair_and_repaired_pair_keep_original_writer_admission_and_retirement() {
    for repair in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("metadata.json");
        let store = UiMetadataStore::new(path.clone());
        store.save(&UiStateV3::default()).unwrap();
        let blocked = paths_for_metadata_store(&store).generations_dir();
        std::fs::write(&blocked, "not a directory").unwrap();
        let services = AppServices::from_config(
            StartupConfig {
                metadata_path: path.clone(),
                session_root_override: None,
            },
            octarium_host::RuntimeDependencies::from_registration(
                octarium_pi::test_support::registration(),
            )
            .unwrap(),
        );
        let recovery = LocalStartupRecovery::from_services(&services);
        let mut resources = LocalStartup(services).resolve(67);
        assert!(resources.owner.is_none());
        let first = resources
            .writer
            .legacy
            .as_mut()
            .expect("local fixture writer")
            .0
            .schedule(UiStateV3::default())
            .unwrap();
        resources
            .writer
            .legacy
            .as_ref()
            .expect("local fixture writer")
            .0
            .flush(Duration::from_secs(2))
            .unwrap();
        if repair {
            std::fs::remove_file(&blocked).unwrap();
            let store = UiMetadataStore::new(path.clone());
            octarium_host::activate_for_desktop(&store, &DraftStore::for_metadata_path(&path))
                .unwrap();
        }
        let mut resources = recovery.resolve_repaired(resources);
        assert_eq!(resources.request_id, 67);
        assert_eq!(resources.owner.is_some(), repair);
        assert_eq!(resources.writer.activated.is_some(), repair);
        let next = resources
            .writer
            .legacy
            .as_mut()
            .expect("local fixture writer")
            .0
            .schedule(UiStateV3::default())
            .unwrap();
        assert_eq!(next, first + 1); // Original coordinator sequence, not a new worker.
        let (mut legacy, mut activated) = resources
            .writer
            .begin_finalization(Instant::now() + Duration::from_secs(2));
        let limit = Instant::now() + Duration::from_secs(3);
        let legacy = legacy.as_mut().expect("local fixture finalizer");
        loop {
            let outcome = legacy.poll();
            if let Some(writer) = &mut activated {
                writer.poll();
            }
            if legacy.retirement_complete()
                && activated
                    .as_ref()
                    .is_none_or(|writer| writer.retirement_complete())
            {
                assert!(
                    matches!(outcome, Some(PersistenceFinalizeOutcome::Persisted { revision }) if revision == next)
                );
                break;
            }
            assert!(Instant::now() < limit);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            UiMetadataStore::new(path).load().unwrap(),
            UiStateV3::default()
        );
    }
}

#[test]
fn retained_activated_writer_cannot_gain_different_repaired_store_layout_authority() {
    use octarium_ui_app::client::{
        ClientPreferencesWriter, WorkspaceCapture, WorkspaceCaptureWriter, WorkspaceLayoutCapture,
    };
    let original = tempfile::tempdir().unwrap();
    let repaired = tempfile::tempdir().unwrap();
    let a = AppServices::from_config(
        StartupConfig {
            metadata_path: original.path().join("metadata.json"),
            session_root_override: None,
        },
        octarium_host::RuntimeDependencies::from_registration(
            octarium_pi::test_support::registration(),
        )
        .unwrap(),
    );
    let recovery = LocalStartupRecovery::from_services(&a);
    let original_paths = paths_for_metadata_store(&a.metadata_store);
    let mut resources = LocalStartup(a).resolve(69);
    let first = resources.writer.schedule_fonts(Default::default()).unwrap();
    // Two genuine activated pairs exercise the retained-writer/path mismatch
    // without changing an identity or exposing a test-only authority setter.
    let b = AppServices::from_config(
        StartupConfig {
            metadata_path: repaired.path().join("metadata.json"),
            session_root_override: None,
        },
        octarium_host::RuntimeDependencies::from_registration(
            octarium_pi::test_support::registration(),
        )
        .unwrap(),
    );
    let repaired_pair =
        octarium_host::activate_for_desktop(&b.metadata_store, &b.draft_store).unwrap();
    let repaired_paths = paths_for_metadata_store(&b.metadata_store);
    // Publish the actual independently validated pair as an external repair at
    // the ORIGINAL resolver root. Retain the original generation directory.
    let target = original_paths.generation_dir(&repaired_pair.generation);
    std::fs::create_dir_all(&target).unwrap();
    for entry in
        std::fs::read_dir(repaired_paths.generation_dir(&repaired_pair.generation)).unwrap()
    {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_file() {
            std::fs::copy(entry.path(), target.join(entry.file_name())).unwrap();
        }
    }
    std::fs::copy(
        repaired_paths.activation_path(),
        original_paths.activation_path(),
    )
    .unwrap();
    drop(b);
    drop(resources.owner.take());
    let mut resources = recovery.resolve_repaired(resources);
    assert!(resources.owner.is_some());
    let next = resources.writer.schedule_fonts(Default::default()).unwrap();
    assert_eq!(next, first + 1);
    let snapshot = octarium_store::workspaces::dock::empty_dock_state();
    let error = resources
        .writer
        .schedule_workspace_capture(WorkspaceCapture {
            layout: WorkspaceLayoutCapture {
                workspace: octarium_domain::workspace::WorkspaceId::parse("unregistered").unwrap(),
                dock: octarium_client::dock_to_gpui(&snapshot),
                expanded_paths: vec![],
                session_width: 280.0,
                session_visible: true,
                files_width: 320.0,
                files_visible: false,
            },
            sessions: vec![],
        })
        .unwrap_err();
    assert_eq!(error, "activated workspace layout owner is unavailable");
    assert_eq!(
        resources
            .writer
            .activated
            .as_ref()
            .unwrap()
            .flush(Duration::from_secs(2))
            .unwrap(),
        next
    );
}

#[test]
fn existing_owner_recovery_returns_same_activated_writer_sequence() {
    use octarium_ui_app::client::ClientPreferencesWriter;
    let dir = tempfile::tempdir().unwrap();
    let services = AppServices::from_config(
        StartupConfig {
            metadata_path: dir.path().join("metadata.json"),
            session_root_override: None,
        },
        octarium_host::RuntimeDependencies::from_registration(
            octarium_pi::test_support::registration(),
        )
        .unwrap(),
    );
    let recovery = LocalStartupRecovery::from_services(&services);
    let mut resources = LocalStartup(services).resolve(68);
    let first = resources.writer.schedule_fonts(Default::default()).unwrap();
    let mut resources = recovery.resolve_repaired(resources);
    assert!(resources.owner.is_some());
    assert_eq!(resources.request_id, 68);
    let next = resources.writer.schedule_fonts(Default::default()).unwrap();
    assert_eq!(next, first + 1);
    assert_eq!(
        resources
            .writer
            .activated
            .as_ref()
            .unwrap()
            .flush(Duration::from_secs(2))
            .unwrap(),
        next
    );
}
