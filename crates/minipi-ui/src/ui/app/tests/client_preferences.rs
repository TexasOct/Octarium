//! Live client-preference persistence: appearance, theme preset and locale are
//! written to the activated `client-state-v4.json`, not the legacy v3 document.

use super::{
    AppView, AppearancePreference, TestAppContext, ThemePreset, UiStateV3, init_themed_app,
};
use crate::domain::settings::locale::LocalePreference;
use crate::persistence::{
    ClientPreferenceStore, ClientStateV4, DraftStore, MigrationOutcome, MigrationRequest,
    UiMetadataStore, migrate, paths_for_metadata_store,
};
use gpui_kit::test::TestWindowExt as _;
use minipi_api::BackendId;
use std::time::{Duration, Instant};

#[gpui_kit::test]
fn dock_last_session_close_stays_empty_after_split_startup(cx: &mut TestAppContext) {
    use super::{
        CloseFlush, CloseFlushOutcome, register_test_service, register_window_close_handler,
        resolve_startup_metadata, startup_fixture,
    };
    use crate::domain::workspace::{WorkspacePanelPayload, WorkspaceTabKey};
    use crate::ui::test_support::pi::session_summary;
    use crate::workspaces::dock::{
        PanelSnapshot, PanelSnapshotInfo, WorkspaceSnapshot, encode_panel_snapshot,
    };

    for native_close in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let service = crate::files::WorkspaceService::new(directory.path()).unwrap();
        let (view, store, cx) = startup_fixture(cx, directory.path().join("ui-state.json"));
        let fixture_window = cx.update(|window, _| window.window_handle());
        let summaries: Vec<_> = ["closed-a", "history-b"]
            .into_iter()
            .map(|id| {
                let mut summary = session_summary(id);
                summary.workspace_root = service.root().to_path_buf();
                let path = directory.path().join(format!("{id}.jsonl"));
                std::fs::write(
                    &path,
                    format!(
                        "{{\"type\":\"session\",\"version\":3,\"id\":\"{id}\",\"cwd\":\"{}\"}}\n",
                        service.root().display()
                    ),
                )
                .unwrap();
                summary.session_file = Some(path);
                summary
            })
            .collect();
        let id = summaries[0].id.clone();
        let neighbor = summaries[1].id.clone();
        let mut metadata = UiStateV3::default();
        register_test_service(&mut metadata, &service);
        let workspace = metadata.active_workspace.clone().unwrap();
        for summary in &summaries {
            metadata
                .assign_session(&workspace, summary.id.clone())
                .unwrap();
        }
        let mut snapshot = WorkspaceSnapshot::empty(&service).unwrap();
        snapshot.dock.center.children = vec![PanelSnapshot {
            panel_name: "TabPanel".into(),
            children: vec![encode_panel_snapshot(&WorkspacePanelPayload::Session(
                id.clone(),
            ))],
            info: PanelSnapshotInfo::Tabs { active_index: 0 },
        }];
        snapshot.dock.center.info = PanelSnapshotInfo::Stack {
            sizes: vec![600.],
            axis: 0,
        };
        snapshot.sessions.insert(
            id.clone(),
            crate::workspaces::dock::SessionWorkspaceState {
                history: Default::default(),
                name: Some("Saved session".into()),
                prompt_draft: "unsent draft".into(),
                model: None,
                thinking_level: None,
            },
        );
        metadata.update_snapshot(snapshot).unwrap();
        store.save(&metadata).unwrap();
        let generation = "gen-dock-close";
        let paths = paths_for_metadata_store(&store);
        migrate(MigrationRequest {
            metadata_store: &store,
            draft_store: &DraftStore::for_metadata_path(store.path()),
            paths: paths.clone(),
            generation: generation.into(),
            backend_id: BackendId::parse("local-dock-close").unwrap(),
        })
        .unwrap();
        let legacy_before = std::fs::read(store.path()).unwrap();
        let backend_before = std::fs::read(paths.backend_state_path(generation)).unwrap();
        let result = resolve_startup_metadata(1, &store, Some(directory.path().join("sessions")));
        view.update_in(cx, |view, window, cx| {
            view.saved.draft_store = DraftStore::for_metadata_path(store.path());
            view.session_ui.catalog.merge_discovered(summaries.clone());
            view.apply_startup_metadata(result, window, cx);
            view.select_session(id.clone(), window, cx);
            register_window_close_handler(cx.weak_entity(), window, cx);
        });
        cx.run_until_parked();
        super::close::backend_wait(&view, cx, |view, _| view.initial_workspace_ready());
        let close_id = view.read_with(cx, |view, _| {
            let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
            assert_eq!(controller.open_count(), 1);
            (
                "workspace-tab-close",
                controller.panel(&id).unwrap().entity_id(),
            )
        });
        view.read_with(cx, |view, cx| {
            assert_eq!(
                view.session_resource(&id).unwrap().read(cx).drafts().prompt,
                "unsent draft"
            );
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(close_id, cx);
        });
        cx.run_until_parked();
        super::close::backend_wait(&view, cx, |view, _| {
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .open_count()
                == 0
        });
        view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
        view.update_in(cx, |view, window, cx| {
            view.apply_background_event(
                super::BackgroundEvent::Sessions(
                    Some(workspace.clone()),
                    view.background.catalog_generation,
                    Ok(summaries.clone()),
                ),
                window,
                cx,
            );
        });
        view.read_with(cx, |view, cx| {
            assert_eq!(
                view.session_ui
                    .sessions
                    .as_ref()
                    .unwrap()
                    .borrow()
                    .open_count(),
                0,
                "closing the sole dock tab must not open a catalog neighbor"
            );
            assert!(view.session_ui.catalog.selected.is_none());
            assert!(
                !view
                    .workspace
                    .workspace_dock
                    .as_ref()
                    .unwrap()
                    .center_has_tabs(cx)
            );
            assert!(
                !view
                    .workspace
                    .workspace_dock
                    .as_ref()
                    .unwrap()
                    .is_registered(&WorkspaceTabKey::session(neighbor.clone()))
            );
            assert!(
                view.saved.metadata.snapshots[&workspace]
                    .sessions
                    .is_empty()
            );
            if !native_close {
                view.saved
                    .client_preferences
                    .as_ref()
                    .unwrap()
                    .flush(std::time::Duration::from_secs(2))
                    .unwrap();
            }
        });
        if native_close {
            assert!(!cx.simulate_close());
            cx.run_until_parked();
            wait_for_native_writer_retirement(&view, cx);
            view.read_with(cx, |view, _| {
                assert!(matches!(
                    view.shutdown.close_flush,
                    CloseFlush::Settled(CloseFlushOutcome::Persisted { .. })
                ));
            });
        }
        // Both the ordinary flush and native close must update startup's source.
        let reopened = resolve_startup_metadata(2, &store, None);
        assert!(reopened.load.diagnostic.is_none());
        assert!(
            reopened.restored_tabs.is_empty(),
            "startup must read the closed dock from the activated client document"
        );
        assert!(
            reopened.load.metadata.snapshots[&workspace]
                .sessions
                .is_empty()
        );
        assert_eq!(reopened.load.metadata.session_owner(&id), Some(&workspace));
        assert_eq!(
            reopened.load.metadata.session_owner(&neighbor),
            Some(&workspace)
        );
        assert_eq!(
            std::fs::read(paths.backend_state_path(generation)).unwrap(),
            backend_before
        );
        if !native_close {
            assert_eq!(std::fs::read(store.path()).unwrap(), legacy_before);
        }

        // All ordinary-flush assertions above run before disposal. Only now
        // use the genuine native close boundary to retire its real owners.
        let owner = view.read_with(cx, |view, _| view.saved.backend_owner.clone());
        if !native_close {
            assert!(!cx.simulate_close());
            wait_for_native_writer_retirement(&view, cx);
        }
        if let Some(owner) = owner {
            let mut owner = owner.lock().unwrap();
            assert!(matches!(
                owner.poll_shutdown().unwrap(),
                minipi_backend::app::OwnerShutdownPoll::Complete
            ));
            assert!(!owner.shutdown_workers_pending());
        }
        // The startup reload above acquired another genuine workspace worker.
        // Retire that owner too; dropping its facade is not a physical join.
        let deadline = view.read_with(cx, |view, _| view.shutdown.finalization_deadline.unwrap());
        if let Some(owner) = &reopened.backend_owner {
            let mut owner = owner.lock().unwrap();
            owner.begin_shutdown_until(deadline).unwrap();
            loop {
                match owner.poll_shutdown().unwrap() {
                    minipi_backend::app::OwnerShutdownPoll::Complete => break,
                    minipi_backend::app::OwnerShutdownPoll::Failed(error) => {
                        panic!("reopened fixture owner failed to join: {error}");
                    }
                    minipi_backend::app::OwnerShutdownPoll::Pending => {
                        assert!(
                            Instant::now() < deadline,
                            "reopened fixture owner exceeded the original close deadline"
                        );
                        std::thread::yield_now();
                    }
                }
            }
            assert!(!owner.shutdown_workers_pending());
        }
        drop(reopened);
        assert!(view.read_with(cx, |view, _| view.shutdown.window_remove_scheduled));
        cx.run_until_parked();
        assert!(!cx.cx.windows().contains(&fixture_window));
        // The native close task has removed the root/window. Release the
        // fixture's final strong view reference before its directory drops.
        let weak_view = view.downgrade();
        drop(view);
        cx.run_until_parked();
        assert!(weak_view.upgrade().is_none());
    }
}

fn wait_for_native_writer_retirement(
    view: &gpui_kit::Entity<AppView>,
    cx: &mut gpui_kit::VisualTestContext,
) {
    let deadline = view.read_with(cx, |view, _| view.shutdown.finalization_deadline.unwrap());
    loop {
        cx.run_until_parked();
        let complete = view.read_with(cx, |view, _| match &view.shutdown.close_flush {
            crate::ui::shell::close::CloseFlush::Settled(
                crate::ui::shell::close::CloseFlushOutcome::Persisted { .. },
            ) => true,
            crate::ui::shell::close::CloseFlush::Settled(
                crate::ui::shell::close::CloseFlushOutcome::Failed { reason },
            ) => panic!("fixture native writer disposal failed: {reason}"),
            _ => false,
        });
        if complete && view.read_with(cx, |view, _| view.shutdown.window_remove_scheduled) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "fixture native writer disposal exceeded its original deadline"
        );
        cx.background_executor
            .advance_clock(Duration::from_millis(2));
        std::thread::yield_now();
    }
}

/// Build the split generation beside `dir/ui-state.json` and return the metadata
/// store the window will write through plus the activated generation name.
fn activate_split(dir: &std::path::Path) -> (UiMetadataStore, String) {
    let metadata_path = dir.join("ui-state.json");
    let store = UiMetadataStore::new(&metadata_path);
    // Seed a valid legacy document so the rollback input is present and
    // contains a distinct appearance/locale to observe.
    let legacy = UiStateV3 {
        appearance: AppearancePreference::Dark,
        theme_preset: ThemePreset::Rose,
        locale_override: Some("zh-CN".into()),
        ..UiStateV3::default()
    };
    store.save(&legacy).unwrap();
    let paths = paths_for_metadata_store(&store);
    let drafts = DraftStore::for_metadata_path(&metadata_path);
    let generation = "gen-client-test".to_owned();
    let outcome = migrate(MigrationRequest {
        metadata_store: &store,
        draft_store: &drafts,
        paths,
        generation: generation.clone(),
        backend_id: BackendId::parse("local-client-test").unwrap(),
    })
    .unwrap();
    assert!(matches!(outcome, MigrationOutcome::Activated(_)));
    (store, generation)
}

/// Install a real client-preference coordinator into the window, pointing at the
/// activated generation, mirroring what `apply_startup_metadata` does in
/// production.
fn install_client_preferences(
    view: &gpui_kit::Entity<AppView>,
    cx: &mut gpui_kit::VisualTestContext,
    store: &UiMetadataStore,
    generation: &str,
) {
    let result = super::resolve_startup_metadata(1, store, None);
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = Some(1);
        view.saved.draft_store = DraftStore::for_metadata_path(store.path());
        view.apply_startup_metadata(result, window, cx);
        let owner = view.saved.backend_owner.as_ref().unwrap().lock().unwrap();
        assert_eq!(owner.generation(), generation);
        assert_eq!(
            owner.paths().client_state_path(generation),
            view.saved
                .client_preference_store
                .as_ref()
                .unwrap()
                .client_state_path()
        );
    });
}

/// A theme preset selection reaches the activated client document and survives a
/// reopen from the same generation directory.
#[gpui_kit::test]
fn selecting_theme_preset_persists_to_the_client_document(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let (store, generation) = activate_split(directory.path());
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    install_client_preferences(&view, cx, &store, &generation);
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        view.select_theme_preset(ThemePreset::Amber, window, cx);
        view.select_appearance(AppearancePreference::Light, window, cx);
    });
    cx.run_until_parked();

    // Flush the coalescing worker so the debounce cannot hide the write.
    view.update_in(cx, |view, _, _| {
        let coordinator = view.saved.client_preferences.as_mut().unwrap();
        coordinator
            .flush(std::time::Duration::from_secs(2))
            .unwrap();
    });

    // Reopen the store fresh: the new values are on disk in the client document.
    let reloaded = ClientPreferenceStore::new(paths_for_metadata_store(&store), generation.clone())
        .load()
        .unwrap();
    assert_eq!(reloaded.appearance, AppearancePreference::Light);
    assert_eq!(reloaded.theme_preset, ThemePreset::Amber);

    // The legacy document still holds its original appearance: the write went to
    // the client document only.
    let legacy = store.load().unwrap();
    assert_eq!(legacy.appearance, AppearancePreference::Dark);
    assert_eq!(legacy.theme_preset, ThemePreset::Rose);
}

/// A locale selection reaches the activated client document.
#[gpui_kit::test]
fn selecting_locale_persists_to_the_client_document(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let (store, generation) = activate_split(directory.path());
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    install_client_preferences(&view, cx, &store, &generation);
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        view.select_locale(
            LocalePreference::Explicit(crate::domain::settings::locale::SupportedLocale::EnUs),
            window,
            cx,
        );
    });
    cx.run_until_parked();
    view.update_in(cx, |view, _, _| {
        view.saved
            .client_preferences
            .as_mut()
            .unwrap()
            .flush(std::time::Duration::from_secs(2))
            .unwrap();
    });

    let reloaded = ClientPreferenceStore::new(paths_for_metadata_store(&store), generation.clone())
        .load()
        .unwrap();
    assert_eq!(reloaded.locale_override.as_deref(), Some("en-US"));
    // The legacy rollback document keeps its original locale.
    assert_eq!(
        store.load().unwrap().locale_override.as_deref(),
        Some("zh-CN")
    );
}

/// A corrupt client document does not partially hydrate: the client store
/// rejects it and leaves the bytes intact.
#[gpui_kit::test]
fn corrupt_client_document_does_not_partially_hydrate(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let (store, generation) = activate_split(directory.path());
    let paths = paths_for_metadata_store(&store);
    let client_path = paths.client_state_path(&generation);
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    install_client_preferences(&view, cx, &store, &generation);
    std::fs::write(&client_path, b"{ truncated").unwrap();
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        view.select_theme_preset(ThemePreset::Amber, window, cx);
        cx.notify();
    });
    cx.run_until_parked();

    let result = view.update_in(cx, |view, _, _| {
        view.saved
            .client_preferences
            .as_mut()
            .unwrap()
            .flush(std::time::Duration::from_secs(2))
    });
    assert!(
        result.is_err(),
        "an invalid client document must fail the flush"
    );
    // The invalid bytes are preserved, not overwritten with fabricated defaults.
    assert_eq!(std::fs::read(&client_path).unwrap(), b"{ truncated");
}

/// A valid client document round trips its non-preference fields unchanged after
/// a preference write.
#[gpui_kit::test]
fn preference_write_preserves_non_preference_client_fields(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let (store, generation) = activate_split(directory.path());
    let paths = paths_for_metadata_store(&store);
    let client_path = paths.client_state_path(&generation);
    let before: ClientStateV4 =
        serde_json::from_slice(&std::fs::read(&client_path).unwrap()).unwrap();

    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    install_client_preferences(&view, cx, &store, &generation);
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        view.select_theme_preset(ThemePreset::Blue, window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |view, _, _| {
        view.saved
            .client_preferences
            .as_mut()
            .unwrap()
            .flush(std::time::Duration::from_secs(2))
            .unwrap();
    });

    let after: ClientStateV4 =
        serde_json::from_slice(&std::fs::read(&client_path).unwrap()).unwrap();
    assert_eq!(after.theme_preset, ThemePreset::Blue);
    assert_eq!(after.version, before.version);
    assert_eq!(after.generation, before.generation);
    assert_eq!(after.backends, before.backends);
    assert_eq!(after.active_workspace, before.active_workspace);
}

#[gpui_kit::test]
fn pending_choices_survive_late_startup_without_an_available_workspace(cx: &mut TestAppContext) {
    use super::{register_test_service, resolve_startup_metadata, startup_fixture};
    use crate::domain::settings::locale::SupportedLocale;
    use crate::files::WorkspaceService;
    for unavailable in [false, true] {
        for before_read in [false, true] {
            let directory = tempfile::tempdir().unwrap();
            let (view, store, cx) = startup_fixture(cx, directory.path().join("ui-state.json"));
            let mut state = UiStateV3 {
                appearance: AppearancePreference::Dark,
                theme_preset: ThemePreset::Rose,
                locale_override: Some("zh-CN".into()),
                ..UiStateV3::default()
            };
            if unavailable {
                let root = directory.path().join("workspace");
                std::fs::create_dir(&root).unwrap();
                register_test_service(&mut state, &WorkspaceService::new(&root).unwrap());
                std::fs::remove_dir(&root).unwrap();
            }
            store.save(&state).unwrap();
            migrate(MigrationRequest {
                metadata_store: &store,
                draft_store: &DraftStore::for_metadata_path(store.path()),
                paths: paths_for_metadata_store(&store),
                generation: "gen-pending-test".into(),
                backend_id: BackendId::parse("local-pending-test").unwrap(),
            })
            .unwrap();
            let choose = |view: &mut AppView,
                          window: &mut gpui_kit::Window,
                          cx: &mut gpui_kit::Context<AppView>| {
                view.select_appearance(AppearancePreference::Light, window, cx);
                view.select_theme_preset(ThemePreset::Amber, window, cx);
                view.select_locale(
                    LocalePreference::Explicit(SupportedLocale::EnUs),
                    window,
                    cx,
                );
            };
            if before_read {
                view.update_in(cx, choose);
            }
            let result = resolve_startup_metadata(1, &store, None);
            if !before_read {
                view.update_in(cx, choose);
            }
            let paths = result.split_paths.clone().unwrap();
            let generation = result.split_generation.clone().unwrap();
            let backend_before = std::fs::read(paths.backend_state_path(&generation)).unwrap();
            let activation_before = std::fs::read(paths.activation_path()).unwrap();
            let legacy_before = std::fs::read(store.path()).unwrap();
            view.update_in(cx, |view, window, cx| {
                view.apply_startup_metadata(result, window, cx);
                assert!(view.saved.metadata_ready);
                assert_eq!(view.saved.metadata.appearance, AppearancePreference::Light);
                assert_eq!(view.saved.metadata.theme_preset, ThemePreset::Amber);
                assert_eq!(
                    view.saved.metadata.locale_override.as_deref(),
                    Some("en-US")
                );
                assert_eq!(view.saved.metadata.active_workspace, state.active_workspace);
                assert!(view.workspace.workspace_root.is_none());
                assert!(view.file_ui.files_surface.is_none());
                assert!(view.session_ui.sessions.is_none());
                view.saved
                    .client_preferences
                    .as_ref()
                    .unwrap()
                    .flush(std::time::Duration::from_secs(2))
                    .unwrap();
            });
            let loaded = ClientPreferenceStore::new(paths.clone(), generation.clone())
                .load()
                .unwrap();
            assert_eq!(loaded.appearance, AppearancePreference::Light);
            assert_eq!(loaded.theme_preset, ThemePreset::Amber);
            assert_eq!(loaded.locale_override.as_deref(), Some("en-US"));
            assert_eq!(
                std::fs::read(paths.backend_state_path(&generation)).unwrap(),
                backend_before
            );
            assert_eq!(
                std::fs::read(paths.activation_path()).unwrap(),
                activation_before
            );
            assert_eq!(std::fs::read(store.path()).unwrap(), legacy_before);
        }
    }
}

#[gpui_kit::test]
fn native_close_reschedules_the_current_client_preferences(cx: &mut TestAppContext) {
    use super::{CloseFlush, CloseFlushOutcome, register_window_close_handler};
    use crate::persistence::{ClientPreferences, PersistenceCoordinator};
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let (store, generation) = activate_split(directory.path());
    let paths = paths_for_metadata_store(&store);
    let backend_before = std::fs::read(paths.backend_state_path(&generation)).unwrap();
    let activation_before = std::fs::read(paths.activation_path()).unwrap();
    let legacy_before = std::fs::read(store.path()).unwrap();
    let layout_store = UiMetadataStore::new(directory.path().join("layout.json"));
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    install_client_preferences(&view, cx, &store, &generation);
    view.update_in(cx, |view, window, cx| {
        register_window_close_handler(cx.weak_entity(), window, cx);
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3 {
            appearance: AppearancePreference::Light,
            theme_preset: ThemePreset::Amber,
            locale_override: Some("en-US".into()),
            ..UiStateV3::default()
        };
        view.saved.persistence = Some(PersistenceCoordinator::with_debounce(
            layout_store.clone(),
            std::time::Duration::from_secs(30),
        ));
        view.saved
            .client_preferences
            .as_mut()
            .unwrap()
            .schedule(ClientPreferences::new(
                AppearancePreference::Dark,
                ThemePreset::Violet,
                None,
            ))
            .unwrap();
    });
    assert!(!cx.simulate_close());
    cx.run_until_parked();
    wait_for_native_writer_retirement(&view, cx);
    view.read_with(cx, |view, _| {
        assert!(view.shutdown.window_remove_scheduled);
        assert!(matches!(
            view.shutdown.close_flush,
            CloseFlush::Settled(CloseFlushOutcome::Persisted { .. })
        ));
    });
    let loaded = ClientPreferenceStore::new(paths.clone(), generation.clone())
        .load()
        .unwrap();
    assert_eq!(loaded.appearance, AppearancePreference::Light);
    assert_eq!(loaded.theme_preset, ThemePreset::Amber);
    assert_eq!(loaded.locale_override.as_deref(), Some("en-US"));
    assert_eq!(
        layout_store.load().unwrap().theme_preset,
        ThemePreset::Amber
    );
    assert_eq!(
        std::fs::read(paths.backend_state_path(&generation)).unwrap(),
        backend_before
    );
    assert_eq!(
        std::fs::read(paths.activation_path()).unwrap(),
        activation_before
    );
    assert_eq!(std::fs::read(store.path()).unwrap(), legacy_before);
}

#[gpui_kit::test]
fn failed_preference_write_is_reported_by_poll_updates_and_retries(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let (store, generation) = activate_split(directory.path());
    let paths = paths_for_metadata_store(&store);
    let client_path = paths.client_state_path(&generation);
    let original = std::fs::read(&client_path).unwrap();
    let backend_before = std::fs::read(paths.backend_state_path(&generation)).unwrap();
    let activation_before = std::fs::read(paths.activation_path()).unwrap();
    let legacy_before = std::fs::read(store.path()).unwrap();
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    install_client_preferences(&view, cx, &store, &generation);
    std::fs::write(&client_path, b"{ truncated").unwrap();
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        view.shell.clear_banner();
        view.select_theme_preset(ThemePreset::Amber, window, cx);
        assert!(
            view.saved
                .client_preferences
                .as_ref()
                .unwrap()
                .flush(std::time::Duration::from_secs(2))
                .is_err()
        );
        assert!(view.poll_updates(window, cx));
        assert!(view.shell.latest_banner().unwrap().contains("client-state"));
        view.shell.clear_banner();
    });
    assert_eq!(std::fs::read(&client_path).unwrap(), b"{ truncated");
    std::fs::write(&client_path, original).unwrap();
    view.update_in(cx, |view, window, cx| {
        view.select_theme_preset(ThemePreset::Blue, window, cx);
        assert_eq!(
            view.saved
                .client_preferences
                .as_ref()
                .unwrap()
                .flush(std::time::Duration::from_secs(2))
                .unwrap(),
            2
        );
        view.poll_updates(window, cx);
        assert!(view.shell.latest_banner().is_none());
        assert_eq!(view.saved.metadata.theme_preset, ThemePreset::Blue);
    });
    assert_eq!(
        ClientPreferenceStore::new(paths.clone(), generation.clone())
            .load()
            .unwrap()
            .theme_preset,
        ThemePreset::Blue
    );
    assert_eq!(
        std::fs::read(paths.backend_state_path(&generation)).unwrap(),
        backend_before
    );
    assert_eq!(
        std::fs::read(paths.activation_path()).unwrap(),
        activation_before
    );
    assert_eq!(std::fs::read(store.path()).unwrap(), legacy_before);
}

#[gpui_kit::test]
fn activation_failure_reports_each_unsaved_choice_and_recovers_pending_intent(
    cx: &mut TestAppContext,
) {
    use super::{resolve_startup_metadata, startup_fixture};
    use crate::domain::settings::locale::SupportedLocale;
    use crate::i18n::message::{MessageId, UiValue};
    let directory = tempfile::tempdir().unwrap();
    let (store, generation) = activate_split(directory.path());
    let paths = paths_for_metadata_store(&store);
    let client_path = paths.client_state_path(&generation);
    let original = std::fs::read(&client_path).unwrap();
    let backend = std::fs::read(paths.backend_state_path(&generation)).unwrap();
    let activation = std::fs::read(paths.activation_path()).unwrap();
    let legacy = std::fs::read(store.path()).unwrap();
    std::fs::write(&client_path, b"{ unreadable").unwrap();
    let (view, _, cx) = startup_fixture(cx, store.path().to_path_buf());
    let result = resolve_startup_metadata(1, &store, None);
    assert!(result.split_generation.is_none());
    view.update_in(cx, |view, window, cx| {
        view.apply_startup_metadata(result, window, cx);
        assert!(view.saved.metadata_ready);
        assert!(view.saved.client_preferences.is_none());
        for action in 0..3 {
            view.shell.clear_banner();
            match action {
                0 => view.select_appearance(AppearancePreference::Light, window, cx),
                1 => view.select_theme_preset(ThemePreset::Amber, window, cx),
                _ => view.select_locale(
                    LocalePreference::Explicit(SupportedLocale::EnUs),
                    window,
                    cx,
                ),
            }
            let expected = view.locale.i18n.tr(
                MessageId::SettingsSaveFailed,
                &[(
                    "reason",
                    UiValue::Text("activated client preference writer is unavailable".into()),
                )],
            );
            assert_eq!(view.shell.latest_banner(), Some(expected.as_str()));
        }
        assert_eq!(view.saved.metadata.appearance, AppearancePreference::Light);
        assert_eq!(view.saved.metadata.theme_preset, ThemePreset::Amber);
        assert_eq!(
            view.saved.metadata.locale_override.as_deref(),
            Some("en-US")
        );
        assert!(view.appearance.pending_theme_overrides.has_any());
        assert_eq!(
            view.locale.pending_override,
            Some(LocalePreference::Explicit(SupportedLocale::EnUs))
        );
    });
    assert_eq!(std::fs::read(&client_path).unwrap(), b"{ unreadable");
    assert_eq!(
        std::fs::read(paths.backend_state_path(&generation)).unwrap(),
        backend
    );
    assert_eq!(std::fs::read(paths.activation_path()).unwrap(), activation);
    assert_eq!(std::fs::read(store.path()).unwrap(), legacy);
    std::fs::write(&client_path, original.clone()).unwrap();
    // A cold restart sees the unchanged persisted choices, not the unsaved ones.
    let reloaded = ClientPreferenceStore::new(paths.clone(), generation.clone())
        .load()
        .unwrap();
    assert_eq!(reloaded.appearance, AppearancePreference::Dark);
    assert_eq!(reloaded.theme_preset, ThemePreset::Rose);
    assert_eq!(reloaded.locale_override.as_deref(), Some("zh-CN"));
    let result = resolve_startup_metadata(2, &store, None);
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = Some(2);
        view.shell.clear_banner();
        view.apply_startup_metadata(result, window, cx);
        assert_eq!(view.saved.metadata.appearance, AppearancePreference::Light);
        assert_eq!(view.saved.metadata.theme_preset, ThemePreset::Amber);
        assert_eq!(
            view.saved.metadata.locale_override.as_deref(),
            Some("en-US")
        );
        view.saved
            .client_preferences
            .as_ref()
            .unwrap()
            .flush(std::time::Duration::from_secs(2))
            .unwrap();
        assert!(!view.appearance.pending_theme_overrides.has_any());
        assert_eq!(view.locale.pending_override, None);
        view.select_theme_preset(ThemePreset::Blue, window, cx);
        view.saved
            .client_preferences
            .as_ref()
            .unwrap()
            .flush(std::time::Duration::from_secs(2))
            .unwrap();
        assert!(view.shell.latest_banner().is_none());
    });
    let loaded = ClientPreferenceStore::new(paths.clone(), generation.clone())
        .load()
        .unwrap();
    assert_eq!(loaded.appearance, AppearancePreference::Light);
    assert_eq!(loaded.theme_preset, ThemePreset::Blue);
    assert_eq!(loaded.locale_override.as_deref(), Some("en-US"));
    assert_eq!(
        std::fs::read(paths.backend_state_path(&generation)).unwrap(),
        backend
    );
    assert_eq!(std::fs::read(paths.activation_path()).unwrap(), activation);
    assert_eq!(std::fs::read(store.path()).unwrap(), legacy);
}

#[gpui_kit::test]
fn second_activation_recovers_the_actual_writer_and_preload_choices(cx: &mut TestAppContext) {
    use super::{resolve_startup_metadata, startup_fixture};
    let directory = tempfile::tempdir().unwrap();
    let (store, generation) = activate_split(directory.path());
    let paths = paths_for_metadata_store(&store);
    let client_path = paths.client_state_path(&generation);
    let original = std::fs::read(&client_path).unwrap();
    let (view, _, cx) = startup_fixture(cx, store.path().to_path_buf());
    std::fs::write(&client_path, b"{ unreadable").unwrap();
    let result = resolve_startup_metadata(1, &store, None);
    assert!(result.split_paths.is_none());
    view.update_in(cx, |view, window, cx| {
        view.shell.clear_banner();
        view.select_appearance(AppearancePreference::Light, window, cx);
        view.select_theme_preset(ThemePreset::Amber, window, cx);
        view.select_locale(LocalePreference::System, window, cx);
        assert!(
            view.shell.latest_banner().is_none(),
            "pre-load choices defer saving"
        );
    });
    std::fs::write(&client_path, original).unwrap();
    view.update_in(cx, |view, window, cx| {
        view.apply_startup_metadata(result, window, cx);
    });
    super::drain_until(&view, cx, |view, _| {
        view.saved.client_preference_store.is_some()
    });
    view.update_in(cx, |view, _, _| {
        assert_eq!(
            view.saved
                .client_preference_store
                .as_ref()
                .unwrap()
                .generation(),
            generation
        );
        assert_eq!(
            view.saved
                .client_preference_store
                .as_ref()
                .unwrap()
                .client_state_path(),
            client_path
        );
        view.saved
            .client_preferences
            .as_ref()
            .unwrap()
            .flush(std::time::Duration::from_secs(2))
            .unwrap();
    });
    let loaded = ClientPreferenceStore::new(paths, generation)
        .load()
        .unwrap();
    assert_eq!(loaded.appearance, AppearancePreference::Light);
    assert_eq!(loaded.theme_preset, ThemePreset::Amber);
    assert_eq!(loaded.locale_override, None);
}

#[gpui_kit::test]
fn terminal_missing_client_writer_cannot_report_close_persistence_success(cx: &mut TestAppContext) {
    use super::{CloseFlush, CloseFlushOutcome, resolve_startup_metadata, startup_fixture};
    let directory = tempfile::tempdir().unwrap();
    let (store, generation) = activate_split(directory.path());
    let path = paths_for_metadata_store(&store).client_state_path(&generation);
    std::fs::write(&path, b"{ unreadable").unwrap();
    let (view, _, cx) = startup_fixture(cx, store.path().to_path_buf());
    let result = resolve_startup_metadata(1, &store, None);
    view.update_in(cx, |view, window, cx| {
        view.apply_startup_metadata(result, window, cx);
        view.begin_close_persistence(window, cx);
        assert!(matches!(&view.shutdown.close_flush, CloseFlush::Settled(CloseFlushOutcome::Failed { reason }) if reason.contains("client preference writer")));
        assert!(view.shutdown.window_remove_scheduled);
    });
    assert_eq!(std::fs::read(path).unwrap(), b"{ unreadable");
}

#[gpui_kit::test]
fn new_project_workspace_saves_session_layout_in_the_activated_pair(cx: &mut TestAppContext) {
    registered_workspace_roundtrip(cx, false);
}

#[gpui_kit::test]
fn new_project_beside_selected_workspace_saves_both_worksets(cx: &mut TestAppContext) {
    registered_workspace_roundtrip(cx, true);
}

fn registered_workspace_roundtrip(cx: &mut TestAppContext, already_selected: bool) {
    use super::{drain_until, resolve_startup_metadata, startup_fixture};
    use crate::domain::workspace::{ProjectId, ProjectMetadata};
    let directory = tempfile::tempdir().unwrap();
    let store = UiMetadataStore::new(directory.path().join("ui-state.json"));
    let mut metadata = UiStateV3::default();
    if already_selected {
        let root = directory.path().join("existing-project");
        std::fs::create_dir(&root).unwrap();
        let service = crate::files::WorkspaceService::new(root).unwrap();
        super::register_test_service(&mut metadata, &service);
    }
    store.save(&metadata).unwrap();
    let generation = "gen-new-project";
    migrate(MigrationRequest {
        metadata_store: &store,
        draft_store: &DraftStore::for_metadata_path(store.path()),
        paths: paths_for_metadata_store(&store),
        generation: generation.into(),
        backend_id: BackendId::parse("local-new-project").unwrap(),
    })
    .unwrap();
    let (view, _, cx) = startup_fixture(cx, store.path().to_path_buf());
    let result = resolve_startup_metadata(1, &store, Some(directory.path().join("sessions")));
    view.update_in(cx, |view, window, cx| {
        view.saved.draft_store = DraftStore::for_metadata_path(store.path());
        view.apply_startup_metadata(result, window, cx);
    });
    let root = directory.path().join("new-project");
    std::fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let project = ProjectId::from_persisted_path(&root).unwrap();
    view.update_in(cx, |view, window, cx| {
        view.add_validated_project(
            ProjectMetadata {
                id: project.clone(),
                display_name: "New project".into(),
                description: None,
            },
            window,
            cx,
        );
    });
    drain_until(&view, cx, |view, _| {
        view.workspace.workspace_root.as_ref() == Some(&root)
    });
    let workspace = view.read_with(cx, |view, _| {
        view.saved.metadata.active_workspace.clone().unwrap()
    });
    view.update_in(cx, |view, window, cx| view.create_session(window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, _, cx| view.persist_workspace_tab_layout(cx));
    let session = view.read_with(cx, |view, _| {
        view.saved
            .client_preferences
            .as_ref()
            .unwrap()
            .flush(std::time::Duration::from_secs(2))
            .expect("new project session layout must save without MissingWorkspace");
        view.saved.metadata.workspaces[&workspace].session_ids[0].clone()
    });
    let reopened = resolve_startup_metadata(2, &store, None);
    assert_eq!(
        reopened.load.metadata.active_workspace.as_ref(),
        Some(&workspace)
    );
    assert!(reopened.load.metadata.projects.contains_key(&project));
    assert_eq!(
        reopened.load.metadata.session_owner(&session),
        Some(&workspace)
    );
    assert_eq!(reopened.restored_tabs.len(), 1);
    view.update_in(cx, |view, window, cx| {
        view.create_workspace(&project, window, cx)
    });
    let original_count = if already_selected { 2 } else { 1 };
    drain_until(&view, cx, |view, _| {
        view.saved.metadata.workspaces.len() == original_count + 1
    });
    let second = view.read_with(cx, |view, _| {
        view.saved.metadata.workspace_order.last().unwrap().clone()
    });
    view.update_in(cx, |view, window, cx| {
        view.request_workspace_switch(second.clone(), window, cx)
    });
    drain_until(&view, cx, |view, _| {
        view.saved.metadata.active_workspace.as_ref() == Some(&second)
    });
    view.update_in(cx, |view, window, cx| view.create_session(window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, _, cx| view.persist_workspace_tab_layout(cx));
    let second_session = view.read_with(cx, |view, _| {
        view.saved
            .client_preferences
            .as_ref()
            .unwrap()
            .flush(std::time::Duration::from_secs(2))
            .unwrap();
        view.saved.metadata.workspaces[&second].session_ids[0].clone()
    });
    let reopened = resolve_startup_metadata(3, &store, None);
    assert_eq!(
        reopened.load.metadata.active_workspace.as_ref(),
        Some(&second)
    );
    assert_eq!(
        reopened.load.metadata.session_owner(&session),
        Some(&workspace)
    );
    assert_eq!(
        reopened.load.metadata.session_owner(&second_session),
        Some(&second)
    );
    assert_eq!(reopened.restored_tabs.len(), 1);
    assert!(
        ClientPreferenceStore::new(paths_for_metadata_store(&store), generation)
            .load()
            .is_ok()
    );
}
