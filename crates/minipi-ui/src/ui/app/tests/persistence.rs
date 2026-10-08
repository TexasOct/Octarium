use super::{
    AppView, CLOSE_PERSISTENCE_UNAVAILABLE, CloseDecision, CloseFlush, CloseFlushOutcome,
    ClosePhase, CloseRequest, Duration, Instant, RuntimeState, SessionShutdown, TestAppContext,
    ThemePreset, UiStateV3, attach_fake_pi, close_fixture, close_flush_fixture, drain_until,
    init_themed_app, install_close_persistence, install_fake_pi, mount_test_session_dock,
    open_idle_session, thread, wait_for_file,
};

use gpui_kit::test::TestWindowExt as _;

#[gpui_kit::test]
fn selected_panel_end_uses_product_close_coordinator(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let (view, cx) = cx.add_window_view(AppView::new);
    view.update_in(cx, |view, _, _| view.saved.startup_metadata_request = None);
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "panel-end");
    mount_test_session_dock(&view, cx);
    view.update_in(cx, |view, window, cx| {
        // Bind and select the retained dormant panel without starting a real Pi.
        view.bind_session_panel(&id, window, cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("session-end", cx);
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
            view.shell.banner.as_deref(),
            Some("Saved settings cannot change while the window is closing")
        );
    });

    cx.run_until_parked();

    view.read_with(cx, |view, _| {
        assert!(view.shutdown.window_remove_scheduled);
        // Amber differs from the default Teal: its preference write is
        // revision 1; the explicit close-boundary snapshot is revision 2.
        assert_eq!(
            view.shutdown.close_flush,
            CloseFlush::Settled(CloseFlushOutcome::Persisted { revision: 2 })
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
            revision, 2,
            "revision 1 selected Amber; the stale snapshot follows"
        );
        assert_eq!(view.saved.metadata.theme_preset, ThemePreset::Amber);
    });

    assert!(!cx.simulate_close());
    cx.run_until_parked();

    view.read_with(cx, |view, _| {
        assert!(view.shutdown.window_remove_scheduled);
        assert_eq!(
            view.shutdown.close_flush,
            CloseFlush::Settled(CloseFlushOutcome::Persisted { revision: 3 }),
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
            view.shell.banner.as_deref(),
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
    // the branch directly so the assertions below can still read the shell.
    view.update_in(cx, |view, window, cx| {
        view.begin_close_persistence(window, cx);
    });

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
            view.shell.banner.as_deref(),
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
            view.shell.banner.as_deref(),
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
    view.read_with(cx, |view, _| {
        assert!(view.shutdown.window_remove_scheduled);
        assert_eq!(
            view.shutdown.close_flush,
            CloseFlush::Settled(CloseFlushOutcome::Persisted { revision: 2 })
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
