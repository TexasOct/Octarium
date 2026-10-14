use super::{
    TestAppContext, UiStateV3, WorkspaceFileId, WorkspaceService, WorkspaceSnapshot,
    register_test_service, register_test_service_snapshot, resolve_startup_metadata,
    startup_fixture,
};

use crate::domain::workspace::{WorkspacePanelPayload, WorkspaceTabKey};
use crate::ui::test_support::pi::session_summary;
use crate::workspaces::dock::{PanelSnapshot, PanelSnapshotInfo, encode_panel_snapshot};
use gpui_kit::component::Root;
use gpui_kit::test::TestWindowExt as _;

/// Saved tab selection owns activation while retained sessions are filled in
/// traversal order, including when the catalog arrives after the dock.
#[gpui_kit::test]
fn startup_saved_first_session_mounts_composer_and_retains_both_tabs(cx: &mut TestAppContext) {
    for delayed_catalog in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let workspace = directory.path().join("workspace");
        let session_root = directory.path().join("sessions");
        std::fs::create_dir_all(&workspace).unwrap();
        std::fs::create_dir_all(&session_root).unwrap();
        let service = WorkspaceService::new(&workspace).unwrap();
        let (view, store, cx) = startup_fixture(cx, directory.path().join("ui-state.json"));
        view.update(cx, |view, _| {
            view.saved.draft_store =
                crate::persistence::DraftStore::for_metadata_path(store.path());
            view.workspace.restore_pending_sessions.clear();
        });
        cx.update(|window, cx| {
            let view = view.clone();
            window.replace_root(cx, move |window, cx| Root::new(view, window, cx));
        });
        let summaries: Vec<_> = ["restore-a", "restore-b"]
            .into_iter()
            .map(|id| {
                let mut summary = session_summary(id);
                summary.workspace_root = service.root().to_path_buf();
                summary
            })
            .collect();
        let ids: Vec<_> = summaries.iter().map(|summary| summary.id.clone()).collect();
        let mut snapshot = WorkspaceSnapshot::empty(&service).unwrap();
        snapshot.dock.center.children = vec![PanelSnapshot {
            panel_name: "TabPanel".into(),
            children: ids
                .iter()
                .map(|id| encode_panel_snapshot(&WorkspacePanelPayload::Session(id.clone())))
                .collect(),
            info: PanelSnapshotInfo::Tabs { active_index: 0 },
        }];
        snapshot.dock.center.info = PanelSnapshotInfo::Stack {
            sizes: vec![600.],
            axis: 0,
        };
        let mut metadata = UiStateV3::default();
        register_test_service(&mut metadata, &service);
        let workspace_id = metadata.active_workspace.clone().unwrap();
        for id in &ids {
            metadata.assign_session(&workspace_id, id.clone()).unwrap();
        }
        metadata.update_snapshot(snapshot).unwrap();
        store.save(&metadata).unwrap();
        let result = resolve_startup_metadata(1, &store, Some(session_root));
        assert!(
            result.load.diagnostic.is_none(),
            "fixture must restore without recovery"
        );
        assert_eq!(result.restored_tabs.len(), 2);
        view.update_in(cx, |view, window, cx| {
            if !delayed_catalog {
                view.session_ui.catalog.merge_discovered(summaries.clone());
            }
            view.apply_startup_metadata(result, window, cx);
            // Keep the controlled catalog independent of the filesystem worker.
            if delayed_catalog {
                view.background.catalog_generation =
                    view.background.catalog_generation.wrapping_add(1);
            }
        });
        if delayed_catalog {
            view.update_in(cx, |view, window, cx| {
                assert_eq!(view.workspace.restore_pending_sessions, ids);
                view.apply_background_event(
                    super::BackgroundEvent::Sessions(
                        Some(workspace_id.clone()),
                        view.background.catalog_generation,
                        Ok(summaries.clone()),
                    ),
                    window,
                    cx,
                );
            });
        }
        cx.run_until_parked();
        super::close::backend_wait(&view, cx, |view, _| view.initial_workspace_ready());
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let dock = window.within("dock-area");
            assert!(dock.find("session-conversation").visible());
            assert!(dock.find("session-model-context").visible());
            assert!(dock.find("session-thinking-level").visible());
        });
        let retained = view.read_with(cx, |view, cx| {
            let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
            assert_eq!(controller.open_count(), 2);
            assert!(
                controller
                    .resource(&ids[0])
                    .unwrap()
                    .read(cx)
                    .mounts_conversation()
            );
            assert!(
                !controller
                    .resource(&ids[1])
                    .unwrap()
                    .read(cx)
                    .mounts_conversation()
            );
            let dock = view.workspace.workspace_dock.as_ref().unwrap();
            assert!(matches!(
                dock.dump(cx).center.children[0].info,
                PanelSnapshotInfo::Tabs { active_index: 0 }
            ));
            ids.iter()
                .map(|id| {
                    (
                        controller.panel(id).unwrap().entity_id(),
                        controller.resource(id).unwrap().entity_id(),
                    )
                })
                .collect::<Vec<_>>()
        });
        for selected in [1, 0] {
            view.update_in(cx, |view, window, cx| {
                assert!(view.workspace.workspace_dock.as_ref().unwrap().select(
                    &WorkspaceTabKey::session(ids[selected].clone()),
                    window,
                    cx,
                ));
            });
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.render_frame(cx);
                assert!(
                    window
                        .within("dock-area")
                        .find("session-conversation")
                        .visible()
                );
                assert!(
                    window
                        .within("dock-area")
                        .find("session-model-context")
                        .visible()
                );
                assert!(
                    window
                        .within("dock-area")
                        .find("session-thinking-level")
                        .visible()
                );
            });
            view.read_with(cx, |view, cx| {
                let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
                assert_eq!(controller.open_count(), 2);
                for (index, id) in ids.iter().enumerate() {
                    assert_eq!(controller.resource(id).unwrap().read(cx).mounts_conversation(), index == selected);
                    assert_eq!((controller.panel(id).unwrap().entity_id(), controller.resource(id).unwrap().entity_id()), retained[index]);
                }
                assert!(matches!(view.workspace.workspace_dock.as_ref().unwrap().dump(cx).center.children[0].info, PanelSnapshotInfo::Tabs { active_index } if active_index == selected));
            });
        }
    }
}

/// A persisted `active_workspace` selects its own service; the process
/// current directory is never an implicit startup workspace.
#[gpui_kit::test]
fn startup_mounts_persisted_workspace_b_instead_of_startup_directory(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let root_a = directory.path().join("startup-a");
    let root_b = directory.path().join("selected-b");
    std::fs::create_dir_all(root_a.join("a-marker")).unwrap();
    std::fs::create_dir_all(root_b.join("b-marker")).unwrap();
    let (view, store, cx) = startup_fixture(cx, directory.path().join("ui-state.json"));

    let service_a = WorkspaceService::new(&root_a).unwrap();
    let service_b = WorkspaceService::new(&root_b).unwrap();
    let expected_root = service_b.root().to_path_buf();
    let mut state = UiStateV3::default();
    let mut snapshot_a = WorkspaceSnapshot::empty(&service_a).unwrap();
    snapshot_a.expanded_paths = vec![WorkspaceFileId::new("a-marker").unwrap()];
    register_test_service_snapshot(&mut state, &service_a, snapshot_a);
    let b_expanded = vec![WorkspaceFileId::new("b-marker").unwrap()];
    let mut snapshot_b = WorkspaceSnapshot::empty(&service_b).unwrap();
    snapshot_b.expanded_paths = b_expanded.clone();
    register_test_service_snapshot(&mut state, &service_b, snapshot_b);
    let workspace_b = state.active_workspace.clone().unwrap();
    store.save(&state).unwrap();

    let session_override = directory.path().join("sessions");
    std::fs::create_dir_all(&session_override).unwrap();
    let result = resolve_startup_metadata(1, &store, Some(session_override.clone()));
    assert_eq!(
        result
            .workspace_service
            .as_ref()
            .expect("the persisted selection restores")
            .root(),
        expected_root.as_path()
    );
    assert_ne!(expected_root.as_path(), root_a.as_path());

    view.update_in(cx, |view, window, cx| {
        view.apply_startup_metadata(result, window, cx);
    });

    let surface = view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.active_workspace, Some(workspace_b));
        assert_eq!(
            view.workspace.workspace_root.as_deref(),
            Some(expected_root.as_path())
        );
        assert_eq!(
            view.workspace.session_root.as_deref(),
            Some(session_override.as_path())
        );
        assert!(view.shell.latest_banner().is_none());
        view.file_ui
            .files_surface
            .clone()
            .expect("the selected workspace mounts a files surface")
    });
    assert_eq!(
        surface.read_with(cx, |surface, cx| surface.expanded_paths(cx)),
        b_expanded,
        "the mounted surface belongs to the persisted workspace, not startup A"
    );
}

/// Persisted `active_workspace = None` stays unselected: nothing mounts and
/// no session discovery runs, even when a session directory for the process
/// current directory is present.
#[gpui_kit::test]
fn startup_without_a_selected_workspace_mounts_nothing_and_discovers_nothing(
    cx: &mut TestAppContext,
) {
    let directory = tempfile::tempdir().unwrap();
    let (view, store, cx) = startup_fixture(cx, directory.path().join("ui-state.json"));
    store.save(&UiStateV3::default()).unwrap();

    let session_override = directory.path().join("sessions");
    std::fs::create_dir_all(&session_override).unwrap();
    let current_dir = std::env::current_dir().unwrap().canonicalize().unwrap();
    std::fs::write(
        session_override.join("session.jsonl"),
        format!(
            "{{\"type\":\"session\",\"id\":\"startup-none\",\"cwd\":{}}}\n",
            serde_json::to_string(&current_dir.to_string_lossy()).unwrap()
        ),
    )
    .unwrap();

    let result = resolve_startup_metadata(1, &store, Some(session_override));
    assert!(result.workspace_service.is_none());
    assert!(result.workspace_root.is_none());
    assert!(result.session_root.is_none());
    assert!(!result.load.metadata_changed);

    view.update_in(cx, |view, window, cx| {
        view.apply_startup_metadata(result, window, cx);
    });
    cx.run_until_parked();

    view.read_with(cx, |view, _| {
        assert!(view.saved.metadata.active_workspace.is_none());
        assert!(view.workspace.workspace_root.is_none());
        assert!(
            view.workspace.session_root.is_none(),
            "no session root means discovery cannot run"
        );
        assert!(
            view.file_ui.files_surface.is_none(),
            "no workspace surface mounts"
        );
        assert!(view.session_ui.catalog.sessions.is_empty());
    });
}

/// A selected workspace whose root is gone keeps its persisted selection,
/// mounts nothing, and reports the availability error instead of falling
/// back to another directory or resetting the document.
#[gpui_kit::test]
fn startup_unavailable_workspace_preserves_selection_without_fallback(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let root_b = directory.path().join("removed-b");
    std::fs::create_dir_all(&root_b).unwrap();
    let (view, store, cx) = startup_fixture(cx, directory.path().join("ui-state.json"));

    let service_b = WorkspaceService::new(&root_b).unwrap();
    let mut state = UiStateV3::default();
    register_test_service(&mut state, &service_b);
    let workspace_b = state.active_workspace.clone().unwrap();
    store.save(&state).unwrap();
    std::fs::remove_dir(&root_b).unwrap();

    let result = resolve_startup_metadata(1, &store, None);
    assert!(result.workspace_service.is_none());
    assert!(result.workspace_root.is_none());
    assert!(!result.load.metadata_changed);
    assert_eq!(
        result.load.metadata.active_workspace,
        Some(workspace_b.clone())
    );
    assert!(store.path().exists(), "unavailable metadata is not reset");

    view.update_in(cx, |view, window, cx| {
        view.apply_startup_metadata(result, window, cx);
    });

    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.active_workspace, Some(workspace_b));
        assert!(
            view.workspace.workspace_root.is_none(),
            "no fallback workspace root"
        );
        assert!(view.workspace.session_root.is_none());
        assert!(view.file_ui.files_surface.is_none());
        let banner = view.shell.latest_banner().unwrap_or_default();
        assert!(
            banner.contains("unavailable"),
            "unexpected banner: {banner}"
        );
    });
}

pub(super) mod typed_discovery {
    use super::{
        TestAppContext, UiStateV3, WorkspaceService, WorkspaceSnapshot,
        register_test_service_snapshot, resolve_startup_metadata, startup_fixture,
    };
    use crate::domain::{SessionId, workspace::WorkspacePanelPayload};
    use crate::persistence::{DraftStore, UiMetadataStore};
    use crate::ui::app::AppView;
    use crate::ui::sessions::controller::{OpeningJobs, SessionController};
    use crate::workspaces::dock::{PanelSnapshot, PanelSnapshotInfo, encode_panel_snapshot};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Entity, VisualTestContext};
    use std::{path::Path, sync::Arc, time::Duration};

    pub(in crate::ui::app::tests) fn fixture<'a>(
        cx: &'a mut TestAppContext,
        directory: &Path,
        restore: bool,
    ) -> (Entity<AppView>, UiMetadataStore, &'a mut VisualTestContext) {
        let root = directory.join("selected-project");
        let sessions = directory.join("exact-sessions");
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(&sessions).unwrap();
        let service = WorkspaceService::new(&root).unwrap();
        let mut metadata = UiStateV3::default();
        let mut snapshot = WorkspaceSnapshot::empty(&service).unwrap();
        if restore {
            snapshot.dock.center.children = vec![PanelSnapshot {
                panel_name: "TabPanel".into(),
                children: vec![encode_panel_snapshot(&WorkspacePanelPayload::Session(
                    SessionId("typed-owned".into()),
                ))],
                info: PanelSnapshotInfo::Tabs { active_index: 0 },
            }];
            snapshot.dock.center.info = PanelSnapshotInfo::Stack {
                sizes: vec![600.],
                axis: 0,
            };
        }
        register_test_service_snapshot(
            &mut metadata,
            &service,
            WorkspaceSnapshot::empty(&service).unwrap(),
        );
        let workspace = metadata.active_workspace.clone().unwrap();
        metadata
            .assign_session(&workspace, SessionId("typed-owned".into()))
            .unwrap();
        metadata.update_snapshot(snapshot).unwrap();
        for (name, id, cwd) in [
            (
                "different-name",
                "typed-owned",
                service.root().to_path_buf(),
            ),
            ("unowned", "typed-unowned", service.root().to_path_buf()),
            ("foreign", "typed-foreign", directory.join("foreign-root")),
        ] {
            let bytes = format!(
                "{{\"type\":\"session\",\"version\":3,\"id\":{id},\"cwd\":{cwd}}}\n",
                id = serde_json::to_string(id).unwrap(),
                cwd = serde_json::to_string(&cwd).unwrap(),
            );
            std::fs::write(sessions.join(format!("{name}.jsonl")), bytes).unwrap();
        }
        let (view, store, cx) = startup_fixture(cx, directory.join("metadata.json"));
        cx.update(|window, cx| {
            let view = view.clone();
            window.replace_root(cx, move |window, cx| {
                gpui_kit::component::Root::new(view, window, cx)
            });
        });
        store.save(&metadata).unwrap();
        let drafts = DraftStore::for_metadata_path(store.path());
        let mut host = minipi_backend::app::LocalBackendHost::open_with_session_root_override(
            &store,
            &drafts,
            None,
            Some(sessions.clone()),
        )
        .unwrap();
        host.shutdown(Duration::from_secs(2)).unwrap();
        let result = resolve_startup_metadata(1, &store, Some(sessions));
        assert!(result.backend_id.is_some());
        let executable = directory.join("never-execute-pi");
        view.update_in(cx, |view, window, cx| {
            view.saved.draft_store = drafts;
            view.background.catalog_generation = 0;
            while view.background.background_rx.try_recv().is_ok() {}
            view.opening_controller_factory = restore.then(|| {
                Box::new(move |root| {
                    SessionController::with_opening_io(
                        crate::pi::runtime::RuntimeSupervisor::new(executable),
                        root,
                        Arc::new(|_| Err("isolated opening reader".into())),
                        OpeningJobs::default(),
                    )
                }) as Box<dyn FnOnce(std::path::PathBuf) -> SessionController>
            });
            view.apply_startup_metadata(result, window, cx);
        });
        (view, store, cx)
    }

    #[gpui_kit::test]
    fn actual_startup_binding_discovers_and_restores_without_backend_openings(
        cx: &mut TestAppContext,
    ) {
        let directory = tempfile::tempdir().unwrap();
        let (view, store, cx) = fixture(cx, directory.path(), true);
        let legacy = std::fs::read(store.path()).unwrap();
        let file = directory.path().join("exact-sessions/different-name.jsonl");
        let bytes = std::fs::read(&file).unwrap();
        view.read_with(cx, |view, _| {
            let key = view.selected_workspace_key().unwrap();
            let token = &view.workspace.acquire_tokens[&key];
            let mut owner = view.saved.backend_owner.as_ref().unwrap().lock().unwrap();
            let minipi_backend::app::WorkspaceAcquirePoll::Ready { binding, handle } =
                owner.poll_workspace(token).unwrap()
            else {
                panic!("startup must retain its actual acquired owner scope");
            };
            let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
            assert_eq!(
                controller.typed_client_scope(),
                Some((&key, &handle.identity()))
            );
            assert_eq!(binding.service(), Some(&handle.identity()));
            assert_eq!(view.background.catalog_generation, 1);
            assert!(view.background.background_rx.try_recv().is_err());
        });
        super::super::drain_until(&view, cx, |view, _| {
            view.session_ui
                .catalog
                .sessions
                .contains_key(&SessionId("typed-owned".into()))
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
        });
        view.update_in(cx, |view, _, cx| {
            let mut controller = view.session_ui.sessions.as_ref().unwrap().borrow_mut();
            let id = SessionId("typed-owned".into());
            assert!(controller.focus(&id, cx));
            controller.resource(&id).unwrap().update(cx, |resource, _| {
                resource.drafts_mut().prompt = "retained typed discovery draft".into();
            });
        });
        let retained = view.read_with(cx, |view, cx| {
            assert_eq!(view.session_ui.catalog.sessions.len(), 1);
            assert_eq!(view.session_ui.unowned_sessions.len(), 1);
            assert_eq!(view.session_ui.unowned_sessions[0].id.0, "typed-unowned");
            assert!(view.workspace.restore_pending_sessions.is_empty());
            let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
            let id = SessionId("typed-owned".into());
            assert_eq!(controller.open_count(), 1);
            assert_eq!(controller.focused(), Some(&id));
            let resource = controller.resource(&id).unwrap();
            assert!(resource.read(cx).runtime_generation().is_none());
            (
                controller.panel(&id).unwrap().entity_id(),
                resource.entity_id(),
            )
        });
        let root = view.read_with(cx, |view, _| view.workspace.workspace_root.clone().unwrap());
        std::fs::write(
            directory.path().join("exact-sessions/late.jsonl"),
            format!(
                "{{\"type\":\"session\",\"version\":3,\"id\":\"typed-late\",\"cwd\":{}}}\n",
                serde_json::to_string(&root).unwrap(),
            ),
        )
        .unwrap();
        view.update_in(cx, |view, _, _| view.start_catalog_load());
        super::super::drain_until(&view, cx, |view, _| {
            view.session_ui.unowned_sessions.len() == 2
        });
        view.read_with(cx, |view, _| {
            let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
            let id = SessionId("typed-owned".into());
            assert_eq!(
                (
                    controller.panel(&id).unwrap().entity_id(),
                    controller.resource(&id).unwrap().entity_id()
                ),
                retained
            );
            assert_eq!(controller.focused(), Some(&id));
            assert!(view.background.background_rx.try_recv().is_err());
            assert_eq!(
                controller
                    .resource(&id)
                    .unwrap()
                    .read_with(cx, |resource, _| resource.drafts().prompt.clone()),
                "retained typed discovery draft"
            );
            let key = view.selected_workspace_key().unwrap();
            let token = &view.workspace.acquire_tokens[&key];
            let mut owner = view.saved.backend_owner.as_ref().unwrap().lock().unwrap();
            let minipi_backend::app::WorkspaceAcquirePoll::Ready { handle, .. } =
                owner.poll_workspace(token).unwrap()
            else {
                panic!("catalog fixture lost its exact owner scope");
            };
            assert!(
                handle
                    .snapshot_subscribe(vec![], None)
                    .unwrap()
                    .snapshot
                    .sessions
                    .is_empty()
            );
        });
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
        assert_eq!(std::fs::read(store.path()).unwrap(), legacy);
    }

    #[gpui_kit::test]
    fn activated_none_keeps_captured_policy_without_scoped_client_or_cwd(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let (view, store, cx) = startup_fixture(cx, directory.path().join("metadata.json"));
        store.save(&UiStateV3::default()).unwrap();
        let sessions = directory.path().join("unselected-policy");
        let drafts = DraftStore::for_metadata_path(store.path());
        let mut host = minipi_backend::app::LocalBackendHost::open_with_session_root_override(
            &store,
            &drafts,
            None,
            Some(sessions.clone()),
        )
        .unwrap();
        host.shutdown(Duration::from_secs(2)).unwrap();
        let result = resolve_startup_metadata(1, &store, Some(sessions.clone()));
        assert_eq!(result.session_root_override, Some(sessions));
        let generation = view.read_with(cx, |view, _| view.background.catalog_generation);
        view.update_in(cx, |view, window, cx| {
            view.saved.draft_store = drafts;
            view.apply_startup_metadata(result, window, cx);
            view.start_catalog_load();
        });
        view.read_with(cx, |view, _| {
            assert!(view.saved.backend_owner.is_some());
            assert!(view.workspace.acquire_tokens.is_empty());
            assert!(view.session_ui.sessions.is_none());
            assert!(view.workspace.workspace_root.is_none());
            assert!(view.workspace.session_root.is_none());
            assert_eq!(view.background.catalog_generation, generation);
            assert!(view.background.background_rx.try_recv().is_err());
        });
    }
}
