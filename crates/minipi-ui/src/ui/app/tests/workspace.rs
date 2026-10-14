use super::{
    Duration, Instant, RuntimeState, SessionId, SessionSummary, TestAppContext, UiStateV3,
    WorkspaceDock, WorkspaceService, begin_test_workspace_switch, close_fixture, drain_until,
    init_themed_app, open_idle_session, register_test_service, run_ready_tasks, thread,
};

use crate::ui::workspace::switch::RenameTarget;
use crate::workspaces::registry::ProjectIdExt as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{AppContext as _, VisualContext as _};

/// Declare the file-only fixture's real registry before navigation/removal.
/// No session observations, readiness flags or runtime leases are manufactured.
fn adopt_fixture_registry(
    view: &gpui_kit::Entity<super::AppView>,
    cx: &mut gpui_kit::VisualTestContext,
) {
    let (owner, metadata) = view.read_with(cx, |view, _| {
        (
            view.saved
                .backend_owner
                .clone()
                .expect("actual activated fixture owner"),
            view.saved.metadata.clone(),
        )
    });
    assert!(
        metadata
            .workspaces
            .values()
            .all(|workspace| workspace.session_ids.is_empty())
    );
    assert!(view.read_with(cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .is_none_or(|controller| controller.borrow().open_ids().is_empty())
    }));
    let registry = owner.lock().unwrap().registry();
    let mut generated = Vec::new();
    for project in metadata.projects.values() {
        if !registry
            .snapshot()
            .projects
            .iter()
            .any(|stored| stored.id == project.id)
        {
            registry
                .register_project(
                    std::path::PathBuf::from(project.id.as_str()),
                    project.display_name.clone(),
                    project.description.clone(),
                )
                .unwrap();
            generated.extend(
                registry
                    .snapshot()
                    .workspaces
                    .into_iter()
                    .filter(|workspace| workspace.project_id == project.id)
                    .map(|workspace| workspace.id),
            );
        }
    }
    // RegisterProject creates an empty default. Remove only defaults created
    // here before declaring worksets which may legitimately use the same name.
    for id in generated {
        if !metadata.workspaces.contains_key(&id) {
            registry.remove_workspace(&id).unwrap();
        }
    }
    for workspace in metadata.workspaces.values() {
        if registry.registered(&workspace.id).is_none() {
            registry.register_workspace(workspace.clone()).unwrap();
        } else {
            registry.update_workspace(workspace.clone()).unwrap();
        }
    }
    if let Some(id) = metadata.active_workspace {
        let key = minipi_api::WorkspaceKey {
            backend: owner.lock().unwrap().backend_id().clone(),
            workspace: id,
        };
        let token = owner.lock().unwrap().acquire_workspace(key).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let handle = loop {
            match owner.lock().unwrap().poll_workspace(&token).unwrap() {
                minipi_backend::app::WorkspaceAcquirePoll::Ready { handle, .. } => break handle,
                minipi_backend::app::WorkspaceAcquirePoll::Failed(error) => {
                    panic!("actual fixture acquisition failed: {error}")
                }
                minipi_backend::app::WorkspaceAcquirePoll::Pending => {}
            }
            assert!(
                Instant::now() < deadline,
                "actual fixture acquisition did not settle"
            );
            run_ready_tasks(cx);
            thread::yield_now();
        };
        view.update(cx, |view, _| {
            let key = token.workspace().clone();
            let root = view
                .saved
                .session_root_override
                .clone()
                .expect("explicit fixture session root");
            let wake = view.background.session_wake.clone();
            let controller = super::SessionController::from_backend(
                handle,
                key.clone(),
                root.clone(),
                Some(std::sync::Arc::new(move || wake.send())),
            )
            .unwrap();
            view.workspace.acquire_tokens.insert(key, token);
            view.workspace.session_root = Some(root);
            view.session_ui.sessions = Some(std::rc::Rc::new(std::cell::RefCell::new(controller)));
        });
    }
}

fn join_fixture_owner(
    view: &gpui_kit::Entity<super::AppView>,
    cx: &mut gpui_kit::VisualTestContext,
) {
    let owner = view.read_with(cx, |view, _| view.saved.backend_owner.clone().unwrap());
    view.update(cx, |view, _| {
        if let Some(writer) = view.saved.persistence.as_mut() {
            writer.shutdown(Duration::from_secs(2)).unwrap();
        }
    });
    owner
        .lock()
        .unwrap()
        .begin_shutdown(Duration::from_secs(2))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match owner.lock().unwrap().poll_shutdown().unwrap() {
            minipi_backend::app::OwnerShutdownPoll::Complete => break,
            minipi_backend::app::OwnerShutdownPoll::Failed(error) => {
                panic!("fixture shutdown failed: {error}")
            }
            minipi_backend::app::OwnerShutdownPoll::Pending => {}
        }
        assert!(
            Instant::now() < deadline,
            "actual owner must join before fixture storage deletion"
        );
        run_ready_tasks(cx);
        thread::yield_now();
    }
}

#[gpui_kit::test]
fn empty_registry_keeps_project_navigator_and_workspace_placeholder(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    view.update_in(cx, |view, _, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        view.workspace.workspace_root = None;
        view.workspace.session_root = None;
        view.workspace.workspace_dock = None;
        view.session_ui.sessions = None;
        cx.notify();
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let mut layout = window.within("main-layout");
        let projects = layout.within("workspace-project-list");
        assert!(projects.try_find("add-project").is_some());
        assert!(projects.try_find("new-session").is_none());
        assert!(window.try_find("dock-area").is_none());
    });
}

#[gpui_kit::test]
fn empty_center_actions_follow_the_live_dock(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
    let capture = captured.clone();
    let (_root, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| crate::ui::test_support::app::new_isolated_app(window, cx));
        *capture.borrow_mut() = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let view = captured.borrow_mut().take().unwrap();
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        view.saved.persistence = Some(super::PersistenceCoordinator::new(
            super::UiMetadataStore::new(directory.path().join("empty-center-metadata.json")),
        ));
        view.session_ui.sessions = Some(std::rc::Rc::new(std::cell::RefCell::new(
            super::SessionController::new(
                super::RuntimeSupervisor::new(directory.path().join("not-pi")),
                directory.path().join("sessions"),
            ),
        )));
        register_test_service(&mut view.saved.metadata, &service);
        view.workspace.workspace_root = Some(service.root().to_path_buf());
        // `AppView::new` parks the real startup load before the test overrides
        // metadata, so a developer's persisted shell preferences can already be
        // mounted. Reset them so the empty-center toggle starts from the default
        // instead of inheriting the machine's `workspace_visible`.
        view.shell.shell_panels = crate::ui::shell::layout::ShellPanelPreferences::default();
        view.workspace.workspace_dock = Some(WorkspaceDock::new(window, cx));
        cx.notify();
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let mut layout = window.within("main-layout");
        let mut center = layout.within(("resizable-panel", 1usize));
        let empty = center.within("workspace-empty-center");
        assert!(empty.find("new-session").visible());
        assert!(empty.find("empty-show-files").visible());
        window.click("empty-show-files", cx);
    });
    view.read_with(cx, |view, _| {
        assert!(view.shell.shell_panels.workspace_visible)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("new-session", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.session_ui.catalog.sessions.len(), 1);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("workspace-empty-center").is_none());
    });
    view.update_in(cx, |view, window, cx| {
        let dock = view.workspace.workspace_dock.as_mut().unwrap();
        let mut saved = crate::workspaces::dock::empty_dock_state();
        saved.center.children = vec![crate::workspaces::dock::PanelSnapshot {
            panel_name: "TabPanel".into(),
            children: vec![crate::workspaces::dock::PanelSnapshot {
                panel_name: "FuturePanel".into(),
                children: vec![],
                info: crate::workspaces::dock::PanelSnapshotInfo::Panel(
                    serde_json::json!({"kind":"future"}),
                ),
            }],
            info: crate::workspaces::dock::PanelSnapshotInfo::Tabs { active_index: 0 },
        }];
        saved.center.info = crate::workspaces::dock::PanelSnapshotInfo::Stack {
            sizes: vec![200.],
            axis: 0,
        };
        dock.load(saved, window, cx).unwrap();
        cx.notify();
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let mut layout = window.within("main-layout");
        let center = layout.within(("resizable-panel", 1usize));
        assert!(center.try_find("workspace-empty-center").is_none());
    });
}

#[gpui_kit::test]
fn navigator_row_rename_validates_persists_and_cancels(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    let (project, workspace, second) = view.update_in(cx, |view, _, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        view.saved.persistence = Some(super::PersistenceCoordinator::new(
            super::UiMetadataStore::new(directory.path().join("rename-metadata.json")),
        ));
        register_test_service(&mut view.saved.metadata, &service);
        let project = view.saved.metadata.project_order[0].clone();
        view.saved
            .metadata
            .projects
            .get_mut(&project)
            .unwrap()
            .display_name =
            "A very long project name repeated many times across the navigator".repeat(3);
        let workspace = view.saved.metadata.active_workspace.clone().unwrap();
        let second = view
            .saved
            .metadata
            .create_workspace(&project, "Other".into())
            .unwrap();
        cx.notify();
        (project, workspace, second)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let mut layout = window.within("main-layout");
        let mut navigator = layout.within("workspace-project-list");
        let row_id = format!("project-row-{}", project.as_str());
        let row = navigator.within(row_id);
        assert!(
            row.find(format!("new-workspace-{}", project.as_str()))
                .visible()
        );
        assert!(
            row.find(format!("project-menu-{}", project.as_str()))
                .visible()
        );
    });
    cx.update(|window, cx| {
        window.click(format!("project-menu-{}", project.as_str()), cx);
        window.render_frame(cx);
        let mut menu = window.within("popup-menu");
        assert!(menu.find(0usize).visible());
        menu.click(0usize, cx);
    });
    view.read_with(cx, |view, cx| {
        let edit = view.workspace.rename.as_ref().unwrap();
        assert_eq!(edit.target, RenameTarget::Project(project.clone()));
        assert_eq!(
            edit.input.read(cx).value().as_ref(),
            view.saved.metadata.projects[&project].display_name
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let mut layout = window.within("main-layout");
        let navigator = layout.within("workspace-project-list");
        assert!(
            navigator
                .find(format!("rename-project-{}", project.as_str()))
                .visible()
        );
        window.input(" ", cx);
        window.click("save-row-rename", cx);
    });
    view.read_with(cx, |view, cx| {
        let edit = view.workspace.rename.as_ref().unwrap();
        assert!(edit.error.is_some());
        assert_eq!(edit.input.read(cx).value().as_ref(), " ");
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("cancel-row-rename", cx);
    });
    view.read_with(cx, |view, _| {
        assert!(view.workspace.rename.is_none());
        assert_ne!(
            view.saved.metadata.projects[&project].display_name,
            "Renamed project"
        );
    });
    view.update_in(cx, |view, window, cx| {
        view.begin_project_rename(&project, window, cx)
    });
    cx.update(|window, cx| window.render_frame(cx));
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |view, _| assert!(view.workspace.rename.is_none()));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("project-menu-{}", project.as_str()), cx);
        window.render_frame(cx);
        window.within("popup-menu").click(0usize, cx);
        window.render_frame(cx);
        assert!(
            window
                .find(format!("rename-project-{}", project.as_str()))
                .visible()
        );
        window.input("Renamed project", cx);
    });
    view.read_with(cx, |view, cx| {
        assert_eq!(
            view.workspace
                .rename
                .as_ref()
                .unwrap()
                .input
                .read(cx)
                .value()
                .as_ref(),
            "Renamed project"
        );
    });
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |view, _| {
        assert!(view.workspace.rename.is_none());
        assert_eq!(
            view.saved.metadata.projects[&project].display_name,
            "Renamed project"
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("workspace-menu-{}", second.as_str()), cx);
        window.render_frame(cx);
        let mut menu = window.within("popup-menu");
        assert!(menu.find(0usize).visible());
        menu.click(0usize, cx);
        window.render_frame(cx);
        assert!(
            window
                .find(format!("rename-workspace-{}", second.as_str()))
                .visible()
        );
        window.input("Test 1", cx);
    });
    view.read_with(cx, |view, cx| {
        let edit = view.workspace.rename.as_ref().unwrap();
        assert_eq!(edit.target, RenameTarget::Workspace(second.clone()));
        assert_eq!(edit.input.read(cx).value().as_ref(), "Test 1");
    });
    let input = view.read_with(cx, |view, _| {
        view.workspace.rename.as_ref().unwrap().input.clone()
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("save-row-rename", cx);
    });
    view.read_with(cx, |view, cx| {
        assert!(view.workspace.rename.as_ref().unwrap().error.is_some());
        assert_eq!(
            view.workspace
                .rename
                .as_ref()
                .unwrap()
                .input
                .read(cx)
                .value()
                .as_ref(),
            "Test 1"
        );
        assert_eq!(view.saved.metadata.workspaces[&second].name, "Other");
    });
    input.update_in(cx, |input, window, cx| {
        input.set_value("Renamed", window, cx)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("save-row-rename", cx);
    });
    view.read_with(cx, |view, _| {
        assert!(view.workspace.rename.is_none());
        assert_eq!(view.saved.metadata.workspaces[&second].name, "Renamed");
        assert_eq!(
            view.saved.metadata.active_workspace.as_ref(),
            Some(&workspace)
        );
        view.saved
            .persistence
            .as_ref()
            .unwrap()
            .flush(Duration::from_secs(2))
            .unwrap();
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("workspace-menu-{}", second.as_str()), cx);
        window.render_frame(cx);
        window.within("popup-menu").click(0usize, cx);
        window.render_frame(cx);
        window.input("Discarded", cx);
        window.click("cancel-row-rename", cx);
    });
    view.read_with(cx, |view, _| {
        assert!(view.workspace.rename.is_none());
        assert_eq!(view.saved.metadata.workspaces[&second].name, "Renamed");
    });
    let persisted = super::UiMetadataStore::new(directory.path().join("rename-metadata.json"))
        .load()
        .unwrap();
    assert_eq!(persisted.workspaces[&second].name, "Renamed");
    assert_eq!(persisted.projects[&project].display_name, "Renamed project");
}

#[gpui_kit::test]
async fn project_remove_menu_confirms_and_cascades_workspace_metadata(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
    let capture = captured.clone();
    let (_root, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| {
            let mut view = crate::ui::test_support::app::new_isolated_app(window, cx);
            view.saved.startup_metadata_request = None;
            view
        });
        *capture.borrow_mut() = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let view = captured.borrow_mut().take().unwrap();
    let persistence_path = directory.path().join("project-remove-dialog.json");
    let mut persisted_initial = UiStateV3::default();
    register_test_service(&mut persisted_initial, &service);
    persisted_initial.select_workspace(None).unwrap();
    let project = persisted_initial.project_order[0].clone();
    super::UiMetadataStore::new(persistence_path.clone())
        .save(&persisted_initial)
        .unwrap();
    let (initial, dock_id) = view.update_in(cx, |view, _window, _cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        view.saved.persistence = Some(super::PersistenceCoordinator::new(
            super::UiMetadataStore::new(persistence_path.clone()),
        ));
        register_test_service(&mut view.saved.metadata, &service);
        view.saved.metadata.select_workspace(None).unwrap();
        view.workspace.workspace_root = None;
        view.workspace.workspace_dock = None;
        let dock_id = None;
        (view.saved.metadata.clone(), dock_id)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("project-menu-{}", project.as_str()), cx);
        window.render_frame(cx);
        let mut menu = window.within("popup-menu");
        assert!(menu.find(2usize).visible());
        menu.click(2usize, cx);
        window.render_frame(cx);
        assert!(window.has_active_dialog(cx));
        let dialog = window.within("dialog-0");
        assert!(dialog.find("ok").visible());
        assert!(dialog.find("cancel").visible());
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata, initial);
        assert!(view.workspace.pending_project_removal.is_none());
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        let mut dialog = window.within("dialog-0");
        dialog.click("ok", cx);
        window.render_frame(cx);
    });
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(1), |window, cx| {
        !window.has_active_dialog(cx)
    })
    .await;
    view.read_with(cx, |view, _| {
        assert!(!view.saved.metadata.projects.contains_key(&project));
        assert!(view.saved.metadata.workspaces.is_empty());
        assert!(view.saved.metadata.snapshots.is_empty());
        assert!(view.saved.metadata.active_workspace.is_none());
        assert_eq!(
            view.workspace
                .workspace_dock
                .as_ref()
                .map(|dock| dock.area().entity_id()),
            dock_id
        );
        assert!(view.workspace.workspace_switch_state.is_none());
        view.saved
            .persistence
            .as_ref()
            .unwrap()
            .flush(Duration::from_secs(2))
            .unwrap();
    });
    let persisted = super::UiMetadataStore::new(persistence_path)
        .load()
        .unwrap();
    assert!(!persisted.projects.contains_key(&project));
    assert!(persisted.workspaces.is_empty());
    assert!(persisted.snapshots.is_empty());
}

#[gpui_kit::test]
fn project_removal_cascade_preserves_unrelated_data_and_storage(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    let metadata_path = directory.path().join("remove-menu-metadata.json");
    let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
    let capture = captured.clone();
    let (_root, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| crate::ui::test_support::app::new_isolated_app(window, cx));
        *capture.borrow_mut() = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let view = captured.borrow_mut().take().unwrap();
    let (
        project,
        workspaces,
        unrelated,
        unrelated_workspace,
        workspace,
        file_id,
        draft_store,
        history_file,
    ) = view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        view.saved.persistence = Some(super::PersistenceCoordinator::new(
            super::UiMetadataStore::new(metadata_path.clone()),
        ));
        register_test_service(&mut view.saved.metadata, &service);
        let project = view.saved.metadata.project_order[0].clone();
        let second = view
            .saved
            .metadata
            .create_workspace(&project, "Second".into())
            .unwrap();
        let unrelated_root = directory.path().join("unrelated-project");
        std::fs::create_dir(&unrelated_root).unwrap();
        let unrelated_id = crate::domain::workspace::ProjectId::from_canonical_root(
            &std::fs::canonicalize(&unrelated_root).unwrap(),
        )
        .unwrap();
        let unrelated_workspace = view
            .saved
            .metadata
            .register_project(crate::domain::workspace::ProjectMetadata {
                id: unrelated_id.clone(),
                display_name: "Unrelated".into(),
                description: None,
            })
            .unwrap();
        let workspace = view.saved.metadata.active_workspace.clone().unwrap();
        let file_id = crate::domain::workspace::WorkspaceFileId::new("sentinel.txt").unwrap();
        let draft_store = crate::persistence::DraftStore::new(directory.path().join("draft-store"));
        draft_store
            .save(&crate::persistence::FileDraft {
                workspace_id: workspace.clone(),
                file_id: file_id.clone(),
                revision: 1,
                text: "preserved draft sentinel".into(),
                baseline_text: None,
                baseline_fingerprint: None,
                line_ending: crate::files::LineEnding::None,
                source_state: crate::persistence::DraftSourceState::Dirty,
            })
            .unwrap();
        view.saved.draft_store = draft_store.clone();
        let history_dir = directory.path().join("pi-history");
        std::fs::create_dir(&history_dir).unwrap();
        let history_file = history_dir.join("session.jsonl");
        std::fs::write(&history_file, "pi history sentinel\\n").unwrap();
        // Keep this test on the direct metadata path while still rendering the
        // actual Project menu and confirmation dialog.
        view.saved.metadata.select_workspace(None).unwrap();
        view.workspace.workspace_root = None;
        view.workspace.workspace_dock = None;
        let _ = (window, cx);
        (
            project,
            vec![second],
            unrelated_id,
            unrelated_workspace,
            workspace,
            file_id,
            draft_store,
            history_file,
        )
    });
    adopt_fixture_registry(&view, cx);
    let owned_workspaces = view.read_with(cx, |view, _| {
        view.saved
            .metadata
            .workspaces
            .values()
            .filter(|workspace| workspace.project_id == project)
            .map(|workspace| workspace.id.clone())
            .collect::<Vec<_>>()
    });
    assert_eq!(owned_workspaces.len(), 2);
    assert_eq!(workspaces.len(), 1);
    view.update_in(cx, |view, window, cx| {
        assert!(view.remove_project(&project, window, cx));
    });
    super::close::backend_wait(&view, cx, |view, _| {
        view.workspace.workspace_teardown.is_none()
    });
    view.read_with(cx, |view, _| {
        assert!(!view.saved.metadata.projects.contains_key(&project));
        assert!(owned_workspaces.iter().all(|id| {
            !view.saved.metadata.workspaces.contains_key(id)
                && !view.saved.metadata.snapshots.contains_key(id)
        }));
        assert_eq!(view.saved.metadata.project_order, vec![unrelated.clone()]);
        assert_eq!(
            view.saved.metadata.workspace_order,
            vec![unrelated_workspace.clone()]
        );
        assert!(
            view.saved
                .metadata
                .workspaces
                .contains_key(&unrelated_workspace)
        );
        assert!(
            view.saved
                .metadata
                .snapshots
                .contains_key(&unrelated_workspace)
        );
        assert!(view.saved.metadata.active_workspace.is_none());
    });
    view.read_with(cx, |view, _| {
        view.saved
            .persistence
            .as_ref()
            .unwrap()
            .flush(Duration::from_secs(2))
            .unwrap();
    });
    let persisted = super::UiMetadataStore::new(metadata_path).load().unwrap();
    assert_eq!(persisted.projects.len(), 1);
    assert!(persisted.projects.contains_key(&unrelated));
    assert_eq!(persisted.workspaces.len(), 1);
    assert!(persisted.workspaces.contains_key(&unrelated_workspace));
    assert_eq!(persisted.snapshots.len(), 1);
    assert!(persisted.snapshots.contains_key(&unrelated_workspace));
    assert!(persisted.active_workspace.is_none());
    assert!(directory.path().exists());
    assert_eq!(
        std::fs::read_to_string(&history_file).unwrap(),
        "pi history sentinel\\n"
    );
    assert_eq!(
        draft_store
            .load(&workspace, &file_id)
            .unwrap()
            .unwrap()
            .text,
        "preserved draft sentinel"
    );
    join_fixture_owner(&view, cx);
}

#[gpui_kit::test]
fn confirmed_active_project_removal_waits_for_resource_switch(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    let capture = std::rc::Rc::new(std::cell::RefCell::new(None));
    let captured = capture.clone();
    let (_root, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| crate::ui::test_support::app::new_isolated_app(window, cx));
        *capture.borrow_mut() = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let view = captured.borrow_mut().take().unwrap();
    let (project, original, dock_id) = view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        register_test_service(&mut view.saved.metadata, &service);
        view.saved.persistence = None;
        view.workspace.workspace_root = Some(service.root().to_path_buf());
        view.workspace.workspace_dock = Some(WorkspaceDock::new(window, cx));
        (
            view.saved.metadata.project_order[0].clone(),
            view.saved.metadata.clone(),
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .area()
                .entity_id(),
        )
    });
    adopt_fixture_registry(&view, cx);
    view.update_in(cx, |view, window, cx| {
        assert!(view.remove_project(&project, window, cx));
    });
    super::close::backend_wait(&view, cx, |view, cx| view.removal_failure(cx).is_some());
    view.read_with(cx, |view, cx| {
        assert_eq!(view.saved.metadata, original);
        assert_eq!(
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .area()
                .entity_id(),
            dock_id
        );
        assert_eq!(
            view.removal_failure(cx).map(|key| key.target),
            Some(crate::ui::workspace::teardown::RemovalTarget::Project(
                project.clone()
            ))
        );
        assert!(view.workspace.workspace_teardown.is_some());
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.within("dialog").find("ok").visible());
        assert!(window.within("dialog").find("cancel").visible());
        assert!(window.try_find("dismiss-banner").is_none());
        window.within("dialog").click("ok", cx);
    });
    super::close::backend_wait(&view, cx, |view, cx| view.removal_failure(cx).is_some());
    view.read_with(cx, |view, _| assert_eq!(view.saved.metadata, original));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("dialog").click("cancel", cx);
    });
    super::close::backend_wait(&view, cx, |view, _| {
        view.workspace.workspace_teardown.is_none()
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata, original);
        assert!(view.workspace.pending_project_removal.is_none());
    });
    join_fixture_owner(&view, cx);
}

#[gpui_kit::test]
fn active_project_removal_session_cancel_keeps_dirty_files(cx: &mut TestAppContext) {
    let (directory, view, surface, alpha, beta, cx) = super::close::backend_files_fixture(cx);
    surface.update_in(cx, |surface, window, cx| {
        surface.edit_for_test(&alpha, "changed ", window, cx);
        surface.edit_for_test(&beta, "changed ", window, cx);
    });
    let id =
        super::close::backend_idle_session(&view, cx, directory.path().to_path_buf(), "active");
    super::close::backend_start_session(&view, cx, &id, false);
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    let original = view.read_with(cx, |view, _| view.saved.metadata.clone());
    let selected = original.active_workspace.clone().unwrap();
    let project = original.project_order[0].clone();
    view.update_in(cx, |view, window, cx| {
        assert!(view.remove_project(&project, window, cx));
    });
    for _ in 0..2 {
        super::close::backend_wait(&view, cx, |view, cx| {
            view.removal_file_decision(cx).is_some()
        });
        cx.update(|window, cx| {
            window
                .within("dialog")
                .click("workspace-removal-file-discard", cx)
        });
    }
    super::close::backend_wait(&view, cx, |view, _| view.removal_decision().is_some());
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.within("dialog").click("cancel", cx);
    });
    super::close::backend_wait(&view, cx, |view, _| {
        view.workspace.workspace_teardown.is_none()
    });
    view.read_with(cx, |view, cx| {
        assert_eq!(view.saved.metadata, original);
        assert_eq!(
            view.saved.metadata.active_workspace.as_ref(),
            Some(&selected)
        );
        assert!(view.workspace.pending_project_removal.is_none());
        assert!(view.workspace.pending_workspace_switch.is_none());
        assert!(view.workspace.workspace_switch_state.is_none());
        assert!(view.workspace.workspace_root.is_some());
        assert!(view.workspace.workspace_dock.is_some());
        assert!(view.file_ui.files_surface.is_some());
        assert!(view.session_ui.sessions.is_some());
        assert!(surface.read(cx).is_open(&alpha, cx));
        assert!(surface.read(cx).is_open(&beta, cx));
        assert_eq!(resource.read(cx).runtime_state(), &RuntimeState::Running);
        assert_eq!(view.session_resource(&id).unwrap(), resource);
    });
    assert_eq!(
        std::fs::read_to_string(directory.path().join("alpha.rs")).unwrap(),
        "alpha\n"
    );
    assert_eq!(
        std::fs::read_to_string(directory.path().join("beta.rs")).unwrap(),
        "beta\n"
    );
    assert!(!directory.path().join(format!("stopping-{}", id.0)).exists());
    std::fs::write(
        directory.path().join(format!("release-stop-{}", id.0)),
        "release",
    )
    .unwrap();
    join_fixture_owner(&view, cx);
}

#[gpui_kit::test]
fn confirmed_active_project_removal_commits_after_resource_release(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    let project = view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        view.saved.persistence = Some(super::PersistenceCoordinator::new(
            super::UiMetadataStore::new(directory.path().join("remove-metadata.json")),
        ));
        register_test_service(&mut view.saved.metadata, &service);
        view.workspace.workspace_root = Some(service.root().to_path_buf());
        view.workspace.workspace_dock = Some(WorkspaceDock::new(window, cx));
        let project = view.saved.metadata.project_order[0].clone();
        view.saved
            .metadata
            .create_workspace(&project, "Other".into())
            .unwrap();
        project
    });
    adopt_fixture_registry(&view, cx);
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = Some(42);
        assert!(view.remove_project(&project, window, cx));
        assert!(view.saved.startup_metadata_request.is_none());
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while view.read_with(cx, |view, _| view.workspace.workspace_teardown.is_some()) {
        assert!(
            Instant::now() < deadline,
            "removal stalled: {:?}",
            view.read_with(cx, |view, _| view.shell.latest_banner().map(str::to_owned))
        );
        run_ready_tasks(cx);
        view.update_in(cx, |view, window, cx| view.poll_updates(window, cx));
        thread::yield_now();
    }
    view.read_with(cx, |view, _| {
        assert!(!view.saved.metadata.projects.contains_key(&project));
        assert!(view.saved.metadata.workspaces.is_empty());
        assert!(view.saved.metadata.snapshots.is_empty());
        assert!(view.saved.metadata.active_workspace.is_none());
        assert!(view.workspace.workspace_dock.is_none());
        assert!(view.workspace.workspace_root.is_none());
        view.saved
            .persistence
            .as_ref()
            .unwrap()
            .flush(Duration::from_secs(2))
            .unwrap();
    });
    let persisted = super::UiMetadataStore::new(directory.path().join("remove-metadata.json"))
        .load()
        .unwrap();
    assert!(persisted.projects.is_empty());
    assert!(persisted.workspaces.is_empty());
    assert!(persisted.snapshots.is_empty());
    assert!(persisted.active_workspace.is_none());
    assert!(directory.path().exists());
    join_fixture_owner(&view, cx);
}

#[gpui_kit::test]
fn workspace_switch_cancel_preserves_mount_and_no_runtime_is_stopped(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    let (first, second, dock_id) = view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        let mut metadata = UiStateV3::default();
        register_test_service(&mut metadata, &service);
        let first = metadata.active_workspace.clone().unwrap();
        let project = metadata.project_order[0].clone();
        let second = metadata.create_workspace(&project, "Other".into()).unwrap();
        view.saved.metadata = metadata;
        view.workspace.workspace_root = Some(service.root().to_path_buf());
        view.workspace.workspace_dock = Some(WorkspaceDock::new(window, cx));
        let dock_id = view
            .workspace
            .workspace_dock
            .as_ref()
            .unwrap()
            .area()
            .entity_id();
        (first, second, dock_id)
    });
    view.update_in(cx, |view, window, cx| {
        view.request_workspace_switch(second.clone(), window, cx);
    });
    view.update_in(cx, |view, window, cx| {
        view.cancel_workspace_switch(window, cx)
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.active_workspace.as_ref(), Some(&first));
        assert_eq!(
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .area()
                .entity_id(),
            dock_id
        );
        assert!(view.workspace.pending_workspace_switch.is_none());
    });
}

#[gpui_kit::test]
fn switching_from_dirty_files_persists_drafts_without_a_file_prompt(cx: &mut TestAppContext) {
    let (directory, view, surface, alpha, beta, cx) = close_fixture(cx);
    // Direct selection captures the retained buffers before release.
    // Avoid starting asynchronous catalog/registry discovery in this fixture.
    view.update_in(cx, |view, _, _| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
    });
    let (first, second, dock_id, surface_id) = view.update_in(cx, |view, _, _| {
        let first = view.saved.metadata.active_workspace.clone().unwrap();
        let project = view.saved.metadata.project_order[0].clone();
        let second = view
            .saved
            .metadata
            .create_workspace(&project, "Other".into())
            .unwrap();
        (
            first,
            second,
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .area()
                .entity_id(),
            view.file_ui.files_surface.as_ref().unwrap().entity_id(),
        )
    });
    adopt_fixture_registry(&view, cx);
    view.update_in(cx, |view, window, cx| {
        view.request_workspace_switch(second.clone(), window, cx);
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while !view.read_with(cx, |view, _| {
        view.saved.metadata.active_workspace.as_ref() == Some(&second)
    }) {
        assert!(
            Instant::now() < deadline,
            "workspace validation did not complete: {:?}",
            view.read_with(cx, |view, _| view.shell.latest_banner().map(str::to_owned))
        );
        cx.background_executor
            .advance_clock(Duration::from_millis(2));
        run_ready_tasks(cx);
        thread::yield_now();
    }
    view.read_with(cx, |view, cx| {
        assert!(view.workspace.pending_workspace_switch.is_none());
        assert_ne!(
            view.file_ui.files_surface.as_ref().unwrap().entity_id(),
            surface_id
        );
        assert_ne!(
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .area()
                .entity_id(),
            dock_id
        );
        assert!(surface.read(cx).is_open(&alpha, cx));
        assert!(surface.read(cx).is_open(&beta, cx));
        let store = &view.saved.draft_store;
        assert!(
            store
                .load(&first, &alpha)
                .unwrap()
                .unwrap()
                .text
                .starts_with("changed ")
        );
        assert!(
            store
                .load(&first, &beta)
                .unwrap()
                .unwrap()
                .text
                .starts_with("changed ")
        );
    });
    assert_eq!(
        std::fs::read_to_string(directory.path().join("alpha.rs")).unwrap(),
        "alpha\n"
    );
    view.update_in(cx, |view, window, cx| {
        view.request_workspace_switch(first.clone(), window, cx)
    });
    drain_until(&view, cx, |view, cx| {
        view.saved.metadata.active_workspace.as_ref() == Some(&first)
            && view.file_ui.files_surface.as_ref().is_some_and(|surface| {
                surface.read_with(cx, |surface, cx| {
                    surface
                        .snapshot_drafts(cx)
                        .is_ok_and(|drafts| drafts.len() == 2)
                })
            })
    });
    view.read_with(cx, |view, cx| {
        let drafts = view
            .file_ui
            .files_surface
            .as_ref()
            .unwrap()
            .read(cx)
            .snapshot_drafts(cx)
            .unwrap();
        assert!(
            drafts
                .iter()
                .any(|draft| draft.file_id == alpha && draft.text.starts_with("changed "))
        );
    });
}

#[gpui_kit::test]
fn draft_write_failure_keeps_outgoing_editors_mounted(cx: &mut TestAppContext) {
    let (directory, view, surface, alpha, beta, cx) = close_fixture(cx);
    let blocked = directory.path().join("blocked-drafts");
    std::fs::write(&blocked, "not a directory").unwrap();
    let (first, target, dock_id) = view.update_in(cx, |view, _, _| {
        view.saved.draft_store = crate::persistence::DraftStore::new(blocked);
        let first = view.saved.metadata.active_workspace.clone().unwrap();
        let project = view.saved.metadata.project_order[0].clone();
        let target = view
            .saved
            .metadata
            .create_workspace(&project, "Target".into())
            .unwrap();
        (
            first,
            target,
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .area()
                .entity_id(),
        )
    });
    adopt_fixture_registry(&view, cx);
    let key = view.read_with(cx, |view, _| view.selected_workspace_key().unwrap());
    let drafts = surface.read_with(cx, |surface, cx| surface.snapshot_drafts(cx).unwrap());
    view.update_in(cx, |view, window, cx| {
        view.request_workspace_switch(target.clone(), window, cx)
    });
    // Destination draft restoration may publish a later notice. The retained
    // writer's failure must still be visible in the actual shell notice stack.
    drain_until(&view, cx, |view, _| {
        view.shell.notices.iter().any(|notice| {
            notice
                .message
                .contains("Could not persist retained workspace drafts")
        })
    });
    view.read_with(cx, |view, cx| {
        // The asynchronous write fails after direct selection. Retain the
        // original owner and buffers without undoing that newer selection.
        assert_eq!(view.saved.metadata.active_workspace.as_ref(), Some(&target));
        assert_eq!(key.workspace, first);
        let resident = &view.workspace.residents[&key];
        assert_eq!(resident.dock.as_ref().unwrap().area().entity_id(), dock_id);
        assert_eq!(resident.files.files_surface.as_ref(), Some(&surface));
        assert!(surface.read(cx).is_open(&alpha, cx));
        assert!(surface.read(cx).is_open(&beta, cx));
        assert_eq!(
            serde_json::to_value(surface.read(cx).snapshot_drafts(cx).unwrap()).unwrap(),
            serde_json::to_value(&drafts).unwrap()
        );
    });
    join_fixture_owner(&view, cx);
}

#[gpui_kit::test]
fn workspace_switch_later_session_cancel_retains_previously_approved_files(
    cx: &mut TestAppContext,
) {
    let (directory, view, surface, alpha, beta, cx) = close_fixture(cx);
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "active");
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    resource.update(cx, |resource, cx| {
        resource.set_runtime_state(RuntimeState::Running);
        resource.drafts_mut().prompt = "retained draft".into();
        cx.notify();
    });
    let original = view.read_with(cx, |view, cx| {
        (
            view.saved.metadata.active_workspace.clone(),
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .area()
                .entity_id(),
            view.workspace.workspace_dock.as_ref().unwrap().dump(cx),
        )
    });
    begin_test_workspace_switch(&view, cx);
    assert!(
        surface.read_with(cx, |surface, cx| surface.is_open(&alpha, cx)
            && surface.is_open(&beta, cx))
    );
    view.update_in(cx, |view, window, cx| {
        assert_eq!(
            view.workspace
                .workspace_switch_state
                .as_ref()
                .unwrap()
                .decision
                .as_ref(),
            Some(&id)
        );
        view.decide_session_close(&id, false, window, cx);
    });
    view.read_with(cx, |view, cx| {
        assert!(view.workspace.workspace_switch_state.is_none());
        assert_eq!(view.saved.metadata.active_workspace, original.0);
        assert_eq!(
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .area()
                .entity_id(),
            original.1
        );
        assert_eq!(
            view.session_resource(&id).unwrap().entity_id(),
            resource.entity_id()
        );
        assert_eq!(resource.read(cx).drafts().prompt, "retained draft");
        assert!(surface.read(cx).is_open(&alpha, cx));
        assert!(surface.read(cx).is_open(&beta, cx));
    });
    assert!(directory.path().join("alpha.rs").exists());
}

#[gpui_kit::test]
fn workspace_switch_commits_saved_tabs_and_target_preferences(cx: &mut TestAppContext) {
    let (_directory, view, surface, alpha, beta, cx) = close_fixture(cx);
    let original = view.read_with(cx, |view, cx| {
        (
            view.saved.metadata.active_workspace.clone().unwrap(),
            view.workspace.workspace_dock.as_ref().unwrap().dump(cx),
        )
    });
    let target = view.update(cx, |view, _| {
        let project = view.saved.metadata.project_order[0].clone();
        let target = view
            .saved
            .metadata
            .create_workspace(&project, "Target".into())
            .unwrap();
        let snapshot = view.saved.metadata.snapshots.get_mut(&target).unwrap();
        snapshot.files_panel_width = 256.;
        snapshot.files_panel_visible = true;
        target
    });
    adopt_fixture_registry(&view, cx);
    view.update_in(cx, |view, window, cx| {
        view.request_workspace_switch(target.clone(), window, cx)
    });
    drain_until(&view, cx, |view, _| {
        view.saved.metadata.active_workspace.as_ref() == Some(&target)
    });
    view.read_with(cx, |view, cx| {
        assert_eq!(view.saved.metadata.snapshots[&original.0].dock, original.1);
        assert!(view.shell.shell_panels.workspace_visible);
        assert_eq!(view.shell.shell_panels.workspace_width, 256.);
        assert!(view.workspace.workspace_switch_state.is_none());
        assert!(surface.read(cx).is_open(&alpha, cx));
        assert!(surface.read(cx).is_open(&beta, cx));
    });
}

#[gpui_kit::test]
fn discovery_keeps_closed_tabs_closed_and_rejects_old_mount_generation(cx: &mut TestAppContext) {
    let (directory, view, _surface, _, _, cx) = close_fixture(cx);
    let id = SessionId::new("closed-owned");
    let summary = SessionSummary {
        id: id.clone(),
        session_file: None,
        workspace_root: directory.path().to_path_buf(),
        name: Some("Closed".into()),
        first_message: None,
        name_display: None,
        last_activity: 0,
        runtime_state: RuntimeState::Dormant,
        unread_activity: false,
    };
    view.update_in(cx, |view, window, cx| {
        let active = view.saved.metadata.active_workspace.clone().unwrap();
        view.saved
            .metadata
            .assign_session(&active, id.clone())
            .unwrap();
        view.background.catalog_generation = 2;
        view.apply_background_event(
            super::BackgroundEvent::Sessions(Some(active.clone()), 1, Ok(vec![summary.clone()])),
            window,
            cx,
        );
        assert!(!view.session_ui.catalog.sessions.contains_key(&id));
        view.apply_background_event(
            super::BackgroundEvent::Sessions(Some(active), 2, Ok(vec![summary])),
            window,
            cx,
        );
        assert!(view.session_ui.catalog.sessions.contains_key(&id));
        assert!(view.session_resource(&id).is_none());
        assert!(
            !view
                .workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .is_registered(&crate::domain::workspace::WorkspaceTabKey::session(
                    id.clone()
                ))
        );
    });
}

#[gpui_kit::test]
fn navigator_mounts_projects_and_workspaces_without_session_rows(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    view.update_in(cx, |view, _, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.workspace.workspace_root = Some(service.root().to_path_buf());
        register_test_service(&mut view.saved.metadata, &service);
        let first = view.saved.metadata.active_workspace.clone().unwrap();
        let project = view.saved.metadata.project_order[0].clone();
        let second = view
            .saved
            .metadata
            .create_workspace(&project, "Second".into())
            .unwrap();
        let owned = SessionId::new("owned-session");
        let other = SessionId::new("other-session");
        view.saved
            .metadata
            .assign_session(&first, owned.clone())
            .unwrap();
        view.saved
            .metadata
            .assign_session(&second, other.clone())
            .unwrap();
        for (id, name) in [(owned, "Mine"), (other, "Other")] {
            view.session_ui.catalog.sessions.insert(
                id.clone(),
                SessionSummary {
                    id,
                    session_file: None,
                    workspace_root: service.root().to_path_buf(),
                    name: Some(name.into()),
                    first_message: None,
                    name_display: None,
                    last_activity: 0,
                    runtime_state: RuntimeState::Dormant,
                    unread_activity: false,
                },
            );
        }
        cx.notify();
    });
    let project_id = view.read_with(cx, |view, _| view.saved.metadata.project_order[0].clone());
    cx.update(|window, cx| {
        window.render_frame(cx);
        let mut layout = window.within("main-layout");
        let navigator = layout.within("workspace-project-list");
        {
            let projects = &navigator;
            assert!(projects.try_find("add-project").is_some());
            assert!(
                projects
                    .try_find(format!("new-workspace-{}", project_id.as_str()))
                    .is_some()
            );
            assert!(projects.try_find("new-session").is_none());
            assert!(projects.try_find("close-session-owned-session").is_none());
            assert!(projects.try_find("close-session-other-session").is_none());
            assert!(projects.try_find("workspace-session-list").is_none());
            assert!(projects.try_find("session-row-owned-session").is_none());
            assert!(projects.try_find("session-row-other-session").is_none());
        }
        assert!(navigator.try_find("workspace-session-list").is_none());
    });
}
