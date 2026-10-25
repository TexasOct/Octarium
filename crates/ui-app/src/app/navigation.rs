//! Window navigation keeps foreground selection separate from retained resources.
use super::*;
use crate::client::{
    NativeWindowResources, NavigationOperation, WorkspaceCapture, WorkspaceLayoutCapture,
};
use gpui_kit::AppContext as _;
use minipi_ui_workspace::navigation::{NavigationIntent, Navigator, ProjectRow, WorkspaceRow};

pub(super) struct Resident {
    pub(super) features: crate::client::SelectedFeatures,
    scope: std::rc::Rc<()>,
    catalog: minipi_domain::SessionCatalog,
    unowned: Vec<minipi_domain::SessionSummary>,
    pub(super) panels: minipi_ui_shell::ShellPanelPreferences,
    eligible: Vec<crate::client::SessionCapture>,
    focus: Option<gpui_kit::FocusHandle>,
    drawer: minipi_ui_shell::DrawerPane,
    presentations: Option<crate::hosting::SuspendedPresentations>,
}

impl<R: RootStartupResources, T: minipi_ui_terminal::runtime::TerminalRuntime> AppView<R, T> {
    pub(super) fn hydrate_navigator(&self, cx: &mut Context<Self>) {
        let Some(resources) = self
            .startup
            .as_ref()
            .and_then(|s| s.resources())
            .and_then(|s| s.resources.as_ref())
        else {
            return;
        };
        let view = resources.workspaces();
        let rows = view
            .navigation
            .project_order
            .iter()
            .filter_map(|id| view.projects.iter().find(|p| &p.id == id))
            .map(|p| ProjectRow {
                id: p.id.clone(),
                display_name: p.display_name.clone(),
                workspaces: view
                    .navigation
                    .workspace_order
                    .iter()
                    .filter_map(|id| {
                        view.workspaces
                            .iter()
                            .find(|w| &w.id == id && w.project_id == p.id)
                    })
                    .map(|w| WorkspaceRow {
                        id: w.id.clone(),
                        name: w.name.clone(),
                    })
                    .collect(),
            })
            .collect();
        if let Some(nav) = &self.navigator {
            nav.update(cx, |nav, cx| {
                nav.hydrate(rows, view.navigation.active_workspace.clone(), cx)
            });
        }
    }
    pub(super) fn install_navigator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let nav = cx.new(|_| Navigator::default());
        let captured = self.navigation_owner.clone();
        self.navigation_subscription = Some(cx.subscribe_in(
            &nav,
            window,
            move |root, _, intent: &NavigationIntent, window, cx| {
                if std::rc::Rc::ptr_eq(&root.navigation_owner, &captured)
                    && let Some(request) = root.navigation_request
                {
                    request(root, intent.clone(), window, cx);
                }
            },
        ));
        self.navigator = Some(nav.clone());
        self.hydrate_navigator(cx);
        let center = EmptyWorkspace::new(cx);
        self.shell.update(cx, |shell, cx| {
            shell.hydrate_slots(
                minipi_ui_shell::ShellSlots {
                    navigator: nav.into(),
                    center: center.into(),
                    workspace: None,
                },
                cx,
            )
        });
    }
    pub(super) fn selected_capture(&self, cx: &gpui_kit::App) -> Option<WorkspaceCapture> {
        let f = self.selected.as_ref()?;
        Some(Self::capture_features(
            f,
            self.shell.read(cx).panel_preferences(),
            cx,
        ))
    }
    pub(super) fn capture_features(
        features: &crate::client::SelectedFeatures,
        panels: minipi_ui_shell::ShellPanelPreferences,
        cx: &gpui_kit::App,
    ) -> WorkspaceCapture {
        let read = features.sessions.read();
        let workspace = read
            .typed_client_scope()
            .expect("retained scoped sessions")
            .0
            .workspace
            .clone();
        let sessions = read
            .open_ids()
            .iter()
            .filter_map(|id| {
                read.observe_resource(id, cx, |r| crate::client::SessionCapture {
                    id: id.clone(),
                    summary: r.summary().clone(),
                    prompt: r.drafts().prompt.clone(),
                    displayed: r.settings().and_then(|s| s.displayed()).cloned(),
                })
            })
            .collect();
        drop(read);
        WorkspaceCapture {
            layout: WorkspaceLayoutCapture {
                workspace,
                dock: features.dock.capture(cx),
                expanded_paths: features.files.expanded_paths(cx),
                session_width: panels.session_width,
                session_visible: panels.session_visible,
                files_width: panels.workspace_width,
                files_visible: panels.workspace_visible,
            },
            sessions,
        }
    }
}

impl<R: NativeWindowResources, T: minipi_ui_terminal::runtime::TerminalRuntime> AppView<R, T>
where
    <R::Binding as crate::client::SelectedBinding<R>>::TerminalFactory:
        minipi_ui_terminal::runtime::TerminalFactory<Runtime = T>,
{
    pub(super) fn request_navigation(
        &mut self,
        intent: NavigationIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closing || self.removal.is_some() || self.native_close.is_some() {
            return;
        }
        if self.switching {
            // Keep the latest explicit selection; every other mutation waits for its original owner.
            if matches!(intent, NavigationIntent::SelectWorkspace(_)) {
                self.queued_navigation = Some(intent);
            }
            return;
        }
        let operation = match intent {
            NavigationIntent::RemoveProject(_) | NavigationIntent::RemoveWorkspace(_) => {
                self.request_removal(intent, cx);
                return;
            }
            NavigationIntent::RenameProject(_)
            | NavigationIntent::RenameWorkspace(_)
            | NavigationIntent::CancelRename(_) => return,
            NavigationIntent::SelectWorkspace(id) => {
                if self.selected.as_ref().is_some_and(|f| {
                    f.sessions
                        .read()
                        .typed_client_scope()
                        .is_some_and(|(key, _)| key.workspace == id)
                }) && self
                    .startup
                    .as_ref()
                    .and_then(|s| s.resources())
                    .and_then(|s| s.resources.as_ref())
                    .and_then(|r| r.selected_binding())
                    .is_some_and(|(current, _)| current == &id)
                {
                    return;
                }
                if self
                    .selected
                    .as_ref()
                    .is_some_and(|f| !f.session_closes.is_empty())
                    || !self.terminal_closes.is_empty()
                {
                    return;
                }
                NavigationOperation::Select(id)
            }
            NavigationIntent::NewWorkspace(id) => NavigationOperation::NewWorkspace(id),
            NavigationIntent::SubmitRename { target, name } => {
                NavigationOperation::Rename { target, name }
            }
            NavigationIntent::AddProject => {
                self.navigation_serial = self.navigation_serial.wrapping_add(1);
                let serial = self.navigation_serial;
                let owner = self.navigation_owner.clone();
                let selected = self.selected_scope.clone();
                let selection = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: None,
                });
                cx.spawn_in(window, async move |root, cx| {
                    let result = selection.await;
                    let _ = root.update_in(cx, |root, window, cx| {
                        let same_scope = match (&root.selected_scope, &selected) {
                            (Some(a), Some(b)) => std::rc::Rc::ptr_eq(a, b),
                            (None, None) => true,
                            _ => false,
                        };
                        if root.navigation_serial != serial
                            || !std::rc::Rc::ptr_eq(&root.navigation_owner, &owner)
                            || !same_scope
                            || root.closing
                            || root.switching
                            || root.removal.is_some()
                        {
                            return;
                        }
                        match result {
                            Ok(Ok(Some(mut paths))) if paths.len() == 1 => root.run_navigation(
                                NavigationOperation::AddProject(paths.remove(0)),
                                window,
                                cx,
                            ),
                            Ok(Ok(_)) => {}
                            Ok(Err(error)) => root.navigation_error(error.to_string(), cx),
                            Err(error) => root.navigation_error(error.to_string(), cx),
                        }
                    });
                })
                .detach();
                return;
            }
        };
        self.run_navigation(operation, window, cx);
    }
    fn navigation_error(&mut self, error: String, cx: &mut Context<Self>) {
        self.shell.update(cx, |shell, cx| {
            shell.show_notice(minipi_ui_shell::NoticeKind::Error, error, cx)
        });
    }
    fn run_navigation(
        &mut self,
        operation: NavigationOperation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.navigation_serial = self.navigation_serial.wrapping_add(1);
        let capture = self.selected_capture(cx);
        let previous = capture.as_ref().map(|c| c.layout.workspace.clone());
        let rename = match &operation {
            NavigationOperation::Rename { target, .. } => self
                .navigator
                .as_ref()
                .map(|nav| (target.clone(), nav.read(cx).rename_generation())),
            _ => None,
        };
        let Some(owner) = self.startup.as_mut().and_then(|s| s.resources_mut()) else {
            return;
        };
        let Some(resources) = owner.resources.take() else {
            return;
        };
        let mut bundle = StartupOwner {
            resources: Some(resources),
            executor: cx.background_executor().clone(),
            retire: R::retire,
            terminals: std::mem::take(&mut owner.terminals),
        };
        self.switching = true;
        self.sync_navigation_busy(cx);
        let identity = self.navigation_owner.clone();
        let job = cx.background_executor().spawn(async move {
            let resources = bundle.resources.as_mut().unwrap();
            let result = (|| {
                if let Some(capture) = capture {
                    resources.schedule_workspace_capture(capture)?;
                }
                resources.navigate(operation)
            })();
            (bundle, result)
        });
        cx.spawn_in(window, async move |root, cx| {
            let (mut bundle, result) = job.await;
            let _ = root.update_in(cx, |root, window, cx| {
                if !std::rc::Rc::ptr_eq(&root.navigation_owner, &identity) {
                    return;
                }
                let Some(owner) = root.startup.as_mut().and_then(|s| s.resources_mut()) else {
                    return;
                };
                if owner.resources.is_some() {
                    return;
                }
                owner.resources = bundle.resources.take();
                owner.terminals.append(&mut bundle.terminals);
                root.switching = false;
                root.sync_navigation_busy(cx);
                root.hydrate_navigator(cx);
                let acquired = result.is_ok();
                let result = result.and_then(|_| root.mount_navigation_selection(window, cx));
                if acquired && result.is_err() && root.queued_navigation.is_none() {
                    // Construction is fallible. Restore the original foreground binding
                    // before allowing its retained UI to admit more scoped work.
                    root.queued_navigation = previous.map(NavigationIntent::SelectWorkspace);
                }
                if let Some((target, generation)) = rename
                    && let Some(nav) = &root.navigator
                {
                    nav.update(cx, |nav, cx| {
                        if nav.rename_generation() == generation {
                            nav.resolve_rename(&target, result.as_ref().err().cloned(), cx);
                        }
                    });
                }
                if let Err(error) = result {
                    root.navigation_error(error, cx);
                }
                if let Some(next) = root.queued_navigation.take() {
                    root.request_navigation(next, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn mount_navigation_selection(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let resources = self
            .startup
            .as_ref()
            .and_then(|s| s.resources())
            .and_then(|s| s.resources.as_ref())
            .ok_or("original navigation resources unavailable")?;
        let Some((workspace, binding)) = resources.selected_binding() else {
            return Ok(());
        };
        let workspace = workspace.clone();
        if self.selected.as_ref().is_some_and(|f| {
            f.sessions
                .read()
                .typed_client_scope()
                .is_some_and(|(key, _)| key.workspace == workspace)
        }) {
            return Ok(());
        }
        let mut resident = if let Some(resident) = self.residents.remove(&workspace) {
            resident
        } else {
            let scope = std::rc::Rc::new(());
            let captured = scope.clone();
            let weak = cx.weak_entity();
            let callbacks =
                crate::client::MaterialCallbacks(std::rc::Rc::new(move |intent, window, cx| {
                    let _ = weak.update(cx, |root, cx| {
                        root.material_intent(&captured, intent, window, cx)
                    });
                }));
            let saved = resources.restored_workspace(&workspace);
            let mut features = binding.construct_selected(
                resources,
                saved,
                callbacks,
                Self::catalog_sink(scope.clone(), cx),
                window,
                cx,
            )?;
            self.configure_feature_syntax(&mut features, binding.workspace_root(), window, cx);
            features.navigation_subscription.take();
            if let Some(nav) = &self.navigator {
                features.navigator = nav.clone().into();
            }
            let panels = saved
                .map(|s| minipi_ui_shell::ShellPanelPreferences {
                    session_width: s.layout.session_width,
                    session_visible: s.layout.session_visible,
                    workspace_width: s.layout.files_width,
                    workspace_visible: s.layout.files_visible,
                })
                .unwrap_or_else(|| self.shell.read(cx).panel_preferences());
            Resident {
                features,
                scope,
                catalog: Default::default(),
                unowned: vec![],
                panels,
                eligible: saved.map(|s| s.sessions.clone()).unwrap_or_default(),
                focus: None,
                drawer: minipi_ui_shell::DrawerPane::Files,
                presentations: None,
            }
        };
        self.discovery = None;
        if let Some(mut features) = self.selected.take() {
            let presentations = features.subagents.suspend_presentations(cx);
            let old = features
                .sessions
                .read()
                .typed_client_scope()
                .unwrap()
                .0
                .workspace
                .clone();
            let scope = self.selected_scope.take().expect("selected feature scope");
            let mut eligible = Vec::new();
            for (current, seeds) in std::mem::take(&mut self.pending_eligible) {
                if std::rc::Rc::ptr_eq(&scope, &current) {
                    eligible.extend(seeds);
                }
            }
            self.residents.insert(
                old,
                Resident {
                    features,
                    scope,
                    catalog: std::mem::take(&mut self.catalog),
                    unowned: std::mem::take(&mut self.unowned_sessions),
                    panels: self.shell.read(cx).panel_preferences(),
                    eligible,
                    focus: window.focused(cx),
                    drawer: self.shell.read(cx).drawer_pane(),
                    presentations: Some(presentations),
                },
            );
        }
        if let Some(presentations) = resident.presentations.take() {
            resident
                .features
                .subagents
                .resume_presentations(presentations, cx);
        }
        let drawer = resident.features.subagents_drawer();
        let slots = minipi_ui_shell::ShellSlots {
            navigator: self
                .navigator
                .as_ref()
                .expect("window navigator")
                .clone()
                .into(),
            center: resident.features.dock.mount_surface(),
            workspace: Some(resident.features.files.mount()),
        };
        self.shell.update(cx, |shell, cx| {
            shell.set_subagents_drawer(drawer, cx);
            shell.restore_drawer(resident.drawer, cx);
            shell.set_subagents_launcher(None, cx);
            shell.adopt_panel_preferences(resident.panels, cx);
            shell.hydrate_slots(slots, cx);
            shell.set_center_tabs(None, cx);
        });
        resident.features.set_locale(
            crate::hosting::preference_locale(
                self.settings.read(cx).preferences(),
                self.system_locale.as_ref(),
            ),
            window,
            cx,
        );
        self.catalog = resident.catalog;
        self.unowned_sessions = resident.unowned;
        self.pending_eligible
            .push((resident.scope.clone(), resident.eligible));
        self.selected_scope = Some(resident.scope);
        self.selected = Some(resident.features);
        if let Some(focus) = resident.focus {
            focus.focus(window, cx);
        }
        self.terminal_active = Some(workspace);
        self.restore_terminals(window, cx);
        self.drain_eligible(window, cx);
        self.begin_selected_discovery(window, cx);
        Ok(())
    }
}
pub(super) struct EmptyWorkspace<
    R: RootStartupResources,
    T: minipi_ui_terminal::runtime::TerminalRuntime,
> {
    root: gpui_kit::WeakEntity<AppView<R, T>>,
}
impl<R: RootStartupResources, T: minipi_ui_terminal::runtime::TerminalRuntime>
    EmptyWorkspace<R, T>
{
    pub(super) fn new(cx: &mut Context<AppView<R, T>>) -> gpui_kit::Entity<Self> {
        let root = cx.weak_entity();
        cx.new(|_| Self { root })
    }
}
impl<R: RootStartupResources, T: minipi_ui_terminal::runtime::TerminalRuntime> Render
    for EmptyWorkspace<R, T>
{
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::component::button::ButtonVariants as _;
        use gpui_kit::{ParentElement as _, Styled as _};
        let locale = self
            .root
            .upgrade()
            .map(|root| {
                let root = root.read(cx);
                crate::hosting::preference_locale(
                    root.settings.read(cx).preferences(),
                    root.system_locale.as_ref(),
                )
            })
            .unwrap_or_default();
        let mut i18n = minipi_i18n::I18n::new(locale);
        let root = self.root.clone();
        minipi_ui_framework::center_placeholder_card(
            i18n.tr(minipi_i18n::message::MessageId::NavigatorEmptyProjects, &[]),
            gpui_kit::div().w_full().child(
                minipi_component::controls::button("workspace-empty-add-project")
                    .primary()
                    .label(i18n.tr(minipi_i18n::message::MessageId::NavigatorAddProject, &[]))
                    .on_click(move |_, window, cx| {
                        let _ = root.update(cx, |root, cx| {
                            if let Some(request) = root.navigation_request {
                                request(root, NavigationIntent::AddProject, window, cx);
                            }
                        });
                    }),
            ),
            cx,
        )
    }
}
