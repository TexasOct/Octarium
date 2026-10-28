//! Native navigation dispatcher controls. Registry durability has separate Desktop controls.
use std::{cell::RefCell, rc::Rc};

use minipi_domain::workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId};
use minipi_ui_workspace::navigation::NavigationRenameTarget;

use super::*;
mod search_controls;

struct NavigationResources {
    inner: Resources,
    selected: bool,
    mount_failure: Option<WorkspaceId>,
    acquire_failure: Option<WorkspaceId>,
    calls: Arc<Mutex<Vec<String>>>,
}
impl StartupView for NavigationResources {
    fn preferences(&self) -> &StartupPreferences {
        self.inner.preferences()
    }
    fn workspaces(&self) -> &StartupWorkspaces {
        self.inner.workspaces()
    }
    fn restored_workspace(&self, _: &WorkspaceId) -> Option<&RestoredWorkspace> {
        None
    }
}
impl RootStartupResources for NavigationResources {
    type Binding = Binding;
    fn request_id(&self) -> u64 {
        1
    }
    fn retire(self, cx: gpui_kit::BackgroundExecutor) {
        self.inner.retire(cx);
    }
    fn selected_binding(&self) -> Option<(&WorkspaceId, &Binding)> {
        self.selected
            .then_some((&self.inner.binding.key.workspace, &self.inner.binding))
    }
}
impl SelectedBinding<NavigationResources> for Binding {
    type TerminalFactory = FixtureFactory;
    fn workspace_root(&self) -> &std::path::Path {
        std::path::Path::new("/selected")
    }
    fn terminal_factory(
        &self,
        r: &NavigationResources,
        id: &minipi_domain::workspace::WorkspaceTerminalId,
    ) -> Result<FixtureFactory, String> {
        <Binding as SelectedBinding<Resources>>::terminal_factory(self, &r.inner, id)
    }
    fn construct_selected(
        &self,
        r: &NavigationResources,
        restored: Option<&RestoredWorkspace>,
        callbacks: MaterialCallbacks,
        catalog: CatalogSink,
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) -> Result<SelectedFeatures, String> {
        if r.mount_failure.as_ref() == Some(&self.key.workspace) {
            return Err("controlled target construction failure".into());
        }
        <Binding as SelectedBinding<Resources>>::construct_selected(
            self, &r.inner, restored, callbacks, catalog, window, cx,
        )
    }
}
impl SessionRegistration for NavigationResources {
    fn register_new_session(
        &mut self,
        key: &WorkspaceKey,
        ids: &[minipi_domain::SessionId],
    ) -> Result<minipi_domain::SessionSummary, String> {
        self.inner.register_new_session(key, ids)
    }
}
impl SessionDiscovery for NavigationResources {
    fn begin_discovery(&self) -> Result<Option<Box<dyn DiscoveryRequest<Self>>>, String> {
        Ok(None)
    }
}
impl ClientPreferencesWriter for NavigationResources {
    fn schedule_preferences(&mut self, _: Preferences) -> Result<u64, String> {
        Ok(1)
    }
    fn schedule_fonts(
        &mut self,
        _: minipi_domain::settings::fonts::FontPreferences,
    ) -> Result<u64, String> {
        Ok(1)
    }
    fn schedule_syntax_theme(
        &mut self,
        _: minipi_domain::settings::syntax::SyntaxThemePatch,
    ) -> Result<u64, String> {
        Ok(1)
    }
    fn schedule_navigation(&mut self, _: Navigation) -> Result<u64, String> {
        Ok(1)
    }
}
impl ClientWriteEvents for NavigationResources {
    fn drain_client_events(&mut self) -> Vec<ClientWriteEvent> {
        vec![]
    }
}
impl WorkspaceCaptureWriter for NavigationResources {
    fn schedule_workspace_capture(&mut self, capture: WorkspaceCapture) -> Result<u64, String> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("capture:{}", capture.layout.workspace));
        Ok(1)
    }
}
impl NativeWindowResources for NavigationResources {
    fn remove_navigation(
        &mut self,
        request: &NavigationRemoval,
        deadline: std::time::Instant,
    ) -> Result<(), NavigationRemovalFailure> {
        self.inner.remove_navigation(request, deadline)?;
        if request
            .workspaces
            .iter()
            .any(|w| w.id == self.inner.binding.key.workspace)
        {
            self.selected = false;
            self.inner.workspaces.navigation.active_workspace = None;
        }
        Ok(())
    }
    fn navigate(&mut self, operation: NavigationOperation) -> Result<(), String> {
        match operation {
            NavigationOperation::Select(id) => {
                self.calls.lock().unwrap().push(format!("select:{id}"));
                if self.acquire_failure.as_ref() == Some(&id) {
                    return Err("PRIVATE_ACQUIRE_FAILURE".into());
                }
                self.inner.binding.key.workspace = id.clone();
                self.inner.spy.lock().unwrap().backend = None;
                self.inner.workspaces.navigation.active_workspace = Some(id);
                self.selected = true;
            }
            NavigationOperation::Rename { target, name } => {
                self.calls.lock().unwrap().push(format!("rename:{name}"));
                if name.trim().is_empty() {
                    return Err("Name must not be empty".into());
                }
                match target {
                    NavigationRenameTarget::Project(id) => {
                        self.inner
                            .workspaces
                            .projects
                            .iter_mut()
                            .find(|p| p.id == id)
                            .unwrap()
                            .display_name = name
                    }
                    NavigationRenameTarget::Workspace(id) => {
                        self.inner
                            .workspaces
                            .workspaces
                            .iter_mut()
                            .find(|w| w.id == id)
                            .unwrap()
                            .name = name
                    }
                }
            }
            NavigationOperation::NewWorkspace(project) => {
                self.calls.lock().unwrap().push("create".into());
                let id = WorkspaceId::parse("created-workspace").unwrap();
                self.inner.workspaces.workspaces.push(WorkspaceDefinition {
                    id: id.clone(),
                    project_id: project,
                    name: "Created workspace".into(),
                    session_ids: vec![],
                });
                self.inner.workspaces.navigation.workspace_order.push(id);
            }
            NavigationOperation::AddProject(_) => self.calls.lock().unwrap().push("add".into()),
        }
        Ok(())
    }
    fn hold_close_admission(&mut self, _: std::time::Instant) -> Result<(), String> {
        Ok(())
    }
    fn cancel_close_admission(&mut self) {}
    fn retire_window(
        self,
        _: gpui_kit::BackgroundExecutor,
        _: std::time::Instant,
    ) -> std::sync::mpsc::Receiver<Result<(), String>> {
        let (s, r) = std::sync::mpsc::channel();
        s.send(Ok(())).unwrap();
        r
    }
}
struct NavigationStartup(NavigationResources);
impl crate::ports::StartupPort for NavigationStartup {
    type Resources = NavigationResources;
    fn resolve(self, _: u64) -> Self::Resources {
        self.0
    }
}
type NavigationRoot = Entity<AppView<NavigationResources, TerminalFixture>>;
fn navigation_app(
    cx: &mut TestAppContext,
    selected: bool,
) -> (
    NavigationRoot,
    Arc<Mutex<Vec<String>>>,
    &mut gpui_kit::VisualTestContext,
) {
    navigation_app_with_backend(cx, selected, None)
}
fn navigation_app_with_backend(
    cx: &mut TestAppContext,
    selected: bool,
    backend: Option<Arc<ClosingBackend>>,
) -> (
    NavigationRoot,
    Arc<Mutex<Vec<String>>>,
    &mut gpui_kit::VisualTestContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        minipi_ui_theme::register_themes(cx);
        cx.set_reduce_motion(true);
    });
    let (resources, calls) = navigation_resources(selected, backend);
    let slot = Rc::new(RefCell::new(None));
    let sink = slot.clone();
    let (_, visual) = cx.add_window_view(move |window, cx| {
        let pane = cx.new(|_| ButtonPane(None));
        let settings = cx.new(|_| SettingsView::new(|_, _, _| {}));
        let shell = cx.new(|cx| {
            minipi_ui_shell::ShellView::new(
                minipi_ui_shell::ShellSlots {
                    navigator: pane.clone().into(),
                    center: pane.into(),
                    workspace: None,
                },
                crate::hosting::shell_labels(
                    minipi_domain::settings::locale::SupportedLocale::EnUs,
                ),
                cx,
            )
        });
        let root = cx.new(|cx| {
            AppView::new(
                shell,
                settings,
                || minipi_domain::settings::locale::SupportedLocale::EnUs,
                window,
                cx,
            )
        });
        root.update(cx, |root, cx| {
            root.enable_native(window, cx);
            root.begin_startup(1, NavigationStartup(resources), window, cx);
        });
        *sink.borrow_mut() = Some(root.clone());
        gpui_kit::component::Root::new(root, window, cx)
    });
    let root = slot.borrow_mut().take().unwrap();
    visual.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(1000.)));
    visual.run_until_parked();
    (root, calls, visual)
}
fn navigation_resources(
    selected: bool,
    backend: Option<Arc<ClosingBackend>>,
) -> (NavigationResources, Arc<Mutex<Vec<String>>>) {
    let calls = Arc::new(Mutex::new(vec![]));
    let project = ProjectId::from_persisted_path(std::path::Path::new("/selected")).unwrap();
    let first = backend
        .as_ref()
        .map(|backend| backend.workspace.workspace.clone())
        .unwrap_or_else(|| WorkspaceId::parse("first").unwrap());
    let backend_id = backend
        .as_ref()
        .map(|backend| backend.workspace.backend.clone())
        .unwrap_or_else(|| BackendId::parse("navigation-control").unwrap());
    let second = WorkspaceId::parse("second").unwrap();
    let resources = NavigationResources {
        selected,
        mount_failure: None,
        acquire_failure: None,
        calls: calls.clone(),
        inner: Resources {
            binding: Binding {
                key: WorkspaceKey {
                    backend: backend_id,
                    workspace: first.clone(),
                },
            },
            spy: Arc::new(Mutex::new(Spy {
                terminal: Some(terminal_runtime()),
                backend: backend.map(|backend| backend as BackendHandle),
                ..Default::default()
            })),
            restored: None,
            preferences: StartupPreferences {
                preferences: Preferences {
                    appearance: Default::default(),
                    theme_preset: Default::default(),
                    locale_override: None,
                },
                fonts: Default::default(),
                syntax: Default::default(),
                diagnostic: None,
                metadata_changed: false,
            },
            workspaces: StartupWorkspaces {
                projects: vec![ProjectMetadata {
                    id: project.clone(),
                    display_name: "Project".into(),
                    description: None,
                }],
                workspaces: vec![
                    WorkspaceDefinition {
                        id: first.clone(),
                        project_id: project.clone(),
                        name: "First".into(),
                        session_ids: vec![],
                    },
                    WorkspaceDefinition {
                        id: second.clone(),
                        project_id: project.clone(),
                        name: "Second".into(),
                        session_ids: vec![],
                    },
                ],
                navigation: Navigation {
                    project_order: vec![project],
                    workspace_order: vec![first.clone(), second],
                    active_workspace: selected.then_some(first),
                },
            },
        },
    };
    (resources, calls)
}

fn settle(root: &NavigationRoot, cx: &mut gpui_kit::VisualTestContext) {
    cx.run_until_parked();
    root.update_in(cx, |root, window, cx| {
        root.poll_hosting(window, cx);
    });
    cx.update(|window, cx| window.render_frame(cx));
}
#[gpui_kit::test]
fn production_dock_band_aligns_with_navigation_and_drawer_at_zoom(cx: &mut TestAppContext) {
    use gpui_kit::{component::Theme, px};

    let (root, _, visual) = navigation_app(cx, true);
    settle(&root, visual);
    root.update_in(visual, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let session = minipi_domain::SessionId::new("anchor");
        features.open_session(&session, None, window, cx).unwrap();
        assert!(features.sessions.read().panel(&session).is_some());
        root.shell.update(cx, |shell, cx| {
            let mut panels = shell.panel_preferences();
            panels.session_visible = true;
            panels.workspace_visible = true;
            shell.adopt_panel_preferences(panels, cx);
        });
    });
    for rem in [16., 20.] {
        visual.update(|window, cx| {
            Theme::update(cx, |theme| theme.font_size = px(rem));
            window.render_frame(cx);
            window.render_frame(cx);
            assert_eq!(window.rem_size(), px(rem));
            // Inspect the actual nonempty Dock skin, not the optional shell tab slot.
            assert!(window.try_find("center-tab-band").is_none());
            let dock = window
                .within("dock-area")
                .find("framework-tab-band")
                .bounds();
            let tab = window.within("dock-area").find(0usize).bounds();
            assert!(tab.size.height > px(0.));
            assert!(tab.top() >= dock.top() && tab.bottom() <= dock.bottom());
            assert!(dock.size.height > tab.size.height);
            let chrome = window.find("conversation-chrome").bounds();
            assert_eq!(dock.top(), chrome.bottom());
            // Geometry alone does not establish the Quiet layer hierarchy.
            // The real top band, Dock strip and drawer heading paint chrome,
            // not the darker outer canvas or sidebar surface.
            let tokens = minipi_ui_theme::MaterialTokens::current(cx);
            let scale = window.scale_factor();
            for bounds in [chrome, dock, window.find("drawer-heading").bounds()] {
                assert!(
                    window.painted_quads().into_iter().any(|quad| {
                        quad.background.as_solid() == Some(tokens.surface_container_high)
                            && (quad.bounds.left().as_f32() / scale - bounds.left().as_f32()).abs()
                                < 1.
                            && (quad.bounds.top().as_f32() / scale - bounds.top().as_f32()).abs()
                                < 1.
                            && (quad.bounds.size.width.as_f32() / scale
                                - bounds.size.width.as_f32())
                            .abs()
                                < 1.
                            && (quad.bounds.size.height.as_f32() / scale
                                - bounds.size.height.as_f32())
                            .abs()
                                < 1.
                    }),
                    "chrome role missing for {bounds:?} at rem {rem}",
                );
            }
            // Navigation has its own header/search rhythm; only the drawer
            // shares the Dock's control band height.
            let heading = window.find("drawer-heading").bounds();
            assert_eq!(heading.top(), dock.top(), "drawer top at rem {rem}");
            let project = root.read_with(cx, |root, cx| {
                root.navigator.as_ref().unwrap().read(cx).projects()[0]
                    .id
                    .clone()
            });
            let project_icon = window
                .find(format!("project-icon-{}", project.as_str()))
                .bounds();
            assert_eq!(
                window.find("navigator-search-icon").bounds().left(),
                project_icon.left()
            );
            assert_eq!(
                window.find("settings-icon").bounds().left(),
                project_icon.left()
            );
            let project_add = window
                .find(format!("new-workspace-{}", project.as_str()))
                .bounds();
            let project_menu = window
                .find(format!("project-menu-{}", project.as_str()))
                .bounds();
            assert_eq!(project_add.center().y, project_icon.center().y);
            assert_eq!(project_menu.center().y, project_icon.center().y);
            assert_eq!(
                heading.bottom(),
                dock.bottom(),
                "drawer bottom at rem {rem}"
            );
        });
    }
}

#[gpui_kit::test]
fn navigation_empty_root_selects_and_retains_full_workspace_on_return(cx: &mut TestAppContext) {
    let (root, calls, visual) = navigation_app(cx, false);
    root.read_with(visual, |root, _| assert!(root.selected.is_none()));
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("workspace-empty-state").is_some());
        assert!(window.try_find("workspace-empty-add-project").is_some());
        window.click("first", cx);
    });
    settle(&root, visual);
    let (dock, resource) = root.update_in(visual, |root, _, cx| {
        let features = root.selected.as_ref().unwrap();
        let id = minipi_domain::SessionId::new("anchor");
        features
            .sessions
            .set_draft(
                &id,
                minipi_domain::session::DraftMode::Prompt,
                "A draft remains".into(),
                cx,
            )
            .unwrap();
        (
            features.dock.mount().entity_id(),
            features.sessions.read().resource(&id).unwrap(),
        )
    });
    visual.update(|window, _| assert_eq!(window.find("chrome-title").label(), Some("First")));
    visual.update(|window, cx| window.click("second", cx));
    settle(&root, visual);
    visual.update(|window, _| assert_eq!(window.find("chrome-title").label(), Some("Second")));
    root.read_with(visual, |root, _| {
        assert!(
            root.residents
                .contains_key(&WorkspaceId::parse("first").unwrap())
        )
    });
    visual.update(|window, cx| window.click("first", cx));
    settle(&root, visual);
    visual.update(|window, _| assert_eq!(window.find("chrome-title").label(), Some("First")));
    root.read_with(visual, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert_eq!(f.dock.mount().entity_id(), dock);
        assert_eq!(
            f.sessions
                .read()
                .resource(&minipi_domain::SessionId::new("anchor"))
                .unwrap()
                .entity_id(),
            resource.entity_id()
        );
        resource.read_with(cx, |r, _| assert_eq!(r.drafts().prompt, "A draft remains"));
    });
    assert_eq!(
        calls
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.starts_with("select:"))
            .count(),
        3
    );
}
#[gpui_kit::test]
fn workspace_chrome_title_tracks_the_active_workspace_rename(cx: &mut TestAppContext) {
    let (root, _, visual) = navigation_app(cx, false);
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("first", cx);
    });
    settle(&root, visual);
    let project_name = root.read_with(visual, |root, cx| {
        let navigator = root.navigator.as_ref().unwrap().read(cx);
        let active = navigator.active_workspace().unwrap();
        navigator
            .projects()
            .iter()
            .find(|project| {
                project
                    .workspaces
                    .iter()
                    .any(|workspace| &workspace.id == active)
            })
            .unwrap()
            .display_name
            .clone()
    });
    visual.update(|window, cx| {
        assert_eq!(
            window.find("chrome-project").label(),
            Some(project_name.as_str())
        );
        assert_eq!(window.find("chrome-title").label(), Some("First"));
        window.hover("workspace-row-first", cx);
        window.render_frame(cx);
        window.click("workspace-menu-first", cx);
        window.render_frame(cx);
        window.within("popup-menu").click(0usize, cx);
        window.render_frame(cx);
    });
    visual.simulate_keystrokes("cmd-a");
    visual.update(|window, cx| {
        window.input("Renamed workspace", cx);
        window.click("save-row-rename", cx);
    });
    settle(&root, visual);
    visual.update(|window, _| {
        assert_eq!(
            window.find("chrome-title").label(),
            Some("Renamed workspace")
        );
    });
}

#[gpui_kit::test]
fn navigation_real_menu_rename_feedback_cancel_and_chooser_cancel(cx: &mut TestAppContext) {
    let (root, calls, visual) = navigation_app(cx, false);
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.hover("workspace-row-first", cx);
        window.render_frame(cx);
        window.click("workspace-menu-first", cx);
        window.render_frame(cx);
        window.within("popup-menu").click(0usize, cx);
        window.render_frame(cx);
    });
    visual.simulate_keystrokes("backspace enter");
    settle(&root, visual);
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("rename-workspace-error").visible());
        window.input("Renamed", cx);
        window.click("save-row-rename", cx);
    });
    settle(&root, visual);
    root.read_with(visual, |root, cx| {
        assert_eq!(
            root.navigator.as_ref().unwrap().read(cx).projects()[0].workspaces[0].name,
            "Renamed"
        )
    });
    visual.update(|window, cx| {
        window.hover("workspace-row-first", cx);
        window.render_frame(cx);
        window.click("workspace-menu-first", cx);
        window.render_frame(cx);
        window.within("popup-menu").click(0usize, cx);
        window.render_frame(cx);
        window.input("Cancelled", cx);
        window.click("cancel-row-rename", cx);
        window.click("add-project", cx);
    });
    assert!(visual.cx.did_prompt_for_paths());
    visual.cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        None
    });
    settle(&root, visual);
    let calls = calls.lock().unwrap();
    assert_eq!(calls.iter().filter(|c| c.starts_with("rename:")).count(), 2);
    assert!(!calls.iter().any(|c| c == "add"));
}

#[gpui_kit::test]
fn navigation_rapid_selection_and_stale_chooser_keep_original_terminal_owner(
    cx: &mut TestAppContext,
) {
    let (root, calls, visual) = navigation_app(cx, false);
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("first", cx);
        window.click("second", cx);
    });
    settle(&root, visual);
    root.read_with(visual, |root, cx| {
        assert_eq!(
            root.navigator
                .as_ref()
                .unwrap()
                .read(cx)
                .active_workspace()
                .unwrap()
                .as_str(),
            "second"
        )
    });
    visual.update(|window, cx| window.click("first", cx));
    settle(&root, visual);
    let terminal = minipi_domain::workspace::WorkspaceTerminalId::new();
    let first = WorkspaceId::parse("first").unwrap();
    let (panel, runtime, scope) = root.update_in(visual, |root, window, cx| {
        let area = root
            .selected
            .as_ref()
            .unwrap()
            .dock
            .mount()
            .downcast::<gpui_kit::component::dock::DockArea>()
            .ok()
            .unwrap();
        root.mount_terminal(
            terminal.clone(),
            crate::app::terminals::Placement::New(current_target(&area, cx)),
            window,
            cx,
        )
        .unwrap();
        let runtime = root
            .startup
            .as_ref()
            .unwrap()
            .resources()
            .unwrap()
            .resources
            .as_ref()
            .unwrap()
            .inner
            .spy
            .lock()
            .unwrap()
            .terminal
            .as_ref()
            .unwrap()
            .clone();
        (
            root.terminals.get(&first, &terminal).unwrap().clone(),
            runtime,
            root.selected_scope.clone().unwrap(),
        )
    });
    settle(&root, visual);
    visual.update(|window, cx| {
        window.click("add-project", cx);
        window.click("second", cx);
    });
    settle(&root, visual);
    // An A chooser cannot register into B after its original navigation scope changed.
    visual
        .cx
        .simulate_path_prompt_response(|_| Some(vec![std::path::PathBuf::from("/selected")]));
    settle(&root, visual);
    root.update_in(visual, |root, window, cx| {
        let area = root
            .selected
            .as_ref()
            .unwrap()
            .dock
            .mount()
            .downcast::<gpui_kit::component::dock::DockArea>()
            .ok()
            .unwrap();
        root.material_intent(
            &scope,
            MaterialIntent::NewSession {
                target: current_target(&area, cx),
            },
            window,
            cx,
        );
    });
    visual.update(|window, cx| window.click("first", cx));
    settle(&root, visual);
    root.read_with(visual, |root, _| {
        assert_eq!(
            root.terminals.get(&first, &terminal).unwrap().entity_id(),
            panel.entity_id()
        );
        assert!(
            root.startup
                .as_ref()
                .unwrap()
                .resources()
                .unwrap()
                .resources
                .as_ref()
                .unwrap()
                .inner
                .spy
                .lock()
                .unwrap()
                .inputs
                .is_empty()
        );
    });
    assert_eq!(runtime.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(
        runtime.requests.load(std::sync::atomic::Ordering::SeqCst),
        0
    );
    assert!(!calls.lock().unwrap().iter().any(|c| c == "add"));
    runtime
        .reaped
        .store(true, std::sync::atomic::Ordering::SeqCst);
}

#[gpui_kit::test]
fn navigation_active_a_survives_inactive_deletion_and_b_return_without_release(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(true);
    let (root, _, visual) = navigation_app_with_backend(cx, true, Some(backend.clone()));
    settle(&root, visual);
    let id = minipi_domain::SessionId::new("anchor");
    let (resource, dock) = root.update_in(visual, |root, _, cx| {
        let features = root.selected.as_ref().unwrap();
        let resource = features.sessions.read().resource(&id).unwrap();
        resource.read_with(cx, |resource, _| assert!(resource.has_active_work()));
        features
            .sessions
            .set_draft(
                &id,
                minipi_domain::session::DraftMode::Prompt,
                "running A draft".into(),
                cx,
            )
            .unwrap();
        (resource, features.dock.mount().entity_id())
    });
    // Unvisited B removal never prepares, releases or stops A.
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.hover("workspace-row-second", cx);
        window.render_frame(cx);
        window.click("workspace-menu-second", cx);
        window.render_frame(cx);
        window.within("popup-menu").click(2usize, cx);
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("navigation-remove-confirm").visible());
        window.click("navigation-remove-confirm", cx);
    });
    for _ in 0..4 {
        visual
            .background_executor
            .advance_clock(std::time::Duration::from_millis(4));
        settle(&root, visual);
    }
    assert!(
        backend.pending.lock().unwrap().is_empty(),
        "inactive deletion must not issue A prepare/stop/release"
    );
    assert_eq!(
        root.read_with(visual, |root, _| root
            .selected
            .as_ref()
            .unwrap()
            .dock
            .mount()
            .entity_id()),
        dock
    );
    root.read_with(visual, |root, cx| {
        assert!(!root.closing);
        assert_eq!(
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .read()
                .resource(&id)
                .unwrap()
                .entity_id(),
            resource.entity_id()
        );
        resource.read_with(cx, |r, _| {
            assert!(r.has_active_work());
            assert_eq!(r.drafts().prompt, "running A draft");
        });
    });
    // Reinsert B only as fixture registry data, then exercise ordinary row selection.
    root.update_in(visual, |root, _, cx| {
        let r = root
            .startup
            .as_mut()
            .unwrap()
            .resources_mut()
            .unwrap()
            .resources
            .as_mut()
            .unwrap();
        let second = WorkspaceId::parse("second").unwrap();
        let project = r.inner.workspaces.projects[0].id.clone();
        r.inner.workspaces.workspaces.push(WorkspaceDefinition {
            id: second.clone(),
            project_id: project,
            name: "B".into(),
            session_ids: vec![],
        });
        r.inner.workspaces.navigation.workspace_order.push(second);
        root.hydrate_navigator(cx);
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("second", cx);
    });
    settle(&root, visual);
    visual.update(|window, cx| window.click("selected", cx));
    settle(&root, visual);
    root.read_with(visual, |root, cx| {
        assert_eq!(
            root.selected.as_ref().unwrap().dock.mount().entity_id(),
            dock
        );
        assert_eq!(
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .read()
                .resource(&id)
                .unwrap()
                .entity_id(),
            resource.entity_id()
        );
        resource.read_with(cx, |r, _| {
            assert!(r.has_active_work());
            assert_eq!(r.drafts().prompt, "running A draft");
        });
    });
    assert!(
        backend.pending.lock().unwrap().is_empty(),
        "ordinary selection must not prepare/stop/release A"
    );
    assert_eq!(
        backend.opens.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "return must reuse A rather than reopen it"
    );
}

#[gpui_kit::test]
fn navigation_remove_resident_workspace_prepares_without_borrow_panic(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(true);
    let (root, _, visual) = navigation_app_with_backend(cx, true, Some(backend.clone()));
    settle(&root, visual);
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("second", cx);
    });
    settle(&root, visual);
    let selected_dock = root.read_with(visual, |root, _| {
        assert!(
            root.residents
                .contains_key(&WorkspaceId::parse("selected").unwrap())
        );
        root.selected.as_ref().unwrap().dock.mount().entity_id()
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.hover("workspace-row-selected", cx);
        window.render_frame(cx);
        window.click("workspace-menu-selected", cx);
        window.render_frame(cx);
        window.within("popup-menu").click(2usize, cx);
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("navigation-remove-confirm", cx);
    });
    settle(&root, visual);
    root.update_in(visual, |root, window, cx| {
        if let Some(tick) = root.native_tick {
            tick(root, window, cx);
        }
    });
    assert!(
        !backend.pending.lock().unwrap().is_empty(),
        "resident session must be prepared"
    );
    root.read_with(visual, |root, _| {
        assert_eq!(
            root.selected.as_ref().unwrap().dock.mount().entity_id(),
            selected_dock
        );
        assert!(
            root.closing,
            "pending preparation must retain removal admission"
        );
    });
    let token = backend.prepare();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while backend.pending.lock().unwrap().is_empty() {
        settle(&root, visual);
        root.update_in(visual, |root, window, cx| {
            if let Some(tick) = root.native_tick {
                tick(root, window, cx);
            }
        });
        assert!(
            std::time::Instant::now() < deadline,
            "preparation must reach commit"
        );
        std::thread::yield_now();
    }
    let commit = backend.next();
    assert!(
        matches!(commit.payload, Command::CommitSessionClose { token: original, .. } if original == token)
    );
    commit
        .completion
        .complete(Ok(CommandResult::Applied { revision: 3 }))
        .unwrap();
    while root.read_with(visual, |root, _| root.removal.is_some()) {
        settle(&root, visual);
        root.update_in(visual, |root, window, cx| {
            if let Some(tick) = root.native_tick {
                tick(root, window, cx);
            }
        });
        assert!(
            std::time::Instant::now() < deadline,
            "resident removal must settle"
        );
        std::thread::yield_now();
    }
    root.read_with(visual, |root, _| {
        assert!(!root.closing);
        assert!(
            !root
                .residents
                .contains_key(&WorkspaceId::parse("selected").unwrap())
        );
        assert_eq!(
            root.selected.as_ref().unwrap().dock.mount().entity_id(),
            selected_dock
        );
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("selected").is_none());
        assert!(window.find("second").visible());
    });
}

#[gpui_kit::test]
fn navigation_delayed_registration_cannot_publish_into_same_request_replacement_owner(
    cx: &mut TestAppContext,
) {
    let (root, old_calls, visual) = navigation_app(cx, false);
    let (replacement, replacement_calls) = navigation_resources(false, None);
    let old_spy = root.read_with(visual, |root, _| {
        root.startup
            .as_ref()
            .unwrap()
            .resources()
            .unwrap()
            .resources
            .as_ref()
            .unwrap()
            .inner
            .spy
            .clone()
    });
    // Admit real root navigation, replace startup before its background result can
    // publish, and deliberately reuse the numeric startup request ID.
    root.update_in(visual, |root, window, cx| {
        root.request_navigation(
            minipi_ui_workspace::navigation::NavigationIntent::NewWorkspace(
                ProjectId::from_persisted_path(std::path::Path::new("/selected")).unwrap(),
            ),
            window,
            cx,
        );
        assert!(root.switching);
        root.begin_startup(1, NavigationStartup(replacement), window, cx);
    });
    settle(&root, visual);
    assert!(old_calls.lock().unwrap().iter().any(|c| c == "create"));
    assert!(replacement_calls.lock().unwrap().is_empty());
    assert_eq!(
        old_spy.lock().unwrap().retired,
        1,
        "stale delivery must retire its exact original owner once"
    );
    root.read_with(visual, |root, cx| {
        assert!(!root.switching);
        assert!(root.selected.is_none());
        assert_eq!(
            root.navigator.as_ref().unwrap().read(cx).projects()[0]
                .workspaces
                .len(),
            2,
            "late old registration cannot add a row to the replacement"
        );
    });
}

#[gpui_kit::test]
fn navigation_failed_target_mount_restores_original_binding_before_admitting_work(
    cx: &mut TestAppContext,
) {
    let logs = tempfile::tempdir().unwrap();
    let guard = minipi_logging::start(
        minipi_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    let (root, calls, visual) = navigation_app(cx, true);
    root.update(visual, |root, _| root.set_logger(Some(logger.clone())));
    let dock = root.update_in(visual, |root, _, _| {
        root.startup
            .as_mut()
            .unwrap()
            .resources_mut()
            .unwrap()
            .resources
            .as_mut()
            .unwrap()
            .mount_failure = Some(WorkspaceId::parse("second").unwrap());
        root.selected.as_ref().unwrap().dock.mount().entity_id()
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("second", cx);
    });
    settle(&root, visual);
    root.read_with(visual, |root, cx| {
        assert!(!root.switching);
        assert_eq!(
            root.selected.as_ref().unwrap().dock.mount().entity_id(),
            dock
        );
        assert_eq!(
            root.startup
                .as_ref()
                .unwrap()
                .resources()
                .unwrap()
                .resources
                .as_ref()
                .unwrap()
                .selected_binding()
                .unwrap()
                .0
                .as_str(),
            "first"
        );
        assert_eq!(
            root.navigator
                .as_ref()
                .unwrap()
                .read(cx)
                .active_workspace()
                .unwrap()
                .as_str(),
            "first"
        );
    });
    assert_eq!(
        calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.starts_with("select:"))
            .cloned()
            .collect::<Vec<_>>(),
        vec!["select:second", "select:first"]
    );
    assert!(
        guard
            .shutdown(std::time::Duration::from_millis(500))
            .is_completed()
    );
    let mut records = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        if entry.path().extension().is_some_and(|e| e == "jsonl") {
            records.extend(
                std::fs::read_to_string(entry.path())
                    .unwrap()
                    .lines()
                    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
            );
        }
    }
    let failure = records
        .iter()
        .find(|r| r["event"] == "workspace.switch.failed")
        .unwrap();
    assert_eq!(failure["fields"]["phase"], "mount");
    assert_ne!(
        failure["fields"]["from_workspace_ref"],
        failure["fields"]["to_workspace_ref"]
    );
    let backend = logger.reference(
        minipi_logging::IdentityKind::Service,
        None,
        "navigation-control",
    );
    let target = logger
        .reference(
            minipi_logging::IdentityKind::Workspace,
            backend.as_ref(),
            "second",
        )
        .unwrap();
    assert_eq!(failure["fields"]["to_workspace_ref"], target.as_str());
    assert!(failure["context"]["operation_id"].is_string());
}

fn navigation_drawer_roundtrip(cx: &mut TestAppContext, leave_files_selected: bool) {
    let (root, _, visual) = navigation_app(cx, true);
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("toggle-workspace-files", cx);
    });
    settle(&root, visual);
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("drawer-menu-subagents", cx);
    });
    settle(&root, visual);
    let browser = root.read_with(visual, |root, cx| {
        assert_eq!(
            root.shell.read(cx).drawer_pane(),
            minipi_ui_shell::DrawerPane::Subagents
        );
        root.selected
            .as_ref()
            .unwrap()
            .subagents
            .sidebar
            .as_ref()
            .unwrap()
            .clone()
    });
    let chosen = minipi_domain::SessionId::new("anchor");
    browser.update(visual, |browser, cx| {
        browser.select_scope(Some(chosen.clone()), cx)
    });
    settle(&root, visual);
    if leave_files_selected {
        visual.update(|window, cx| window.click("drawer-menu-files", cx));
        settle(&root, visual);
    }
    visual.update(|window, cx| window.click("second", cx));
    settle(&root, visual);
    root.read_with(visual, |root, cx| {
        assert_eq!(
            root.shell.read(cx).drawer_pane(),
            minipi_ui_shell::DrawerPane::Files,
            "new B must not inherit A's drawer choice"
        );
        assert!(
            root.selected.as_ref().unwrap().subagents.sidebar.is_none(),
            "A's sidebar must not be presented in B"
        );
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("sa-workspace-browser").is_none());
        window.click("first", cx);
    });
    settle(&root, visual);
    let expected = if leave_files_selected {
        minipi_ui_shell::DrawerPane::Files
    } else {
        minipi_ui_shell::DrawerPane::Subagents
    };
    root.read_with(visual, |root, cx| {
        assert_eq!(
            root.shell.read(cx).drawer_pane(),
            expected,
            "return must restore A's actual drawer selection independently of sidebar existence"
        );
        let features = root.selected.as_ref().unwrap();
        assert_eq!(
            features.subagents.sidebar.as_ref().unwrap().entity_id(),
            browser.entity_id(),
            "return must restore the original sidebar presentation"
        );
        assert_eq!(
            features.subagents.browser.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        assert_eq!(
            browser.read(cx).scope(),
            Some(&chosen),
            "workspace navigation cannot change the chosen browser source"
        );
    });
    // A later hosting reconciliation must not steal Files selection merely
    // because A still retains a sidebar browser.
    settle(&root, visual);
    root.read_with(visual, |root, cx| {
        assert_eq!(root.shell.read(cx).drawer_pane(), expected)
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.try_find("sa-workspace-browser").is_some(),
            !leave_files_selected
        );
    });
}

#[gpui_kit::test]
fn navigation_subagents_drawer_choice_and_source_survive_workspace_return(cx: &mut TestAppContext) {
    navigation_drawer_roundtrip(cx, false);
}

#[gpui_kit::test]
fn navigation_files_choice_survives_workspace_return_with_retained_sidebar(
    cx: &mut TestAppContext,
) {
    navigation_drawer_roundtrip(cx, true);
}

#[gpui_kit::test]
fn logging_later_owner_supplement_and_acquire_failure_preserve_diagnostic_and_target(
    cx: &mut TestAppContext,
) {
    let logs = tempfile::tempdir().unwrap();
    let guard = minipi_logging::start(
        minipi_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    let (root, _, visual) = navigation_app(cx, true);
    root.update(visual, |root, _| {
        root.set_logger(Some(logger.clone()));
        root.start_logging_diagnostic(
            minipi_logging::DiagnosticOptions::new(&[minipi_logging::DiagnosticScope::Workspace])
                .unwrap(),
        )
        .unwrap();
    });
    root.update(visual, |root, cx| root.poll_diagnostic_capture(cx));
    let original = logger.diagnostic_observation();
    root.update_in(visual, |root, window, cx| {
        root.request_navigation(
            minipi_ui_workspace::navigation::NavigationIntent::SelectWorkspace(
                WorkspaceId::parse("second").unwrap(),
            ),
            window,
            cx,
        )
    });
    settle(&root, visual);
    root.update(visual, |root, cx| {
        root.poll_diagnostic_capture(cx);
        root.poll_diagnostic_capture(cx);
    });
    logger
        .renew_diagnostic(std::time::Duration::from_secs(60))
        .unwrap();
    root.update(visual, |root, cx| root.poll_diagnostic_capture(cx));
    root.update(visual, |root, _| {
        root.startup
            .as_mut()
            .unwrap()
            .resources_mut()
            .unwrap()
            .resources
            .as_mut()
            .unwrap()
            .acquire_failure = Some(WorkspaceId::parse("first").unwrap())
    });
    root.update_in(visual, |root, window, cx| {
        root.request_navigation(
            minipi_ui_workspace::navigation::NavigationIntent::SelectWorkspace(
                WorkspaceId::parse("first").unwrap(),
            ),
            window,
            cx,
        )
    });
    settle(&root, visual);
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(
        guard
            .shutdown(std::time::Duration::from_millis(500))
            .is_completed()
    );
    let mut records = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        if entry.path().extension().is_some_and(|e| e == "jsonl") {
            let text = std::fs::read_to_string(entry.path()).unwrap();
            assert!(!text.contains("PRIVATE_"));
            records.extend(
                text.lines()
                    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
            );
        }
    }
    let snapshots: Vec<_> = records
        .iter()
        .filter(|r| {
            r["event"] == "diagnostic.workspace.snapshot"
                && r["fields"]["owner_resources_known"] == true
        })
        .collect();
    assert_eq!(snapshots.len(), 2);
    assert_ne!(
        snapshots[0]["fields"]["selected_owner_ref"],
        snapshots[1]["fields"]["selected_owner_ref"]
    );
    for record in snapshots {
        assert_eq!(
            record["context"],
            serde_json::to_value(original.context()).unwrap()
        );
    }
    let failure = records
        .iter()
        .find(|r| r["event"] == "workspace.switch.failed")
        .unwrap();
    assert_eq!(failure["fields"]["phase"], "acquire");
    assert_ne!(
        failure["fields"]["from_workspace_ref"],
        failure["fields"]["to_workspace_ref"]
    );
    let backend = logger.reference(
        minipi_logging::IdentityKind::Service,
        None,
        "navigation-control",
    );
    assert_eq!(
        failure["fields"]["to_workspace_ref"],
        logger
            .reference(
                minipi_logging::IdentityKind::Workspace,
                backend.as_ref(),
                "first"
            )
            .unwrap()
            .as_str()
    );
}
