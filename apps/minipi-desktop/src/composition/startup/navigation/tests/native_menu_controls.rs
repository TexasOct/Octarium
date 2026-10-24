use super::super::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};
#[track_caller]
fn persisted(
    cx: &mut gpui_kit::VisualTestContext,
    store: &UiMetadataStore,
    drafts: &DraftStore,
    ready: impl Fn(&UiStateV3) -> bool,
) -> UiStateV3 {
    let deadline = Instant::now() + Duration::from_secs(6);
    let mut last_state;
    loop {
        cx.run_until_parked();
        let navigator_ready = cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find("navigator-ready").is_some()
        });
        match minipi_backend::app::read_adopted_split(store, drafts) {
            Ok(adopted) => {
                let state = client_view_from_published(&adopted.published);
                last_state = format!(
                    "workspaces={:?}, active={:?}, navigator_ready={navigator_ready}",
                    state.workspace_order, state.active_workspace
                );
                if ready(&state) && navigator_ready {
                    return state;
                }
            }
            Err(error) => {
                last_state =
                    format!("store read failed: {error}; navigator_ready={navigator_ready}")
            }
        }
        assert!(
            Instant::now() < deadline,
            "native menu persistence did not settle: {last_state}"
        );
        cx.background_executor
            .advance_clock(Duration::from_millis(4));
        std::thread::sleep(Duration::from_millis(2));
    }
}
#[gpui_kit::test]
fn navigation_real_native_empty_menu_registers_renames_and_selects_original_activated_store(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        minipi_ui_theme::register_themes(cx);
        cx.set_reduce_motion(true);
    });
    let dir = tempfile::tempdir().unwrap();
    let project_root = dir.path().join("project");
    std::fs::create_dir(&project_root).unwrap();
    let metadata_path = dir.path().join("metadata.json");
    let store = UiMetadataStore::new(metadata_path.clone());
    let drafts = DraftStore::for_metadata_path(&metadata_path);
    let services = AppServices::from_config(minipi_backend::app::StartupConfig {
        metadata_path,
        session_root_override: Some(dir.path().join("history")),
    });
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let placeholder = cx.new(|_| minipi_ui_workspace::navigation::Navigator::default());
        let settings = cx.new(|_| minipi_ui_settings::SettingsView::new(|_, _, _| {}));
        let shell = cx.new(|cx| {
            minipi_ui_shell::ShellView::new(
                minipi_ui_shell::ShellSlots {
                    navigator: placeholder.clone().into(),
                    center: placeholder.into(),
                    workspace: None,
                },
                minipi_ui_app::shell_labels(minipi_domain::settings::locale::SupportedLocale::EnUs),
                cx,
            )
        });
        let root = cx.new(|cx| {
            minipi_ui_app::AppView::<NativeStartupResources, crate::LocalTerminalRuntime>::new(
                shell,
                settings,
                || minipi_domain::settings::locale::SupportedLocale::EnUs,
                window,
                cx,
            )
        });
        root.update(cx, |root, cx| {
            root.enable_native(window, cx);
            root.begin_startup(
                1,
                crate::native::NativeStartup(LocalStartup(services)),
                window,
                cx,
            );
        });
        gpui_kit::component::Root::new(root, window, cx)
    });
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(1000.)));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("add-project", cx);
    });
    cx.cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        Some(vec![project_root.clone()])
    });
    let state = persisted(cx, &store, &drafts, |state| {
        state.projects.len() == 1 && state.active_workspace.is_some()
    });
    let project = state.project_order[0].clone();
    let first = state.active_workspace.unwrap();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("new-workspace-{}", project.as_str()), cx);
    });
    let state = persisted(cx, &store, &drafts, |state| {
        state.workspaces.len() == 2
            && state
                .active_workspace
                .as_ref()
                .is_some_and(|id| id != &first)
    });
    let second = state.active_workspace.unwrap();
    assert_ne!(first, second);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("workspace-menu-{}", second.as_str()), cx);
        window.render_frame(cx);
        window.within("popup-menu").click(0usize, cx);
        window.render_frame(cx);
        window.input("Native workspace", cx);
        window.click("save-row-rename", cx);
    });
    persisted(cx, &store, &drafts, |state| {
        state.workspaces[&second].name == "Native workspace"
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("project-menu-{}", project.as_str()), cx);
        window.render_frame(cx);
        window.within("popup-menu").click(0usize, cx);
        window.render_frame(cx);
        window.input("Native project", cx);
        window.click("save-row-rename", cx);
    });
    persisted(cx, &store, &drafts, |state| {
        state.projects[&project].display_name == "Native project"
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(first.as_str().to_owned(), cx);
    });
    let state = persisted(cx, &store, &drafts, |state| {
        state.active_workspace.as_ref() == Some(&first)
    });
    assert_eq!(state.workspace_order, vec![first.clone(), second.clone()]);
    assert_eq!(state.snapshots.len(), 2);
    // Delete an already visited hidden workspace while retaining A's foreground.
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("new-workspace-{}", project.as_str()), cx);
    });
    let state = persisted(cx, &store, &drafts, |state| {
        state.workspaces.len() == 3
            && state
                .active_workspace
                .as_ref()
                .is_some_and(|id| id != &first && id != &second)
    });
    let hidden = state.active_workspace.unwrap();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(first.as_str().to_owned(), cx);
    });
    persisted(cx, &store, &drafts, |state| {
        state.active_workspace.as_ref() == Some(&first)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("workspace-menu-{}", hidden.as_str()), cx);
        window.render_frame(cx);
        window.within("popup-menu").click(2usize, cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("navigation-remove-confirm").visible());
        window.click("navigation-remove-confirm", cx);
    });
    let state = persisted(cx, &store, &drafts, |state| {
        !state.workspaces.contains_key(&hidden) && state.active_workspace.as_ref() == Some(&first)
    });
    assert_eq!(state.workspace_order, vec![first.clone(), second.clone()]);
    assert_eq!(state.snapshots.len(), 2);
    // Selected deletion leaves the same window navigator usable with an empty center.
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("workspace-menu-{}", first.as_str()), cx);
        window.render_frame(cx);
        window.within("popup-menu").click(2usize, cx);
    });
    // Menu actions publish through GPUI's deferred event effects. Observe the
    // next completed frame before using the root's confirmation control.
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("navigation-remove-confirm").visible());
        window.click("navigation-remove-confirm", cx);
    });
    persisted(cx, &store, &drafts, |state| {
        !state.workspaces.contains_key(&first) && state.active_workspace.is_none()
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(second.as_str().to_owned(), cx);
    });
    persisted(cx, &store, &drafts, |state| {
        state.active_workspace.as_ref() == Some(&second)
    });
    // Create another resident, then cascade through selected and hidden UI owners.
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("new-workspace-{}", project.as_str()), cx);
    });
    persisted(cx, &store, &drafts, |state| {
        state.workspaces.len() == 2
            && state
                .active_workspace
                .as_ref()
                .is_some_and(|id| id != &second)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(format!("project-menu-{}", project.as_str()), cx);
        window.render_frame(cx);
        window.within("popup-menu").click(2usize, cx);
    });
    // Menu actions publish through GPUI's deferred event effects. Observe the
    // next completed frame before using the root's confirmation control.
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("navigation-remove-confirm").visible());
        window.click("navigation-remove-confirm", cx);
    });
    persisted(cx, &store, &drafts, |state| {
        state.projects.is_empty() && state.workspaces.is_empty()
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("add-project", cx);
    });
    assert!(cx.cx.did_prompt_for_paths());
    cx.cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
}
