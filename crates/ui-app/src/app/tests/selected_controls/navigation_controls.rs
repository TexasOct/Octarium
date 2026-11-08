//! Native navigation dispatcher controls. Registry durability has separate Desktop controls.
use std::{cell::RefCell, rc::Rc};

use octarium_domain::workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId};
use octarium_ui_workspace::navigation::NavigationRenameTarget;

use super::*;
mod creation_chrome;
mod file_watch_controls;
mod search_controls;

struct NavigationResources {
    inner: Resources,
    selected: bool,
    mount_failure: Option<WorkspaceId>,
    acquire_failure: Option<WorkspaceId>,
    watch_counts: Option<Arc<Mutex<std::collections::BTreeMap<WorkspaceId, usize>>>>,
    calls: Arc<Mutex<Vec<String>>>,
    project_reader: Option<ProjectSettingsReader>,
    creation_backend: Option<BackendHandle>,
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
        id: &octarium_domain::workspace::WorkspaceTerminalId,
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
        let features = <Binding as SelectedBinding<Resources>>::construct_selected(
            self, &r.inner, restored, callbacks, catalog, window, cx,
        )?;
        if let Some(counts) = &r.watch_counts {
            features
                .files
                .rebind_navigator(
                    file_watch_controls::directory_service(
                        self.key.workspace.clone(),
                        counts.clone(),
                    ),
                    "Watch fixture".into(),
                    window,
                    cx,
                )
                .map_err(|error| error.to_string())?;
        }
        Ok(features)
    }
}
impl SessionRegistration for NavigationResources {
    fn begin_register_new_session(
        &mut self,
        key: &WorkspaceKey,
        ids: &[octarium_domain::SessionId],
        initial: Option<octarium_api::commands::SessionInitialState>,
    ) -> Result<SessionRegistrationRead, String> {
        self.inner.begin_register_new_session(key, ids, initial)
    }
    fn begin_register_agent_session(
        &mut self,
        key: &WorkspaceKey,
        ids: &[octarium_domain::SessionId],
        agent: String,
    ) -> Result<SessionRegistrationRead, String> {
        self.inner.begin_register_agent_session(key, ids, agent)
    }
    fn register_new_session(
        &mut self,
        key: &WorkspaceKey,
        ids: &[octarium_domain::SessionId],
    ) -> Result<octarium_domain::SessionSummary, String> {
        self.inner.register_new_session(key, ids)
    }
}
impl SessionDiscovery for NavigationResources {
    fn project_settings_reader(&self) -> Option<ProjectSettingsReader> {
        self.project_reader.clone()
    }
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
        _: octarium_domain::settings::fonts::FontPreferences,
    ) -> Result<u64, String> {
        Ok(1)
    }
    fn schedule_syntax_theme(
        &mut self,
        _: octarium_domain::settings::syntax::SyntaxThemePatch,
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
    fn navigate(&mut self, operation: NavigationOperation) -> Result<NavigationOutcome, String> {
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
            NavigationOperation::NewWorkspace { project, name } => {
                self.calls.lock().unwrap().push(format!("create:{name}"));
                let id = WorkspaceId::parse("created-workspace").unwrap();
                self.inner.workspaces.workspaces.push(WorkspaceDefinition {
                    id: id.clone(),
                    project_id: project,
                    name,
                    session_ids: vec![],
                });
                self.inner
                    .workspaces
                    .navigation
                    .workspace_order
                    .push(id.clone());
                self.inner.binding.key.workspace = id.clone();
                self.inner.spy.lock().unwrap().backend = self.creation_backend.clone();
                if let Some(backend) = &self.creation_backend {
                    self.inner.binding.key.backend = backend.identity().backend;
                }
                self.inner.workspaces.navigation.active_workspace = Some(id);
                self.selected = true;
            }
            NavigationOperation::AddProject(root) => {
                self.calls.lock().unwrap().push("add".into());
                // Registration writes only the project row; the guided page
                // owns its first workspace.
                let project = ProjectMetadata {
                    id: ProjectId::from_persisted_path(&root).map_err(|e| e.to_string())?,
                    display_name: "Added".into(),
                    description: None,
                };
                let id = project.id.clone();
                self.inner.workspaces.projects.push(project);
                self.inner
                    .workspaces
                    .navigation
                    .project_order
                    .push(id.clone());
                return Ok(NavigationOutcome::added_project(id));
            }
        }
        Ok(NavigationOutcome::default())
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
        octarium_ui_theme::register_themes(cx);
        cx.set_reduce_motion(true);
    });
    let (resources, calls) = navigation_resources(selected, backend);
    let slot = Rc::new(RefCell::new(None));
    let sink = slot.clone();
    let (_, visual) = cx.add_window_view(move |window, cx| {
        let pane = cx.new(|_| ButtonPane(None));
        let settings = cx.new(|_| SettingsView::new(|_, _, _| {}));
        let shell = cx.new(|cx| {
            octarium_ui_shell::ShellView::new(
                octarium_ui_shell::ShellSlots {
                    navigator: pane.clone().into(),
                    center: pane.into(),
                    workspace: None,
                },
                crate::hosting::shell_labels(
                    octarium_domain::settings::locale::SupportedLocale::EnUs,
                ),
                cx,
            )
        });
        let root = cx.new(|cx| {
            AppView::new(
                shell,
                settings,
                || octarium_domain::settings::locale::SupportedLocale::EnUs,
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
        project_reader: None,
        creation_backend: None,
        selected,
        mount_failure: None,
        acquire_failure: None,
        watch_counts: None,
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
        let session = octarium_domain::SessionId::new("anchor");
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
            let tokens = octarium_ui_theme::MaterialTokens::current(cx);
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
            // The drawer uses main's top control band, aligned with Dock.
            let heading = window.find("drawer-heading").bounds();
            let drawer = window.find("subagents-drawer").bounds();
            assert_eq!(heading.top(), dock.top(), "drawer heading top at rem {rem}");
            assert_eq!(heading.bottom(), drawer.top());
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
                "drawer heading bottom at rem {rem}"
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
        let id = octarium_domain::SessionId::new("anchor");
        features
            .sessions
            .set_draft(
                &id,
                octarium_domain::session::DraftMode::Prompt,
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
                .resource(&octarium_domain::SessionId::new("anchor"))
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
        window.hover("navigator-heading", cx);
        window.render_frame(cx);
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
fn navigation_add_project_opens_the_guided_page_and_writes_no_workspace(cx: &mut TestAppContext) {
    let (root, calls, visual) = navigation_app(cx, true);
    settle(&root, visual);
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.hover("navigator-heading", cx);
        window.render_frame(cx);
        window.click("add-project", cx);
    });
    assert!(visual.cx.did_prompt_for_paths());
    visual
        .cx
        .simulate_path_prompt_response(|_| Some(vec![std::path::PathBuf::from("/added-project")]));
    settle(&root, visual);
    let calls = calls.lock().unwrap();
    assert_eq!(calls.iter().filter(|call| *call == "add").count(), 1);
    assert!(
        !calls.iter().any(|call| call.starts_with("create:")),
        "registration must not create a default workspace"
    );
    drop(calls);
    root.read_with(visual, |root, cx| {
        let projects = root.navigator.as_ref().unwrap().read(cx).projects();
        let added = projects
            .iter()
            .find(|project| project.id.as_str() == "/added-project")
            .expect("added project row");
        assert!(
            added.workspaces.is_empty(),
            "the new project owns no workspace until its first prompt"
        );
        assert!(
            root.pending_creation.is_some(),
            "the guided page owns first-workspace creation"
        );
    });
    visual.update(|window, _| {
        assert!(
            window.find("workspace-create").visible(),
            "adding a project continues into the guided page"
        );
        assert_eq!(
            window.find("workspace-create-project").label(),
            Some("Project: Added")
        );
    });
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
    let terminal = octarium_domain::workspace::WorkspaceTerminalId::new();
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
        window.hover("navigator-heading", cx);
        window.render_frame(cx);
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
    let id = octarium_domain::SessionId::new("anchor");
    let (resource, dock) = root.update_in(visual, |root, _, cx| {
        let features = root.selected.as_ref().unwrap();
        let resource = features.sessions.read().resource(&id).unwrap();
        resource.read_with(cx, |resource, _| assert!(resource.has_active_work()));
        features
            .sessions
            .set_draft(
                &id,
                octarium_domain::session::DraftMode::Prompt,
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
            octarium_ui_workspace::navigation::NavigationIntent::NewWorkspace(
                ProjectId::from_persisted_path(std::path::Path::new("/selected")).unwrap(),
            ),
            window,
            cx,
        );
    });
    // The page defers registration; only its first prompt starts the
    // navigation this test replaces.
    root.read_with(visual, |root, _| assert!(!root.switching));
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.input("Delayed", cx);
    });
    visual.update(|window, cx| window.click("workspace-create-start", cx));
    root.update_in(visual, |root, window, cx| {
        assert!(root.switching);
        root.begin_startup(1, NavigationStartup(replacement), window, cx);
    });
    settle(&root, visual);
    assert!(
        old_calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c == "create:Delayed")
    );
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
fn workspace_page_registers_only_after_the_first_prompt(cx: &mut TestAppContext) {
    let (root, calls, visual) = navigation_app(cx, true);
    settle(&root, visual);
    let (original_dock, original_workspace) = root.read_with(visual, |root, _| {
        let features = root.selected.as_ref().unwrap();
        (
            features.dock.mount().entity_id(),
            features
                .sessions
                .read()
                .typed_client_scope()
                .unwrap()
                .0
                .workspace
                .clone(),
        )
    });
    let project = root.read_with(visual, |root, cx| {
        root.navigator.as_ref().unwrap().read(cx).projects()[0]
            .id
            .clone()
    });
    let add = format!("new-workspace-{}", project.as_str());
    let rows_before = root.read_with(visual, |root, cx| {
        root.navigator.as_ref().unwrap().read(cx).projects()[0]
            .workspaces
            .len()
    });
    let open_page = |visual: &mut gpui_kit::VisualTestContext| {
        visual.update(|window, cx| {
            window.hover(format!("project-row-{}", project.as_str()), cx);
            window.render_frame(cx);
        });
        // Emitted intents flush at the end of the update that dispatched the
        // click, so the page is observed on the following frame.
        visual.update(|window, cx| window.click(add.clone(), cx));
        visual.update(|window, cx| window.render_frame(cx));
    };
    open_page(visual);
    root.read_with(visual, |root, cx| {
        assert!(root.selected.is_none());
        assert!(root.selected_scope.is_none());
        assert!(root.terminal_active.is_none());
        assert!(
            root.navigator
                .as_ref()
                .unwrap()
                .read(cx)
                .active_workspace()
                .is_none()
        );
        assert!(
            root.selected_capture(cx).is_some(),
            "resident draft is still captured"
        );
    });
    visual.update(|window, cx| {
        assert!(
            window.find("workspace-create").visible(),
            "the add action opens the guided page"
        );
        assert_eq!(
            window.find("workspace-create-project").label(),
            Some("Project: Project")
        );
        // Escape is the remaining keyboard dismissal now that the visible
        // cancel action is gone.
        window.press("escape", cx);
    });
    settle(&root, visual);
    visual.update(|window, _| {
        assert!(
            window.try_find("workspace-create").is_none(),
            "cancelling restores the selected workspace's center"
        );
    });
    assert!(
        calls
            .lock()
            .unwrap()
            .iter()
            .all(|call| !call.starts_with("create")),
        "opening or cancelling the page registers nothing"
    );
    root.read_with(visual, |root, cx| {
        assert_eq!(
            root.navigator.as_ref().unwrap().read(cx).projects()[0]
                .workspaces
                .len(),
            rows_before,
            "the abandoned draft left the navigator untouched"
        );
    });
    // The first prompt names the workspace; Enter from the shared editor
    // wrapper submits without waiting for the action button.
    root.read_with(visual, |root, _| {
        assert_eq!(
            root.selected.as_ref().unwrap().dock.mount().entity_id(),
            original_dock
        )
    });
    // Clicking the formerly selected row is real navigation out of the draft.
    open_page(visual);
    visual.update(|window, cx| window.click(original_workspace.as_str().to_owned(), cx));
    settle(&root, visual);
    root.read_with(visual, |root, _| {
        assert!(root.pending_creation.is_none());
        assert_eq!(
            root.selected.as_ref().unwrap().dock.mount().entity_id(),
            original_dock
        );
    });
    open_page(visual);
    visual.update(|window, cx| {
        window.input("修复登录回归\n顺带补测试", cx);
        window.render_frame(cx);
    });
    visual.update(|window, cx| window.press("enter", cx));
    settle(&root, visual);
    assert!(
        calls
            .lock()
            .unwrap()
            .iter()
            .any(|call| call == "create:修复登录回归 顺带补测试"),
        "the resolved name reaches the registry operation"
    );
    root.read_with(visual, |root, cx| {
        let rows = &root.navigator.as_ref().unwrap().read(cx).projects()[0].workspaces;
        assert_eq!(
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .read()
                .typed_client_scope()
                .unwrap()
                .0
                .workspace
                .as_str(),
            "created-workspace"
        );
        assert!(
            rows.iter()
                .any(|workspace| workspace.name == "修复登录回归 顺带补测试")
        );
    });
    visual.update(|window, _| {
        assert!(
            window.try_find("workspace-create").is_none(),
            "the page gives way to the mounted workspace"
        );
    });
}

#[gpui_kit::test]
fn workspace_page_project_picker_changes_registration_destination(cx: &mut TestAppContext) {
    let (root, calls, visual) = navigation_app(cx, true);
    let backend = creation_chrome::CreationBackend::new();
    settle(&root, visual);
    let destination =
        ProjectId::from_persisted_path(std::path::Path::new("/other-project")).unwrap();
    root.update_in(visual, |root, window, cx| {
        let resources = root
            .startup
            .as_mut()
            .unwrap()
            .resources_mut()
            .unwrap()
            .resources
            .as_mut()
            .unwrap();
        resources.creation_backend = Some(backend.clone());
        let calls = resources.calls.clone();
        resources.project_reader = Some(Arc::new(move |project| {
            calls
                .lock()
                .unwrap()
                .push(format!("models:{}", project.as_str()));
            Box::pin(async { Ok(creation_chrome::project_settings("destination-model")) })
        }));
        let mut project = resources.inner.workspaces.projects[0].clone();
        let original = project.id.clone();
        project.id = destination.clone();
        project.display_name = "Other project".into();
        resources.inner.workspaces.projects.push(project);
        resources
            .inner
            .workspaces
            .navigation
            .project_order
            .push(destination.clone());
        root.hydrate_navigator(cx);
        root.request_navigation(
            octarium_ui_workspace::navigation::NavigationIntent::NewWorkspace(original),
            window,
            cx,
        );
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.input("Keep my draft", cx);
    });
    visual.update(|window, cx| window.click("workspace-create-project", cx));
    visual.update(|window, cx| window.render_frame(cx));
    visual.update(|window, cx| {
        window.click(
            format!("workspace-create-project-option-{}", destination.as_str()),
            cx,
        )
    });
    visual.update(|window, cx| window.render_frame(cx));
    settle(&root, visual);
    root.read_with(visual, |root, cx| {
        assert!(root.selected.is_none());
        assert_eq!(
            root.pending_creation
                .as_ref()
                .unwrap()
                .page
                .read(cx)
                .prompt(cx),
            "Keep my draft"
        );
    });
    visual.update(|window, _| {
        assert_eq!(
            window.find("workspace-create-project").label(),
            Some("Project: Other project")
        );
        assert!(
            window.try_find("workspace-create-model").is_some(),
            "selected project must discover models before any workspace/session exists"
        );
        assert_eq!(
            window.find("workspace-create-model-value").label(),
            Some("destination-model")
        );
    });
    assert!(
        !calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.starts_with("create:"))
    );
    assert!(
        calls
            .lock()
            .unwrap()
            .contains(&format!("models:{}", destination.as_str()))
    );
    assert!(
        backend.commands.lock().unwrap().is_empty(),
        "setup must not issue any session commands"
    );
    visual.update(|window, cx| window.click("workspace-create-model", cx));
    visual.update(|window, cx| window.render_frame(cx));
    visual.update(|window, cx| {
        window.click(
            "workspace-create-model-option-1-p-alternate-destination-model",
            cx,
        )
    });
    visual.update(|window, cx| window.click("workspace-create-thinking", cx));
    visual.update(|window, cx| window.render_frame(cx));
    visual.update(|window, cx| window.click("workspace-create-thinking-option-high", cx));
    visual.update(|window, cx| window.press("enter", cx));
    settle(&root, visual);
    root.read_with(visual, |root, cx| {
        let nav = root.navigator.as_ref().unwrap().read(cx);
        let project = nav.projects().iter().find(|p| p.id == destination).unwrap();
        assert_eq!(project.workspaces.len(), 1);
        assert_eq!(project.workspaces[0].name, "Keep my draft");
    });
    let commands = backend.commands.lock().unwrap();
    let (session, initial) = commands
        .iter()
        .find_map(|command| {
            if let Command::OpenSessionInitialized {
                session, initial, ..
            } = command
            {
                Some((session, initial))
            } else {
                None
            }
        })
        .unwrap_or_else(|| {
            panic!("chosen settings reach the actual typed session open: {commands:?}")
        });
    assert_eq!(session.workspace.workspace.as_str(), "created-workspace");
    assert_eq!(session.session.0, "created");
    assert_eq!(
        initial.model.as_ref().unwrap().identity.id,
        "alternate-destination-model"
    );
    assert_eq!(initial.thinking.as_ref().unwrap().0, "high");
}

#[gpui_kit::test]
fn workspace_page_centers_the_draft_form_in_the_center_pane(cx: &mut TestAppContext) {
    use gpui_kit::{component::Theme, px};
    let (root, _, visual) = navigation_app(cx, true);
    settle(&root, visual);
    let project = root.read_with(visual, |root, cx| {
        root.navigator.as_ref().unwrap().read(cx).projects()[0]
            .id
            .clone()
    });
    let add = format!("new-workspace-{}", project.as_str());
    visual.update(|window, cx| {
        window.hover(format!("project-row-{}", project.as_str()), cx);
        window.render_frame(cx);
    });
    visual.update(|window, cx| window.click(add, cx));
    visual.update(|window, cx| window.render_frame(cx));
    for rem in [14., 16., 20.] {
        visual.update(|window, cx| {
            Theme::update(cx, |theme| theme.font_size = px(rem));
            window.render_frame(cx);
            window.render_frame(cx);
            let pane = window.find("workspace-window").bounds();
            let form = window.find("workspace-create-form").bounds();
            assert!(window.find("workspace-create-title").bounds().size.height >= px(rem * 1.8));
            // The draft is the whole page's subject, so it centers as a form
            // in the center pane at every interface rem.
            assert!(
                (form.center().x - pane.center().x).abs() <= px(1.),
                "form x center at rem {rem}: {form:?} in {pane:?}"
            );
            assert!(
                (form.center().y - pane.center().y).abs() <= px(1.),
                "form y center at rem {rem}: {form:?} in {pane:?}"
            );
        });
    }
}

const ONE_PIXEL_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0xFC, 0xCF, 0xC0, 0x50,
    0x0F, 0x00, 0x04, 0x85, 0x01, 0x80, 0x84, 0xA9, 0x8C, 0x21, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

#[gpui_kit::test]
fn workspace_page_attaches_images_before_the_workspace_exists(cx: &mut TestAppContext) {
    let (root, _, visual) = navigation_app(cx, true);
    settle(&root, visual);
    let project = root.read_with(visual, |root, cx| {
        root.navigator.as_ref().unwrap().read(cx).projects()[0]
            .id
            .clone()
    });
    visual.update(|window, cx| {
        window.hover(format!("project-row-{}", project.as_str()), cx);
        window.render_frame(cx);
    });
    visual.update(|window, cx| window.click(format!("new-workspace-{}", project.as_str()), cx));
    visual.update(|window, cx| window.render_frame(cx));
    // No catalog source in this fixture: retain the disabled model control
    // and the available attachment action without inventing capabilities.
    visual.update(|window, _| {
        assert!(window.find("workspace-create").visible());
        assert!(window.find("workspace-create-model").visible());
        assert!(window.find("workspace-create-attach").visible());
    });

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pixel.png");
    std::fs::write(&path, ONE_PIXEL_PNG).unwrap();
    visual.update(|window, cx| window.click("workspace-create-attach", cx));
    visual.cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories && options.multiple);
        Some(vec![path.clone()])
    });
    settle(&root, visual);
    visual.update(|window, _| {
        assert!(window.find("workspace-create-attachments").visible());
        assert!(window.find("workspace-create-attachment-0").visible());
        assert!(
            window
                .find("workspace-create-attachment-remove-0")
                .visible()
        );
    });
    visual.update(|window, cx| window.click("workspace-create-attachment-remove-0", cx));
    visual.update(|window, cx| window.render_frame(cx));
    visual.update(|window, _| {
        assert!(window.try_find("workspace-create-attachments").is_none());
    });
}

#[gpui_kit::test]
fn workspace_page_retries_only_the_session_after_a_failed_start(cx: &mut TestAppContext) {
    let (root, calls, visual) = navigation_app(cx, true);
    settle(&root, visual);
    let project = root.read_with(visual, |root, cx| {
        root.navigator.as_ref().unwrap().read(cx).projects()[0]
            .id
            .clone()
    });
    let add = format!("new-workspace-{}", project.as_str());
    visual.update(|window, cx| {
        window.hover(format!("project-row-{}", project.as_str()), cx);
        window.render_frame(cx);
    });
    visual.update(|window, cx| window.click(add, cx));
    visual.update(|window, cx| window.render_frame(cx));
    // Refuse the session start while leaving workspace registration healthy.
    root.update_in(visual, |root, _, _| {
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
            .fail = true;
    });
    visual.update(|window, cx| {
        window.input("Retry session", cx);
        window.render_frame(cx);
    });
    visual.update(|window, cx| window.press("enter", cx));
    settle(&root, visual);
    visual.update(|window, _| {
        assert!(
            window.find("workspace-create").visible(),
            "a failed session start returns to the retained draft"
        );
    });
    let created = |calls: &Arc<Mutex<Vec<String>>>| {
        calls
            .lock()
            .unwrap()
            .iter()
            .filter(|call| call.starts_with("create:"))
            .count()
    };
    assert_eq!(created(&calls), 1, "the workspace exists once");
    visual.update(|window, cx| window.click("workspace-create-project", cx));
    visual.update(|window, cx| window.render_frame(cx));
    visual.update(|window, _| {
        assert!(
            window.try_find("workspace-create-project-popup").is_none(),
            "registered retry keeps its project"
        )
    });
    root.read_with(visual, |root, cx| {
        assert!(root.selected.is_none());
        assert!(
            root.navigator
                .as_ref()
                .unwrap()
                .read(cx)
                .active_workspace()
                .is_none()
        );
    });
    // Allow the session to open, then retry from the same draft.
    root.update_in(visual, |root, _, _| {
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
            .fail = false;
    });
    root.update_in(visual, |root, window, cx| {
        let page = root.pending_creation.as_ref().unwrap().page.clone();
        page.update(cx, |page, cx| page.focus(window, cx));
    });
    visual.update(|window, cx| window.press("enter", cx));
    settle(&root, visual);
    visual.update(|window, _| {
        assert!(
            window.try_find("workspace-create").is_none(),
            "the retried session takes over the center"
        );
    });
    assert_eq!(
        created(&calls),
        1,
        "a retry must not register a second workspace"
    );
}

#[gpui_kit::test]
fn workspace_page_cancel_after_registered_failure_restores_origin(cx: &mut TestAppContext) {
    let (root, calls, visual) = navigation_app(cx, true);
    settle(&root, visual);
    let (project, dock) = root.read_with(visual, |root, cx| {
        (
            root.navigator.as_ref().unwrap().read(cx).projects()[0]
                .id
                .clone(),
            root.selected.as_ref().unwrap().dock.mount().entity_id(),
        )
    });
    root.update_in(visual, |root, window, cx| {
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
            .fail = true;
        root.request_navigation(
            octarium_ui_workspace::navigation::NavigationIntent::NewWorkspace(project),
            window,
            cx,
        );
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.input("Cancelled retry", cx);
    });
    visual.update(|window, cx| window.press("enter", cx));
    settle(&root, visual);
    root.read_with(visual, |root, _| {
        assert!(root.selected.is_none());
        assert_eq!(
            root.pending_creation
                .as_ref()
                .unwrap()
                .workspace
                .as_ref()
                .unwrap()
                .as_str(),
            "created-workspace"
        );
    });
    root.update_in(visual, |root, window, cx| {
        root.cancel_workspace_page(window, cx)
    });
    settle(&root, visual);
    root.read_with(visual, |root, cx| {
        assert!(root.pending_creation.is_none());
        assert_eq!(
            root.selected.as_ref().unwrap().dock.mount().entity_id(),
            dock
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
            .filter(|c| c.starts_with("create:"))
            .count(),
        1
    );
}

#[gpui_kit::test]
fn navigation_failed_target_mount_restores_original_binding_before_admitting_work(
    cx: &mut TestAppContext,
) {
    let logs = tempfile::tempdir().unwrap();
    let guard = octarium_logging::start(
        octarium_logging::LoggingOptions::new()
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
        octarium_logging::IdentityKind::Service,
        None,
        "navigation-control",
    );
    let target = logger
        .reference(
            octarium_logging::IdentityKind::Workspace,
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
            octarium_ui_shell::DrawerPane::Subagents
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
    let chosen = octarium_domain::SessionId::new("anchor");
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
            octarium_ui_shell::DrawerPane::Files,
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
        octarium_ui_shell::DrawerPane::Files
    } else {
        octarium_ui_shell::DrawerPane::Subagents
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
    let mut verified = false;
    for _ in 0..3 {
        if navigation_logging_attempt(cx) {
            verified = true;
            break;
        }
    }
    assert!(
        verified,
        "later-owner diagnostic records were dropped on every attempt"
    );
}

/// One navigation-logging scenario. `false` means the bounded sink or the
/// shutdown budget dropped a record; the caller retries instead of reading
/// transport contention as a semantic failure.
fn navigation_logging_attempt(cx: &mut TestAppContext) -> bool {
    let logs = tempfile::tempdir().unwrap();
    let guard = octarium_logging::start(
        octarium_logging::LoggingOptions::new()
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
            octarium_logging::DiagnosticOptions::new(&[
                octarium_logging::DiagnosticScope::Workspace,
            ])
            .unwrap(),
        )
        .unwrap();
    });
    // Settle before the first snapshot so `owner_resources_known` does not
    // depend on how much startup the poller happened to drain.
    settle(&root, visual);
    root.update(visual, |root, cx| root.poll_diagnostic_capture(cx));
    let original = logger.diagnostic_observation();
    root.update_in(visual, |root, window, cx| {
        root.request_navigation(
            octarium_ui_workspace::navigation::NavigationIntent::SelectWorkspace(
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
            octarium_ui_workspace::navigation::NavigationIntent::SelectWorkspace(
                WorkspaceId::parse("first").unwrap(),
            ),
            window,
            cx,
        )
    });
    settle(&root, visual);
    assert_eq!(logger.health().invalid_fields(), 0);
    let report = guard.shutdown(std::time::Duration::from_millis(500));
    let health = serde_json::to_value(report.health()).unwrap();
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
    // Extra polls may repeat the same owner; distinct owners are the invariant.
    let mut owners: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for record in &snapshots {
        owners.insert(record["fields"]["selected_owner_ref"].to_string());
    }
    let failure = records
        .iter()
        .find(|r| r["event"] == "workspace.switch.failed");
    let dropped = navigation_sink_dropped(&health);
    if !report.is_completed() || owners.len() != 2 || failure.is_none() {
        assert!(
            dropped > 0 || !report.is_completed(),
            "missing diagnostic records without sink drops (snapshots={}, distinct owners={})",
            snapshots.len(),
            owners.len()
        );
        return false;
    }
    for record in &snapshots {
        assert_eq!(
            record["context"],
            serde_json::to_value(original.context()).unwrap()
        );
    }
    let failure = failure.unwrap();
    assert_eq!(failure["fields"]["phase"], "acquire");
    assert_ne!(
        failure["fields"]["from_workspace_ref"],
        failure["fields"]["to_workspace_ref"]
    );
    let backend = logger.reference(
        octarium_logging::IdentityKind::Service,
        None,
        "navigation-control",
    );
    assert_eq!(
        failure["fields"]["to_workspace_ref"],
        logger
            .reference(
                octarium_logging::IdentityKind::Workspace,
                backend.as_ref(),
                "first"
            )
            .unwrap()
            .as_str()
    );
    true
}

fn navigation_sink_dropped(health: &serde_json::Value) -> u64 {
    let files = &health["files_json"];
    health["control_dropped"].as_u64().unwrap_or(0)
        + files["contention_dropped"].as_u64().unwrap_or(0)
        + files["queue_dropped"]
            .as_array()
            .map(|levels| levels.iter().filter_map(serde_json::Value::as_u64).sum())
            .unwrap_or(0)
}
