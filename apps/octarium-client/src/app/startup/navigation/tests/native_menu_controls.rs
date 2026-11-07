use gpui_kit::{AppContext as _, TestAppContext, test::TestWindowExt as _};
use octarium_host::AppServices;

use super::super::*;
use crate::workspaces::LocalTerminalRuntime;

mod runtime;
/// Creates a workspace the way the UI does: the add action opens the guided
/// page, and its first prompt names and registers the row.
fn create_workspace(cx: &mut gpui_kit::VisualTestContext, project: &ProjectId, prompt: &str) {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.hover(format!("project-row-{}", project.as_str()), cx);
        window.render_frame(cx);
        window.click(format!("new-workspace-{}", project.as_str()), cx);
    });
    // Session-free catalog discovery now starts on page entry. Let the
    // injected background read settle before invoking the first prompt.
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.input(prompt, cx);
        window.render_frame(cx);
        window.click("workspace-create-start", cx);
    });
}

/// The page starts the workspace's first session, and its registry assignment
/// is the authority field a later removal compares. The assignment becomes
/// durable when the workspace is captured, so navigate away and then wait for
/// the exact workspace row.
fn session_assigned(state: &UiStateV3, id: &WorkspaceId) -> bool {
    state
        .workspaces
        .get(id)
        .is_some_and(|workspace| !workspace.session_ids.is_empty())
}

/// Workspaces created from the page own a session. Removal may therefore need
/// the session-close decision that removal of empty workspaces never showed,
/// and it may arrive after the runtime has been prepared for stopping.
fn confirm_session_close(cx: &mut gpui_kit::VisualTestContext) {
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut progressed = false;
    loop {
        let (ready, confirmed) = cx.update(|window, cx| {
            window.render_frame(cx);
            let ready = window.try_find("navigator-ready").is_some();
            if window.try_find("session-close-confirm").is_some() {
                window.click("session-close-confirm", cx);
                (ready, true)
            } else {
                (ready, false)
            }
        });
        if confirmed || !ready {
            progressed = true;
        }
        if progressed && ready && !confirmed {
            return;
        }
        if Instant::now() > deadline {
            return;
        }
        cx.run_until_parked();
        cx.background_executor
            .advance_clock(Duration::from_millis(4));
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[track_caller]
fn persisted(
    cx: &mut gpui_kit::VisualTestContext,
    store: &UiMetadataStore,
    drafts: &DraftStore,
    ready: impl Fn(&UiStateV3) -> bool,
) -> UiStateV3 {
    persisted_within(cx, store, drafts, Duration::from_secs(6), ready)
}

#[track_caller]
fn persisted_within(
    cx: &mut gpui_kit::VisualTestContext,
    store: &UiMetadataStore,
    drafts: &DraftStore,
    timeout: Duration,
    ready: impl Fn(&UiStateV3) -> bool,
) -> UiStateV3 {
    let deadline = Instant::now() + timeout;
    let mut last_state;
    loop {
        cx.run_until_parked();
        let navigator_ready = cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find("navigator-ready").is_some()
        });
        match octarium_host::read_adopted_split(store, drafts) {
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
    // The real native structure watcher and host callbacks wake from OS threads.
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        cx.set_reduce_motion(true);
    });
    let runtime_trace = std::sync::Arc::new(std::sync::Mutex::new(runtime::Trace::default()));
    let factory_trace = runtime_trace.clone();
    let dir = tempfile::tempdir().unwrap();
    let project_root = dir.path().join("project");
    std::fs::create_dir(&project_root).unwrap();
    let metadata_path = dir.path().join("metadata.json");
    let store = UiMetadataStore::new(metadata_path.clone());
    let drafts = DraftStore::for_metadata_path(&metadata_path);
    let services = AppServices::from_config_with_runtime_dependencies(
        octarium_host::StartupConfig {
            metadata_path,
            session_root_override: Some(dir.path().join("history")),
        },
        octarium_host::RuntimeDependencies::from_catalog(
            move || Box::new(runtime::MenuRuntime::new(factory_trace.clone())),
            std::sync::Arc::new(octarium_pi::agent::catalog::PiCatalog::with_model_reader(
                std::sync::Arc::new(|_| {
                    Ok(octarium_agent_protocol::ModelCatalog {
                        models: vec![],
                        capabilities: vec![],
                        default: octarium_agent_protocol::ModelDefaults {
                            model: None,
                            thinking: None,
                        },
                    })
                }),
            )),
        ),
    );
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let placeholder = cx.new(|_| octarium_ui_workspace::navigation::Navigator::default());
        let settings = cx.new(|_| octarium_ui_settings::SettingsView::new(|_, _, _| {}));
        let shell = cx.new(|cx| {
            octarium_ui_shell::ShellView::new(
                octarium_ui_shell::ShellSlots {
                    navigator: placeholder.clone().into(),
                    center: placeholder.into(),
                    workspace: None,
                },
                octarium_ui_app::shell_labels(
                    octarium_domain::settings::locale::SupportedLocale::EnUs,
                ),
                cx,
            )
        });
        let root = cx.new(|cx| {
            octarium_ui_app::AppView::<NativeStartupResources, LocalTerminalRuntime>::new(
                shell,
                settings,
                || octarium_domain::settings::locale::SupportedLocale::EnUs,
                window,
                cx,
            )
        });
        root.update(cx, |root, cx| {
            root.enable_native(window, cx);
            root.begin_startup(
                1,
                crate::windows::NativeStartup(LocalStartup(services)),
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
        window.hover("navigator-heading", cx);
        window.render_frame(cx);
        window.click("add-project", cx);
    });
    cx.cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        Some(vec![project_root.clone()])
    });
    // Adding a project registers only the project row and continues into the
    // guided page; the first prompt names and registers its first workspace.
    let state = persisted(cx, &store, &drafts, |state| {
        state.projects.len() == 1 && state.workspaces.is_empty()
    });

    let project = state.project_order[0].clone();
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.input("Workspace one", cx);
        window.render_frame(cx);
        window.click("workspace-create-start", cx);
    });
    let state = persisted(cx, &store, &drafts, |state| {
        state.workspaces.len() == 1 && state.active_workspace.is_some()
    });
    let first = state.active_workspace.unwrap();
    create_workspace(cx, &project, "Workspace two");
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
        window.hover(format!("workspace-row-{}", second.as_str()), cx);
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
        window.hover(format!("project-row-{}", project.as_str()), cx);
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
    create_workspace(cx, &project, "Workspace three");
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
        state.active_workspace.as_ref() == Some(&first) && session_assigned(state, &hidden)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.hover(format!("workspace-row-{}", hidden.as_str()), cx);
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
    confirm_session_close(cx);
    let state = persisted(cx, &store, &drafts, |state| {
        !state.workspaces.contains_key(&hidden) && state.active_workspace.as_ref() == Some(&first)
    });
    assert_eq!(state.workspace_order, vec![first.clone(), second.clone()]);
    assert_eq!(state.snapshots.len(), 2);
    // Selected deletion leaves the same window navigator usable with an empty center.
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.hover(format!("workspace-row-{}", first.as_str()), cx);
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
    confirm_session_close(cx);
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
    create_workspace(cx, &project, "Workspace four");
    let four = persisted(cx, &store, &drafts, |state| {
        state.workspaces.len() == 2
            && state
                .active_workspace
                .as_ref()
                .is_some_and(|id| id != &second)
    })
    .active_workspace
    .unwrap();
    // Selecting the other resident captures Workspace four, which is also what
    // makes the new session id part of the registry authority the removal
    // captures next.
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(second.as_str().to_owned(), cx);
    });
    persisted(cx, &store, &drafts, |state| {
        state.active_workspace.as_ref() == Some(&second) && session_assigned(state, &four)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.hover(format!("project-row-{}", project.as_str()), cx);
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
    confirm_session_close(cx);
    persisted(cx, &store, &drafts, |state| {
        state.projects.is_empty() && state.workspaces.is_empty()
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.hover("navigator-heading", cx);
        window.render_frame(cx);
        window.click("add-project", cx);
    });
    assert!(cx.cx.did_prompt_for_paths());
    cx.cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    let trace = runtime_trace.lock().unwrap();
    let mut prompts = trace.prompts.clone();
    prompts.sort();
    assert_eq!(
        prompts,
        [
            "Workspace four",
            "Workspace one",
            "Workspace three",
            "Workspace two"
        ]
    );
    assert_eq!(trace.starts.len(), 4);
    assert_eq!(
        trace.stops.len(),
        4,
        "removed owners stop their original runtimes"
    );
}

#[gpui_kit::test]
fn concrete_desktop_owner_snapshot_ordinary_capture_nonzero_writer_and_unknown_selection(
    cx: &mut TestAppContext,
) {
    for selected in [true, false] {
        let (dir, mut resources) = super::empty();
        let logs = tempfile::tempdir().unwrap();
        let guard = octarium_logging::start(
            octarium_logging::LoggingOptions::new()
                .with_directory(logs.path())
                .unwrap()
                .with_filter("octarium=debug")
                .unwrap()
                .with_stderr(false),
        )
        .unwrap();
        let logger = guard.logger();
        let directory = logger.directory().unwrap().to_path_buf();
        if selected {
            let project = dir.path().join("PRIVATE_PROJECT");
            std::fs::create_dir(&project).unwrap();
            super::add_project_with_workspace(&mut resources, project);
        }
        resources
            .0
            .writer
            .activated
            .as_mut()
            .unwrap()
            .set_logger(Some(logger.clone()));
        use octarium_ui_app::client::ClientPreferencesWriter as _;
        let revision = resources
            .schedule_preferences(octarium_ui_app::client::Preferences {
                appearance: Default::default(),
                theme_preset: Default::default(),
                locale_override: Some("en-US".into()),
            })
            .unwrap();
        super::flush(&resources);
        let owner = resources.0.owner.is_some();
        let expected_ref = resources.0.selected.as_ref().map(|scope| {
            logger
                .reference(
                    octarium_logging::IdentityKind::Workspace,
                    None,
                    &format!(
                        "{}:{}",
                        scope.workspace.backend.as_str(),
                        scope.workspace.workspace.as_str()
                    ),
                )
                .unwrap()
        });
        let known = octarium_pi::runtime::resolution_known();
        struct Immediate(Option<NativeStartupResources>);
        impl octarium_ui_app::ports::StartupPort for Immediate {
            type Resources = NativeStartupResources;
            fn resolve(mut self, _: u64) -> NativeStartupResources {
                self.0.take().unwrap()
            }
        }
        cx.update(|cx| {
            gpui_kit::init(cx);
            octarium_ui_theme::register_themes(cx);
            cx.set_reduce_motion(true);
        });
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        let output = slot.clone();
        let (_, visual) = cx.add_window_view(|window, cx| {
            let pane = cx.new(|_| octarium_ui_workspace::navigation::Navigator::default());
            let settings = cx.new(|_| octarium_ui_settings::SettingsView::new(|_, _, _| {}));
            let shell = cx.new(|cx| {
                octarium_ui_shell::ShellView::new(
                    octarium_ui_shell::ShellSlots {
                        navigator: pane.clone().into(),
                        center: pane.into(),
                        workspace: None,
                    },
                    octarium_ui_app::shell_labels(
                        octarium_domain::settings::locale::SupportedLocale::EnUs,
                    ),
                    cx,
                )
            });
            let root = cx.new(|cx| {
                octarium_ui_app::AppView::<NativeStartupResources, LocalTerminalRuntime>::new(
                    shell,
                    settings,
                    || octarium_domain::settings::locale::SupportedLocale::EnUs,
                    window,
                    cx,
                )
            });
            root.update(cx, |root, cx| {
                root.set_logger(Some(logger.clone()));
                root.begin_startup(1, Immediate(Some(resources)), window, cx)
            });
            output.replace(Some(root.clone()));
            gpui_kit::component::Root::new(root, window, cx)
        });
        visual.run_until_parked();
        let app = slot.borrow().as_ref().unwrap().clone();
        app.update(visual, |app, _| {
            app.start_logging_diagnostic(
                octarium_logging::DiagnosticOptions::new(&[
                    octarium_logging::DiagnosticScope::Workspace,
                ])
                .unwrap()
                .with_duration(Duration::from_secs(1))
                .unwrap(),
            )
            .unwrap()
        });
        let operation = serde_json::to_value(logger.diagnostic_observation().context()).unwrap();
        for _ in 0..4 {
            visual
                .background_executor
                .advance_clock(Duration::from_millis(5));
            visual.run_until_parked();
        }
        logger.renew_diagnostic(Duration::from_secs(1)).unwrap();
        for _ in 0..4 {
            visual
                .background_executor
                .advance_clock(Duration::from_millis(5));
            visual.run_until_parked();
        }
        std::thread::sleep(Duration::from_millis(1010));
        for _ in 0..2 {
            visual
                .background_executor
                .advance_clock(Duration::from_millis(5));
            visual.run_until_parked();
        }
        let shutdown = guard.shutdown(Duration::from_millis(500));
        assert!(shutdown.is_completed());
        assert_eq!(shutdown.health().invalid_fields(), 0);
        let mut records = Vec::new();
        for entry in std::fs::read_dir(directory).unwrap().flatten() {
            if entry
                .path()
                .extension()
                .is_some_and(|e| e == "jsonl" || e == "log")
            {
                let text = std::fs::read_to_string(entry.path()).unwrap();
                assert!(!text.contains("PRIVATE"));
                if entry.path().extension().unwrap() == "jsonl" {
                    records.extend(
                        text.lines()
                            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
                    );
                }
            }
        }
        let snapshots: Vec<_> = records
            .iter()
            .filter(|r| r["event"] == "diagnostic.desktop_owner.snapshot")
            .collect();
        assert_eq!(snapshots.len(), 1);
        assert_eq!(snapshots[0]["context"], operation);
        assert_eq!(snapshots[0]["fields"]["owner_present"], owner);
        assert_eq!(snapshots[0]["fields"]["dependencies_known"], known);
        if let Some(expected) = expected_ref {
            assert_eq!(
                snapshots[0]["fields"]["selected_owner_ref"],
                expected.as_str()
            );
        } else {
            assert!(snapshots[0]["fields"].get("selected_owner_ref").is_none());
        }
        let writer: Vec<_> = records
            .iter()
            .filter(|r| r["event"] == "diagnostic.writer.snapshot")
            .collect();
        assert_eq!(writer.len(), 1);
        assert_eq!(
            writer[0]["context"]["operation_id"],
            operation["operation_id"]
        );
        assert_eq!(writer[0]["fields"]["admitted_revision"], revision);
        assert_eq!(writer[0]["fields"]["persisted_revision"], revision);
        assert_eq!(writer[0]["fields"]["pending"], false);
        let ui: Vec<_> = records
            .iter()
            .filter(|r| r["event"] == "diagnostic.workspace.snapshot")
            .collect();
        assert_eq!(ui.len(), 1);
        assert_eq!(ui[0]["context"], operation);
        assert_eq!(ui[0]["fields"]["selected_present"], selected);
    }
}
