//! Window navigation keeps foreground selection separate from retained resources.
use gpui_kit::AppContext as _;
use octarium_ui_workspace::navigation::{NavigationIntent, Navigator, ProjectRow, WorkspaceRow};

use super::*;
use crate::client::{
    NativeWindowResources, NavigationOperation, WorkspaceCapture, WorkspaceLayoutCapture,
};

pub(super) struct Resident {
    pub(super) features: crate::client::SelectedFeatures,
    pub(super) scope: std::rc::Rc<()>,
    catalog: octarium_domain::SessionCatalog,
    unowned: Vec<octarium_domain::SessionSummary>,
    pub(super) panels: octarium_ui_shell::ShellPanelPreferences,
    eligible: Vec<crate::client::SessionCapture>,
    focus: Option<gpui_kit::FocusHandle>,
    drawer: octarium_ui_shell::DrawerPane,
    presentations: Option<crate::hosting::SuspendedPresentations>,
}

impl<R: RootStartupResources, T: octarium_ui_terminal::runtime::TerminalRuntime> AppView<R, T> {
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
            let active = if self.pending_creation.is_some() {
                None
            } else {
                view.navigation.active_workspace.clone()
            };
            nav.update(cx, |nav, cx| nav.hydrate(rows, active, cx));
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
            shell.set_workspace_context_visible(true, cx);
            shell.hydrate_slots(
                octarium_ui_shell::ShellSlots {
                    navigator: nav.into(),
                    center: center.into(),
                    workspace: None,
                },
                cx,
            )
        });
    }
    pub(super) fn selected_capture(&self, cx: &gpui_kit::App) -> Option<WorkspaceCapture> {
        let Some(f) = self.selected.as_ref() else {
            let previous = self
                .pending_creation
                .as_ref()?
                .previous_workspace
                .as_ref()?;
            let resident = self.residents.get(previous)?;
            return Some(Self::capture_features(
                &resident.features,
                resident.panels,
                cx,
            ));
        };
        Some(Self::capture_features(
            f,
            self.shell.read(cx).panel_preferences(),
            cx,
        ))
    }
    pub(super) fn capture_features(
        features: &crate::client::SelectedFeatures,
        panels: octarium_ui_shell::ShellPanelPreferences,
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

impl<R: NativeWindowResources, T: octarium_ui_terminal::runtime::TerminalRuntime> AppView<R, T>
where
    <R::Binding as crate::client::SelectedBinding<R>>::TerminalFactory:
        octarium_ui_terminal::runtime::TerminalFactory<Runtime = T>,
{
    pub(super) fn request_navigation(
        &mut self,
        intent: NavigationIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(intent, NavigationIntent::OpenSearch) {
            self.open_workspace_search(window, cx);
            return;
        }
        self.pending_search = None;
        if self.closing || self.removal.is_some() || self.native_close.is_some() {
            self.log_navigation_disposition("busy");
            return;
        }
        if self.switching {
            self.log_navigation_disposition("busy");
            // Keep the latest explicit selection; every other mutation waits for its original
            // owner.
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
            NavigationIntent::OpenSearch => return,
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
                    self.log_navigation_disposition("no_op");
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
            NavigationIntent::NewWorkspace(project) => {
                // The page stands in for the row; registration waits for the
                // first prompt that names the workspace.
                self.begin_workspace_creation(project, window, cx);
                return;
            }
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
                            Ok(Ok(_)) => root.log_navigation_disposition("picker_cancelled"),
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
    /// Replaces the center with the guided draft; no registry, service or
    /// session is created until the page's first prompt is submitted.
    fn begin_workspace_creation(
        &mut self,
        project: octarium_domain::workspace::ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.navigator.is_none() {
            return;
        }
        let Some(_) = self.navigation_project_name(&project) else {
            return;
        };
        let locale = crate::hosting::preference_locale(
            self.settings.read(cx).preferences(),
            self.system_locale.as_ref(),
        );
        // Project extensions may change available models. Carry only catalogs
        // actually observed in each destination project.
        let projects = creation::CreationProjects {
            select_agent: self
                .startup
                .as_ref()
                .and_then(|s| s.resources())
                .and_then(|s| s.resources.as_ref())
                .and_then(|resources| resources.project_agent_selection()),
            reader: self
                .startup
                .as_ref()
                .and_then(|s| s.resources())
                .and_then(|s| s.resources.as_ref())
                .and_then(|resources| resources.project_agent_settings_reader()),
            selected: project,
            choices: self
                .navigator
                .as_ref()
                .unwrap()
                .read(cx)
                .projects()
                .iter()
                .map(|row| {
                    let catalog =
                        self.selected
                            .iter()
                            .chain(self.residents.values().map(|r| &r.features))
                            .filter(|features| {
                                features.sessions.read().typed_client_scope().is_some_and(
                                    |(key, _)| row.workspaces.iter().any(|w| w.id == key.workspace),
                                )
                            })
                            .find_map(|features| {
                                features.sessions.known_settings(cx).and_then(|settings| {
                                    creation::CreationCatalog::from_settings(&settings)
                                })
                            });
                    creation::CreationProject {
                        id: row.id.clone(),
                        name: row.display_name.clone().into(),
                        catalog,
                    }
                })
                .collect(),
        };
        let previous_workspace = self.selected_workspace_id().or_else(|| {
            self.pending_creation
                .as_ref()
                .and_then(|p| p.previous_workspace.clone())
        });
        self.suspend_selection(window, cx);
        let weak = cx.weak_entity();
        let submit_weak = weak.clone();
        let on_submit: creation::SubmitCommand = std::rc::Rc::new(move |window, cx, payload| {
            let _ = submit_weak.update(cx, |root, cx| {
                root.commit_workspace_page(payload, window, cx)
            });
        });
        let on_cancel: creation::PageCommand = std::rc::Rc::new(move |window, cx| {
            let _ = weak.update(cx, |root, cx| root.cancel_workspace_page(window, cx));
        });
        let page =
            creation::NewWorkspacePage::new(projects, locale, on_submit, on_cancel, window, cx);
        self.pending_creation = Some(creation::PendingCreation {
            previous_workspace,
            page: page.clone(),
            payload: None,
            admission: None,
            workspace: None,
        });
        self.hydrate_center(page.into(), None, cx);
        self.hydrate_navigator(cx);
    }
    /// Abandon the draft and restore its origin. A registered retry destination
    /// remains registered; cancellation never removes workspace metadata.
    pub(super) fn cancel_workspace_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.switching || self.pending_creation.is_none() {
            return;
        }
        if let Some(pending) = self.pending_creation.as_mut() {
            pending.admission = None;
            pending.payload = None;
        }
        let previous = self
            .pending_creation
            .as_ref()
            .and_then(|p| p.previous_workspace.clone().or_else(|| p.workspace.clone()));
        if let Some(previous) = previous {
            // The binding may already point at a registered retry destination.
            self.run_navigation(NavigationOperation::Select(previous), window, cx);
            return;
        }
        self.pending_creation = None;
        self.restore_navigation_center(cx);
    }
    /// The first prompt resolves the row name, then the ordinary navigation
    /// path registers and acquires the workspace.
    pub(super) fn commit_workspace_page(
        &mut self,
        payload: creation::CreationPayload,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closing || self.switching || self.removal.is_some() {
            return;
        }
        let Some(pending) = self.pending_creation.as_ref() else {
            return;
        };
        if pending.payload.is_some() || pending.admission.is_some() {
            return;
        }
        let project = payload.project.clone();
        // A previous attempt already registered the workspace; retry only the
        // session so the first prompt's failure stays inside session semantics.
        if let Some(workspace) = pending.workspace.clone() {
            if let Some(pending) = self.pending_creation.as_mut() {
                pending.payload = Some(payload);
            }
            self.run_navigation(NavigationOperation::Select(workspace), window, cx);
            return;
        }
        let Some(base) = creation::workspace_name_from_prompt(&payload.prompt) else {
            return;
        };
        let existing = self.project_workspace_names(&project);
        let Some(name) =
            creation::available_workspace_name(&base, existing.iter().map(String::as_str))
        else {
            return;
        };
        if let Some(pending) = self.pending_creation.as_mut() {
            pending.payload = Some(payload);
        }
        self.run_navigation(
            NavigationOperation::NewWorkspace { project, name },
            window,
            cx,
        );
    }
    /// Runs only after the created workspace is mounted, so the session and its
    /// first prompt go through the same typed path as a composer submission.
    fn finish_workspace_creation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut pending) = self.pending_creation.take() else {
            return;
        };
        let Some(payload) = pending.payload.take() else {
            return;
        };
        let Some(target) = self
            .selected
            .as_ref()
            .and_then(|features| features.dock.center_target(cx))
        else {
            self.keep_workspace_page(pending, window, cx);
            self.navigation_error("Workspace creation has no center target".into(), cx);
            return;
        };
        // Record the created workspace before opening the session so a retry
        // never registers a second row for the same draft.
        if pending.workspace.is_none() {
            pending.workspace = self.selected_workspace_id();
        }
        let token = std::rc::Rc::new(());
        pending.admission = Some(token.clone());
        self.pending_creation = Some(pending);
        let callback_token = token.clone();
        let result = self.create_session_id_at(
            target,
            super::SessionCreationIntent::Ordinary(payload.initial),
            super::SessionCreationOrigin::Page(token),
            Box::new(move |root, result, window, cx| {
                if !root
                    .pending_creation
                    .as_ref()
                    .and_then(|pending| pending.admission.as_ref())
                    .is_some_and(|token| std::rc::Rc::ptr_eq(token, &callback_token))
                {
                    return;
                }
                let pending = root.pending_creation.take().expect("current creation");
                let session = match result {
                    Ok(session) => session,
                    Err(error) => {
                        if !root.closing && !root.switching {
                            root.keep_workspace_page(pending, window, cx);
                            root.navigation_error(error, cx);
                        }
                        return;
                    }
                };
                let Some(sessions) = root
                    .selected
                    .as_ref()
                    .map(|features| features.sessions.clone())
                else {
                    return;
                };
                let submitted = sessions.submit_first_prompt(
                    &session,
                    payload.prompt,
                    payload.images,
                    window,
                    cx,
                );
                root.restore_navigation_center(cx);
                if !submitted {
                    root.navigation_error("Session composer unavailable".into(), cx);
                }
            }),
            window,
            cx,
        );
        if let Err(error) = result {
            if let Some(pending) = self.pending_creation.take() {
                self.keep_workspace_page(pending, window, cx);
            }
            self.navigation_error(error, cx);
        }
    }
    fn keep_workspace_page(
        &mut self,
        mut pending: creation::PendingCreation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        pending.payload = None;
        pending.admission = None;
        let page = pending.page.clone();
        page.update(cx, |page, cx| {
            page.set_busy(false, cx);
            if pending.workspace.is_some() {
                page.lock_project(cx);
            }
        });
        self.pending_creation = Some(pending);
        self.suspend_selection(window, cx);
        self.hydrate_center(page.into(), None, cx);
        self.hydrate_navigator(cx);
    }
    fn selected_workspace_id(&self) -> Option<octarium_domain::workspace::WorkspaceId> {
        self.selected.as_ref().and_then(|features| {
            features
                .sessions
                .read()
                .typed_client_scope()
                .map(|(key, _)| key.workspace.clone())
        })
    }
    fn hydrate_center(
        &self,
        center: gpui_kit::AnyView,
        workspace: Option<gpui_kit::AnyView>,
        cx: &mut Context<Self>,
    ) {
        let Some(navigator) = &self.navigator else {
            return;
        };
        self.shell.update(cx, |shell, cx| {
            shell.set_workspace_context_visible(self.pending_creation.is_none(), cx);
            shell.hydrate_slots(
                octarium_ui_shell::ShellSlots {
                    navigator: navigator.clone().into(),
                    center,
                    workspace,
                },
                cx,
            )
        });
    }
    fn restore_navigation_center(&mut self, cx: &mut Context<Self>) {
        let center: gpui_kit::AnyView = match &self.selected {
            Some(features) => features.dock.mount_surface(),
            None => EmptyWorkspace::<R, T>::new(cx).into(),
        };
        let workspace = self
            .selected
            .as_ref()
            .map(|features| features.files.mount());
        self.hydrate_center(center, workspace, cx);
        self.hydrate_navigator(cx);
    }
    fn navigation_project_name(
        &self,
        project: &octarium_domain::workspace::ProjectId,
    ) -> Option<gpui_kit::SharedString> {
        self.startup
            .as_ref()
            .and_then(|startup| startup.resources())
            .and_then(|owner| owner.resources.as_ref())
            .and_then(|resources| {
                resources
                    .workspaces()
                    .projects
                    .iter()
                    .find(|row| &row.id == project)
                    .map(|row| row.display_name.clone().into())
            })
    }
    fn project_workspace_names(
        &self,
        project: &octarium_domain::workspace::ProjectId,
    ) -> Vec<String> {
        self.startup
            .as_ref()
            .and_then(|startup| startup.resources())
            .and_then(|owner| owner.resources.as_ref())
            .map(|resources| {
                resources
                    .workspaces()
                    .workspaces
                    .iter()
                    .filter(|workspace| &workspace.project_id == project)
                    .map(|workspace| workspace.name.clone())
                    .collect()
            })
            .unwrap_or_default()
    }
    fn log_navigation_disposition(&mut self, disposition: &'static str) {
        let context = self.evidence.operation();
        if let Some(logger) = &self.evidence.logger {
            logger.emit(&crate::instrumentation::SWITCH_DISPOSITION, &context, |f| {
                f.label("disposition", disposition);
            });
        }
    }
    fn navigation_error(&mut self, error: String, cx: &mut Context<Self>) {
        self.shell.update(cx, |shell, cx| {
            shell.show_notice(octarium_ui_shell::NoticeKind::Error, error, cx)
        });
    }
    fn run_navigation(
        &mut self,
        operation: NavigationOperation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let started = std::time::Instant::now();
        let context = self.evidence.operation();
        let kind = match &operation {
            NavigationOperation::Select(_) => "select",
            NavigationOperation::AddProject(_) => "add_project",
            NavigationOperation::NewWorkspace { .. } => "new_workspace",
            NavigationOperation::Rename { .. } => "rename",
        };
        // A creation completion owns the pending page; ordinary navigation
        // replaces it, and only a failed creation hands it back for editing.
        let is_creation = matches!(&operation, NavigationOperation::NewWorkspace { .. })
            || matches!(&operation, NavigationOperation::Select(id) if
                self.pending_creation.as_ref().is_some_and(|p|
                    p.payload.is_some() && p.workspace.as_ref() == Some(id)));
        if !is_creation && let Some(pending) = self.pending_creation.as_mut() {
            pending.admission = None;
        }
        self.navigation_serial = self.navigation_serial.wrapping_add(1);
        let capture = self.selected_capture(cx);
        let previous = capture.as_ref().map(|c| c.layout.workspace.clone());
        let from_scope = self
            .selected
            .as_ref()
            .or_else(|| {
                self.pending_creation
                    .as_ref()
                    .and_then(|p| p.previous_workspace.as_ref())
                    .and_then(|id| self.residents.get(id))
                    .map(|r| &r.features)
            })
            .and_then(|features| {
                features
                    .sessions
                    .read()
                    .typed_client_scope()
                    .map(|(workspace, _)| workspace.clone())
            });
        let requested_workspace = match &operation {
            NavigationOperation::Select(id) => Some(id.clone()),
            _ => None,
        };
        let requested_scope = requested_workspace.as_ref().and_then(|id| {
            from_scope.as_ref().map(|from| octarium_api::WorkspaceKey {
                backend: from.backend.clone(),
                workspace: id.clone(),
            })
        });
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
        if let Some(logger) = &self.evidence.logger {
            logger.emit(&crate::instrumentation::SWITCH_REQUESTED, &context, |f| {
                f.label("kind", kind);
                f.label("phase", "admitted");
            });
        }
        self.switching = true;
        self.sync_navigation_busy(cx);
        let identity = self.navigation_owner.clone();
        let navigation_scope = self
            .evidence
            .logger
            .as_ref()
            .map(|logger| octarium_logging::LogScope::new(logger.clone(), context.clone()));
        let job = cx.background_executor().spawn(async move {
            let resources = bundle.resources.as_mut().unwrap();
            let result = (|| {
                if let Some(capture) = capture {
                    resources.schedule_workspace_capture(capture)?;
                }
                let navigate = || resources.navigate(operation);
                if let Some(scope) = navigation_scope {
                    scope.run(navigate)
                } else {
                    navigate()
                }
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
                let target = root
                    .startup
                    .as_ref()
                    .and_then(|p| p.resources())
                    .and_then(|o| o.resources.as_ref())
                    .and_then(|r| r.selected_binding())
                    .map(|(id, _)| id.clone());
                let resident_hit = target
                    .as_ref()
                    .is_some_and(|id| root.residents.contains_key(id));
                let result = result.and_then(|outcome| {
                    root.mount_navigation_selection(window, cx)
                        .map(|()| outcome)
                });
                let current = root.selected.as_ref().and_then(|f| {
                    f.sessions
                        .read()
                        .typed_client_scope()
                        .map(|(key, _)| key.workspace.clone())
                });
                let published_scope = root.selected.as_ref().and_then(|features| {
                    features
                        .sessions
                        .read()
                        .typed_client_scope()
                        .map(|(workspace, _)| workspace.clone())
                });
                let to_scope = if result.is_err() {
                    requested_scope.clone().or_else(|| {
                        target
                            .as_ref()
                            .filter(|target| Some(*target) != previous.as_ref())
                            .and_then(|id| {
                                from_scope.as_ref().map(|from| octarium_api::WorkspaceKey {
                                    backend: from.backend.clone(),
                                    workspace: id.clone(),
                                })
                            })
                    })
                } else {
                    published_scope
                };
                if (result.is_err() || current != previous)
                    && let Some(logger) = &root.evidence.logger
                {
                    logger.emit(
                        if result.is_ok() {
                            &crate::instrumentation::SWITCH_COMPLETED
                        } else {
                            &crate::instrumentation::SWITCH_FAILED
                        },
                        &context,
                        |f| {
                            f.label("kind", kind);
                            f.label(
                                "phase",
                                if !acquired {
                                    "acquire"
                                } else if result.is_err() {
                                    "mount"
                                } else {
                                    "published"
                                },
                            );
                            f.boolean("resident_hit", resident_hit);
                            f.unsigned(
                                "duration_ms",
                                started.elapsed().as_millis().min(u64::MAX as u128) as u64,
                            );
                            if let Some(reference) = from_scope.as_ref().and_then(|key| {
                                let backend = logger.reference(
                                    octarium_logging::IdentityKind::Service,
                                    None,
                                    key.backend.as_str(),
                                );
                                logger.reference(
                                    octarium_logging::IdentityKind::Workspace,
                                    backend.as_ref(),
                                    key.workspace.as_str(),
                                )
                            }) {
                                f.reference("from_workspace_ref", &reference);
                            }
                            if let Some(reference) = to_scope.as_ref().and_then(|key| {
                                let backend = logger.reference(
                                    octarium_logging::IdentityKind::Service,
                                    None,
                                    key.backend.as_str(),
                                );
                                logger.reference(
                                    octarium_logging::IdentityKind::Workspace,
                                    backend.as_ref(),
                                    key.workspace.as_str(),
                                )
                            }) {
                                f.reference("to_workspace_ref", &reference);
                            }
                        },
                    );
                }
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
                match (result.is_ok(), is_creation) {
                    (true, true) => {
                        // The page's prompt named this workspace, so the first
                        // session continues from it instead of an empty composer.
                        if root
                            .pending_creation
                            .as_ref()
                            .is_some_and(|pending| pending.payload.is_some())
                        {
                            root.finish_workspace_creation(window, cx);
                        }
                    }
                    (true, false) => {
                        root.pending_creation = None;
                        let added_project = result
                            .as_ref()
                            .ok()
                            .and_then(|outcome| outcome.added_project.clone());
                        match added_project {
                            // A newly registered project owns no workspace yet, so
                            // the guided page names and registers its first one
                            // instead of a "Default" row appearing in the sidebar.
                            Some(project) => root.begin_workspace_creation(project, window, cx),
                            None => root.restore_navigation_center(cx),
                        }
                    }
                    (false, true) => {
                        // Registration or acquisition was refused: keep the
                        // retained page and restore its command surface.
                        if let Some(pending) = root.pending_creation.as_mut() {
                            pending.payload = None;
                            let page = pending.page.clone();
                            page.update(cx, |page, cx| page.set_busy(false, cx));
                        }
                    }
                    (false, false) => {}
                }
                if let Err(error) = result {
                    root.navigation_error(error, cx);
                }
                root.hydrate_navigator(cx);
                if let Some(next) = root.queued_navigation.take() {
                    root.request_navigation(next, window, cx);
                } else {
                    root.complete_search(window, cx);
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
            let files = &self.selected.as_ref().unwrap().files;
            if files
                .root(cx)
                .is_some_and(|root| root != binding.workspace_root())
            {
                files.set_active(false, window, cx);
                return Err(
                    "Workspace project root changed; reopen the workspace before browsing files"
                        .into(),
                );
            }
            return Ok(());
        }
        let mut resident = if let Some(resident) = self.residents.remove(&workspace) {
            if resident
                .features
                .files
                .root(cx)
                .is_some_and(|root| root != binding.workspace_root())
            {
                self.residents.insert(workspace, resident);
                return Err(
                    "Workspace project root changed; reopen the workspace before browsing files"
                        .into(),
                );
            }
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
                .map(|s| octarium_ui_shell::ShellPanelPreferences {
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
                drawer: octarium_ui_shell::DrawerPane::Files,
                presentations: None,
            }
        };
        self.suspend_selection(window, cx);
        if let Some(presentations) = resident.presentations.take() {
            resident
                .features
                .subagents
                .resume_presentations(presentations, cx);
        }
        let drawer = resident.features.subagents_drawer();
        let slots = octarium_ui_shell::ShellSlots {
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
            shell.set_workspace_context_visible(true, cx);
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
        resident
            .features
            .files
            .set_visible(self.shell.read(cx).files_visible(), window, cx);
        resident.features.files.set_active(true, window, cx);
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

    /// Keep live workspace resources resident while removing foreground command
    /// authority. Used by both workspace switching and the unbound draft page.
    fn suspend_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.discovery = None;
        if let Some(mut features) = self.selected.take() {
            features.files.set_active(false, window, cx);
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
        self.terminal_active = None;
        self.shell.update(cx, |shell, cx| {
            shell.set_subagents_drawer(None, cx);
            shell.set_subagents_launcher(None, cx);
            shell.set_center_tabs(None, cx);
        });
    }
}
pub(super) struct EmptyWorkspace<
    R: RootStartupResources,
    T: octarium_ui_terminal::runtime::TerminalRuntime,
> {
    root: gpui_kit::WeakEntity<AppView<R, T>>,
}
impl<R: RootStartupResources, T: octarium_ui_terminal::runtime::TerminalRuntime>
    EmptyWorkspace<R, T>
{
    pub(super) fn new(cx: &mut Context<AppView<R, T>>) -> gpui_kit::Entity<Self> {
        let root = cx.weak_entity();
        cx.new(|_| Self { root })
    }
}
impl<R: RootStartupResources, T: octarium_ui_terminal::runtime::TerminalRuntime> Render
    for EmptyWorkspace<R, T>
{
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::{ParentElement as _, Styled as _, component::button::ButtonVariants as _};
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
        let mut i18n = octarium_i18n::I18n::new(locale);
        let root = self.root.clone();
        octarium_ui_framework::center_placeholder_card(
            i18n.tr(
                octarium_i18n::message::MessageId::NavigatorEmptyProjects,
                &[],
            ),
            gpui_kit::div().w_full().child(
                octarium_component::controls::button("workspace-empty-add-project")
                    .primary()
                    .label(i18n.tr(octarium_i18n::message::MessageId::NavigatorAddProject, &[]))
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
