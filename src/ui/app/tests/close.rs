use super::{
    AppView, CloseDecision, CloseFlush, CloseFlushOutcome, ClosePhase, CloseRequest, Duration,
    Instant, RuntimeState, SessionShutdown, TestAppContext, ThemePreset, WorkspaceFileId,
    arm_pending_startup, attach_fake_pi, close_fixture, close_flush_fixture, init_themed_app,
    install_close_persistence, install_fake_pi, open_idle_session, register_window_close_handler,
    thread, wait_for_file,
};

use gpui_kit::test::TestWindowExt as _;

#[gpui_kit::test]
fn dock_dormant_session_close_control_releases_resource_and_panel(cx: &mut TestAppContext) {
    let (directory, view, _surface, _alpha, _beta, cx) = close_fixture(cx);
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "dock-dormant");
    view.update_in(cx, |view, window, cx| {
        view.bind_session_panel(&id, window, cx)
    });
    let (panel, resource) = view.read_with(cx, |view, _| {
        let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
        (
            controller.panel(&id).unwrap().clone(),
            view.session_resource(&id).unwrap(),
        )
    });
    let close_id = ("workspace-tab-close", panel.entity_id());
    let panel_weak = panel.downgrade();
    let resource_weak = resource.downgrade();
    drop(panel);
    drop(resource);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(close_id, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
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
            !view
                .workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .is_registered(&crate::domain::workspace::WorkspaceTabKey::session(id))
        );
    });
    assert!(panel_weak.upgrade().is_none());
    assert!(resource_weak.upgrade().is_none());
}

#[cfg(unix)]
#[gpui_kit::test]
fn dock_active_session_controls_cancel_then_stop_wait_for_ack(cx: &mut TestAppContext) {
    let (directory, view, _surface, _alpha, _beta, cx) = close_fixture(cx);
    let root = directory.path();
    install_fake_pi(&view, cx, root);
    let id = open_idle_session(&view, cx, root.to_path_buf(), "dock-active");
    attach_fake_pi(&view, cx, &id, root);
    let resource_weak = view.read_with(cx, |view, _| {
        view.session_resource(&id).unwrap().downgrade()
    });
    view.update_in(cx, |view, window, cx| {
        view.bind_session_panel(&id, window, cx)
    });
    let panel = view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .panel(&id)
            .unwrap()
            .clone()
    });
    let close_id = ("workspace-tab-close", panel.entity_id());
    let weak = panel.downgrade();
    drop(panel);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(close_id, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("session-close-cancel", cx);
    });
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .is_open(&id)
    }));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(close_id, cx);
        window.render_frame(cx);
        window.click("session-stop-and-close", cx);
    });
    assert!(view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .is_open(&id)
    }));
    assert!(weak.upgrade().is_some());
    assert!(matches!(
        resource_weak
            .upgrade()
            .unwrap()
            .read_with(cx, |resource, _| resource.close_phase()),
        ClosePhase::Stopping { generation: 1, .. }
    ));
    wait_for_file(&root.join("exited"));
    let deadline = Instant::now() + Duration::from_secs(5);
    while view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .is_open(&id)
    }) {
        assert!(
            Instant::now() < deadline,
            "tab stop acknowledgement was not drained"
        );
        view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
        thread::yield_now();
    }
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(weak.upgrade().is_none());
    assert!(resource_weak.upgrade().is_none());
}

#[gpui_kit::test]
fn dock_file_close_control_cancel_then_discard_releases_only_target(cx: &mut TestAppContext) {
    let (_directory, view, surface, alpha, beta, cx) = close_fixture(cx);
    let panel = surface.read_with(cx, |surface, _| surface.panel(&alpha).unwrap());
    let weak = panel.downgrade();
    let close_id = ("workspace-tab-close", panel.entity_id());
    drop(panel);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(close_id, cx);
    });
    cx.run_until_parked();
    assert!(!view.read_with(cx, |view, _| view.file_ui.file_close_requested));
    assert!(surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("file-close-cancel", cx);
    });
    cx.run_until_parked();
    assert!(surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(close_id, cx);
        window.render_frame(cx);
        window.click("file-close-discard", cx);
    });
    cx.run_until_parked();
    assert!(!surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
    assert!(surface.read_with(cx, |surface, cx| surface.is_open(&beta, cx)));
    assert!(weak.upgrade().is_none());
    view.read_with(cx, |view, _| {
        let dock = view.workspace.workspace_dock.as_ref().unwrap();
        assert!(!dock.is_registered(&crate::domain::workspace::WorkspaceTabKey::file(alpha)));
        assert!(dock.is_registered(&crate::domain::workspace::WorkspaceTabKey::file(beta)));
    });
}

#[gpui_kit::test]
fn dock_file_close_control_save_retains_tab_until_write_completes(cx: &mut TestAppContext) {
    let (directory, view, surface, alpha, _beta, cx) = close_fixture(cx);
    let panel = surface.read_with(cx, |surface, _| surface.panel(&alpha).unwrap());
    let close_id = ("workspace-tab-close", panel.entity_id());
    let weak = panel.downgrade();
    drop(panel);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(close_id, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("file-close-save", cx);
    });
    assert!(surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
    assert!(weak.upgrade().is_some());
    surface.update_in(cx, |surface, window, cx| {
        surface.complete_manual_io(window, cx)
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(!surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
    assert!(weak.upgrade().is_none());
    assert_eq!(
        std::fs::read_to_string(directory.path().join("alpha.rs")).unwrap(),
        "changed alpha\n"
    );
    view.read_with(cx, |view, _| {
        assert!(
            !view
                .workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .is_registered(&crate::domain::workspace::WorkspaceTabKey::file(alpha))
        )
    });
}

#[gpui_kit::test]
fn dock_clean_inactive_file_close_control_preserves_selected_tab(cx: &mut TestAppContext) {
    let (_directory, view, surface, alpha, beta, cx) = close_fixture(cx);
    surface.update_in(cx, |surface, window, cx| {
        surface.save_for_test(&alpha, window, cx);
        surface.complete_manual_io(window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        view.open_file_panel(&surface, &beta, window, cx)
    });
    let panel = surface.read_with(cx, |surface, _| surface.panel(&alpha).unwrap());
    let close_id = ("workspace-tab-close", panel.entity_id());
    drop(panel);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(close_id, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(!surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
    assert_eq!(
        surface.read_with(cx, |surface, _| surface.active_file().cloned()),
        Some(beta)
    );
    cx.update(|window, _| assert!(window.try_find("file-decision").is_none()));
    view.read_with(cx, |view, cx| {
        let live = view.workspace.workspace_dock.as_ref().unwrap().dump(cx);
        let id = view.saved.metadata.active_workspace.as_ref().unwrap();
        assert_eq!(view.saved.metadata.snapshots[id].dock, live);
    });
}

#[gpui_kit::test]
fn native_close_waits_for_startup_metadata_before_deciding(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(AppView::new);
    arm_pending_startup(&view, cx);
    cx.update(|window, cx| {
        register_window_close_handler(view.downgrade(), window, cx);
    });

    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
        assert!(view.file_ui.file_close_requested);
        assert!(view.file_ui.closing_file_id.is_none());
        assert!(!view.shutdown.window_remove_scheduled);
    });
}

#[gpui_kit::test]
fn file_cancel_does_not_enter_session_shutdown(cx: &mut TestAppContext) {
    let (directory, view, surface, alpha, _beta, cx) = close_fixture(cx);
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "keep-open");
    assert!(!cx.simulate_close());
    surface.update_in(cx, |surface, window, cx| {
        assert_eq!(
            surface.resolve_close(&alpha, CloseDecision::Cancel, window, cx),
            CloseRequest::Cancelled
        );
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(!view.is_closing());
        assert_eq!(view.shutdown.session_shutdown, SessionShutdown::Idle);
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
    });
}

#[gpui_kit::test]
fn controller_only_session_is_included_before_native_persistence(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (view, _store, cx) = close_flush_fixture(cx, directory.path().join("ui-state.json"));
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "controller-only");
    view.update_in(cx, |view, _, _| {
        view.session_ui.catalog.sessions.remove(&id);
        view.session_ui
            .catalog
            .active_order
            .retain(|item| item != &id);
        view.session_ui.catalog.selected = None;
    });
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    resource.update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Running)
    });
    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
            assert!(view.session_ui.sessions.as_ref().unwrap().borrow().is_open(&id));
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(pending), .. } if pending == &id));
            assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
            assert!(view.saved.persistence.is_some());
            assert!(!view.shutdown.window_remove_scheduled);
            assert!(!view.shutdown.closing_sessions.is_empty());
        });
}

#[cfg(unix)]
#[gpui_kit::test]
fn controller_only_child_is_reaped_before_final_persistence(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let (view, store, cx) = close_flush_fixture(cx, root.join("ui-state.json"));
    install_fake_pi(&view, cx, root);
    let id = open_idle_session(&view, cx, root.to_path_buf(), "controller-only-child");
    attach_fake_pi(&view, cx, &id, root);
    let pid: i32 = std::fs::read_to_string(root.join("pid"))
        .unwrap()
        .parse()
        .unwrap();
    view.update_in(cx, |view, _, _| {
        view.session_ui.catalog.sessions.remove(&id);
        view.session_ui
            .catalog
            .active_order
            .retain(|candidate| candidate != &id);
        view.session_ui.catalog.selected = None;
        assert!(!view.shutdown.closing_sessions.contains(&id));
    });
    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(pending), .. } if pending == &id));
            assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
            assert!(view.saved.persistence.is_some());
            assert!(!view.shutdown.window_remove_scheduled);
        });
    view.update_in(cx, |view, window, cx| {
        view.decide_session_close(&id, true, window, cx)
    });
    view.read_with(cx, |view, _| {
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        assert!(view.saved.persistence.is_some());
    });
    // The marker comes from the child after stdin closes. Only the
    // controller's matching stop outcome may then advance the shell.
    wait_for_file(&root.join("exited"));
    let deadline = Instant::now() + Duration::from_secs(5);
    while view.read_with(cx, |view, _| view.saved.persistence.is_some()) {
        assert!(
            Instant::now() < deadline,
            "stop acknowledgement did not reach AppView"
        );
        view.update_in(cx, |view, window, cx| {
            view.poll_updates(window, cx);
        });
        thread::yield_now();
    }
    assert_eq!(
        unsafe { libc::kill(pid, 0) },
        -1,
        "child must be reaped before final flush"
    );
    cx.run_until_parked();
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
        assert!(matches!(
            view.shutdown.close_flush,
            CloseFlush::Settled(CloseFlushOutcome::Persisted { .. })
        ));
        assert!(view.shutdown.window_remove_scheduled);
    });
    assert!(store.path().exists());
}

#[gpui_kit::test]
fn native_close_waits_for_generation_ack_before_persistence(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (view, _store, cx) = close_flush_fixture(cx, directory.path().join("ui-state.json"));
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "attached-idle");
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    resource.update(cx, |resource, _| {
        resource.attach_runtime(1).unwrap();
        resource.set_runtime_state(RuntimeState::Idle);
    });

    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
        assert!(matches!(
            view.shutdown.session_shutdown,
            SessionShutdown::Stopping { .. }
        ));
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        assert!(
            view.saved.persistence.is_some(),
            "finalization cannot start before the matching stop acknowledgement"
        );
    });
    // The test deliberately attached a resource lease without a real
    // RuntimeSupervisor process. A NotRunning result is not a generation
    // acknowledgement, so the controller must retain the resource and
    // the shell must not finalize metadata on this false-positive path.
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        assert!(view.saved.persistence.is_some());
    });
}

#[gpui_kit::test]
fn native_session_close_cancel_keeps_active_resource_and_unfreezes_settings(
    cx: &mut TestAppContext,
) {
    let directory = tempfile::tempdir().unwrap();
    let (view, _store, cx) = close_flush_fixture(cx, directory.path().join("ui-state.json"));
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "native-cancel");
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    resource.update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Running)
    });
    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(pending), .. } if pending == &id));
            assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        });
    view.update_in(cx, |view, window, cx| {
        view.decide_session_close(&id, false, window, cx);
    });
    view.update_in(cx, |view, window, cx| {
        assert!(!view.is_closing());
        view.select_theme_preset(ThemePreset::Green, window, cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.theme_preset, ThemePreset::Green);
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.runtime_state().clone()),
            RuntimeState::Running
        );
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
    });
}

#[gpui_kit::test]
fn confirmed_a_cancelled_b_leaves_c_untouched(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (view, _store, cx) = close_flush_fixture(cx, directory.path().join("ui-state.json"));
    let a = open_idle_session(&view, cx, directory.path().to_path_buf(), "a");
    let b = open_idle_session(&view, cx, directory.path().to_path_buf(), "b");
    let c = open_idle_session(&view, cx, directory.path().to_path_buf(), "c");
    for id in [&a, &b, &c] {
        let resource = view.read_with(cx, |view, _| view.session_resource(id).unwrap());
        resource.update(cx, |resource, _| {
            resource.set_runtime_state(RuntimeState::Running)
        });
    }
    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(id), .. } if id == &a));
        });
    view.update_in(cx, |view, window, cx| {
        view.decide_session_close(&a, true, window, cx)
    });
    view.read_with(cx, |view, _| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(id), .. } if id == &b));
        });
    view.update_in(cx, |view, window, cx| {
        view.decide_session_close(&b, false, window, cx)
    });
    view.read_with(cx, |view, _| {
        assert!(!view.is_closing());
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
        assert!(!controller.is_open(&a));
        assert!(controller.is_open(&b) && controller.is_open(&c));
        assert!(matches!(
            view.session_resource(&c)
                .unwrap()
                .read_with(cx, |resource, _| resource.close_phase()),
            crate::ui::sessions::resource::ClosePhase::Open
        ));
    });
    view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(!view.is_closing());
        let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
        assert!(controller.is_open(&b) && controller.is_open(&c));
        for id in [&b, &c] {
            assert_eq!(
                view.session_resource(id)
                    .unwrap()
                    .read_with(cx, |resource, _| resource.close_phase()),
                ClosePhase::Open
            );
        }
        assert!(
            !view.shutdown.closing_sessions.contains(&b)
                && !view.shutdown.closing_sessions.contains(&c)
        );
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        assert!(view.saved.persistence.is_some());
        assert!(!view.shutdown.window_remove_scheduled);
    });
}

#[gpui_kit::test]
fn native_cancel_preserves_files_surface_and_leaves_c_untouched(cx: &mut TestAppContext) {
    let (_directory, view, surface, alpha, beta, cx) = close_fixture(cx);
    let root = view.read_with(cx, |view, _| view.workspace.workspace_root.clone().unwrap());
    let a = open_idle_session(&view, cx, root.clone(), "n-a");
    let b = open_idle_session(&view, cx, root.clone(), "n-b");
    let c = open_idle_session(&view, cx, root, "n-c");
    for id in [&a, &b, &c] {
        let resource = view.read_with(cx, |view, _| view.session_resource(id).unwrap());
        resource.update(cx, |resource, _| {
            resource.set_runtime_state(RuntimeState::Running)
        });
    }

    assert!(!cx.simulate_close());
    // Resolve every dirty-file decision first. Session decisions come next,
    // but the FilesSurface is deliberately not torn down yet.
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
    surface.update_in(cx, |surface, window, cx| {
        assert_eq!(
            surface.resolve_close(&beta, CloseDecision::Discard, window, cx),
            CloseRequest::Ready
        );
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
            assert!(
                matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(id), .. } if id == &a),
                "the first active session decision must be raised before any teardown"
            );
            assert!(view.file_ui.files_surface.is_some());
        });

    // A is confirmed (no attached process): it releases without a prompt.
    view.update_in(cx, |view, window, cx| {
        view.decide_session_close(&a, true, window, cx)
    });
    view.read_with(cx, |view, _| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(id), .. } if id == &b));
        });
    // B cancels: the whole native close is withdrawn and C is untouched.
    view.update_in(cx, |view, window, cx| {
        view.decide_session_close(&b, false, window, cx)
    });
    view.read_with(cx, |view, _| {
        assert!(!view.is_closing());
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        let controller = view.session_ui.sessions.as_ref().unwrap().borrow();
        assert!(!controller.is_open(&a));
        assert!(controller.is_open(&b) && controller.is_open(&c));
    });
    // The workspace is still alive and usable after the canceled close:
    // its retained surface reopened a file instead of being torn down.
    assert_eq!(
        view.read_with(cx, |view, _| view
            .file_ui
            .files_surface
            .as_ref()
            .unwrap()
            .entity_id()),
        surface.entity_id()
    );
    surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&alpha, window, cx);
        surface.complete_manual_io(window, cx);
    });
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.file_ui.files_surface.is_some()));
    assert!(surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
    // The retained surface must still support a fresh edit and tree traversal.
    surface.update_in(cx, |surface, window, cx| {
        surface.edit_for_test(&alpha, "after cancel ", window, cx);
        surface.open_file(&beta, window, cx);
        surface.complete_manual_io(window, cx);
        surface.edit_for_test(&beta, "still editable ", window, cx);
    });
    cx.run_until_parked();
    assert!(surface.read_with(cx, |surface, cx| surface.is_open(&beta, cx)));
    assert!(surface.read_with(cx, |surface, cx| {
        surface.files_needing_decision(cx).contains(&beta)
    }));
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.file_ui.files_surface.as_ref().unwrap().entity_id(),
            surface.entity_id()
        );
        assert!(!view.shutdown.window_remove_scheduled);
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
    });
}

#[cfg(unix)]
#[gpui_kit::test]
fn native_file_decisions_and_two_live_pi_children_cancel_without_teardown(cx: &mut TestAppContext) {
    let (directory, view, surface, alpha, beta, cx) = close_fixture(cx);
    let root = directory.path();
    std::fs::create_dir(root.join("src")).unwrap();
    std::fs::write(root.join("src/after.rs"), "after\n").unwrap();
    let store = install_close_persistence(&view, cx, root.join("close-ui-state.json"));
    install_fake_pi(&view, cx, root);
    let a = open_idle_session(&view, cx, root.to_path_buf(), "a");
    let b = open_idle_session(&view, cx, root.to_path_buf(), "b");
    let c = open_idle_session(&view, cx, root.to_path_buf(), "c");
    attach_fake_pi(&view, cx, &a, root);
    attach_fake_pi(&view, cx, &b, root);
    let a_pid: i32 = std::fs::read_to_string(root.join("pid-a"))
        .unwrap()
        .parse()
        .unwrap();
    let b_pid: i32 = std::fs::read_to_string(root.join("pid-b"))
        .unwrap()
        .parse()
        .unwrap();
    assert_ne!(a_pid, b_pid);
    let c_resource = view.read_with(cx, |view, _| view.session_resource(&c).unwrap());
    c_resource.update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Running)
    });

    assert!(!cx.simulate_close());
    assert_eq!(
        view.read_with(cx, |view, _| view.file_ui.closing_file_id.clone()),
        Some(alpha.clone())
    );
    assert_eq!(
        surface.update_in(cx, |surface, window, cx| surface.resolve_close(
            &alpha,
            CloseDecision::Save,
            window,
            cx
        )),
        CloseRequest::Deferred
    );
    surface.update_in(cx, |surface, window, cx| {
        surface.complete_manual_io(window, cx)
    });
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |view, _| view.file_ui.closing_file_id.clone()),
        Some(beta.clone())
    );
    assert_eq!(
        surface.update_in(cx, |surface, window, cx| surface.resolve_close(
            &beta,
            CloseDecision::Discard,
            window,
            cx
        )),
        CloseRequest::Ready
    );
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(id), .. } if id == &a));
            assert_eq!(view.file_ui.files_surface.as_ref().unwrap().entity_id(), surface.entity_id());
            assert!(view.saved.persistence.is_some());
        });
    view.update_in(cx, |view, window, cx| {
        view.decide_session_close(&a, true, window, cx)
    });
    view.read_with(cx, |view, _| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(id), .. } if id == &b));
            assert!(view.session_ui.sessions.as_ref().unwrap().borrow().is_open(&a));
        });
    view.update_in(cx, |view, window, cx| {
        view.decide_session_close(&b, false, window, cx)
    });
    wait_for_file(&root.join("exited-a"));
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
        view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
        thread::yield_now();
    }
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
    assert_eq!(unsafe { libc::kill(a_pid, 0) }, -1, "A must be reaped");
    assert_eq!(unsafe { libc::kill(b_pid, 0) }, 0, "B must remain alive");
    assert!(!root.join("exited-b").exists());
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
        assert_eq!(
            view.file_ui.files_surface.as_ref().unwrap().entity_id(),
            surface.entity_id()
        );
        assert!(view.saved.persistence.is_some());
        assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
        assert!(!view.shutdown.window_remove_scheduled);
    });
    assert!(
        !store.path().exists(),
        "Cancel must not schedule a final snapshot"
    );
    view.update_in(cx, |view, window, cx| {
        view.select_theme_preset(ThemePreset::Green, window, cx)
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.theme_preset, ThemePreset::Green)
    });

    // The tree remains mounted after Cancel. Reopening and editing a
    // contained file exercises the same FilesSurface path as the browser.
    let after = WorkspaceFileId::new("src/after.rs").unwrap();
    surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&after, window, cx);
        surface.complete_manual_io(window, cx);
    });
    cx.run_until_parked();
    assert!(surface.read_with(cx, |surface, cx| surface.is_open(&after, cx)));
    surface.update_in(cx, |surface, window, cx| {
        surface.edit_for_test(&after, "edited ", window, cx)
    });
    cx.run_until_parked();
    assert!(surface.read_with(cx, |surface, cx| {
        surface.files_needing_decision(cx).contains(&after)
    }));
    assert_eq!(unsafe { libc::kill(b_pid, 0) }, 0);
    // Explicitly release B; the canceled native close must not have done so.
    view.update_in(cx, |view, _, cx| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow_mut()
            .request_close(&b, Instant::now(), cx);
    });
    view.update_in(cx, |view, _, cx| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow_mut()
            .confirm_stop_and_close(&b, Instant::now(), cx)
            .unwrap();
    });
    wait_for_file(&root.join("exited-b"));
}

#[gpui_kit::test]
fn pending_session_deadline_keeps_files_and_persistence_alive(cx: &mut TestAppContext) {
    let (directory, view, surface, alpha, _beta, cx) = close_fixture(cx);
    let store = install_close_persistence(&view, cx, directory.path().join("ui-state.json"));
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "unacknowledged");
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    resource.update(cx, |resource, _| {
        resource.attach_runtime(1).unwrap();
        resource.set_runtime_state(RuntimeState::Idle);
    });
    // Keep the FilesSurface mounted while resolving the file stage.
    assert!(!cx.simulate_close());
    surface.update_in(cx, |surface, window, cx| {
        assert_eq!(
            surface.resolve_close(&alpha, CloseDecision::Discard, window, cx),
            CloseRequest::Ready
        );
    });
    cx.run_until_parked();
    surface.update_in(cx, |surface, window, cx| {
        let beta = WorkspaceFileId::new("beta.rs").unwrap();
        assert_eq!(
            surface.resolve_close(&beta, CloseDecision::Discard, window, cx),
            CloseRequest::Ready
        );
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        let SessionShutdown::Stopping {
            deadline,
            decision,
            pending,
            ..
        } = &mut view.shutdown.session_shutdown
        else {
            panic!("session stop was not requested");
        };
        assert!(decision.is_none());
        assert!(pending.contains(&id));
        *deadline = Instant::now();
        view.advance_session_shutdown(window, cx);
    });
    // Check the deadline before draining the stop worker's acknowledgement.
    // This fixture attaches a lease without starting a supervisor process,
    // so that worker may legitimately report Stopped as soon as it runs.
    view.read_with(cx, |view, cx| {
            assert!(matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { timed_out: true, pending, .. } if pending.contains(&id)));
            assert!(view.shell.banner.as_deref().unwrap().contains("did not stop"));
            assert!(view.session_ui.sessions.as_ref().unwrap().borrow().is_open(&id));
            assert!(matches!(
                resource.read_with(cx, |resource, _| resource.close_phase()),
                ClosePhase::Stopping { generation: 1, .. }
            ));
            assert!(view.file_ui.files_surface.as_ref().is_some_and(|mounted| mounted.entity_id() == surface.entity_id()));
            assert!(view.saved.persistence.is_some());
            assert!(matches!(view.shutdown.close_flush, CloseFlush::Idle));
            assert!(!view.shutdown.window_remove_scheduled);
        });
    assert!(!store.path().exists());
}

#[gpui_kit::test]
fn product_session_close_cancel_keeps_the_resource(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (view, _store, cx) = close_flush_fixture(cx, directory.path().join("ui-state.json"));
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "product-cancel");
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    resource.update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Running)
    });
    view.update_in(cx, |view, _, cx| view.request_session_close(&id, cx));
    view.read_with(cx, |view, _| {
        assert_eq!(view.shutdown.product_close_decision.as_ref(), Some(&id));
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
    });
    view.update_in(cx, |view, window, cx| {
        view.decide_session_close(&id, false, window, cx)
    });
    view.read_with(cx, |view, _| {
        assert!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .is_open(&id)
        );
        assert_eq!(
            view.session_resource(&id)
                .unwrap()
                .read_with(cx, |resource, _| resource.runtime_state().clone()),
            RuntimeState::Running
        );
        assert!(view.shutdown.product_close_decision.is_none());
        assert!(view.shutdown.closing_sessions.is_empty());
    });
}

#[gpui_kit::test]
fn native_close_rejects_dirty_and_in_flight_files_and_cancel_resets_it(cx: &mut TestAppContext) {
    let (_directory, view, surface, alpha, _beta, cx) = close_fixture(cx);

    assert!(!cx.simulate_close());
    assert_eq!(
        view.read_with(cx, |view, _| view.file_ui.closing_file_id.clone()),
        Some(alpha.clone())
    );
    assert_eq!(
        surface.update_in(cx, |surface, window, cx| surface.resolve_close(
            &alpha,
            CloseDecision::Cancel,
            window,
            cx
        )),
        CloseRequest::Cancelled
    );
    cx.run_until_parked();
    assert!(!view.read_with(cx, |view, _| view.file_ui.file_close_requested));

    surface.update_in(cx, |surface, window, cx| {
        surface.save_for_test(&alpha, window, cx);
    });
    assert!(
        surface
            .read_with(cx, |surface, cx| surface.pending_close_files(cx))
            .contains(&alpha)
    );
    assert!(!cx.simulate_close());
    assert_eq!(
        view.read_with(cx, |view, _| view.file_ui.closing_file_id.clone()),
        Some(alpha.clone())
    );
    surface.update_in(cx, |surface, window, cx| {
        assert_eq!(
            surface.resolve_close(&alpha, CloseDecision::Cancel, window, cx),
            CloseRequest::Cancelled
        );
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(!view.file_ui.file_close_requested);
        assert!(view.file_ui.closing_file_id.is_none());
    });
    assert!(surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
}

#[gpui_kit::test]
fn native_close_keeps_target_decision_visible_when_another_file_opens(cx: &mut TestAppContext) {
    let (_directory, view, surface, alpha, beta, cx) = close_fixture(cx);

    assert!(!cx.simulate_close());
    assert_eq!(
        view.read_with(cx, |view, _| view.file_ui.closing_file_id.clone()),
        Some(alpha.clone())
    );
    surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&beta, window, cx);
        surface.complete_manual_io(window, cx);
    });
    cx.run_until_parked();

    assert_eq!(
        surface.read_with(cx, |surface, _| surface.active_file().cloned()),
        Some(alpha.clone())
    );
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("file-decision").is_some());
        assert!(window.try_find("file-close-cancel").is_some());
        window.click("file-close-cancel", cx);
    });
    cx.run_until_parked();
    assert!(!view.read_with(cx, |view, _| view.file_ui.file_close_requested));

    surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&beta, window, cx);
        surface.complete_manual_io(window, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        surface.read_with(cx, |surface, _| surface.active_file().cloned()),
        Some(beta)
    );
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("file-decision").is_none());
    });
}

#[gpui_kit::test]
fn save_and_discard_close_multiple_dirty_files_then_remove_window(cx: &mut TestAppContext) {
    let (_directory, view, surface, alpha, beta, cx) = close_fixture(cx);
    assert!(!cx.simulate_close());
    view.read_with(cx, |view, _| {
        assert_eq!(view.file_ui.closing_file_id.as_ref(), Some(&alpha));
        assert!(view.workspace.workspace_dock.is_some());
    });
    assert_eq!(
        surface.read_with(cx, |surface, _| surface.active_file().cloned()),
        Some(alpha.clone())
    );
    assert_eq!(
        surface.update_in(cx, |surface, window, cx| surface.resolve_close(
            &alpha,
            CloseDecision::Save,
            window,
            cx
        )),
        CloseRequest::Deferred
    );
    surface.update_in(cx, |surface, window, cx| {
        surface.complete_manual_io(window, cx)
    });
    cx.run_until_parked();

    assert!(!surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)));
    assert_eq!(
        view.read_with(cx, |view, _| view.file_ui.closing_file_id.clone()),
        Some(beta.clone())
    );
    assert_eq!(
        surface.read_with(cx, |surface, _| surface.active_file().cloned()),
        Some(beta.clone())
    );
    assert_eq!(
        surface.update_in(cx, |surface, window, cx| surface.resolve_close(
            &beta,
            CloseDecision::Discard,
            window,
            cx
        )),
        CloseRequest::Ready
    );
    cx.run_until_parked();

    assert!(!surface.read_with(cx, |surface, cx| surface.is_open(&beta, cx)));
    assert!(view.read_with(cx, |view, _| view.shutdown.window_remove_scheduled));
}
