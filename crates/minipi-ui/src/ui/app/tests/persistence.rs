use super::{
    CLOSE_PERSISTENCE_UNAVAILABLE, CloseDecision, CloseFlush, CloseFlushOutcome, ClosePhase,
    CloseRequest, Duration, Instant, RuntimeState, SessionShutdown, TestAppContext, ThemePreset,
    UiStateV3, attach_fake_pi, close_fixture, close_flush_fixture, drain_until, init_themed_app,
    install_close_persistence, install_fake_pi, mount_test_session_dock, open_idle_session, thread,
    wait_for_file,
};

use gpui_kit::test::TestWindowExt as _;

pub(super) fn wait_native_removal(
    view: &gpui_kit::Entity<crate::ui::app::AppView>,
    cx: &mut gpui_kit::VisualTestContext,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !view.read_with(cx, |view, _| view.shutdown.window_remove_scheduled) {
        assert!(
            Instant::now() < deadline,
            "actual owner did not join before native removal"
        );
        super::run_ready_tasks(cx);
        cx.run_until_parked();
        cx.background_executor
            .advance_clock(Duration::from_millis(2));
        thread::yield_now();
    }
}

#[gpui_kit::test]
fn selected_panel_end_uses_product_close_coordinator(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    view.update_in(cx, |view, _, _| view.saved.startup_metadata_request = None);
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "panel-end");
    mount_test_session_dock(&view, cx);
    view.update_in(cx, |view, window, cx| {
        // Bind and select the retained dormant panel without starting a real Pi.
        view.bind_session_panel(&id, window, cx);
    });
    cx.update(|window, cx| window.render_frame(cx));
    view.update_in(cx, |view, _, cx| {
        view.request_session_close(&id, cx);
    });
    drain_until(&view, cx, |view, _| {
        !view
            .session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .is_open(&id)
    });
}

#[gpui_kit::test]
fn native_session_close_precedes_persistence_flush(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (view, _store, cx) = close_flush_fixture(cx, directory.path().join("ui-state.json"));
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "native-idle");
    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
        assert!(
            !view
                .session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
        assert!(
            !view.session_ui.catalog.sessions.contains_key(&id)
                || matches!(
                    view.shutdown.session_shutdown,
                    SessionShutdown::Stopping { .. }
                )
        );
        assert!(matches!(
            view.shutdown.close_flush,
            CloseFlush::Running | CloseFlush::Settled(_)
        ));
    });
}

#[cfg(unix)]
#[gpui_kit::test]
fn confirmed_child_a_cancelled_b_does_not_request_c_or_flush(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let (view, store, cx) = close_flush_fixture(cx, root.join("ui-state.json"));
    install_fake_pi(&view, cx, root);
    let a = open_idle_session(&view, cx, root.to_path_buf(), "a");
    let b = open_idle_session(&view, cx, root.to_path_buf(), "b");
    let c = open_idle_session(&view, cx, root.to_path_buf(), "c");
    attach_fake_pi(&view, cx, &a, root);
    for id in [&b, &c] {
        let resource = view.read_with(cx, |view, _| view.session_resource(id).unwrap());
        resource.update(cx, |resource, _| {
            resource.set_runtime_state(RuntimeState::Running)
        });
    }
    assert!(!cx.simulate_close());
    view.update_in(cx, |view, window, cx| {
        view.decide_session_close(&a, true, window, cx)
    });
    view.read_with(cx, |view, _| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(id), .. } if id == &b));
            assert!(view.session_ui.sessions.as_ref().unwrap().borrow().is_open(&a));
            assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        });
    view.update_in(cx, |view, window, cx| {
        view.decide_session_close(&b, false, window, cx)
    });
    wait_for_file(&root.join("exited"));
    let deadline = Instant::now() + Duration::from_secs(5);
    while view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .is_open(&a)
    }) {
        assert!(
            Instant::now() < deadline,
            "A's stop acknowledgement was not drained"
        );
        view.update_in(cx, |view, window, cx| {
            view.poll_updates(window, cx);
        });
        thread::yield_now();
    }
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        view.poll_updates(window, cx);
    });
    view.read_with(cx, |view, _| {
        let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
        assert!(!controller.is_open(&a));
        assert!(controller.is_open(&b) && controller.is_open(&c));
        for id in [&b, &c] {
            assert_eq!(
                view.session_resource(id)
                    .unwrap()
                    .read_with(cx, |resource, _| resource.close_phase()),
                ClosePhase::Open
            );
            assert!(!view.shutdown.closing_sessions.contains(id));
        }
        assert!(!view.is_closing());
        assert!(view.saved.persistence.is_some());
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        assert!(!view.shutdown.window_remove_scheduled);
    });
    assert!(
        !store.path().exists(),
        "the cancelled close cannot flush the snapshot"
    );
}

#[gpui_kit::test]
fn native_close_persists_long_debounce_snapshot_before_removing_window(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (view, store, cx) = close_flush_fixture(cx, directory.path().join("ui-state.json"));
    assert!(
        !store.path().exists(),
        "a 30s debounce must not have written the scheduled snapshot yet"
    );

    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Running));
        assert!(
            view.saved.persistence.is_none(),
            "the close path takes ownership of the coordinator"
        );
        assert!(!view.shutdown.window_remove_scheduled);
    });

    // Persisted state is frozen as soon as close starts. This must not
    // mutate the in-memory preset and then claim that the older Amber
    // revision represents the latest state.
    view.update_in(cx, |view, window, cx| {
        view.select_theme_preset(ThemePreset::Rose, window, cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.theme_preset, ThemePreset::Amber);
        assert_eq!(
            view.shell.latest_banner(),
            Some("Saved settings cannot change while the window is closing")
        );
    });

    cx.run_until_parked();

    wait_native_removal(&view, cx);

    view.read_with(cx, |view, _| {
        assert!(view.shutdown.window_remove_scheduled);
        // Theme selections are written to the activated client document, not
        // the legacy coordinator, so the close-boundary snapshot is the only
        // legacy revision: revision 1.
        assert_eq!(
            view.shutdown.close_flush,
            CloseFlush::Settled(CloseFlushOutcome::Persisted { revision: 1 })
        );
        // The snapshot is already on disk at the moment removal is queued.
        assert_eq!(store.load_or_recover().0.theme_preset, ThemePreset::Amber);
    });
}

/// The close path schedules its own final snapshot, so the revision that
/// reaches disk is the close boundary and not an older pending revision.
#[gpui_kit::test]
fn native_close_persists_the_explicitly_scheduled_final_revision(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (view, store, cx) = close_flush_fixture(cx, directory.path().join("ui-state.json"));

    // Overtake the pending snapshot with a distinguishable stale one. If the
    // close path flushed "whatever was pending", Violet would reach disk.
    // A theme selection no longer schedules a legacy revision, so this stale
    // snapshot is the first one.
    view.update_in(cx, |view, _, _| {
        let stale = UiStateV3 {
            theme_preset: ThemePreset::Violet,
            ..view.saved.metadata.clone()
        };
        let revision = view
            .saved
            .persistence
            .as_mut()
            .expect("the close fixture installs the coordinator")
            .schedule(stale)
            .unwrap();
        assert_eq!(
            revision, 1,
            "a theme selection writes to the client document, so the stale legacy snapshot is first"
        );
        assert_eq!(view.saved.metadata.theme_preset, ThemePreset::Amber);
    });

    assert!(!cx.simulate_close());
    cx.run_until_parked();
    wait_native_removal(&view, cx);

    view.read_with(cx, |view, _| {
        assert!(view.shutdown.window_remove_scheduled);
        assert_eq!(
            view.shutdown.close_flush,
            CloseFlush::Settled(CloseFlushOutcome::Persisted { revision: 2 }),
            "the close boundary must be its own revision after the stale snapshot"
        );
        assert_eq!(view.saved.metadata.theme_preset, ThemePreset::Amber);
        // The close revision is on disk before removal runs: the stale
        // pending revision lost.
        assert_eq!(store.load_or_recover().0.theme_preset, ThemePreset::Amber);
    });
}

#[gpui_kit::test]
fn native_close_reports_persistence_failure_and_still_removes_window(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let blocked = directory.path().join("blocked");
    std::fs::write(&blocked, "not a directory").unwrap();
    let (view, _store, cx) = close_flush_fixture(cx, blocked.join("ui-state.json"));

    assert!(!cx.simulate_close());
    cx.run_until_parked();
    wait_native_removal(&view, cx);

    view.read_with(cx, |view, _| {
        assert!(view.shutdown.window_remove_scheduled);
        let CloseFlush::Settled(CloseFlushOutcome::Failed { reason }) = &view.shutdown.close_flush
        else {
            panic!(
                "expected a reported persistence failure, got {:?}",
                view.shutdown.close_flush
            );
        };
        assert!(
            reason.contains("GUI metadata"),
            "unexpected reason: {reason}"
        );
        assert_eq!(
            view.shell.latest_banner(),
            Some(format!("Could not save GUI metadata: {reason}").as_str())
        );
    });
}

/// A missing coordinator must report a real failure instead of claiming a
/// fabricated revision-`0` success, and removal is still queued.
#[gpui_kit::test]
fn native_close_without_a_coordinator_reports_failure_and_removes_window(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (view, _store, cx) = close_flush_fixture(cx, directory.path().join("ui-state.json"));
    view.update_in(cx, |view, _, _| {
        view.saved.persistence = None;
    });

    // The unavailable-worker branch settles and queues removal in one step,
    // which removes the test window during the close callback itself. Drive
    // branch directly so the assertions below can still read the shell.
    view.update_in(cx, |view, window, cx| {
        view.begin_close_persistence(window, cx);
    });

    // The actual owner joins before removal, including a writer refusal.
    wait_native_removal(&view, cx);

    view.read_with(cx, |view, _| {
        assert!(view.shutdown.window_remove_scheduled);
        let CloseFlush::Settled(CloseFlushOutcome::Failed { reason }) = &view.shutdown.close_flush
        else {
            panic!(
                "an unavailable worker must not report success, got {:?}",
                view.shutdown.close_flush
            );
        };
        assert_eq!(reason, CLOSE_PERSISTENCE_UNAVAILABLE);
        assert_eq!(
            view.shell.latest_banner(),
            Some(format!("Could not save GUI metadata: {CLOSE_PERSISTENCE_UNAVAILABLE}").as_str())
        );
    });
}

/// A final schedule that fails against a live coordinator reports the same
/// failure path instead of pretending the close boundary was persisted.
#[gpui_kit::test]
fn native_close_reports_a_failed_final_schedule(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (view, _store, cx) = close_flush_fixture(cx, directory.path().join("ui-state.json"));
    view.update_in(cx, |view, _, _| {
        // Shut the worker down and keep the coordinator handle, so the final
        // schedule fails on a dead command channel rather than a missing one.
        view.saved
            .persistence
            .as_mut()
            .expect("the close fixture installs the coordinator")
            .shutdown(Duration::from_secs(2))
            .expect("the idle worker shuts down cleanly");
    });

    view.update_in(cx, |view, window, cx| {
        view.begin_close_persistence(window, cx);
    });

    wait_native_removal(&view, cx);

    view.read_with(cx, |view, _| {
        assert!(view.shutdown.window_remove_scheduled);
        let CloseFlush::Settled(CloseFlushOutcome::Failed { reason }) = &view.shutdown.close_flush
        else {
            panic!(
                "a failed final schedule must not report success, got {:?}",
                view.shutdown.close_flush
            );
        };
        assert!(reason.contains("shut down"), "unexpected reason: {reason}");
        assert_eq!(
            view.shell.latest_banner(),
            Some(format!("Could not save GUI metadata: {reason}").as_str())
        );
    });
}

#[gpui_kit::test]
fn native_close_starts_one_final_flush_for_repeated_close_requests(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (view, store, cx) = close_flush_fixture(cx, directory.path().join("ui-state.json"));

    assert!(!cx.simulate_close());
    // A repeated native close request while the flush is in flight must not
    // start a second flush or take a second coordinator.
    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Running));
        assert!(view.saved.persistence.is_none());
        assert!(!view.shutdown.window_remove_scheduled);
    });

    cx.run_until_parked();
    wait_native_removal(&view, cx);
    view.read_with(cx, |view, _| {
        assert!(view.shutdown.window_remove_scheduled);
        // The theme selection writes to the client document, so the close
        // boundary is the only legacy revision.
        assert_eq!(
            view.shutdown.close_flush,
            CloseFlush::Settled(CloseFlushOutcome::Persisted { revision: 1 })
        );
    });
    assert_eq!(store.load_or_recover().0.theme_preset, ThemePreset::Amber);
}

/// `finish_close_persistence` accepts a completion only while a flush is
/// running, so a duplicated or late completion leaves settled close state
/// and the single queued window removal untouched.

#[test]
fn only_a_running_close_flush_accepts_a_completion() {
    assert!(!CloseFlush::Idle.is_running());
    assert!(CloseFlush::Running.is_running());
    assert!(!CloseFlush::Settled(CloseFlushOutcome::Persisted { revision: 1 }).is_running());
    assert!(
        !CloseFlush::Settled(CloseFlushOutcome::Failed {
            reason: "late".into()
        })
        .is_running()
    );
}

#[gpui_kit::test]
fn workspace_capture_records_open_session_name_draft_and_selection(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    view.update_in(cx, |view, _, _| view.saved.startup_metadata_request = None);
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "captured");
    mount_test_session_dock(&view, cx);
    view.update_in(cx, |view, window, cx| {
        view.bind_session_panel(&id, window, cx);
        let resource = view.session_resource(&id).unwrap();
        resource.update(cx, |resource, cx| {
            resource.set_name(Some("Captured name".into()));
            resource.drafts_mut().prompt = "draft text".into();
            resource.settings.local = Some(
                crate::pi::protocol::decode_selection(serde_json::json!({
                    "sessionId":"captured",
                    "model":{"provider":"p","id":"m","name":"Model","reasoning":true},
                    "thinkingLevel":"high"
                }))
                .unwrap(),
            );
            resource.settings.local_explicit = true;
            cx.notify();
        });
    });
    view.read_with(cx, |view, cx| {
        let mut candidate = view.saved.metadata.clone();
        view.capture_selected_workspace_snapshot(&mut candidate, cx)
            .unwrap();
        let workspace = view.saved.metadata.active_workspace.clone().unwrap();
        let record = candidate.snapshots[&workspace].sessions.get(&id).unwrap();
        assert_eq!(record.name.as_deref(), Some("Captured name"));
        assert_eq!(record.prompt_draft, "draft text");
        let model = record.model.as_ref().unwrap();
        assert_eq!((model.provider.as_str(), model.id.as_str()), ("p", "m"));
        assert!(model.reasoning);
        assert_eq!(
            record.thinking_level,
            Some(crate::pi::protocol::ThinkingLevel::High)
        );
    });
}

#[gpui_kit::test]
fn restored_session_workspace_state_seeds_name_draft_and_selection(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    view.update_in(cx, |view, _, _| view.saved.startup_metadata_request = None);
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "restored");
    view.update_in(cx, |view, _, cx| {
        let workspace = view.saved.metadata.active_workspace.clone().unwrap();
        view.saved
            .metadata
            .snapshots
            .get_mut(&workspace)
            .unwrap()
            .sessions
            .insert(
                id.clone(),
                crate::workspaces::dock::SessionWorkspaceState {
                    history: Default::default(),
                    name: Some("Restored name".into()),
                    prompt_draft: "restored draft".into(),
                    model: Some(crate::workspaces::dock::SessionModelState {
                        provider: "p".into(),
                        id: "m".into(),
                        name: "Model".into(),
                        reasoning: true,
                    }),
                    thinking_level: Some(crate::pi::protocol::ThinkingLevel::High),
                },
            );
        let resource = view.session_resource(&id).unwrap();
        resource.update(cx, |resource, cx| {
            resource.set_name(None);
            cx.notify();
        });
        view.apply_restored_session_state(&id, cx);
    });
    view.read_with(cx, |view, cx| {
        let resource = view.session_resource(&id).unwrap();
        let resource = resource.read(cx);
        assert_eq!(resource.summary().name.as_deref(), Some("Restored name"));
        assert_eq!(resource.drafts().prompt, "restored draft");
        let local = resource.settings.local.as_ref().unwrap();
        assert_eq!(local.model.as_ref().unwrap().id, "m");
        assert_eq!(
            local.thinking_level,
            Some(crate::pi::protocol::ThinkingLevel::High)
        );
        assert!(resource.settings.local_explicit);
    });
}

#[gpui_kit::test]
fn native_close_flushes_the_snapshot_only_after_dirty_file_teardown(cx: &mut TestAppContext) {
    let (directory, view, surface, alpha, beta, cx) = close_fixture(cx);
    let store = install_close_persistence(&view, cx, directory.path().join("ui-state.json"));
    view.update_in(cx, |view, window, cx| {
        view.select_theme_preset(ThemePreset::Amber, window, cx);
    });

    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
        assert_eq!(view.file_ui.closing_file_id.as_ref(), Some(&alpha));
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        assert!(
            view.saved.persistence.is_some(),
            "the final flush must wait for dirty-file teardown"
        );
    });

    surface.update_in(cx, |surface, window, cx| {
        assert_eq!(
            surface.resolve_close(&alpha, CloseDecision::Save, window, cx),
            CloseRequest::Deferred
        );
    });
    surface.update_in(cx, |surface, window, cx| {
        surface.complete_manual_io(window, cx)
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert_eq!(view.file_ui.closing_file_id.as_ref(), Some(&beta));
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
    });

    surface.update_in(cx, |surface, window, cx| {
        assert_eq!(
            surface.resolve_close(&beta, CloseDecision::Discard, window, cx),
            CloseRequest::Ready
        );
    });
    cx.run_until_parked();

    wait_native_removal(&view, cx);
    view.read_with(cx, |view, _| {
        assert!(view.shutdown.window_remove_scheduled);
        assert!(matches!(
            view.shutdown.close_flush,
            CloseFlush::Settled(CloseFlushOutcome::Persisted { .. })
        ));
    });
    assert_eq!(store.load_or_recover().0.theme_preset, ThemePreset::Amber);
}

#[gpui_kit::test]
fn cancelled_dirty_close_allows_persisted_settings_to_change_again(cx: &mut TestAppContext) {
    let (_directory, view, surface, alpha, _beta, cx) = close_fixture(cx);

    assert!(!cx.simulate_close());
    surface.update_in(cx, |surface, window, cx| {
        assert_eq!(
            surface.resolve_close(&alpha, CloseDecision::Cancel, window, cx),
            CloseRequest::Cancelled
        );
    });
    cx.run_until_parked();

    view.update_in(cx, |view, window, cx| {
        assert!(!view.is_closing());
        view.select_theme_preset(ThemePreset::Green, window, cx);
    });
    assert_eq!(
        view.read_with(cx, |view, _| view.saved.metadata.theme_preset),
        ThemePreset::Green
    );
}

#[gpui_kit::test]
fn native_close_keeps_open_session_tabs_in_the_final_snapshot(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (view, store, cx) = close_flush_fixture(cx, directory.path().join("ui-state.json"));
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "kept");
    mount_test_session_dock(&view, cx);
    view.update_in(cx, |view, window, cx| {
        view.bind_session_panel(&id, window, cx);
    });
    assert!(!cx.simulate_close());
    cx.run_until_parked();
    wait_native_removal(&view, cx);
    view.read_with(cx, |view, _| {
        assert!(view.shutdown.window_remove_scheduled);
    });
    let metadata = store.load_or_recover().0;
    let workspace = metadata.active_workspace.clone().unwrap();
    let snapshot = &metadata.snapshots[&workspace];
    let mut has_session = false;
    fn walk(node: &crate::workspaces::dock::PanelSnapshot, found: &mut bool) {
        match &node.info {
            crate::workspaces::dock::PanelSnapshotInfo::Panel(value) => {
                if matches!(
                    crate::domain::workspace::decode_panel_payload(value),
                    Ok(crate::domain::workspace::DecodedPanelPayload::Known(
                        crate::domain::workspace::WorkspacePanelPayload::Session(_)
                    ))
                ) {
                    *found = true;
                }
            }
            _ => node.children.iter().for_each(|child| walk(child, found)),
        }
    }
    walk(&snapshot.dock.center, &mut has_session);
    assert!(
        has_session,
        "the final close snapshot must retain the open session tab"
    );
    assert_eq!(
        snapshot
            .sessions
            .get(&id)
            .and_then(|state| state.name.as_deref()),
        Some("kept")
    );
}
