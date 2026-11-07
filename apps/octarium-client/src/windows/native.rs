//! Native composition over the one acquired resource bundle and retained AppView.
use std::{
    rc::Rc,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use gpui_kit::{App, AppContext as _, Context, Entity, IntoElement, Render, Window};
use octarium_ui_app::{client::*, ports::StartupPort};

use crate::app::startup::{NativeSelectedDescriptor, NativeStartupResources, RemoteStartup};

/// Completion or expiry of one component cannot shorten the other's budget.
fn retirement_delivery_ready(
    now: Instant,
    owner_pending: bool,
    owner_deadline: Instant,
    writers_done: bool,
    writer_deadline: Instant,
) -> bool {
    (!owner_pending || now >= owner_deadline) && (writers_done || now >= writer_deadline)
}

#[cfg(test)]
mod tests;

pub struct NativeStartup<S = RemoteStartup>(pub S);
impl<S: StartupPort<Resources = crate::app::startup::LocalStartupResources>> StartupPort
    for NativeStartup<S>
{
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
        workspace: &octarium_domain::workspace::WorkspaceId,
    ) -> Option<&RestoredWorkspace> {
        self.0.metadata.restored_workspace(workspace)
    }
}
impl octarium_ui_app::RootStartupResources for NativeStartupResources {
    type Binding = NativeSelectedDescriptor;
    fn log_diagnostic_snapshot(
        &self,
        logger: &octarium_logging::Logger,
        observation: &octarium_logging::DiagnosticObservation,
    ) {
        if !logger.diagnostic_is_current(observation) {
            return;
        }
        let context = observation.context();
        logger.emit(&crate::instrumentation::OWNER_SNAPSHOT, &context, |f| {
            f.boolean("owner_present", self.0.owner.is_some());
            f.boolean("dependencies_known", self.dependency_resolution_known());
            if let Some(scope) = &self.0.selected
                && let Some(reference) = logger.reference(
                    octarium_logging::IdentityKind::Workspace,
                    None,
                    &format!(
                        "{}:{}",
                        scope.workspace.backend.as_str(),
                        scope.workspace.workspace.as_str()
                    ),
                )
            {
                f.reference("selected_owner_ref", &reference);
            }
        });
        if !logger.diagnostic_is_current(observation) {
            return;
        }
        if let Some(writer) = &self.0.writer.activated {
            writer.log_diagnostic_snapshot(logger, &context);
        }
    }
    fn dependency_resolution_known(&self) -> bool {
        self.0.owner.as_ref().is_some_and(|owner| {
            owner
                .0
                .dependency_resolution_known(self.0.selected.as_ref().map(|scope| &scope.workspace))
        })
    }
    fn startup_owner_present(&self) -> bool {
        self.0.owner.is_some()
    }
    fn startup_degraded(&self) -> bool {
        self.0.backend_error.is_some()
            || self.0.workspace_error.is_some()
            || self.0.metadata.preferences().diagnostic.is_some()
    }
    fn request_id(&self) -> u64 {
        self.0.request_id
    }
    fn selected_binding(
        &self,
    ) -> Option<(&octarium_domain::workspace::WorkspaceId, &Self::Binding)> {
        self.1
            .as_ref()
            .map(|binding| (&binding.workspace().workspace, binding))
    }
    fn retire(self, executor: gpui_kit::BackgroundExecutor) {
        let _ = self.retire_window(executor, Instant::now() + Duration::from_secs(2));
    }
}
impl SelectedBinding<NativeStartupResources> for NativeSelectedDescriptor {
    type TerminalFactory = crate::workspaces::ScopedTerminalFactory;
    fn workspace_root(&self) -> &std::path::Path {
        self.workspace_root()
    }
    fn terminal_factory(
        &self,
        resources: &NativeStartupResources,
        terminal: &octarium_domain::workspace::WorkspaceTerminalId,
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
        let sessions = octarium_ui_sessions::SessionsHandle::from_backend(
            scope.handle.clone(),
            scope.workspace.clone(),
            None,
        )
        .map_err(|e| e.to_string())?;
        let files = octarium_ui_files::FilesSurface::new_inactive(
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
        let git: Arc<dyn octarium_ui_files::git::GitService> = match resources
            .0
            .owner
            .as_ref()
            .and_then(|owner| owner.0.remote_client())
        {
            Some(client) => Arc::new(crate::files::git::DaemonGit(
                client
                    .workspace_git(self.workspace())
                    .map_err(|e| e.to_string())?,
            )),
            #[cfg(feature = "legacy-test-support")]
            None => Arc::new(crate::files::git::LocalGit::new(
                self.workspace().clone(),
                self.workspace_root().to_path_buf(),
            )),
            #[cfg(not(feature = "legacy-test-support"))]
            None => return Err("daemon Git capability is unavailable".into()),
        };
        files.attach_git(self.workspace().clone(), git, window, cx);
        files.restore_drafts(&resources.draft_source(self.workspace())?, None, window, cx)?;
        let view = resources.workspaces();
        let rows = view
            .navigation
            .project_order
            .iter()
            .filter_map(|id| view.projects.iter().find(|p| &p.id == id))
            .map(|project| octarium_ui_workspace::navigation::ProjectRow {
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
                    .map(|w| octarium_ui_workspace::navigation::WorkspaceRow {
                        id: w.id.clone(),
                        name: w.name.clone(),
                    })
                    .collect(),
            })
            .collect();
        let navigator = cx.new(|_| {
            octarium_ui_workspace::navigation::Navigator::new(
                rows,
                view.navigation.active_workspace.clone(),
            )
        });
        let mut features = SelectedFeatures::new(
            sessions,
            files,
            navigator.into(),
            octarium_ui_framework::PanelRegistry::default(),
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
            let report = features.dock.restore(
                &saved.layout.dock,
                |layout| {
                    let mut snapshot = prior.clone();
                    snapshot.dock = octarium_ui_framework::dock_from_gpui(layout);
                    match &service {
                        #[cfg(feature = "legacy-test-support")]
                        crate::files::FileAccess::Local(service) => octarium_store::workspaces::dock::WorkspaceSnapshotAdapter::validate_for_restore(
                            &snapshot,
                            service,
                            |id| resources.0.writer.metadata.session_owner(id) == Some(&self.workspace().workspace),
                        ).map(|_| ()).map_err(|e| e.to_string()),
                        // This callback runs on the UI thread. File identities
                        // are resolved by each daemon-backed panel's background
                        // job, not by synchronous client filesystem inspection.
                        crate::files::FileAccess::Daemon { .. } => octarium_store::workspaces::dock::WorkspaceSnapshotAdapter::validate_structure(&snapshot)
                            .map(|_| ()).map_err(|e| e.to_string()),
                    }
                },
                window,
                cx,
            )?;
            if let Some(logger) = &resources.0.metadata.logger {
                logger.emit(
                    if report.rejected.is_empty() && report.admission_errors.is_empty() {
                        &crate::instrumentation::RESTORE_COMPLETED
                    } else {
                        &crate::instrumentation::RESTORE_PARTIAL
                    },
                    &crate::instrumentation::workspace_context(logger, self.workspace()),
                    |f| {
                        f.boolean("saved_present", true);
                        f.unsigned("rejected_count", report.rejected.len() as u64);
                        f.unsigned(
                            "admission_error_count",
                            report.admission_errors.len() as u64,
                        );
                    },
                );
            }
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
        p: octarium_domain::settings::fonts::FontPreferences,
    ) -> Result<u64, String> {
        self.0.writer.schedule_fonts(p)
    }
    fn schedule_syntax_theme(
        &mut self,
        p: octarium_domain::settings::syntax::SyntaxThemePatch,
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
    fn navigate(&mut self, operation: NavigationOperation) -> Result<NavigationOutcome, String> {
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
    ) -> Result<(), octarium_ui_app::client::NavigationRemovalFailure> {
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
    fn hold_close_admission_classified(&mut self, deadline: Instant) -> Result<(), CloseFailure> {
        if self.2.is_some() {
            return Err(CloseFailure::new(
                ClosePhase::Admission,
                CloseFailureReason::Busy,
                "workspace shutdown admission is already held".into(),
            ));
        }
        if let Some(owner) = &mut self.0.owner {
            self.2 = Some(owner.0.hold_shutdown_admission(deadline).map_err(|error| {
                let reason = CloseFailureReason::from_backend_code(error.code);
                CloseFailure::new(ClosePhase::Admission, reason, error.to_string())
            })?);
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
        let original = self.retire_window_classified(executor.clone(), deadline);
        let (send, receive) = mpsc::channel();
        let worker = executor.clone();
        executor
            .spawn(async move {
                loop {
                    match original.try_recv() {
                        Ok(result) => {
                            let _ = send.send(result.map_err(CloseFailure::into_detail));
                            break;
                        }
                        Err(mpsc::TryRecvError::Disconnected) => {
                            let _ = send.send(Err("native cleanup disconnected".into()));
                            break;
                        }
                        Err(mpsc::TryRecvError::Empty) => {
                            worker.timer(Duration::from_millis(2)).await
                        }
                    }
                }
            })
            .detach();
        receive
    }
    fn retire_window_classified(
        self,
        executor: gpui_kit::BackgroundExecutor,
        deadline: Instant,
    ) -> mpsc::Receiver<Result<(), CloseFailure>> {
        let (send, receive) = mpsc::channel();
        let crate::app::startup::LocalStartupResources { owner, writer, .. } = self.0;
        let flush = writer.retire_close_writers(executor.clone(), deadline);
        let worker = executor.clone();
        executor
            .spawn(async move {
                let mut owner = owner;
                // Backend retirement has its own once-captured budget. Writer
                // time spent preparing/releasing must not consume it.
                let backend_deadline = Instant::now() + Duration::from_secs(2);
                let mut errors = Vec::new();
                let mut failure = None;
                let reason = |error: &octarium_api::BackendError| {
                    CloseFailureReason::from_backend_code(error.code)
                };
                if let Some(owner) = &mut owner
                    && let Err(error) = owner.0.begin_shutdown_until(backend_deadline)
                {
                    failure.get_or_insert((ClosePhase::Owner, reason(&error)));
                    errors.push(error.to_string());
                }
                let mut flush_result = None;
                let mut delivery = Some(send);
                loop {
                    if flush_result.is_none() {
                        match flush.try_recv() {
                            Ok(outcome) => {
                                if let octarium_ui_app::persistence::CloseFlushOutcome::Failed {
                                    reason,
                                    failure_reason,
                                } = &outcome
                                {
                                    failure.get_or_insert((ClosePhase::Writers, *failure_reason));
                                    errors.push(reason.clone());
                                }
                                flush_result = Some(outcome);
                            }
                            Err(mpsc::TryRecvError::Disconnected) => {
                                failure.get_or_insert((
                                    ClosePhase::Writers,
                                    CloseFailureReason::Disconnected,
                                ));
                                errors.push("writer finalization disconnected".into());
                                flush_result =
                                    Some(octarium_ui_app::persistence::CloseFlushOutcome::Failed {
                                        reason: "writer finalization disconnected".into(),
                                        failure_reason: CloseFailureReason::Disconnected,
                                    });
                            }
                            Err(mpsc::TryRecvError::Empty) => {}
                        }
                    }
                    let mut pending = false;
                    if let Some(owner) = &mut owner {
                        match owner.0.poll_shutdown() {
                            Ok(crate::OwnerShutdownPoll::Failed(error)) | Err(error) => {
                                failure.get_or_insert((ClosePhase::Owner, reason(&error)));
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
                        // Each pending component keeps its original independent
                        // budget. Writer expiry cannot truncate owner shutdown.
                        if retirement_delivery_ready(
                            Instant::now(),
                            pending,
                            backend_deadline,
                            flush_result.is_some(),
                            deadline,
                        ) {
                            if pending || flush_result.is_none() {
                                failure.get_or_insert((
                                    ClosePhase::Retirement,
                                    CloseFailureReason::DeadlineExceeded,
                                ));
                                errors.push("native close deadline exceeded".into());
                            }
                            let result = if errors.is_empty() {
                                Ok(())
                            } else {
                                let (phase, reason) = failure.unwrap_or((
                                    ClosePhase::Retirement,
                                    CloseFailureReason::Unknown,
                                ));
                                Err(CloseFailure::new(phase, reason, errors.join("; ")))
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
                    worker.timer(Duration::from_millis(2)).await;
                }
            })
            .detach();
        receive
    }
}

struct StartupPane;
impl Render for StartupPane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        octarium_ui_shell::ShellView::placeholder("Octarium".into(), "Loading workspace…".into())
    }
}
pub fn open(
    cx: &mut App,
) -> gpui_kit::Result<(
    octarium_ui_app::launch::WindowHost,
    Entity<
        octarium_ui_app::AppView<NativeStartupResources, crate::workspaces::LocalTerminalRuntime>,
    >,
)> {
    open_with_logger(cx, None)
}
pub fn open_with_logger(
    cx: &mut App,
    logger: Option<octarium_logging::Logger>,
) -> gpui_kit::Result<(
    octarium_ui_app::launch::WindowHost,
    Entity<
        octarium_ui_app::AppView<NativeStartupResources, crate::workspaces::LocalTerminalRuntime>,
    >,
)> {
    open_with_logging_lifetime(cx, logger, None)
}
/// The executable creates one root window and injects its final logger retirement.
pub fn open_with_logging_lifetime(
    cx: &mut App,
    logger: Option<octarium_logging::Logger>,
    shutdown_logging: Option<Box<dyn FnOnce() -> octarium_ui_app::LoggingShutdownStatus + Send>>,
) -> gpui_kit::Result<(
    octarium_ui_app::launch::WindowHost,
    Entity<
        octarium_ui_app::AppView<NativeStartupResources, crate::workspaces::LocalTerminalRuntime>,
    >,
)> {
    type NativeApp =
        octarium_ui_app::AppView<NativeStartupResources, crate::workspaces::LocalTerminalRuntime>;
    let original = Rc::new(std::cell::RefCell::new(
        None::<(
            octarium_ui_app::launch::WindowHost,
            gpui_kit::WeakEntity<NativeApp>,
        )>,
    ));
    let sink = original.clone();
    let settings_owner = original.clone();
    let opened = octarium_ui_app::launch::open_app(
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
                octarium_ui_settings::SettingsView::new(move |change, window, cx| {
                    if let Some((_, app)) = settings_owner.borrow().as_ref() {
                        let _ = app.update(cx, |app, cx| {
                            app.apply_native_preferences(change, window, cx)
                        });
                    }
                })
            });
            let pane = cx.new(|_| StartupPane);
            let shell = cx.new(|cx| {
                octarium_ui_shell::ShellView::new(
                    octarium_ui_shell::ShellSlots {
                        navigator: pane.clone().into(),
                        center: pane.into(),
                        workspace: None,
                    },
                    octarium_ui_shell::ShellLabels {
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
            app.update(cx, |app, cx| {
                app.set_logger(logger.clone());
                app.set_logging_shutdown(shutdown_logging);
                app.enable_native(window, cx);
            });
            let startup = NativeStartup(crate::app::startup::RemoteStartup::from_environment(
                logger.clone(),
            ));
            app.update(cx, |app, cx| app.begin_startup(1, startup, window, cx));
            app
        },
    )?;
    *original.borrow_mut() = Some((opened.0.clone(), opened.1.downgrade()));
    Ok(opened)
}

pub(super) fn system_locale() -> octarium_domain::settings::locale::SupportedLocale {
    crate::locale::resolve_with_source(
        octarium_domain::settings::locale::LocalePreference::System,
        &crate::os_locale::SystemLocales,
    )
}
