use std::time::{Duration, Instant};

use octarium_client::{persistence::LocalClientWriter, startup::LocalStartup};
use octarium_host::{AppServices, StartupConfig};
use octarium_store::persistence::{PersistenceCoordinator, UiMetadataStore, UiStateV3};
use octarium_ui_app::{
    persistence::{CloseFlushOutcome, CloseWriter, WriterFinalization, WriterOutcome},
    ports::StartupPort,
};

#[gpui_kit::test]
fn actual_paired_writers_retire_through_app(cx: &mut gpui_kit::TestAppContext) {
    use octarium_ui_app::{client::ClientPreferencesWriter, persistence::PairedCloseWriters};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("metadata.json");
    let mut resources = LocalStartup(AppServices::from_config(
        StartupConfig {
            metadata_path: path.clone(),
            session_root_override: None,
        },
        octarium_host::RuntimeDependencies::from_registration(
            octarium_pi::test_support::registration(),
        )
        .unwrap(),
    ))
    .resolve(1);
    assert!(resources.writer.activated.is_some());
    let metadata_store = UiMetadataStore::new(path.clone());
    let drafts = octarium_store::persistence::DraftStore::for_metadata_path(&path);
    let adopted = octarium_host::read_adopted_split(&metadata_store, &drafts).unwrap();
    let client_store = octarium_store::persistence::ClientPreferenceStore::new(
        octarium_store::persistence::paths_for_metadata_store(&metadata_store),
        adopted.generation.clone(),
    );
    let mut preferences = client_store.load().unwrap();
    preferences.locale_override = Some("zh-CN".into());
    resources
        .writer
        .schedule_preferences(octarium_ui_app::client::Preferences {
            appearance: preferences.appearance,
            theme_preset: preferences.theme_preset,
            locale_override: preferences.locale_override.clone(),
        })
        .unwrap();
    let fonts = octarium_domain::settings::fonts::FontPreferences::default();
    resources.writer.schedule_fonts(fonts.clone()).unwrap();
    resources
        .writer
        .schedule_syntax_theme(octarium_domain::settings::syntax::SyntaxThemePatch::Light(
            Some("InspiredGitHub".into()),
        ))
        .unwrap();
    resources
        .writer
        .schedule_navigation(octarium_ui_app::client::Navigation {
            project_order: vec![],
            workspace_order: vec![],
            active_workspace: None,
        })
        .unwrap();
    let revision = resources
        .writer
        .legacy
        .as_mut()
        .expect("local fixture writer")
        .0
        .schedule(UiStateV3::default())
        .unwrap();
    let result = resources.writer.retire_until(
        cx.background_executor.clone(),
        Instant::now() + Duration::from_secs(2),
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    let outcome = loop {
        cx.background_executor
            .advance_clock(Duration::from_millis(2));
        cx.run_until_parked();
        if let Ok(outcome) = result.try_recv() {
            break outcome;
        }
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    };
    assert_eq!(outcome, CloseFlushOutcome::Persisted { revision });
    assert!(path.exists());
    assert_eq!(client_store.load().unwrap(), preferences);
    let published = octarium_host::read_adopted_split(&metadata_store, &drafts).unwrap();
    assert_eq!(published.generation, adopted.generation);
    assert_eq!(published.backend_id, adopted.backend_id);
    assert_eq!(metadata_store.load().unwrap(), UiStateV3::default());
    let backend = resources.owner.as_ref().unwrap().0.backend_id();
    let navigation = published
        .published
        .client_state
        .backends
        .iter()
        .find(|state| &state.backend_id == backend)
        .unwrap();
    assert!(navigation.project_order.is_empty());
    assert!(navigation.workspace_order.is_empty());
    assert!(published.published.client_state.active_workspace.is_none());
    assert_eq!(client_store.load_fonts().unwrap(), fonts);
    assert_eq!(
        client_store.load_syntax_themes().unwrap().light.as_deref(),
        Some("InspiredGitHub")
    );
    assert!(result.try_recv().is_err());
    assert!(matches!(
        result.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    ));
}

#[test]
fn real_store_failure_and_expired_deadline_remain_terminal_until_physical_join() {
    for expired in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, "not a directory").unwrap();
        let mut writer =
            PersistenceCoordinator::new(UiMetadataStore::new(blocked.join("metadata.json")));
        writer.schedule(UiStateV3::default()).unwrap();
        let deadline = if expired {
            Instant::now() - Duration::from_millis(1)
        } else {
            Instant::now() + Duration::from_secs(2)
        };
        let mut finalizer = LocalClientWriter(writer).begin_finalization(deadline);
        let limit = Instant::now() + Duration::from_secs(3);
        let mut terminal = None;
        while !finalizer.retirement_complete() {
            if let Some(outcome) = finalizer.poll() {
                if let Some(previous) = &terminal {
                    assert_eq!(previous, &outcome);
                }
                terminal = Some(outcome);
            }
            assert!(Instant::now() < limit);
            std::thread::sleep(Duration::from_millis(2));
        }
        let outcome = finalizer.poll().unwrap();
        if expired {
            assert_eq!(outcome, WriterOutcome::TimedOut);
        } else {
            assert!(matches!(outcome, WriterOutcome::Failed { .. }));
        }
        assert_eq!(finalizer.poll(), Some(outcome));
    }
}

#[gpui_kit::test]
fn paired_capability_preserves_supplied_expired_deadline(cx: &mut gpui_kit::TestAppContext) {
    use octarium_ui_app::persistence::PairedCloseWriters;
    let dir = tempfile::tempdir().unwrap();
    let resources = LocalStartup(AppServices::from_config(
        StartupConfig {
            metadata_path: dir.path().join("metadata.json"),
            session_root_override: None,
        },
        octarium_host::RuntimeDependencies::from_registration(
            octarium_pi::test_support::registration(),
        )
        .unwrap(),
    ))
    .resolve(2);
    assert!(resources.writer.activated.is_some());
    let result = resources.writer.retire_until(
        cx.background_executor.clone(),
        Instant::now() - Duration::from_millis(1),
    );
    let limit = Instant::now() + Duration::from_secs(3);
    let outcome = loop {
        cx.background_executor
            .advance_clock(Duration::from_millis(2));
        cx.run_until_parked();
        if let Ok(outcome) = result.try_recv() {
            break outcome;
        }
        assert!(Instant::now() < limit);
        std::thread::yield_now();
    };
    assert_eq!(outcome, CloseFlushOutcome::Failed { failure_reason: octarium_ui_app::client::CloseFailureReason::DeadlineExceeded, reason: "timed out after 2 seconds waiting for client preference shutdown; timed out after 2 seconds waiting for GUI metadata shutdown".into() });
    assert!(matches!(
        result.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    ));
}

#[gpui_kit::test]
fn app_delivery_reports_actual_store_failure_and_expiry(cx: &mut gpui_kit::TestAppContext) {
    for expired in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, "not a directory").unwrap();
        let mut writer =
            PersistenceCoordinator::new(UiMetadataStore::new(blocked.join("metadata.json")));
        writer.schedule(UiStateV3::default()).unwrap();
        let deadline = if expired {
            Instant::now() - Duration::from_millis(1)
        } else {
            Instant::now() + Duration::from_secs(2)
        };
        let result = octarium_ui_app::persistence::retire_close_writers(
            cx.background_executor.clone(),
            None::<octarium_client::persistence::LocalPreferenceWriter>,
            LocalClientWriter(writer),
            deadline,
        );
        let limit = Instant::now() + Duration::from_secs(3);
        let outcome = loop {
            cx.background_executor
                .advance_clock(Duration::from_millis(2));
            cx.run_until_parked();
            if let Ok(outcome) = result.try_recv() {
                break outcome;
            }
            assert!(Instant::now() < limit);
            std::thread::yield_now();
        };
        let CloseFlushOutcome::Failed {
            reason,
            failure_reason,
        } = outcome
        else {
            panic!("failed native writer reported success");
        };
        assert_eq!(
            failure_reason,
            if expired {
                octarium_ui_app::client::CloseFailureReason::DeadlineExceeded
            } else {
                octarium_ui_app::client::CloseFailureReason::FinalizationFailed
            }
        );
        if expired {
            assert_eq!(
                reason,
                "timed out after 2 seconds waiting for GUI metadata shutdown"
            );
        } else {
            assert!(!reason.is_empty());
            assert!(!reason.contains("timed out"));
        }
        assert!(result.try_recv().is_err());
    }
}

#[gpui_kit::test]
fn native_classified_admission_and_retirement_keep_actual_deadline_reason(
    cx: &mut gpui_kit::TestAppContext,
) {
    use octarium_ui_app::client::{CloseFailureReason, ClosePhase, NativeWindowResources};
    let directory = tempfile::tempdir().unwrap();
    let resources = LocalStartup(AppServices::from_config(
        StartupConfig {
            metadata_path: directory.path().join("metadata.json"),
            session_root_override: None,
        },
        octarium_host::RuntimeDependencies::from_registration(
            octarium_pi::test_support::registration(),
        )
        .unwrap(),
    ))
    .resolve(3);
    let mut native = octarium_client::startup::NativeStartupResources::new(resources);
    let deadline = Instant::now() - Duration::from_millis(1);
    native.hold_close_admission_classified(deadline).unwrap();
    let failure = native
        .hold_close_admission_classified(deadline)
        .unwrap_err();
    assert_eq!(failure.phase(), ClosePhase::Admission);
    assert_eq!(failure.reason(), CloseFailureReason::Busy);
    assert_eq!(
        failure.into_detail(),
        "workspace shutdown admission is already held"
    );
    let result = native.retire_window_classified(cx.background_executor.clone(), deadline);
    let limit = Instant::now() + Duration::from_secs(3);
    let failure = loop {
        cx.background_executor
            .advance_clock(Duration::from_millis(2));
        cx.run_until_parked();
        if let Ok(result) = result.try_recv() {
            break result.unwrap_err();
        }
        assert!(Instant::now() < limit);
        std::thread::yield_now();
    };
    assert_eq!(failure.phase(), ClosePhase::Retirement);
    assert_eq!(failure.reason(), CloseFailureReason::DeadlineExceeded);
    assert_eq!(failure.into_detail(), "native close deadline exceeded");
    assert!(matches!(
        result.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    ));
}

#[gpui_kit::test]
fn native_classified_retirement_success_delivers_once_after_both_writer_receipts(
    cx: &mut gpui_kit::TestAppContext,
) {
    use octarium_ui_app::client::{ClientPreferencesWriter, NativeWindowResources};
    let directory = tempfile::tempdir().unwrap();
    let metadata = directory.path().join("metadata.json");
    let mut resources = LocalStartup(AppServices::from_config(
        StartupConfig {
            metadata_path: metadata.clone(),
            session_root_override: None,
        },
        octarium_host::RuntimeDependencies::from_registration(
            octarium_pi::test_support::registration(),
        )
        .unwrap(),
    ))
    .resolve(4);
    let revision = resources
        .writer
        .schedule_preferences(octarium_ui_app::client::Preferences {
            appearance: Default::default(),
            theme_preset: Default::default(),
            locale_override: Some("zh-CN".into()),
        })
        .unwrap();
    let mut native = octarium_client::startup::NativeStartupResources::new(resources);
    let deadline = Instant::now() + Duration::from_secs(2);
    native.hold_close_admission_classified(deadline).unwrap();
    let result = native.retire_window_classified(cx.background_executor.clone(), deadline);
    let limit = Instant::now() + Duration::from_secs(3);
    loop {
        cx.background_executor
            .advance_clock(Duration::from_millis(2));
        cx.run_until_parked();
        if let Ok(result) = result.try_recv() {
            result.unwrap();
            break;
        }
        assert!(Instant::now() < limit);
        std::thread::yield_now();
    }
    assert!(matches!(
        result.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    ));
    let store = octarium_store::persistence::UiMetadataStore::new(metadata);
    let drafts = octarium_store::persistence::DraftStore::for_metadata_path(store.path());
    let adopted = octarium_host::read_adopted_split(&store, &drafts).unwrap();
    let preferences = octarium_store::persistence::ClientPreferenceStore::new(
        octarium_store::persistence::paths_for_metadata_store(&store),
        adopted.generation,
    );
    assert_eq!(
        preferences.load().unwrap().locale_override,
        Some("zh-CN".into())
    );
    assert_eq!(revision, 1);
}
