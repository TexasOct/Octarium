use super::{
    AppView, Duration, ExtensionMethod, ExtensionRequest, Instant, PiEvent, Root, RuntimeState,
    TestAppContext, UiStateV3, WorkspaceDock, WorkspaceFileId, WorkspaceService, drain_until,
    init_themed_app, install_command_pi, mount_files_surface, mount_test_session_dock,
    open_idle_session, recorded_commands, register_test_service, run_ready_tasks, thread,
    wait_for_file,
};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Focusable as _};

#[gpui_kit::test]
fn new_sessions_remain_unnamed_without_starting_pi(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let service = WorkspaceService::new(&workspace).unwrap();
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.workspace.workspace_root = Some(service.root().to_path_buf());
        view.workspace.workspace_dock = Some(WorkspaceDock::new(window, cx));
        let mut metadata = UiStateV3::default();
        register_test_service(&mut metadata, &service);
        view.saved.metadata = metadata;
    });
    open_idle_session(&view, cx, root.path().to_path_buf(), "existing");
    let reserved_name = view.update_in(cx, |view, window, cx| {
        let base = view
            .locale
            .i18n
            .tr(crate::i18n::message::MessageId::AppNewSessionName, &[]);
        let reserved = format!("{base} 1");
        let existing = crate::domain::SessionId::new("existing");
        view.session_resource(&existing)
            .unwrap()
            .update(cx, |r, _| r.set_name(Some(reserved.clone())));
        // Retained resources remain authoritative even without a discovery row.
        view.session_ui.catalog.sessions.remove(&existing);
        view.create_session(window, cx);
        view.create_session(window, cx);
        reserved
    });
    view.read_with(cx, |view, cx| {
        let new: Vec<_> = view
            .session_ui
            .catalog
            .sessions
            .values()
            .filter(|s| s.id.0 != "existing")
            .map(|s| view.summary_for(&s.id, cx).unwrap())
            .collect();
        assert_eq!(new.len(), 2);
        assert_ne!(new[0].id, new[1].id);
        for summary in new {
            assert_ne!(summary.name.as_ref(), Some(&reserved_name));
            assert!(summary.name.is_none());
            assert!(summary.first_message.is_none());
            assert_eq!(summary.runtime_state, RuntimeState::Dormant);
            assert!(summary.session_file.is_none());
            assert!(
                !view
                    .session_resource(&summary.id)
                    .unwrap()
                    .read_with(cx, |r, _| r.has_runtime())
            );
        }
    });
    view.update_in(cx, |view, window, cx| {
        let id = view.session_ui.catalog.selected.clone().unwrap();
        let name = view.summary_for(&id, cx).unwrap().name;
        let controller = view.session_ui.sessions.clone().unwrap();
        controller
            .borrow_mut()
            .request_close(&id, Instant::now(), cx);
        assert!(!controller.borrow().is_open(&id));
        view.remove_session_catalog(&id, window, cx);
        assert_eq!(
            view.session_ui.catalog.sessions.get(&id).unwrap().name,
            name
        );
        view.select_session(id.clone(), window, cx);
        assert_eq!(view.summary_for(&id, cx).unwrap().name, name);
        assert!(
            !view
                .session_resource(&id)
                .unwrap()
                .read_with(cx, |r, _| r.has_runtime())
        );
        let ids: Vec<_> = view.session_ui.catalog.sessions.keys().cloned().collect();
        for id in &ids {
            controller
                .borrow_mut()
                .request_close(id, Instant::now(), cx);
            view.remove_session_catalog(id, window, cx);
        }
        assert!(
            ids.iter().all(|id| !controller.borrow().is_open(id)),
            "closing the last creation must not reopen an earlier closed tab"
        );
    });
}

#[gpui_kit::test]
fn selected_center_mounts_retained_panel_without_recreating_its_scroller(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(workspace.join("readme.md"), "workspace file\n").unwrap();
    let service = WorkspaceService::new(&workspace).unwrap();
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    cx.update(|window, cx| {
        let view = view.clone();
        window.replace_root(cx, move |window, cx| Root::new(view, window, cx));
    });
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.shell.shell_panels.workspace_visible = false;
        view.workspace.workspace_root = Some(service.root().to_path_buf());
        view.workspace.workspace_dock = Some(WorkspaceDock::new(window, cx));
        let mut metadata = UiStateV3::default();
        register_test_service(&mut metadata, &service);
        view.saved.metadata = metadata;
        let surface = mount_files_surface(service.clone(), &view.saved.metadata, window, cx);
        view.install_files_surface(surface, window, cx);
    });
    let first = open_idle_session(&view, cx, root.path().to_path_buf(), "first");
    let second = open_idle_session(&view, cx, root.path().to_path_buf(), "second");
    let panel_a = view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .panel(&first)
            .unwrap()
            .clone()
    });
    let initial_dock_id = view.read_with(cx, |view, _| {
        view.workspace
            .workspace_dock
            .as_ref()
            .unwrap()
            .area()
            .entity_id()
    });
    view.update_in(cx, |view, window, cx| {
        view.select_session(first.clone(), window, cx)
    });
    // Dock activation is delivered after the selection update returns.
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(!view.read_with(cx, |view, _| view.shell.shell_panels.workspace_visible));
        let toggle = window.find("toggle-workspace-files");
        assert!(toggle.bounds().size.width > gpui_kit::px(24.));
        assert_ne!(toggle.disabled(), Some(true));
        assert!(!toggle.selected().unwrap_or(false));
        // Hidden resizable panels are omitted from test-support element
        // registration; the persisted visibility preference is asserted above.
    });
    cx.update(|window, _| {
        assert!(window.try_find("dock-area").is_some());
        assert!(
            window
                .within("dock-area")
                .try_find("session-conversation")
                .is_some()
        );
    });
    let first_active = view.read_with(cx, |view, cx| {
        view.session_resource(&first)
            .unwrap()
            .read_with(cx, |resource, _| resource.is_active())
    });
    assert!(first_active, "the selected panel must be active");
    let selected_focus = panel_a.read_with(cx, |panel, cx| panel.focus_handle(cx));
    cx.update(|window, _| {
        assert!(
            selected_focus.is_focused(window),
            "programmatic selection must move native focus to the selected panel"
        );
    });
    let scroller = panel_a.read_with(cx, |panel, _| panel.scroller().entity_id());
    let surface = view.read_with(cx, |view, _| view.file_ui.files_surface.clone().unwrap());
    let files_surface_id = surface.entity_id();
    let file_id = WorkspaceFileId::new("readme.md").unwrap();
    surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&file_id, window, cx);
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    let file_panel = loop {
        if let Some(panel) = surface.read_with(cx, |surface, _| surface.panel(&file_id)) {
            break panel;
        }
        assert!(
            Instant::now() < deadline,
            "file panel did not open asynchronously"
        );
        run_ready_tasks(cx);
        cx.run_until_parked();
        thread::yield_now();
    };
    let file_panel_id = file_panel.entity_id();
    let file_key = crate::domain::workspace::WorkspaceTabKey::file(file_id.clone());
    view.read_with(cx, |view, _| {
        let dock = view.workspace.workspace_dock.as_ref().unwrap();
        assert_eq!(dock.area().entity_id(), initial_dock_id);
        assert!(
            dock.is_registered(&file_key),
            "opened file must belong to the shared DockArea"
        );
    });
    view.read_with(cx, |view, _| view.session_resource(&first).unwrap())
        .update(cx, |resource, _| {
            resource.drafts_mut().prompt = "draft for A".into()
        });

    view.update_in(cx, |view, window, cx| {
        view.select_session(second.clone(), window, cx)
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("dock-area").is_some());
        let mut layout = window.within("main-layout");
        let center = layout.within(("resizable-panel", 1usize));
        assert!(center.try_find("session-conversation").is_some());
    });
    assert!(view.read_with(cx, |view, cx| {
        view.session_resource(&second)
            .unwrap()
            .read_with(cx, |resource, _| resource.is_active())
    }));
    assert!(!view.read_with(cx, |view, cx| {
        view.session_resource(&first)
            .unwrap()
            .read_with(cx, |resource, _| resource.is_active())
    }));
    assert_eq!(
        panel_a.read_with(cx, |panel, _| panel.scroller().entity_id()),
        scroller
    );
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .area()
                .entity_id(),
            initial_dock_id
        );
        assert_eq!(
            view.file_ui.files_surface.as_ref().unwrap().entity_id(),
            files_surface_id
        );
        assert_eq!(
            surface.read_with(cx, |surface, _| surface
                .panel(&file_id)
                .unwrap()
                .entity_id()),
            file_panel_id
        );
    });
    let renders_before_toggle = view.read_with(cx, |view, _| view.shell.shell_renders.get());
    cx.update(|window, cx| {
        window.click("toggle-workspace-files", cx);
    });
    assert!(view.read_with(cx, |view, _| view.shell.shell_panels.workspace_visible));
    assert!(view.read_with(cx, |view, _| view.shell.shell_renders.get()) > renders_before_toggle);
    view.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        let files = window
            .try_find("files-tree-panel")
            .expect("visible Files panel registers its root");
        assert!(
            files.visible(),
            "Files panel should be visible after toggle"
        );
        let files_bounds = files.bounds();
        let navigator_bounds = window.find("files-tree-navigator").bounds();
        assert!(files_bounds.size.width >= gpui_kit::px(180.));
        assert!(navigator_bounds.size.height > gpui_kit::px(300.));
        assert!(navigator_bounds.size.height <= files_bounds.size.height);
    });

    view.update_in(cx, |view, window, cx| {
        view.select_session(first.clone(), window, cx)
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(
        panel_a.read_with(cx, |panel, _| panel.scroller().entity_id()),
        scroller
    );
    assert_eq!(
        view.read_with(cx, |view, _| view.session_resource(&first).unwrap())
            .read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "draft for A"
    );
    assert!(view.read_with(cx, |view, cx| {
        view.session_resource(&first)
            .unwrap()
            .read_with(cx, |resource, _| resource.is_active())
    }));
}

#[gpui_kit::test]
fn session_panel_is_mounted_inside_the_workspace(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    view.update_in(cx, |view, _, _| view.saved.startup_metadata_request = None);
    let first = open_idle_session(&view, cx, directory.path().to_path_buf(), "first");
    let second = open_idle_session(&view, cx, directory.path().to_path_buf(), "second");
    mount_test_session_dock(&view, cx);
    view.update_in(cx, |view, window, cx| {
        view.select_session(first.clone(), window, cx)
    });
    cx.run_until_parked();
    let panel = view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .panel(&first)
            .unwrap()
            .clone()
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let mut layout = window.within("main-layout");
        let workspace = layout.within(("resizable-panel", 1usize));
        assert!(workspace.try_find("session-conversation").is_some());
    });
    view.update_in(cx, |view, window, cx| {
        view.select_session(second.clone(), window, cx);
    });
    cx.run_until_parked();
    let selected = view.read_with(cx, |view, _| view.session_ui.catalog.selected.clone());
    assert_eq!(selected, Some(second.clone()));
    let second_panel = view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .panel(&second)
            .unwrap()
            .clone()
    });
    let second_composer = second_panel.read_with(cx, |panel, cx| panel.composer_focus_handle(cx));
    cx.update(|window, cx| {
        assert!(!panel.read(cx).focus_handle(cx).is_focused(window));
        assert!(second_panel.read(cx).focus_handle(cx).is_focused(window));
        second_panel.read(cx).focus_handle(cx).focus(window, cx);
        window.render_frame(cx);
        second_composer.focus(window, cx);
        window.input("typed after selection", cx);
    });
    assert_eq!(
        view.read_with(cx, |view, cx| view
            .session_resource(&second)
            .unwrap()
            .read_with(cx, |resource, _| resource.drafts().prompt.clone())),
        "typed after selection"
    );
}

#[cfg(unix)]
#[gpui_kit::test]
fn selected_panel_composer_click_delivers_to_controller_once(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let services =
        minipi_backend::app::AppServices::from_config(minipi_backend::app::StartupConfig {
            metadata_path: directory.path().join("ui-state.json"),
            session_root_override: Some(directory.path().join("sessions")),
        });
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *slot.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = slot.borrow_mut().take().unwrap();
    view.update_in(cx, |view, _, _| view.saved.startup_metadata_request = None);
    install_command_pi(&view, cx, directory.path());
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "panel-submit");
    mount_test_session_dock(&view, cx);
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    view.update_in(cx, |view, window, cx| {
        view.select_session(id.clone(), window, cx);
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
    cx.update(|window, cx| {
        window.render_frame(cx);
        let mut layout = window.within("main-layout");
        let center = layout.within(("resizable-panel", 1usize));
        assert!(center.try_find("session-conversation").is_some());
        panel.read(cx).focus_handle(cx).focus(window, cx);
        window.focus_next(cx);
        window.input("panel prompt", cx);
        window.click("session-composer-send", cx);
    });
    drain_until(&view, cx, |view, cx| {
        view.session_resource(&id)
            .unwrap()
            .read_with(cx, |resource, _| resource.runtime_generation().is_some())
    });
    let commands = recorded_commands(&view, cx, directory.path(), &id);
    let prompts: Vec<_> = commands
        .iter()
        .filter(|command| command["type"] == "prompt")
        .collect();
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0]["message"], "panel prompt");
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        ""
    );
}

#[cfg(unix)]
#[gpui_kit::test]
fn selected_panel_extension_reply_and_stop_use_controller(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let services =
        minipi_backend::app::AppServices::from_config(minipi_backend::app::StartupConfig {
            metadata_path: directory.path().join("ui-state.json"),
            session_root_override: Some(directory.path().join("sessions")),
        });
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *slot.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = slot.borrow_mut().take().unwrap();
    view.update_in(cx, |view, _, _| view.saved.startup_metadata_request = None);
    install_command_pi(&view, cx, directory.path());
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "panel-controls");
    mount_test_session_dock(&view, cx);
    view.update_in(cx, |view, window, cx| {
        view.select_session(id.clone(), window, cx);
        assert!(
            view.session_resource(&id)
                .unwrap()
                .read_with(cx, |resource, _| {
                    resource.runtime_generation().is_none()
                })
        );
        // Start the fixture before exercising extension and Stop controls.
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow_mut()
            .ensure_runtime(&id, cx)
            .unwrap();
    });
    drain_until(&view, cx, |view, cx| {
        view.session_resource(&id)
            .unwrap()
            .read_with(cx, |resource, _| resource.runtime_generation().is_some())
    });
    view.update_in(cx, |view, window, cx| {
        view.select_session(id.clone(), window, cx);
    });
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    resource.update(cx, |resource, cx| {
        resource
            .conversation_mut()
            .apply(PiEvent::ExtensionRequest(ExtensionRequest {
                id: "answer-1".into(),
                method: ExtensionMethod::Confirm,
                title: Some("Continue?".into()),
                message: None,
                options: vec![],
                placeholder: None,
                prefill: None,
                timeout_ms: None,
                raw: serde_json::Value::Null,
            }));
        resource.set_runtime_state(RuntimeState::WaitingForInput);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let mut layout = window.within("main-layout");
        let mut center = layout.within(("resizable-panel", 1usize));
        assert!(center.try_find("extension-confirm").is_some());
        center.click("extension-confirm", cx);
    });
    assert!(resource.read_with(cx, |resource, _| {
        resource.conversation().pending_extension_request.is_none()
    }));
    resource.update(cx, |resource, cx| {
        resource.set_runtime_state(RuntimeState::Running);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("session-stop", cx);
    });

    // Stop sends clear_queue first. The fake Pi withholds the response, so
    // no abort may exist yet and no queue draft may have been projected.
    let clear_id_path = directory.path().join(format!("clear-id-{}", id.0));
    wait_for_file(&clear_id_path);
    let clear_id = std::fs::read_to_string(&clear_id_path).unwrap();
    assert!(!clear_id.is_empty(), "clear_queue carries a request id");
    assert!(
        !directory
            .path()
            .join(format!("clear-response-{}", id.0))
            .exists(),
        "Pi holds the response until the test releases it"
    );
    let before = recorded_commands(&view, cx, directory.path(), &id);
    assert!(
        before.iter().any(
            |command| command["type"] == "extension_ui_response" && command["id"] == "answer-1"
        )
    );
    let clears: Vec<_> = before
        .iter()
        .filter(|command| command["type"] == "clear_queue")
        .collect();
    assert_eq!(clears.len(), 1, "Stop sends exactly one clear_queue");
    assert_eq!(clears[0]["id"].as_str(), Some(clear_id.as_str()));
    assert!(
        !before.iter().any(|command| command["type"] == "abort"),
        "abort must wait for the matching clear_queue response"
    );
    assert!(resource.read_with(cx, |resource, _| resource.drafts().steer.is_empty()));
    assert!(
        resource.read_with(cx, |resource, _| resource.drafts().follow_up.is_empty()),
        "drafts stay empty until the response restores the queue"
    );

    // Release the successful response for that exact request id.
    std::fs::write(
        directory.path().join(format!("release-clear-{}", id.0)),
        b"released",
    )
    .unwrap();
    drain_until(&view, cx, |view, cx| {
        let resource = view.session_resource(&id).unwrap();
        resource.read_with(cx, |resource, _| {
            resource.drafts().steer == "queued steer"
                && resource.drafts().follow_up == "queued later"
        })
    });

    // The response id matches the request, and abort is sent only after it.
    let response_id =
        std::fs::read_to_string(directory.path().join(format!("clear-response-{}", id.0))).unwrap();
    assert_eq!(response_id, clear_id, "Pi answered the exact request id");
    let after = recorded_commands(&view, cx, directory.path(), &id);
    let clear = after
        .iter()
        .position(|command| command["type"] == "clear_queue")
        .expect("Stop sends clear_queue");
    assert_eq!(after[clear]["id"].as_str(), Some(clear_id.as_str()));
    let abort = after
        .iter()
        .position(|command| command["type"] == "abort")
        .expect("abort follows the clear_queue response");
    assert!(
        abort > clear,
        "abort is sent after the clear_queue response"
    );
    let abort_id = after[abort]["id"].as_str().unwrap_or_default();
    assert!(!abort_id.is_empty(), "abort carries its own request id");
    assert_ne!(abort_id, clear_id, "abort reuses no clear_queue request id");
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().steer.clone()),
        "queued steer"
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().follow_up.clone()),
        "queued later"
    );
}
