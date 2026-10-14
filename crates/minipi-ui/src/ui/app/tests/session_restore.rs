use super::{
    BackgroundEvent, RuntimeSupervisor, SessionController, SessionId, TestAppContext, UiStateV3,
    WorkspaceService, WorkspaceSnapshot, register_test_service, resolve_startup_metadata,
    startup_fixture,
};
use crate::domain::workspace::{WorkspacePanelPayload, WorkspaceTabKey};
use crate::pi::offline::OfflineSettings;
use crate::pi::protocol::ThinkingLevel;
use crate::ui::sessions::controller::OpeningJobs;
use crate::workspaces::dock::{
    PanelSnapshot, PanelSnapshotInfo, SessionHistoryState, SessionModelState,
    SessionWorkspaceState, encode_panel_snapshot,
};
use gpui_kit::component::Root;
use gpui_kit::test::TestWindowExt as _;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

fn restored_empty(
    cx: &mut TestAppContext,
    discovered: bool,
    saved_history: bool,
    explicit: bool,
    reenter: bool,
) {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("workspace");
    let sessions = directory.path().join("sessions");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&sessions).unwrap();
    let service = WorkspaceService::new(&root).unwrap();
    let (view, store, cx) = startup_fixture(cx, directory.path().join("metadata.json"));
    view.update(cx, |view, _| {
        view.workspace.restore_pending_sessions.clear();
        view.saved.draft_store = crate::persistence::DraftStore::for_metadata_path(store.path());
    });
    cx.update(|window, cx| {
        let view = view.clone();
        window.replace_root(cx, move |window, cx| Root::new(view, window, cx));
    });
    let ids = [SessionId::new_provisional(), SessionId::new_provisional()];
    let mut history_bytes = Vec::new();
    if saved_history {
        for id in &ids {
            let bytes = format!(
                "{}\n{}\n",
                serde_json::json!({"type":"session","version":3,"id":id.0,"cwd":service.root()}),
                serde_json::json!({"type":"message","id":"answer","parentId":null,"message":{"role":"assistant","content":[{"type":"text","text":"saved answer"}],"usage":{"input":40000,"cacheRead":0,"cacheWrite":0,"totalTokens":40050}}})
            );
            std::fs::write(sessions.join(format!("{}.jsonl", id.0)), &bytes).unwrap();
            history_bytes.push(bytes);
        }
    }
    let mut state = UiStateV3::default();
    register_test_service(&mut state, &service);
    let workspace = state.active_workspace.clone().unwrap();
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
    for id in &ids {
        state.assign_session(&workspace, id.clone()).unwrap();
        snapshot.sessions.insert(
            id.clone(),
            SessionWorkspaceState {
                history: if explicit {
                    SessionHistoryState::Pathless
                } else {
                    SessionHistoryState::Unknown
                },
                name: Some("Empty saved tab".into()),
                prompt_draft: "unsubmitted draft 中文".into(),
                model: Some(SessionModelState {
                    provider: "p".into(),
                    id: "a".into(),
                    name: "A".into(),
                    reasoning: true,
                }),
                thinking_level: Some(ThinkingLevel::High),
            },
        );
    }
    state.update_snapshot(snapshot).unwrap();
    store.save(&state).unwrap();
    let jobs = OpeningJobs::default();
    let queued = jobs.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let reads = calls.clone();
    let executable = directory.path().join("never-launch-pi");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::write(
            &executable,
            format!(
                "#!/bin/sh\necho launched >> '{}'\nexit 1\n",
                directory.path().join("launches").display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let result = resolve_startup_metadata(1, &store, Some(sessions.clone()));
    view.update_in(cx, |view, window, cx| {
        view.opening_controller_factory = Some(Box::new(move |root| SessionController::with_opening_io(
            RuntimeSupervisor::new(executable), root, Arc::new(move |_| {
                reads.fetch_add(1, Ordering::SeqCst);
                serde_json::from_value::<OfflineSettings>(serde_json::json!({
                    "models":[{"provider":"p","id":"a","name":"A","reasoning":true,"contextWindow":100000}],
                    "capabilities":[{"model":{"provider":"p","modelId":"a"},"levels":["off","high"],"defaultThinking":"high","continuationThinking":"off","isVirtual":false}],
                    "default":{"model":{"provider":"p","modelId":"a"},"thinking":"off"}
                })).map_err(|error| error.to_string())
            }), queued
        )));
        if discovered {
            for id in &ids {
                let mut summary = crate::ui::test_support::pi::session_summary(&id.0);
                summary.workspace_root = service.root().to_path_buf();
                if saved_history { summary.session_file = Some(sessions.join(format!("{}.jsonl", id.0))); }
                view.session_ui.catalog.insert_new(summary);
            }
        }
        view.apply_startup_metadata(result, window, cx);
        if !discovered {
            assert_eq!(view.workspace.restore_pending_sessions, ids);
            assert_eq!(view.session_ui.sessions.as_ref().unwrap().borrow().open_count(), 0, "pathless and legacy restoration wait for the scoped discovery result");
        }
        view.background.catalog_generation += 1;
        let discovered_history = if saved_history && !discovered {
            crate::pi::history::index::discover_sessions(service.root(), &sessions).unwrap()
        } else {
            vec![]
        };
        view.apply_background_event(BackgroundEvent::Sessions(Some(workspace.clone()), view.background.catalog_generation, Ok(discovered_history)), window, cx);
    });
    if saved_history && !discovered {
        view.read_with(cx, |view, cx| {
            for id in &ids {
                let path = sessions.join(format!("{}.jsonl", id.0));
                assert_eq!(
                    view.session_resource(id)
                        .unwrap()
                        .read(cx)
                        .summary()
                        .session_file
                        .as_ref(),
                    Some(&path),
                    "discovery must resolve stale Pathless snapshots to actual saved history"
                );
                assert_eq!(
                    view.session_ui.catalog.sessions[id].session_file.as_ref(),
                    Some(&path)
                );
            }
        });
    }
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .open_count(),
            2,
            "owned empty saved leaves must mount without JSONL discovery"
        );
    });
    assert_eq!(
        jobs.lock().unwrap().len(),
        if saved_history { 4 } else { 2 },
        "opening must schedule the actual offline reader before Send"
    );
    while let Some(job) = jobs.lock().unwrap().pop_front() {
        job();
    }
    super::drain_until(&view, cx, |view, cx| {
        ids.iter().all(|id| {
            view.session_resource(id).is_some_and(|resource| {
                resource.read_with(cx, |resource, _| resource.settings.catalog_loaded)
            })
        })
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        if saved_history {
            assert!(
                window
                    .within("dock-area")
                    .find("session-context-usage")
                    .visible(),
                "saved usage and offline capacity must hydrate the context ring before Send"
            );
        }
    });
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    view.read_with(cx, |view, cx| {
        let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
        for (index, id) in ids.iter().enumerate() {
            assert_eq!(view.saved.metadata.session_owner(id), Some(&workspace));
            let resource = controller.resource(id).unwrap().read(cx);
            assert_eq!(resource.session_id(), id);
            assert_eq!(resource.summary().name.as_deref(), Some("Empty saved tab"));
            assert_eq!(resource.summary().session_file.is_some(), saved_history);
            if saved_history && index == 0 {
                assert_eq!(resource.conversation().history_entries.len(), 1);
                assert_eq!(
                    resource.conversation().history_entries[0].raw,
                    serde_json::from_str::<serde_json::Value>(
                        history_bytes[index].lines().nth(1).unwrap()
                    )
                    .unwrap()
                );
            }
            if saved_history && index == 0 {
                assert_eq!(resource.conversation().context_tokens, Some(40000));
            }
            assert_eq!(resource.drafts().prompt, "unsubmitted draft 中文");
            assert!(resource.settings.catalog_loaded && !resource.settings.catalog_loading);
            assert_eq!(resource.settings.models.len(), 1);
            let selected = resource.settings.displayed().unwrap();
            assert_eq!(selected.model.as_ref().unwrap().id, "a");
            assert_eq!(
                selected
                    .model
                    .as_ref()
                    .unwrap()
                    .metadata
                    .get("contextWindow")
                    .and_then(serde_json::Value::as_u64),
                Some(100000)
            );
            assert_eq!(selected.thinking_level, Some(ThinkingLevel::High));
            assert!(!resource.has_runtime());
            assert_eq!(resource.mounts_conversation(), index == 0);
            if index == 0 {
                assert_eq!(
                    controller
                        .panel(id)
                        .unwrap()
                        .read(cx)
                        .restored_composer_value(cx),
                    "unsubmitted draft 中文",
                    "focused saved composer must hydrate before Send"
                );
            }
        }
        assert!(matches!(
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .dump(cx)
                .center
                .children[0]
                .info,
            PanelSnapshotInfo::Tabs { active_index: 0 }
        ));
        assert!(
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .is_registered(&WorkspaceTabKey::session(ids[0].clone()))
        );
        let mut captured = view.saved.metadata.clone();
        view.capture_selected_workspace_snapshot(&mut captured, cx)
            .unwrap();
        for id in &ids {
            let history = &captured.snapshots[&workspace].sessions[id].history;
            if saved_history {
                assert_eq!(
                    history,
                    &SessionHistoryState::Saved(sessions.join(format!("{}.jsonl", id.0)))
                );
            } else {
                assert_eq!(
                    history,
                    &if explicit {
                        SessionHistoryState::Pathless
                    } else {
                        SessionHistoryState::Unknown
                    }
                );
            }
        }
    });
    assert_eq!(
        std::fs::read_dir(&sessions).unwrap().count(),
        if saved_history { 2 } else { 0 }
    );
    for (id, bytes) in ids.iter().zip(history_bytes) {
        assert_eq!(
            std::fs::read_to_string(sessions.join(format!("{}.jsonl", id.0))).unwrap(),
            bytes
        );
    }
    assert!(!directory.path().join("launches").exists());
    if reenter {
        // Exercise the dock's New Session callback, capture, and both real
        // workspace transitions, including reconstruction after catalog loss.
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("new-session", cx);
        });
        let created = view.read_with(cx, |view, _| {
            view.session_ui.catalog.selected.clone().unwrap()
        });
        while let Some(job) = jobs.lock().unwrap().pop_front() {
            job();
        }
        super::drain_until(&view, cx, |view, cx| {
            view.session_resource(&created)
                .unwrap()
                .read_with(cx, |resource, _| resource.settings.catalog_loaded)
        });
        view.update_in(cx, |view, _, cx| {
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow_mut()
                .settings_intent(
                    &created,
                    crate::sessions::SettingsIntent::Thinking(ThinkingLevel::High),
                    cx,
                );
            view.session_resource(&created)
                .unwrap()
                .update(cx, |resource, cx| {
                    resource.set_name(Some("Dock created".into()));
                    resource.drafts_mut().prompt = "never submitted".into();
                    cx.notify();
                });
        });
        let other = super::begin_test_workspace_switch(&view, cx);
        super::drain_until(&view, cx, |view, _| {
            view.saved.metadata.active_workspace.as_ref() == Some(&other)
        });
        view.update_in(cx, |view, window, cx| {
            view.request_workspace_switch(workspace.clone(), window, cx)
        });
        super::drain_until(&view, cx, |view, _| {
            view.saved.metadata.active_workspace.as_ref() == Some(&workspace)
                && view.session_resource(&created).is_some()
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
        });
        view.read_with(cx, |view, cx| {
            assert_eq!(
                view.saved.metadata.snapshots[&workspace].sessions[&created].history,
                SessionHistoryState::Pathless
            );
            let resource = view
                .session_resource(&created)
                .expect("dock-created empty tab survives workspace re-entry");
            let resource = resource.read(cx);
            assert_eq!(resource.session_id(), &created);
            assert_eq!(
                view.saved.metadata.session_owner(&created),
                Some(&workspace)
            );
            assert_eq!(resource.summary().name.as_deref(), Some("Dock created"));
            assert_eq!(resource.drafts().prompt, "never submitted");
            assert!(resource.mounts_conversation());
            assert!(!resource.has_runtime());
            assert!(resource.summary().session_file.is_none());
            let selection = resource.settings.displayed().unwrap();
            assert_eq!(selection.model.as_ref().unwrap().id, "a");
            assert_eq!(selection.thinking_level, Some(ThinkingLevel::High));
        });
        assert!(!directory.path().join("launches").exists());
        assert_eq!(std::fs::read_dir(&sessions).unwrap().count(), 0);
    }
}

#[gpui_kit::test]
fn legacy_empty_session_restore_without_discovery(cx: &mut TestAppContext) {
    restored_empty(cx, false, false, false, false);
}

#[gpui_kit::test]
fn focused_session_restore_hydrates_reader_and_composer_before_send(cx: &mut TestAppContext) {
    restored_empty(cx, true, false, false, false);
}

#[gpui_kit::test]
fn restored_history_context_ring_hydrates_from_offline_catalog_before_send(
    cx: &mut TestAppContext,
) {
    restored_empty(cx, true, true, false, false);
}

#[gpui_kit::test]
fn explicit_pathless_session_restores_after_scoped_discovery(cx: &mut TestAppContext) {
    restored_empty(cx, false, false, true, false);
}

#[gpui_kit::test]
fn stale_pathless_snapshot_discovers_saved_history_before_opening(cx: &mut TestAppContext) {
    restored_empty(cx, false, true, true, false);
}

#[gpui_kit::test]
fn dock_created_unsent_session_survives_workspace_reentry(cx: &mut TestAppContext) {
    restored_empty(cx, false, false, true, true);
}

#[gpui_kit::test]
fn known_missing_and_corrupt_history_restore_as_saved_read_failures(cx: &mut TestAppContext) {
    for corrupt in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        let (view, store, cx) = startup_fixture(cx, directory.path().join("metadata.json"));
        view.update(cx, |view, _| {
            view.workspace.restore_pending_sessions.clear();
            view.saved.draft_store =
                crate::persistence::DraftStore::for_metadata_path(store.path());
        });
        let id = SessionId::new_provisional();
        let path = directory.path().join("known.jsonl");
        if corrupt {
            std::fs::write(&path, "invalid header\n").unwrap();
        }
        let mut metadata = UiStateV3::default();
        register_test_service(&mut metadata, &service);
        let workspace = metadata.active_workspace.clone().unwrap();
        metadata.assign_session(&workspace, id.clone()).unwrap();
        let snapshot = metadata.snapshots.get_mut(&workspace).unwrap();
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
            SessionWorkspaceState {
                history: SessionHistoryState::Saved(path.clone()),
                prompt_draft: "keep on failure".into(),
                ..Default::default()
            },
        );
        store.save(&metadata).unwrap();
        let jobs = OpeningJobs::default();
        let queued = jobs.clone();
        let result = resolve_startup_metadata(1, &store, Some(directory.path().join("sessions")));
        view.update_in(cx, |view, window, cx| {
            view.opening_controller_factory = Some(Box::new(move |root| SessionController::with_opening_io(RuntimeSupervisor::new(root.join("never-pi")), root, Arc::new(|_| serde_json::from_value(serde_json::json!({"models":[],"capabilities":[],"default":{"thinking":"off"}})).map_err(|error| error.to_string())), queued)));
            view.apply_startup_metadata(result, window, cx);
            assert!(view.session_resource(&id).is_some(), "known saved history opens its reader even when discovery cannot index it");
        });
        while let Some(job) = jobs.lock().unwrap().pop_front() {
            job();
        }
        view.update_in(cx, |view, window, cx| {
            view.poll_updates(window, cx);
        });
        view.read_with(cx, |view, cx| {
            let resource = view.session_resource(&id).unwrap();
            let resource = resource.read(cx);
            assert_eq!(resource.summary().session_file.as_ref(), Some(&path));
            assert_eq!(resource.drafts().prompt, "keep on failure");
            let failure = resource.settings.failure.as_ref().unwrap();
            assert_eq!(failure.kind, crate::sessions::SettingsFailureKind::Read);
            assert!(failure.detail.contains(if corrupt {
                "Invalid Pi session header"
            } else {
                "Could not read"
            }));
            assert!(!resource.has_runtime());
        });
        assert_eq!(path.exists(), corrupt);
        if corrupt {
            assert_eq!(std::fs::read_to_string(path).unwrap(), "invalid header\n");
        }
    }
}
