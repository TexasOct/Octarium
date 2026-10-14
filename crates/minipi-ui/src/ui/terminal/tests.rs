use super::*;
use crate::domain::workspace::WorkspacePanelPayload;
use crate::ui::workspace::dock::WorkspaceDock;
use gpui_kit::TestAppContext;
use gpui_kit::VisualContext as _;
use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use minipi_backend::app::{AppServices, StartupConfig};

fn screen(runtime: &minipi_backend::terminal::TerminalRuntime) -> String {
    runtime.with_term(|term| {
        term.renderable_content()
            .display_iter
            .filter(|cell| {
                !cell.cell.flags.intersects(
                    alacritty_terminal::term::cell::Flags::WIDE_CHAR_SPACER
                        | alacritty_terminal::term::cell::Flags::LEADING_WIDE_CHAR_SPACER,
                )
            })
            .map(|cell| cell.cell.c)
            .collect()
    })
}

fn services(root: &std::path::Path) -> AppServices {
    AppServices::from_config(StartupConfig {
        metadata_path: root.join("metadata.json"),
        session_root_override: Some(root.join("sessions")),
    })
}

#[gpui_kit::test]
fn terminal_panel_registry_survives_dock_replacement_and_reuses_saved_slot(
    cx: &mut TestAppContext,
) {
    crate::ui::test_support::app::init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let services = services(directory.path());
    let (view, cx) =
        cx.add_window_view(move |window, cx| AppView::test_with_services(window, cx, services));
    let id = WorkspaceTerminalId::new();
    let panel = view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.workspace.workspace_root = Some(directory.path().to_path_buf());
        let project =
            crate::domain::workspace::ProjectId::from_persisted_path(directory.path()).unwrap();
        let workspace = view
            .saved
            .metadata
            .register_project(crate::domain::workspace::ProjectMetadata {
                id: project,
                display_name: "Terminal fixture".into(),
                description: None,
            })
            .unwrap();
        view.saved.metadata.active_workspace = Some(workspace.clone());
        // Construct the retained panel without touching the operator's shell configuration.
        let panel = cx.new(|cx| panel::TerminalPanel::unstarted(id.clone(), cx));
        view.terminal_ui
            .panels
            .insert((workspace, id.clone()), panel.clone());
        let mut dock = WorkspaceDock::new(window, cx);
        assert!(dock.add_terminal(
            WorkspaceTabKey::terminal(id.clone()),
            panel.clone(),
            window,
            cx
        ));
        view.workspace.workspace_dock = Some(dock);
        panel
    });
    let saved = view.read_with(cx, |view, cx| {
        view.workspace.workspace_dock.as_ref().unwrap().dump(cx)
    });
    view.update_in(cx, |view, window, cx| {
        view.workspace.workspace_dock = Some(WorkspaceDock::new(window, cx));
        view.workspace
            .workspace_dock
            .as_mut()
            .unwrap()
            .load(saved.clone(), window, cx)
            .unwrap();
        let key = WorkspaceTabKey::terminal(id.clone());
        assert!(
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .has_saved_slot(&key)
        );
        view.restore_terminal_panel(id.clone(), window, cx);
        assert!(
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .is_registered(&key)
        );
        assert_eq!(
            view.terminal_ui.panels.values().next().unwrap().entity_id(),
            panel.entity_id()
        );
    });
    let restored = view.read_with(cx, |view, cx| {
        view.workspace.workspace_dock.as_ref().unwrap().dump(cx)
    });
    assert_eq!(saved.center.children, restored.center.children);
    assert_eq!(saved.version, restored.version);
    assert_eq!(saved.center.panel_name, restored.center.panel_name);
    assert!(matches!(
        restored.center.info,
        crate::workspaces::dock::PanelSnapshotInfo::Stack { axis: 0, .. }
    ));
    assert_eq!(
        panel.read_with(cx, gpui_kit::component::dock::BasePanel::dump),
        crate::ui::workspace::snapshot::encode_panel_state(&WorkspacePanelPayload::Terminal(id))
    );
}

#[gpui_kit::test]
async fn painted_terminal_input_survives_real_workspace_navigation_and_explicit_close(
    cx: &mut TestAppContext,
) {
    crate::ui::test_support::app::init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    std::fs::create_dir(root.join("a")).unwrap();
    std::fs::create_dir(root.join("b")).unwrap();
    std::fs::write(
        root.join(".bash_profile"),
        "export MINIPI_PROFILE_TOKEN=login_loaded\n",
    )
    .unwrap();
    let mut metadata = crate::persistence::UiStateV3::default();
    let mut register = |name: &str| {
        metadata
            .register_project(crate::domain::workspace::ProjectMetadata {
                id: crate::domain::workspace::ProjectId::from_persisted_path(&root.join(name))
                    .unwrap(),
                display_name: name.into(),
                description: None,
            })
            .unwrap()
    };
    let a = register("a");
    let b = register("b");
    metadata.select_workspace(Some(a.clone())).unwrap();
    std::fs::write(
        root.join("metadata.json"),
        serde_json::to_vec(&metadata).unwrap(),
    )
    .unwrap();
    let services = services(&root);
    minipi_backend::app::activate_for_desktop(&services.metadata_store, &services.draft_store)
        .unwrap();
    let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
    let capture = captured.clone();
    let (_root, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *capture.borrow_mut() = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let view = captured.borrow_mut().take().unwrap();
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(5), |window, cx| {
        window.render_frame(cx);
        let view = view.read(cx);
        view.initial_workspace_ready()
            && view.saved.metadata.active_workspace.as_ref() == Some(&a)
            && view.workspace.workspace_dock.is_some()
            && view.workspace.workspace_root.is_some()
            && window.try_find("new-terminal").is_some()
    })
    .await;
    view.update_in(cx, |view, _, cx| {
        view.terminal_ui.launch_environment = Some(minipi_backend::terminal::LoginEnvironment {
            shell: "/bin/bash".into(),
            home: root.clone(),
            user: "terminal-fixture".into(),
        });
        cx.notify();
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("new-terminal", cx);
    });
    cx.wait_for(handle, Duration::from_secs(5), |window, cx| {
        window.render_frame(cx);
        view.read(cx)
            .terminal_ui
            .panels
            .values()
            .next()
            .is_some_and(|panel| panel.read(cx).runtime().is_some())
    })
    .await;
    let (id, panel, runtime) = view.read_with(cx, |view, cx| {
        let ((workspace, id), panel) = view.terminal_ui.panels.iter().next().unwrap();
        assert_eq!(workspace, &a);
        (
            id.clone(),
            panel.clone(),
            panel.read(cx).runtime().unwrap().clone(),
        )
    });
    let pid = runtime.process_id();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("terminal-panel").visible());
        window.press("ctrl-u", cx);
        window.input(
            "printf '%s|%s\\n' \"$MINIPI_PROFILE_TOKEN\" \"中文终端\"",
            cx,
        );
        window.press("enter", cx);
    });
    cx.wait_for(handle, Duration::from_secs(5), |_, _| {
        screen(&runtime).contains("login_loaded|中文终端")
    })
    .await;
    cx.update(|window, cx| {
        window.render_frame(cx);
        window
            .within("workspace-project-list")
            .click(b.as_str().to_owned(), cx);
    });
    cx.wait_for(handle, Duration::from_secs(5), |window, cx| {
        window.render_frame(cx);
        let view = view.read(cx);
        view.saved.metadata.active_workspace.as_ref() == Some(&b)
            && view.workspace.workspace_switch_state.is_none()
    })
    .await;
    assert!(!runtime.exited());
    runtime
        .write(b"export MINIPI_KEEP=still_alive; printf 'hidden_%s\\n' complete\r".to_vec())
        .unwrap();
    cx.wait_for(handle, Duration::from_secs(5), |_, _| {
        screen(&runtime).contains("hidden_complete")
    })
    .await;
    cx.update(|window, cx| {
        window.render_frame(cx);
        window
            .within("workspace-project-list")
            .click(a.as_str().to_owned(), cx);
    });
    cx.wait_for(handle, Duration::from_secs(5), |window, cx| {
        window.render_frame(cx);
        let view = view.read(cx);
        view.saved.metadata.active_workspace.as_ref() == Some(&a)
            && view.workspace.workspace_switch_state.is_none()
            && view
                .workspace
                .workspace_dock
                .as_ref()
                .is_some_and(|dock| dock.is_registered(&WorkspaceTabKey::terminal(id.clone())))
    })
    .await;
    view.read_with(cx, |view, cx| {
        let retained = &view.terminal_ui.panels[&(a.clone(), id.clone())];
        assert_eq!(retained.entity_id(), panel.entity_id());
        assert!(std::sync::Arc::ptr_eq(
            retained.read(cx).runtime().unwrap(),
            &runtime
        ));
        assert_eq!(runtime.process_id(), pid);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        use gpui_kit::Focusable as _;
        assert!(panel.read(cx).focus_handle(cx).is_focused(window));
        window.press("ctrl-u", cx);
        window.input("printf 'restored_%s\\n' \"$MINIPI_KEEP\"", cx);
        window.press("enter", cx);
    });
    cx.wait_for(handle, Duration::from_secs(5), |_, _| {
        screen(&runtime).contains("restored_still_alive")
    })
    .await;
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(("workspace-tab-close", panel.entity_id()), cx);
    });
    cx.wait_for(handle, Duration::from_secs(5), |_, _| {
        runtime.cleanup_finished()
    })
    .await;
    view.read_with(cx, |view, cx| {
        assert!(view.terminal_ui.panels.is_empty());
        assert!(
            !view
                .workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .center_has_tabs(cx)
        );
        let saved = &view.saved.metadata.snapshots[&a];
        assert!(
            crate::workspaces::dock::WorkspaceSnapshotAdapter::validate_structure(saved)
                .unwrap()
                .is_empty()
        );
    });
    assert!(runtime.exited());

    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("new-terminal", cx);
    });
    cx.wait_for(handle, Duration::from_secs(5), |window, cx| {
        window.render_frame(cx);
        view.read(cx)
            .terminal_ui
            .panels
            .values()
            .next()
            .is_some_and(|panel| panel.read(cx).runtime().is_some())
    })
    .await;
    let (second_panel, second) = view.read_with(cx, |view, cx| {
        let panel = view.terminal_ui.panels.values().next().unwrap();
        (panel.clone(), panel.read(cx).runtime().unwrap().clone())
    });
    let close_label = view.read_with(cx, |view, _| {
        crate::i18n::I18n::new(view.locale.resolved_locale())
            .tr(crate::i18n::message::MessageId::WorkspaceCloseTab, &[])
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("menu", cx);
    });
    cx.wait_for(handle, Duration::from_secs(1), |window, _| {
        window.try_find("popup-menu").is_some()
    })
    .await;
    cx.update(|window, cx| window.within("popup-menu").click(0usize, cx));
    cx.wait_for(handle, Duration::from_secs(5), |_, cx| {
        let view = view.read(cx);
        view.terminal_ui.panels.len() == 2
            && view
                .terminal_ui
                .panels
                .values()
                .all(|panel| panel.read(cx).runtime().is_some())
    })
    .await;
    let third = view.read_with(cx, |view, cx| {
        view.terminal_ui
            .panels
            .values()
            .find(|panel| panel.entity_id() != second_panel.entity_id())
            .unwrap()
            .read(cx)
            .runtime()
            .unwrap()
            .clone()
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("menu", cx);
    });
    cx.wait_for(handle, Duration::from_secs(1), |window, _| {
        window.try_find("popup-menu").is_some()
    })
    .await;
    cx.update(|window, cx| {
        let menu = window.within("popup-menu");
        let index = (0usize..16)
            .find(|index| {
                menu.try_find(*index)
                    .is_some_and(|item| item.label().is_some_and(|label| label == close_label))
            })
            .expect("Terminal menu exposes the localized close entry");
        window.within("popup-menu").click(index, cx);
    });
    cx.wait_for(handle, Duration::from_secs(5), |_, cx| {
        view.read(cx).terminal_ui.panels.len() == 1 && third.cleanup_finished()
    })
    .await;
    assert!(third.exited());
    assert!(!second.exited());
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(("workspace-tab-close", second_panel.entity_id()), cx);
    });
    cx.wait_for(handle, Duration::from_secs(5), |_, cx| {
        view.read(cx).terminal_ui.panels.is_empty() && second.cleanup_finished()
    })
    .await;
    assert!(second.exited());
}
