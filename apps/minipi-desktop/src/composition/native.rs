//! Native composition over the one acquired resource bundle and retained AppView.
use std::{
    rc::Rc,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use gpui_kit::{App, AppContext as _, Context, Entity, IntoElement, Render, Window};
use minipi_ui_app::{client::*, ports::StartupPort};

use crate::startup::{LocalStartup, NativeSelectedDescriptor, NativeStartupResources};

pub struct NativeStartup(pub LocalStartup);
impl StartupPort for NativeStartup {
    type Resources = NativeStartupResources;
    fn resolve(self, request_id: u64) -> Self::Resources {
        NativeStartupResources::new(self.0.resolve(request_id))
    }
}
impl StartupView for NativeStartupResources {
    fn syntax_resource_directory(&self) -> Option<std::path::PathBuf> {
        self.0.metadata.syntax_resource_directory()
    }
    fn preferences(&self) -> &StartupPreferences {
        self.0.metadata.preferences()
    }
    fn workspaces(&self) -> &StartupWorkspaces {
        self.0.metadata.workspaces()
    }
    fn restored_workspace(
        &self,
        workspace: &minipi_domain::workspace::WorkspaceId,
    ) -> Option<&RestoredWorkspace> {
        self.0.metadata.restored_workspace(workspace)
    }
}
impl minipi_ui_app::RootStartupResources for NativeStartupResources {
    type Binding = NativeSelectedDescriptor;
    fn request_id(&self) -> u64 {
        self.0.request_id
    }
    fn selected_binding(&self) -> Option<(&minipi_domain::workspace::WorkspaceId, &Self::Binding)> {
        self.1
            .as_ref()
            .map(|binding| (&binding.workspace().workspace, binding))
    }
    fn retire(self, executor: gpui_kit::BackgroundExecutor) {
        let _ = self.retire_window(
            executor,
            Instant::now() + minipi_backend::app::BACKEND_SHUTDOWN_TIMEOUT,
        );
    }
}
impl SelectedBinding<NativeStartupResources> for NativeSelectedDescriptor {
    type TerminalFactory = crate::ScopedTerminalFactory;
    fn workspace_root(&self) -> &std::path::Path {
        self.workspace_root()
    }
    fn terminal_factory(
        &self,
        resources: &NativeStartupResources,
        terminal: &minipi_domain::workspace::WorkspaceTerminalId,
    ) -> Result<Self::TerminalFactory, String> {
        self.terminal_factory(resources, terminal)
    }
    fn construct_selected(
        &self,
        resources: &NativeStartupResources,
        restored: Option<&RestoredWorkspace>,
        callbacks: MaterialCallbacks,
        _catalog: CatalogSink,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<SelectedFeatures, String> {
        self.validate(resources)?;
        let scope = resources
            .0
            .selected
            .as_ref()
            .ok_or("selected acquisition unavailable")?;
        let sessions = minipi_ui_sessions::SessionsHandle::from_backend(
            scope.handle.clone(),
            scope.workspace.clone(),
            None,
        )
        .map_err(|e| e.to_string())?;
        let files = minipi_ui_files::FilesSurface::new(
            self.directory_service(resources)?,
            Arc::new(self.file_factory(resources)?),
            self.workspace_root().display().to_string(),
            restored
                .map(|saved| saved.layout.expanded_paths.clone())
                .unwrap_or_default(),
            window,
            cx,
        )
        .map_err(|e| e.to_string())?;
        files.restore_drafts(&resources.draft_source(self.workspace())?, None, window, cx)?;
        let view = resources.workspaces();
        let rows = view
            .navigation
            .project_order
            .iter()
            .filter_map(|id| view.projects.iter().find(|p| &p.id == id))
            .map(|project| minipi_ui_workspace::navigation::ProjectRow {
                id: project.id.clone(),
                display_name: project.display_name.clone(),
                workspaces: view
                    .navigation
                    .workspace_order
                    .iter()
                    .filter_map(|id| {
                        view.workspaces
                            .iter()
                            .find(|w| &w.id == id && w.project_id == project.id)
                    })
                    .map(|w| minipi_ui_workspace::navigation::WorkspaceRow {
                        id: w.id.clone(),
                        name: w.name.clone(),
                    })
                    .collect(),
            })
            .collect();
        let navigator = cx.new(|_| {
            minipi_ui_workspace::navigation::Navigator::new(
                rows,
                view.navigation.active_workspace.clone(),
            )
        });
        let mut features = SelectedFeatures::new(
            sessions,
            files,
            navigator.into(),
            minipi_ui_framework::PanelRegistry::default(),
            callbacks,
            window,
            cx,
        )?;
        if let Some(saved) = restored {
            let service = self.file_factory(resources)?.service;
            let prior = resources
                .0
                .writer
                .metadata
                .snapshots
                .get(&self.workspace().workspace)
                .ok_or("workspace snapshot unavailable")?;
            let report = features.dock.restore(&saved.layout.dock, |layout| {
                let mut snapshot = prior.clone();
                snapshot.dock = minipi_ui_framework::dock_from_gpui(layout);
                minipi_backend::workspaces::dock::WorkspaceSnapshotAdapter::validate_for_restore(&snapshot, &service, |id| resources.0.writer.metadata.session_owner(id) == Some(&self.workspace().workspace))
                    .map(|_| ()).map_err(|e| e.to_string())
            }, window, cx)?;
            features.retain_restore_report(report);
        }
        Ok(features)
    }
}
impl ClientPreferencesWriter for NativeStartupResources {
    fn schedule_preferences(&mut self, p: Preferences) -> Result<u64, String> {
        self.0.writer.schedule_preferences(p)
    }
    fn schedule_fonts(
        &mut self,
        p: minipi_domain::settings::fonts::FontPreferences,
    ) -> Result<u64, String> {
        self.0.writer.schedule_fonts(p)
    }
    fn schedule_syntax_theme(
        &mut self,
        p: minipi_domain::settings::syntax::SyntaxThemePatch,
    ) -> Result<u64, String> {
        self.0.writer.schedule_syntax_theme(p)
    }
    fn schedule_navigation(&mut self, p: Navigation) -> Result<u64, String> {
        let revision = self.0.writer.schedule_navigation(p)?;
        self.refresh_navigation_view();
        Ok(revision)
    }
}
impl ClientWriteEvents for NativeStartupResources {
    fn drain_client_events(&mut self) -> Vec<ClientWriteEvent> {
        self.0.writer.drain_client_events()
    }
}
impl WorkspaceCaptureWriter for NativeStartupResources {
    fn schedule_workspace_capture(&mut self, capture: WorkspaceCapture) -> Result<u64, String> {
        self.0.writer.schedule_workspace_capture(capture)
    }
}
impl NativeWindowResources for NativeStartupResources {
    fn navigate(&mut self, operation: NavigationOperation) -> Result<(), String> {
        self.navigate_retained(operation)
    }
    fn capture_navigation_removal(&self, request: &mut NavigationRemoval) -> Result<(), String> {
        request.authority = Some(
            self.0
                .owner
                .as_ref()
                .ok_or("backend owner unavailable")?
                .0
                .registry()
                .capture_current_authority()
                .map_err(|e| e.to_string())?,
        );
        Ok(())
    }
    fn remove_navigation(
        &mut self,
        request: &NavigationRemoval,
        deadline: Instant,
    ) -> Result<(), minipi_ui_app::client::NavigationRemovalFailure> {
        self.remove_navigation_captured(request, deadline)
    }
    fn hold_close_admission(&mut self, deadline: Instant) -> Result<(), String> {
        if self.2.is_some() {
            return Err("workspace shutdown admission is already held".into());
        }
        if let Some(owner) = &mut self.0.owner {
            self.2 = Some(
                owner
                    .0
                    .hold_shutdown_admission(deadline)
                    .map_err(|e| e.to_string())?,
            );
        }
        Ok(())
    }
    fn cancel_close_admission(&mut self) {
        if let (Some(token), Some(owner)) = (self.2.take(), &mut self.0.owner) {
            owner.0.cancel_shutdown_admission(&token);
        }
    }
    fn retire_window(
        self,
        executor: gpui_kit::BackgroundExecutor,
        deadline: Instant,
    ) -> mpsc::Receiver<Result<(), String>> {
        let (send, receive) = mpsc::channel();
        let crate::startup::LocalStartupResources { owner, writer, .. } = self.0;
        let flush = writer.retire_close_writers(executor.clone(), deadline);
        executor
            .spawn(async move {
                let mut owner = owner;
                let mut errors = Vec::new();
                if let Some(owner) = &mut owner
                    && let Err(error) = owner.0.begin_shutdown_until(deadline)
                {
                    errors.push(error.to_string());
                }
                let mut flush_result = None;
                let mut delivery = Some(send);
                loop {
                    if flush_result.is_none() {
                        match flush.try_recv() {
                            Ok(outcome) => {
                                if let minipi_ui_app::persistence::CloseFlushOutcome::Failed {
                                    reason,
                                } = &outcome
                                {
                                    errors.push(reason.clone());
                                }
                                flush_result = Some(outcome);
                            }
                            Err(mpsc::TryRecvError::Disconnected) => {
                                errors.push("writer finalization disconnected".into());
                                flush_result =
                                    Some(minipi_ui_app::persistence::CloseFlushOutcome::Failed {
                                        reason: "writer finalization disconnected".into(),
                                    });
                            }
                            Err(mpsc::TryRecvError::Empty) => {}
                        }
                    }
                    let mut pending = false;
                    if let Some(owner) = &mut owner {
                        match owner.0.poll_shutdown() {
                            Ok(minipi_backend::app::OwnerShutdownPoll::Failed(error))
                            | Err(error) => {
                                let error = error.to_string();
                                if !errors.contains(&error) {
                                    errors.push(error);
                                }
                            }
                            _ => {}
                        }
                        pending = owner.0.shutdown_workers_pending();
                    }
                    if let Some(send) = delivery.take() {
                        if (!pending && flush_result.is_some()) || Instant::now() >= deadline {
                            if pending || flush_result.is_none() {
                                errors.push("native close deadline exceeded".into());
                            }
                            let result = if errors.is_empty() {
                                Ok(())
                            } else {
                                Err(errors.join("; "))
                            };
                            let _ = send.send(result);
                        } else {
                            delivery = Some(send);
                        }
                    }
                    // An error/timeout does not surrender physical cleanup ownership.
                    if !pending && flush_result.is_some() && delivery.is_none() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
            })
            .detach();
        receive
    }
}

struct StartupPane;
impl Render for StartupPane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        minipi_ui_shell::ShellView::placeholder("MiniPi".into(), "Loading workspace…".into())
    }
}
pub fn open(
    cx: &mut App,
) -> gpui_kit::Result<(
    minipi_ui_app::launch::WindowHost,
    Entity<minipi_ui_app::AppView<NativeStartupResources, crate::LocalTerminalRuntime>>,
)> {
    type NativeApp = minipi_ui_app::AppView<NativeStartupResources, crate::LocalTerminalRuntime>;
    let original = Rc::new(std::cell::RefCell::new(
        None::<(
            minipi_ui_app::launch::WindowHost,
            gpui_kit::WeakEntity<NativeApp>,
        )>,
    ));
    let sink = original.clone();
    let settings_owner = original.clone();
    let opened = minipi_ui_app::launch::open_app(
        cx,
        Rc::new(move |request, window, cx| {
            if let Some((host, app)) = sink.borrow().as_ref() {
                let _ = app.update(cx, |app, cx| {
                    app.request_native_close(host.clone(), request, window, cx)
                });
            }
        }),
        move |_, window, cx| {
            let settings = cx.new(|_| {
                minipi_ui_settings::SettingsView::new(move |change, window, cx| {
                    if let Some((_, app)) = settings_owner.borrow().as_ref() {
                        let _ = app.update(cx, |app, cx| {
                            app.apply_native_preferences(change, window, cx)
                        });
                    }
                })
            });
            let pane = cx.new(|_| StartupPane);
            let shell = cx.new(|cx| {
                minipi_ui_shell::ShellView::new(
                    minipi_ui_shell::ShellSlots {
                        navigator: pane.clone().into(),
                        center: pane.into(),
                        workspace: None,
                    },
                    minipi_ui_shell::ShellLabels {
                        sessions: "Sessions".into(),
                        files: "Files".into(),
                        settings: "Settings".into(),
                        dismiss: "Dismiss".into(),
                        new_session: "New session".into(),
                        subagents: "Subagents".into(),
                    },
                    cx,
                )
            });
            let app = cx.new(|cx| NativeApp::new(shell, settings, system_locale, window, cx));
            app.update(cx, |app, cx| app.enable_native(window, cx));
            let startup = NativeStartup(LocalStartup(
                minipi_backend::app::AppServices::from_environment(),
            ));
            app.update(cx, |app, cx| app.begin_startup(1, startup, window, cx));
            app
        },
    )?;
    *original.borrow_mut() = Some((opened.0.clone(), opened.1.downgrade()));
    Ok(opened)
}

pub(super) fn system_locale() -> minipi_domain::settings::locale::SupportedLocale {
    minipi_backend::settings::locale::resolve_with_source(
        minipi_domain::settings::locale::LocalePreference::System,
        &minipi_backend::settings::os_locale::SystemLocales,
    )
}
