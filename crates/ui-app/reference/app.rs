//! Application root retaining the feature entities mounted in its window.
use gpui_kit::{Context, Entity, IntoElement, Render, Subscription, Window};
use octarium_ui_settings::SettingsView;
use octarium_ui_shell::{ShellAction, ShellView};

use crate::client::SelectedBinding as _;

mod host_close;
pub(crate) mod host_files;
mod native;
mod navigation;
mod removal;
mod session_capture;
// App-owned search command surface.
mod search;
mod syntax;
mod terminals;
// Guided new-workspace draft; it registers nothing until the first prompt.
mod creation;

/// Register application shortcuts before native menus/windows are created.
/// Embedded hosts are also supported through `AppView::new`.
pub fn init(cx: &mut gpui_kit::App) {
    octarium_component::shortcuts::init(cx);
}

/// Window-aware dispatch retained independently of any selected workspace.
type WindowNavigationRequest<V> =
    fn(&mut V, octarium_ui_workspace::navigation::NavigationIntent, &mut Window, &mut Context<V>);

type SessionScopeCapture<V> = fn(&mut V, &std::rc::Rc<()>, &mut Context<V>) -> bool;

type NativeCreateAt<V> = fn(
    &mut V,
    gpui_kit::component::dock::NodeId,
    Option<String>,
    (octarium_domain::SessionId, gpui_kit::EntityId),
    octarium_ui_sessions::NewSessionCompletion,
    &mut Window,
    &mut Context<V>,
) -> Result<(), String>;

enum SessionCreationIntent {
    Ordinary(Option<octarium_api::commands::SessionInitialState>),
    Agent(String),
}

enum SessionCreationOrigin {
    Workspace,
    Source(octarium_domain::SessionId, gpui_kit::EntityId),
    Page(std::rc::Rc<()>),
}

type SessionCreationCompletion<V> = Box<
    dyn FnOnce(&mut V, Result<octarium_domain::SessionId, String>, &mut Window, &mut Context<V>),
>;

#[derive(PartialEq)]
struct DiagnosticCapture {
    generation: u64,
    readiness: u8,
    navigation_serial: u64,
    selected_owner: Option<(octarium_api::WorkspaceKey, octarium_api::ServiceId)>,
}

#[cfg(test)]
type DiagnosticBoundary =
    dyn FnMut(&'static str, &octarium_logging::Logger, &octarium_logging::DiagnosticObservation);

pub struct AppView<R: Send + 'static = (), T: octarium_ui_terminal::runtime::TerminalRuntime = octarium_ui_terminal::runtime::NoTerminalRuntime> {
    evidence: crate::instrumentation::Evidence,
    logging_health_notified: bool,
    diagnostic_capture: Option<DiagnosticCapture>,
    #[cfg(test)]
    diagnostic_boundary: Option<Box<DiagnosticBoundary>>,
    #[cfg(test)]
    diagnostic_attempts: std::cell::RefCell<Vec<(&'static str,octarium_logging::LogContext)>>,
    #[cfg(test)]
    feature_receipts: std::cell::RefCell<Vec<(octarium_logging::LogContext,octarium_logging::EmitOutcome)>>,
    startup_phase: &'static str,
    dependencies_known: bool,
    diagnostic_tick: Option<fn(&mut Self, &gpui_kit::App)>,
    shutdown_logging: Option<crate::logging_shutdown::ShutdownCallback>,
    logging_shutdown_status: Option<crate::LoggingShutdownStatus>,
    shell: Entity<ShellView>,
    settings: Entity<SettingsView>,
    system_locale: std::rc::Rc<dyn Fn() -> octarium_domain::settings::locale::SupportedLocale>,
    _subscriptions: Vec<Subscription>,
    startup: Option<crate::startup::StartupPublication<StartupOwner<R, T>>>,
    switching: bool,
    navigation_owner: std::rc::Rc<()>,
    navigation_serial: u64,
    navigation_subscription: Option<Subscription>,
    queued_navigation: Option<octarium_ui_workspace::navigation::NavigationIntent>,
    residents: std::collections::HashMap<octarium_domain::workspace::WorkspaceId, navigation::Resident>,
    selected: Option<crate::client::SelectedFeatures>,
    selected_scope: Option<std::rc::Rc<()>>,
    closing: bool,
    terminals: octarium_ui_terminal::lifecycle::TerminalRegistry<T>,
    terminal_active: Option<octarium_domain::workspace::WorkspaceId>,
    terminal_closes: Vec<terminals::TerminalClose<T>>,
    catalog: octarium_domain::SessionCatalog,
    unowned_sessions: Vec<octarium_domain::SessionSummary>,
    pending_catalog: Vec<(std::rc::Rc<()>, crate::client::DiscoveredCatalog)>,
    discovery: Option<DiscoveryOwner<R>>,
    dock_close_removed: bool,
    persist_dock_close: Option<fn(&mut Self, &mut Context<Self>)>,
    persist_session_scope: Option<SessionScopeCapture<Self>>,
    session_capture_observers: std::collections::HashMap<gpui_kit::EntityId, (octarium_ui_sessions::WeakSessionObservation, Subscription)>,
    restore_selected_terminals: Option<fn(&mut Self, &mut Window, &mut Context<Self>)>,
    /// Owner-side create for the band's action. Set once the selected features
    /// exist, because the request needs the binding's own callbacks.
    create_selected: Option<fn(&mut Self, &mut Window, &mut Context<Self>)>,
    pub(super) native_create_at: Option<NativeCreateAt<Self>>,
    pending_eligible: Vec<(std::rc::Rc<()>, Vec<crate::client::SessionCapture>)>,
    native_close: Option<native::Closing>,
    native_tick: Option<fn(&mut Self, &mut Window, &mut Context<Self>)>,
    removal: Option<removal::Removal<R, T>>,
    navigation_request: Option<WindowNavigationRequest<Self>>,
    navigator: Option<Entity<octarium_ui_workspace::navigation::Navigator>>,
    native_preferences: Vec<octarium_ui_settings::PreferenceChange>,
    native_presented: Option<octarium_ui_settings::SettingsPreferences>,
    syntax_resources: Option<Entity<octarium_ui_syntax::SyntaxResources>>,
    workspace_search: Option<(Entity<search::WorkspaceSearch>, Subscription)>,
    pending_search: Option<(octarium_domain::workspace::WorkspaceId, octarium_ui_framework::PanelKey)>,
    /// Add-workspace page; present only while no row has been registered.
    pending_creation: Option<creation::PendingCreation>,
}

impl<R: Send + 'static, T: octarium_ui_terminal::runtime::TerminalRuntime> AppView<R, T> {
    /// Only the executable's final root owner supplies this worker-only callback.
    pub fn set_logging_shutdown(
        &mut self,
        shutdown: Option<Box<dyn FnOnce() -> crate::LoggingShutdownStatus + Send>>,
    ) {
        self.shutdown_logging = shutdown;
    }
    pub fn logging_shutdown_status(&self) -> Option<crate::LoggingShutdownStatus> {
        self.logging_shutdown_status
    }
    pub fn set_logger(&mut self, logger: Option<octarium_logging::Logger>) {
        self.evidence.logger = logger;
    }
    /// Existing composition/control seam: temporary options never become preferences.
    pub fn start_logging_diagnostic(
        &mut self,
        options: octarium_logging::DiagnosticOptions,
    ) -> Result<(), octarium_logging::DiagnosticError> {
        let logger = self
            .evidence
            .logger
            .as_ref()
            .ok_or(octarium_logging::DiagnosticError::Closed)?;
        logger.start_diagnostic(options)?;
        Ok(())
    }
    /// Capture already-retained feature counters without queries, I/O or starting a runtime.
    pub fn start_logging_diagnostic_with_snapshot(
        &mut self,
        options: octarium_logging::DiagnosticOptions,
        cx: &gpui_kit::App,
    ) -> Result<(), octarium_logging::DiagnosticError>
    where
        R: RootStartupResources,
    {
        self.start_logging_diagnostic(options)?;
        self.poll_diagnostic_capture(cx);
        Ok(())
    }
    fn poll_diagnostic_capture(&mut self, cx: &gpui_kit::App)
    where
        R: RootStartupResources,
    {
        let Some(logger) = self.evidence.logger.clone() else {
            return;
        };
        let observation = logger.diagnostic_observation();
        if observation.active().is_none() {
            return;
        }
        let readiness = if self
            .startup
            .as_ref()
            .and_then(|p| p.resources())
            .and_then(|o| o.resources.as_ref())
            .is_some()
        {
            2
        } else if self.startup.is_some() {
            1
        } else {
            0
        };
        // Selection publications own a serial even when readiness stays Ready.
        let capture = DiagnosticCapture {
            generation: observation.generation(),
            readiness,
            navigation_serial: self.navigation_serial,
            selected_owner: self.selected.as_ref().and_then(|features| {
                features
                    .sessions
                    .read()
                    .typed_client_scope()
                    .map(|(workspace, service)| (workspace.clone(), service.clone()))
            }),
        };
        if self.diagnostic_capture.as_ref() == Some(&capture) {
            return;
        }
        self.diagnostic_capture = Some(capture);
        #[cfg(test)]
        if let Some(hook) = &mut self.diagnostic_boundary {
            hook("acquired", &logger, &observation);
        }
        self.log_diagnostic_snapshot(&logger, &observation);
        self.log_feature_snapshot(cx, &logger, &observation);
    }
    fn log_feature_snapshot(
        &mut self,
        cx: &gpui_kit::App,
        logger: &octarium_logging::Logger,
        observation: &octarium_logging::DiagnosticObservation,
    ) where
        R: RootStartupResources,
    {
        let Some(status) = observation.active() else {
            return;
        };
        let context = observation.context();
        if status.scopes().iter().any(|scope| {
            matches!(
                scope,
                octarium_logging::DiagnosticScope::Workspace
                    | octarium_logging::DiagnosticScope::Startup
            )
        }) && logger.diagnostic_is_current(observation)
            && let Some(resources) = self
                .startup
                .as_ref()
                .and_then(|p| p.resources())
                .and_then(|o| o.resources.as_ref())
        {
            resources.log_diagnostic_snapshot(logger, observation);
        }
        #[cfg(test)]
        if let Some(hook) = &mut self.diagnostic_boundary {
            hook("owner_returned", logger, observation);
        }
        if !logger.diagnostic_is_current(observation) {
            return;
        }
        if status
            .scopes()
            .contains(&octarium_logging::DiagnosticScope::FilesAndTerminal)
        {
            let file_count = self
                .selected
                .iter()
                .chain(self.residents.values().map(|r| &r.features))
                .map(|f| f.files.opened(cx).len())
                .sum::<usize>();
            let files_known = self
                .startup
                .as_ref()
                .and_then(|p| p.resources())
                .and_then(|o| o.resources.as_ref())
                .is_some()
                && !self.switching;
            let admitted_io = files_known
                .then(|| {
                    self.selected
                        .iter()
                        .chain(self.residents.values().map(|r| &r.features))
                        .map(|features| features.files.admitted_io_count(cx))
                        .sum::<Option<u64>>()
                })
                .flatten();
            let terminals = self.terminals.settlements(cx);
            #[cfg(test)]
            if let Some(hook) = &mut self.diagnostic_boundary {
                hook("features_read", logger, observation);
            }
            if !logger.diagnostic_is_current(observation) {
                return;
            }
            #[cfg(test)]
            self.diagnostic_attempts
                .borrow_mut()
                .push(("diagnostic.features.snapshot", context.clone()));
            let outcome = logger.emit(&crate::instrumentation::SNAPSHOT_FEATURES, &context, |f| {
                f.boolean("files_known", files_known);
                f.boolean("terminals_known", true);
                if files_known {
                    f.unsigned("file_count", file_count as u64);
                }
                f.unsigned("terminal_count", terminals.len() as u64);
                f.boolean("admitted_io_known", admitted_io.is_some());
                if let Some(count) = admitted_io {
                    f.unsigned("admitted_io_count", count);
                }
                f.unsigned(
                    "terminal_running_count",
                    terminals
                        .iter()
                        .filter(|terminal| terminal.is_running())
                        .count() as u64,
                );
                f.unsigned(
                    "terminal_closing_count",
                    terminals
                        .iter()
                        .filter(|terminal| terminal.is_closing())
                        .count() as u64,
                );
                f.unsigned(
                    "terminal_cleanup_pending_count",
                    terminals
                        .iter()
                        .filter(|terminal| terminal.is_closing() && !terminal.cleanup_finished())
                        .count() as u64,
                );
            });
            #[cfg(test)]
            {
                let mut receipts = self.feature_receipts.borrow_mut();
                assert!(receipts.len() < 16, "feature receipt overflow");
                receipts.push((context.clone(), outcome));
            }
            #[cfg(not(test))]
            let _ = outcome;
        }
        if status
            .scopes()
            .contains(&octarium_logging::DiagnosticScope::Sessions)
        {
            for features in self
                .selected
                .iter()
                .chain(self.residents.values().map(|r| &r.features))
            {
                let read = features.sessions.read();
                for id in read.open_ids() {
                    if !logger.diagnostic_is_current(observation) {
                        break;
                    }
                    read.observe_resource(&id, cx, |resource| {
                        let mut session_context = context.clone();
                        let service_ref = read.typed_client_scope().and_then(|(_, service)| {
                            logger.reference(
                                octarium_logging::IdentityKind::Service,
                                None,
                                &format!(
                                    "{}:{}:{}",
                                    service.backend.as_str().len(),
                                    service.backend.as_str(),
                                    service.epoch
                                ),
                            )
                        });
                        if let Some(service) = &service_ref {
                            session_context = session_context.with_reference(
                                octarium_logging::IdentityKind::Service,
                                service.clone(),
                            );
                        }
                        let workspace = read.typed_client_scope().and_then(|(workspace, _)| {
                            logger.reference(
                                octarium_logging::IdentityKind::Workspace,
                                service_ref.as_ref(),
                                workspace.workspace.as_str(),
                            )
                        });
                        if let Some(reference) = logger.reference(
                            octarium_logging::IdentityKind::Session,
                            workspace.as_ref(),
                            &id.0,
                        ) {
                            session_context = session_context
                                .with_reference(octarium_logging::IdentityKind::Session, reference);
                        }
                        if let Some(workspace) = workspace {
                            session_context = session_context.with_reference(
                                octarium_logging::IdentityKind::Workspace,
                                workspace,
                            );
                        }
                        if let Some(generation) = resource.runtime_generation() {
                            session_context = session_context.with_generation(generation);
                        }
                        if !logger.diagnostic_is_current(observation) {
                            return;
                        }
                        #[cfg(test)]
                        self.diagnostic_attempts
                            .borrow_mut()
                            .push(("diagnostic.session.snapshot", session_context.clone()));
                        logger.emit(
                            &crate::instrumentation::SNAPSHOT_SESSION,
                            &session_context,
                            |f| {
                                f.label(
                                    "state",
                                    crate::instrumentation::state_label(
                                        &resource.summary().runtime_state,
                                    ),
                                );
                                f.boolean(
                                    "generation_known",
                                    resource.runtime_generation().is_some(),
                                );
                                f.boolean("backend_pending_known", false);
                            },
                        );
                    });
                }
            }
        }
    }
    fn log_startup_discarded(
        &self,
        context: &octarium_logging::LogContext,
        started: std::time::Instant,
        reason: &'static str,
    ) {
        if let Some(logger) = &self.evidence.logger {
            logger.emit(&crate::instrumentation::STARTUP_DISCARDED, context, |f| {
                f.label("reason", reason);
                f.label("phase", "publication");
                f.label("effect", "none");
                f.unsigned(
                    "duration_ms",
                    started.elapsed().as_millis().min(u64::MAX as u128) as u64,
                );
            });
        }
    }
    pub fn logging_handle(&self) -> Option<octarium_logging::Logger> {
        self.evidence.logger.clone()
    }
    fn poll_logging_health(&mut self, cx: &mut Context<Self>) {
        if self.logging_health_notified {
            return;
        }
        let Some(logger) = &self.evidence.logger else {
            return;
        };
        let health = logger.health();
        if health.is_file_start_failed()
            || (health.text().status() == octarium_logging::SinkStatus::Failed
                && health.json().status() == octarium_logging::SinkStatus::Failed)
        {
            self.logging_health_notified = true;
            self.shell.update(cx, |shell, cx| {
                shell.show_notice(
                    octarium_ui_shell::NoticeKind::Error,
                    "Persistent diagnostic logging is unavailable for this launch.".into(),
                    cx,
                )
            });
        }
    }
    fn log_diagnostic_snapshot(
        &mut self,
        logger: &octarium_logging::Logger,
        observation: &octarium_logging::DiagnosticObservation,
    ) {
        use octarium_logging::DiagnosticScope;

        use crate::instrumentation as log;
        let Some(status) = observation.active() else {
            return;
        };
        let context = observation.context();
        let session_count = self
            .selected
            .iter()
            .chain(self.residents.values().map(|r| &r.features))
            .map(|f| f.sessions.read().open_ids().len())
            .sum::<usize>();
        for scope in status.scopes() {
            if !logger.diagnostic_is_current(observation) {
                break;
            }
            let (spec, label) = match scope {
                DiagnosticScope::Startup => (&log::SNAPSHOT_STARTUP, "startup"),
                DiagnosticScope::Sessions => (&log::SNAPSHOT_SESSIONS, "sessions"),
                DiagnosticScope::Wire => (&log::SNAPSHOT_WIRE, "wire"),
                DiagnosticScope::Workspace => (&log::SNAPSHOT_WORKSPACE, "workspace"),
                DiagnosticScope::FilesAndTerminal => {
                    (&log::SNAPSHOT_FILES_TERMINAL, "files_terminal")
                }
                DiagnosticScope::UiPerformance => (&log::SNAPSHOT_UI, "ui_performance"),
            };
            #[cfg(test)]
            self.diagnostic_attempts
                .borrow_mut()
                .push((spec.name(), context.clone()));
            logger.emit(spec, &context, |f| {
                f.label("scope", label);
                f.boolean("selected_present", self.selected.is_some());
                if let Some((workspace, service)) = self.selected.as_ref().and_then(|f| {
                    f.sessions
                        .read()
                        .typed_client_scope()
                        .map(|(w, s)| (w.clone(), s.clone()))
                }) {
                    let service_ref = logger.reference(
                        octarium_logging::IdentityKind::Service,
                        None,
                        &format!(
                            "{}:{}:{}",
                            service.backend.as_str().len(),
                            service.backend.as_str(),
                            service.epoch
                        ),
                    );
                    if let Some(reference) = logger.reference(
                        octarium_logging::IdentityKind::Workspace,
                        service_ref.as_ref(),
                        workspace.workspace.as_str(),
                    ) {
                        f.reference("selected_owner_ref", &reference);
                    }
                }
                f.label("startup_phase", self.startup_phase);
                f.boolean("dependencies_known", self.dependencies_known);
                f.boolean("closing", self.closing);
                f.boolean("switching", self.switching);
                let resources_known = self
                    .startup
                    .as_ref()
                    .and_then(|p| p.resources())
                    .and_then(|o| o.resources.as_ref())
                    .is_some()
                    && !self.switching;
                let counts_known = resources_known
                    && !matches!(
                        scope,
                        DiagnosticScope::UiPerformance | DiagnosticScope::Wire
                    );
                f.boolean("owner_resources_known", resources_known);
                f.boolean("counts_known", counts_known);
                if counts_known {
                    f.unsigned("resident_count", self.residents.len() as u64);
                    f.unsigned("session_count", session_count as u64);
                }
            });
        }
    }
    /// Shell notifies for both user and restored visibility transitions.
    /// Monitoring stays selected-only; only directory reads/projection pause.
    fn sync_files_visibility(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(features) = &self.selected {
            features
                .files
                .set_visible(self.shell.read(cx).files_visible(), window, cx);
            // Files also consumes Git observation colors; Subagents/closed
            // drawer do not initiate background Git refreshes.
            features.files.set_git_visible(
                self.shell.read(cx).git_visible() || self.shell.read(cx).files_visible(),
                window,
                cx,
            );
        }
    }

    /// Adopt retained feature entities without rebuilding focus, settings
    /// pending state or Shell's resizable layout.
    pub fn new(
        shell: Entity<ShellView>,
        settings: Entity<SettingsView>,
        system_locale: impl Fn() -> octarium_domain::settings::locale::SupportedLocale + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        init(cx);
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(2))
                    .await;
                if this
                    .update_in(cx, |root, window, cx| {
                        root.poll_terminals(cx);
                        root.poll_logging_health(cx);
                        if let Some(tick) = root.diagnostic_tick {
                            tick(root, cx);
                        }
                        root.poll_hosting(window, cx);
                        if let Some(tick) = root.native_tick {
                            tick(root, window, cx);
                        }
                        root.session_capture_observers
                            .retain(|_, (resource, _)| resource.upgrade().is_some());
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let subscription = cx.subscribe_in(
            &shell,
            window,
            |view: &mut Self, _, action: &ShellAction, window, cx| match action {
                ShellAction::OpenSettings => view
                    .settings
                    .update(cx, |settings, cx| settings.open(window, cx)),
                ShellAction::OpenSubagents => view.request_subagents(cx),
                ShellAction::SelectDrawer(octarium_ui_shell::DrawerPane::Subagents) => {
                    if let Some(features) = &view.selected {
                        features.request_subagents_sidebar(cx);
                    }
                }
                ShellAction::CreateSession => view.request_selected_creation(window, cx),
                _ => {}
            },
        );
        let files_visibility = cx.observe_in(&shell, window, |view, _, window, cx| {
            view.sync_files_visibility(window, cx);
        });
        Self {
            evidence: Default::default(),
            logging_health_notified: false,
            diagnostic_capture: None,
            #[cfg(test)]
            diagnostic_boundary: None,
            #[cfg(test)]
            diagnostic_attempts: Default::default(),
            #[cfg(test)]
            feature_receipts: Default::default(),
            startup_phase: "not_started",
            dependencies_known: false,
            diagnostic_tick: None,
            shutdown_logging: None,
            logging_shutdown_status: None,
            shell,
            settings,
            system_locale: std::rc::Rc::new(system_locale),
            _subscriptions: vec![subscription, files_visibility],
            startup: None,
            switching: false,
            navigation_owner: std::rc::Rc::new(()),
            navigation_serial: 0,
            navigation_subscription: None,
            queued_navigation: None,
            residents: Default::default(),
            selected: None,
            selected_scope: None,
            closing: false,
            terminals: Default::default(),
            terminal_active: None,
            terminal_closes: Vec::new(),
            catalog: octarium_domain::SessionCatalog::default(),
            unowned_sessions: Vec::new(),
            pending_catalog: Vec::new(),
            discovery: None,
            pending_eligible: Vec::new(),
            native_close: None,
            native_tick: None,
            removal: None,
            navigation_request: None,
            navigator: None,
            native_preferences: Vec::new(),
            native_presented: None,
            syntax_resources: None,
            dock_close_removed: false,
            persist_dock_close: None,
            persist_session_scope: None,
            session_capture_observers: Default::default(),
            restore_selected_terminals: None,
            create_selected: None,
            native_create_at: None,
            workspace_search: None,
            pending_search: None,
            pending_creation: None,
        }
    }

    /// The band's create action runs through the selected owner, never through
    /// a second mutable lease of this view: the owner's callback already asks
    /// for one.
    fn request_selected_creation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(create) = self.create_selected else {
            return;
        };
        let weak = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let _ = weak.update(cx, |root, cx| create(root, window, cx));
        });
    }

    /// Resolve once at the keyboard event and defer only the captured owner
    /// callback: dispatching it while this root is leased would re-enter it.
    fn request_dock_creation(
        &mut self,
        terminal: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closing || self.switching {
            return;
        }
        let Some(features) = self.selected.as_ref() else {
            return;
        };
        let Some(target) = features.dock.creation_target(window, cx) else {
            return;
        };
        let callback = features.callbacks.clone();
        let intent = if terminal {
            crate::client::MaterialIntent::NewTerminal { target }
        } else {
            crate::client::MaterialIntent::NewSession { target }
        };
        window.defer(cx, move |window, cx| (callback.0)(intent, window, cx));
    }

    /// Adopt the shell's subagents request. The retained owner queues it, and
    /// the host tick opens (or reports) the docked panel exactly as it does for
    /// the Dock menu's own action.
    fn request_subagents(&mut self, cx: &mut Context<Self>) {
        if self.closing || self.switching {
            return;
        }
        let Some(features) = self.selected.as_ref() else {
            return;
        };
        features.request_subagents(cx);
        cx.notify();
    }

    pub fn set_closing(&mut self, closing: bool, cx: &mut Context<Self>) {
        self.closing = closing;
        self.sync_navigation_busy(cx);
        if !closing {
            self.drain_catalog(cx);
        }
        self.settings
            .update(cx, |settings, cx| settings.set_closing(closing, cx));
        cx.notify();
    }

    fn sync_navigation_busy(&self, cx: &mut Context<Self>) {
        if let Some(nav) = self.navigator.clone() {
            let busy = self.closing || self.switching;
            // Legacy hosts may forward the intent while leasing their Navigator.
            // Publish only after that original event's lease has been returned.
            cx.defer(move |cx| nav.update(cx, |nav, cx| nav.set_busy(busy, cx)));
        }
    }

    fn drain_catalog(&mut self, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        for (scope, discovered) in std::mem::take(&mut self.pending_catalog) {
            if self.switching
                || !self
                    .selected_scope
                    .as_ref()
                    .is_some_and(|current| std::rc::Rc::ptr_eq(current, &scope))
            {
                continue;
            }
            let selected = self.catalog.selected.clone();
            self.catalog.merge_discovered(discovered.owned);
            self.catalog.selected = selected.filter(|id| self.catalog.sessions.contains_key(id));
            self.unowned_sessions = discovered.unowned;
            cx.notify();
        }
    }

    fn drain_eligible(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing || self.switching {
            return;
        }
        let mut restore_scope = None;
        let mut restored_sessions = Vec::new();
        let Some(features) = self.selected.as_mut() else {
            return;
        };
        let mut seeds = Vec::new();
        for (scope, eligible) in std::mem::take(&mut self.pending_eligible) {
            if self
                .selected_scope
                .as_ref()
                .is_some_and(|current| std::rc::Rc::ptr_eq(current, &scope))
            {
                seeds.extend(eligible);
            }
        }
        for seed in &seeds {
            features
                .subagents
                .eligible
                .insert(seed.id.clone(), seed.clone());
        }
        let requests = std::mem::take(&mut *features.restores.lock().expect("restore queue"));
        let mut pending = Vec::new();
        for request in requests {
            if !features.dock.is_restore_current(&request, cx) {
                continue;
            }
            if request.key().kind().as_str() != "session"
                || !features.dock.can_complete_restore(&request, cx)
            {
                pending.push(request);
                continue;
            }
            let id = octarium_domain::SessionId::new(request.key().id());
            let Some(seed) = seeds.iter().find(|seed| seed.id == id) else {
                pending.push(request);
                continue;
            };
            if seed.summary.id != id {
                features
                    .dock
                    .fail_restore(&request, "restored session identity disagrees", cx);
                continue;
            }
            let Ok(read) = features.sessions.try_read() else {
                pending.push(request);
                continue;
            };
            let retained = read.resource(&id).is_some();
            let closing = read.backend_close_key(&id).is_some();
            drop(read);
            if closing {
                features
                    .dock
                    .fail_restore(&request, "session cleanup is still pending", cx);
                continue;
            }
            let initial = octarium_api::commands::SessionInitialState {
                agent: None,
                name: seed.summary.name.clone(),
                model: seed
                    .displayed
                    .as_ref()
                    .and_then(|s| s.selected_model.as_ref())
                    .map(|model| octarium_api::commands::InitialModel {
                        identity: model.identity.clone(),
                        name: model.name.clone(),
                        reasoning: model.reasoning,
                    }),
                thinking: seed.displayed.as_ref().and_then(|s| s.thinking.clone()),
            };
            let result = if retained {
                Ok(octarium_ui_sessions::OpenResult::Focused)
            } else {
                if restore_scope.is_none() {
                    restore_scope = self.evidence.logger.clone().map(|logger| {
                        octarium_logging::LogScope::new(logger, self.evidence.operation())
                    });
                }
                features.sessions.restore_retained(
                    seed.summary.clone(),
                    Some(initial),
                    restore_scope.clone(),
                    window,
                    cx,
                )
            };
            match result {
                Ok(result) => {
                    if result == octarium_ui_sessions::OpenResult::Opened
                        && let Err(error) = features.sessions.set_draft(
                            &id,
                            octarium_domain::session::DraftMode::Prompt,
                            seed.prompt.clone(),
                            cx,
                        )
                    {
                        self.shell.update(cx, |shell, cx| {
                            shell.show_notice(
                                octarium_ui_shell::NoticeKind::Error,
                                format!("Could not restore session draft: {error:?}"),
                                cx,
                            )
                        });
                    }
                    if let Some(panel) = features.sessions.panel(&id) {
                        match octarium_ui_sessions::session_registration(
                            request.key().scope(),
                            &id,
                            panel,
                            features.close_label(),
                        ) {
                            Ok(registration) => match features.dock.complete_restore(
                                &request,
                                registration.clone(),
                                window,
                                cx,
                            ) {
                                Ok(()) => {
                                    features
                                        .registrations
                                        .insert(request.key().clone(), registration);
                                    restored_sessions.push(id.clone());
                                }
                                Err(_) => {
                                    pending.push(request);
                                }
                            },
                            Err(error) => {
                                features.dock.fail_restore(&request, error, cx);
                            }
                        }
                    }
                }
                Err(octarium_ui_sessions::CommandFeedback::Busy) => pending.push(request),
                Err(error) => {
                    features
                        .dock
                        .fail_restore(&request, format!("{error:?}"), cx);
                }
            }
        }
        // Keep original requests and seeds through temporary close/borrow fences.
        seeds.retain(|seed| {
            pending.iter().any(|request| {
                request.key().kind().as_str() == "session" && request.key().id() == seed.id.0
            })
        });
        let session_restores_pending = pending
            .iter()
            .any(|request| request.key().kind().as_str() == "session");
        features
            .restores
            .lock()
            .expect("restore queue")
            .extend(pending);
        if !session_restores_pending {
            features.sessions.seal_restore_logging();
        }
        if !seeds.is_empty()
            && let Some(scope) = self.selected_scope.clone()
        {
            self.pending_eligible.push((scope, seeds));
        }
        if let Some(scope) = self.selected_scope.clone() {
            for id in restored_sessions {
                // Restoring a partial Dock is not a new capture. Observe only
                // the later native-locator transition after this slot mounted.
                self.observe_session_locator(&scope, &id, cx);
            }
        }
    }

    fn catalog_sink(scope: std::rc::Rc<()>, cx: &Context<Self>) -> crate::client::CatalogSink {
        let weak = cx.weak_entity();
        std::rc::Rc::new(move |discovered, cx| {
            let weak = weak.clone();
            let scope = scope.clone();
            cx.defer(move |cx| {
                let _ = weak.update(cx, |root, cx| {
                    root.pending_catalog.push((scope, discovered));
                    root.drain_catalog(cx);
                });
            });
        })
    }

    /// Settings merges startup values with its retained pre-load choices.
    /// One resolved language for every retained owner. Kit's toolkit locale
    /// covers terminal copy and component defaults; the shell, settings and each
    /// selected feature re-localize in place without replacing any entity.
    pub fn apply_locale(
        &mut self,
        locale: octarium_domain::settings::locale::SupportedLocale,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        gpui_kit::component::set_locale(locale.tag());
        self.settings
            .update(cx, |settings, cx| settings.set_locale(locale, cx));
        let labels = crate::hosting::shell_labels(locale);
        self.shell
            .update(cx, |shell, cx| shell.hydrate_labels(labels, cx));
        if let Some(features) = &mut self.selected {
            features.set_locale(locale, window, cx);
        }
        if let Some(pending) = &self.pending_creation {
            pending
                .page
                .update(cx, |page, cx| page.set_locale(locale, window, cx));
        }
        if let Some(nav) = &self.navigator {
            nav.update(cx, |nav, cx| {
                nav.update_presentation(
                    octarium_ui_workspace::navigation::NavigationLabels::localized(locale),
                    nav.root_unavailable(),
                    cx,
                );
            });
        }
    }

    pub fn adopt_startup_preferences(
        &mut self,
        startup: &crate::client::StartupPreferences,
        cx: &mut Context<Self>,
    ) {
        let preferences = octarium_ui_settings::SettingsPreferences {
            appearance: startup.preferences.appearance,
            theme_preset: startup.preferences.theme_preset,
            locale_override: startup.preferences.locale_override.clone(),
            fonts: startup.fonts.clone(),
            syntax: startup.syntax.clone(),
        };
        self.settings.update(cx, |settings, cx| {
            settings.adopt_preferences(preferences, cx)
        });
    }
}

impl<R: Send + 'static, T: octarium_ui_terminal::runtime::TerminalRuntime> Render
    for AppView<R, T>
{
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.pending_eligible.is_empty() && !self.closing {
            let weak = cx.weak_entity();
            window.defer(cx, move |window, cx| {
                let _ = weak.update(cx, |root, cx| root.drain_eligible(window, cx));
            });
        }
        use gpui_kit::{
            InteractiveElement as _, ParentElement as _, Styled as _,
            component::button::ButtonVariants as _, div,
        };
        // The right drawer is the shell's own right pane: two stacked pane
        // cards, the menu card in the band's row and the content card below it.
        // The host only says what the drawer shows.
        let mut content = div()
            .size_full()
            .relative()
            .on_action(cx.listener(
                |root, _: &octarium_ui_workspace::navigation::OpenWorkspaceSearch, window, cx| {
                    root.open_workspace_search(window, cx);
                },
            ))
            .on_action(cx.listener(
                |root, _: &octarium_component::settings::OpenSettings, window, cx| {
                    root.settings
                        .update(cx, |settings, cx| settings.open(window, cx));
                },
            ))
            .on_action(cx.listener(
                |root, _: &octarium_component::shortcuts::NewAgent, window, cx| {
                    root.request_dock_creation(false, window, cx);
                },
            ))
            .on_action(cx.listener(
                |root, _: &octarium_component::shortcuts::NewTerminal, window, cx| {
                    root.request_dock_creation(true, window, cx);
                },
            ))
            .on_action(cx.listener(
                |root, _: &octarium_component::shortcuts::OpenSubagents, _, cx| {
                    root.request_subagents(cx);
                },
            ))
            .child(self.shell.clone());
        content = self.render_removal(content, cx);
        if self
            .native_close
            .as_ref()
            .is_some_and(native::Closing::awaits_choice)
        {
            let locale = crate::hosting::preference_locale(
                self.settings.read(cx).preferences(),
                self.system_locale.as_ref(),
            );
            let mut i18n = octarium_i18n::I18n::new(locale);
            use octarium_i18n::message::MessageId;
            content = content.child(octarium_component::dialog::confirmation(
                i18n.tr(
                    MessageId::NoticeStopActiveWorkAndClose,
                    &[(
                        "name",
                        octarium_i18n::message::UiValue::Text("Octarium".into()),
                    )],
                ),
                octarium_component::controls::button("window-close-cancel")
                    .label(i18n.tr(MessageId::NoticeCancel, &[]))
                    .on_click(cx.listener(|root, _, _, cx| {
                        root.decide_native_close(false);
                        cx.notify();
                    })),
                octarium_component::controls::button("window-close-confirm")
                    .primary()
                    .label(i18n.tr(MessageId::NoticeStopAndClose, &[]))
                    .on_click(cx.listener(|root, _, _, cx| {
                        root.decide_native_close(true);
                        cx.notify();
                    })),
                cx,
            ));
        }
        if let Some(close) = self.selected.as_ref().and_then(|features| {
            features
                .session_closes
                .iter()
                .find(|close| close.decision && features.dock.is_close_current(&close.request, cx))
        }) {
            let intent = close.intent.clone();
            let cancel_intent = intent.clone();
            let locale = crate::hosting::preference_locale(
                self.settings.read(cx).preferences(),
                self.system_locale.as_ref(),
            );
            let mut i18n = octarium_i18n::I18n::new(locale);
            use octarium_i18n::message::MessageId;
            let unnamed = i18n.tr(MessageId::AppNewSessionName, &[]);
            let name = close
                .request
                .key()
                .and_then(|key| {
                    self.selected
                        .as_ref()?
                        .sessions
                        .summary(&octarium_domain::SessionId::new(key.id()), cx)
                })
                .map(|summary| summary.display_name_or(&unnamed).to_owned())
                .unwrap_or(unnamed);
            content = content.child(octarium_component::dialog::confirmation(
                i18n.tr(
                    MessageId::NoticeStopActiveWorkAndClose,
                    &[("name", octarium_i18n::message::UiValue::Text(name))],
                ),
                octarium_component::controls::button("session-close-cancel")
                    .label(i18n.tr(MessageId::NoticeCancel, &[]))
                    .on_click(cx.listener(move |root, _, _, cx| {
                        root.decide_session_close(&cancel_intent, false, cx)
                    })),
                octarium_component::controls::button("session-close-confirm")
                    .primary()
                    .label(i18n.tr(MessageId::NoticeStopAndClose, &[]))
                    .on_click(cx.listener(move |root, _, _, cx| {
                        root.decide_session_close(&intent, true, cx)
                    })),
                cx,
            ));
        }
        content
    }
}

/// The concrete resources remain owned by the root; Desktop supplies cleanup
/// for rejected publications without exposing mutable resource internals.
pub trait RootStartupResources:
    crate::client::StartupView
    + crate::client::SessionRegistration
    + crate::client::SessionDiscovery
    + Send
    + 'static
{
    /// Inspect retained facts for this exact capture. Do not replace its observation;
    /// recheck it before each emission after callbacks or other owner readwork.
    fn log_diagnostic_snapshot(
        &self,
        _logger: &octarium_logging::Logger,
        _observation: &octarium_logging::DiagnosticObservation,
    ) {
    }
    fn dependency_resolution_known(&self) -> bool {
        false
    }
    fn startup_owner_present(&self) -> bool {
        true
    }
    fn startup_degraded(&self) -> bool {
        false
    }
    fn request_id(&self) -> u64;
    fn retire(self, executor: gpui_kit::BackgroundExecutor);
    type Binding: crate::client::SelectedBinding<Self>;
    fn selected_binding(
        &self,
    ) -> Option<(&octarium_domain::workspace::WorkspaceId, &Self::Binding)>;
}

struct DiscoveryOwner<R: 'static> {
    request: Box<dyn crate::client::DiscoveryRequest<R>>,
    scope: std::rc::Rc<()>,
}
impl<R: 'static> Drop for DiscoveryOwner<R> {
    fn drop(&mut self) {
        let _ = self.request.cancel();
    }
}

struct StartupOwner<R: Send + 'static, T: octarium_ui_terminal::runtime::TerminalRuntime = octarium_ui_terminal::runtime::NoTerminalRuntime> {
    resources: Option<R>,
    executor: gpui_kit::BackgroundExecutor,
    retire: fn(R, gpui_kit::BackgroundExecutor),
    terminals: Vec<octarium_ui_terminal::settlement::StartSettlement<T>>,
}

impl<R: Send + 'static, T: octarium_ui_terminal::runtime::TerminalRuntime> Drop
    for StartupOwner<R, T>
{
    fn drop(&mut self) {
        if let Some(resources) = self.resources.take() {
            let guards = std::mem::take(&mut self.terminals);
            if guards.is_empty() {
                (self.retire)(resources, self.executor.clone());
                return;
            }
            for guard in &guards {
                guard.request_close();
            }
            let executor = self.executor.clone();
            let retire = self.retire;
            self.executor
                .spawn(async move {
                    while guards.iter().any(|guard| !guard.cleanup_finished()) {
                        executor.timer(std::time::Duration::from_millis(2)).await;
                    }
                    retire(resources, executor);
                })
                .detach();
        }
    }
}

impl<R: RootStartupResources, T: octarium_ui_terminal::runtime::TerminalRuntime> AppView<R, T>
where
    <R::Binding as crate::client::SelectedBinding<R>>::TerminalFactory:
        octarium_ui_terminal::runtime::TerminalFactory<Runtime = T>,
{
    /// Create at the center root through the selected binding's own intent
    /// path, which revalidates the target before any resource is admitted.
    fn create_selected_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(features) = self.selected.as_ref() else {
            return;
        };
        features.request_new_session(window, cx);
    }

    fn begin_selected_discovery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.discovery = None;
        let Some(scope) = self.selected_scope.clone() else {
            return;
        };
        let Some(resources) = self
            .startup
            .as_ref()
            .and_then(|publication| publication.resources())
            .and_then(|owner| owner.resources.as_ref())
        else {
            return;
        };
        match resources.begin_discovery() {
            Ok(Some(request)) => {
                self.discovery = Some(DiscoveryOwner {
                    request,
                    scope: scope.clone(),
                })
            }
            Ok(None) => return,
            Err(error) => {
                self.shell.update(cx, |shell, cx| {
                    shell.show_notice(octarium_ui_shell::NoticeKind::Error, error, cx)
                });
                return;
            }
        }
        let executor = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let keep_polling = this
                    .update_in(cx, |root, window, cx| {
                        if !root
                            .selected_scope
                            .as_ref()
                            .is_some_and(|current| std::rc::Rc::ptr_eq(current, &scope))
                        {
                            return false;
                        }
                        let Some(owner) = root.discovery.as_mut() else {
                            return false;
                        };
                        if !std::rc::Rc::ptr_eq(&owner.scope, &scope) {
                            return false;
                        }
                        let Some(resources) = root
                            .startup
                            .as_ref()
                            .and_then(|publication| publication.resources())
                            .and_then(|owner| owner.resources.as_ref())
                        else {
                            return root.removal.is_some();
                        };
                        match owner.request.poll(resources) {
                            Ok(None) => true,
                            Ok(Some(readback)) => {
                                root.pending_catalog.push((scope.clone(), readback.catalog));
                                root.pending_eligible
                                    .push((scope.clone(), readback.eligible));
                                root.discovery = None;
                                root.drain_catalog(cx);
                                root.drain_eligible(window, cx);
                                false
                            }
                            Err(error) => {
                                root.discovery = None;
                                root.shell.update(cx, |shell, cx| {
                                    shell.show_notice(
                                        octarium_ui_shell::NoticeKind::Error,
                                        error,
                                        cx,
                                    )
                                });
                                false
                            }
                        }
                    })
                    .unwrap_or(false);
                if !keep_polling {
                    break;
                }
                executor.timer(std::time::Duration::from_millis(2)).await;
            }
        })
        .detach();
    }
    fn material_intent(
        &mut self,
        scope: &std::rc::Rc<()>,
        intent: crate::client::MaterialIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closing
            || self.switching
            || !self
                .selected_scope
                .as_ref()
                .is_some_and(|current| std::rc::Rc::ptr_eq(current, scope))
        {
            return;
        }
        if let crate::client::MaterialIntent::Navigation(intent) = intent {
            if let Some(request) = self.navigation_request {
                request(self, intent, window, cx);
            }
            return;
        }
        if let crate::client::MaterialIntent::NewTerminal { target } = intent {
            if let Err(error) = self.mount_terminal(
                octarium_domain::workspace::WorkspaceTerminalId::new(),
                terminals::Placement::New(target),
                window,
                cx,
            ) {
                self.shell.update(cx, |shell, cx| {
                    shell.show_notice(octarium_ui_shell::NoticeKind::Error, error, cx)
                });
            }
            return;
        }
        let result = match intent {
            crate::client::MaterialIntent::NewTerminalAgent { target, kind } => self
                .mount_terminal_agent(
                    octarium_domain::workspace::WorkspaceTerminalId::new(),
                    terminals::Placement::New(target),
                    Some(kind),
                    window,
                    cx,
                ),
            crate::client::MaterialIntent::NewSession { target } => {
                self.create_session_at(target, window, cx)
            }
            _ => unreachable!(),
        };
        if let Err(error) = result {
            self.shell.update(cx, |shell, cx| {
                shell.show_notice(octarium_ui_shell::NoticeKind::Error, error, cx)
            });
        }
    }
    pub(super) fn create_session_at(
        &mut self,
        target: gpui_kit::component::dock::NodeId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.create_session_id_at(
            target,
            SessionCreationIntent::Ordinary(None),
            SessionCreationOrigin::Workspace,
            Box::new(|root, result, _, cx| {
                if let Err(error) = result {
                    root.shell.update(cx, |shell, cx| {
                        shell.show_notice(octarium_ui_shell::NoticeKind::Error, error, cx)
                    });
                }
            }),
            window,
            cx,
        )
    }
    fn create_session_initialized_at(
        &mut self,
        target: gpui_kit::component::dock::NodeId,
        agent: Option<String>,
        source: (octarium_domain::SessionId, gpui_kit::EntityId),
        done: octarium_ui_sessions::NewSessionCompletion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.create_session_id_at(
            target,
            agent.map_or(
                SessionCreationIntent::Ordinary(None),
                SessionCreationIntent::Agent,
            ),
            SessionCreationOrigin::Source(source.0, source.1),
            Box::new(move |_, result, window, cx| {
                window.defer(cx, move |window, cx| done(result.map(|_| ()), window, cx));
            }),
            window,
            cx,
        )
    }
    /// Returns the admitted session so the creation page can deliver the
    /// prompt that named the workspace through the same typed command path a
    /// composer submission uses. The page's pre-session model/thinking choice
    /// rides on the initial opening state.
    fn create_session_id_at(
        &mut self,
        target: gpui_kit::component::dock::NodeId,
        intent: SessionCreationIntent,
        origin: SessionCreationOrigin,
        done: SessionCreationCompletion<Self>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(features) = self.selected.as_mut() else {
            return Err("Session creation owner unavailable".into());
        };
        let Some(resources) = self
            .startup
            .as_mut()
            .and_then(|publication| publication.resources_mut())
            .and_then(|owner| owner.resources.as_mut())
        else {
            return Err("Session creation owner unavailable".into());
        };
        if !features.dock.has_target(target, cx) {
            return Err("dock insertion target is retired".into());
        }
        let (workspace, occupied) = {
            let read = features.sessions.read();
            let workspace = read
                .typed_client_scope()
                .ok_or("session scope unavailable")?
                .0
                .clone();
            (
                workspace,
                self.catalog.sessions.keys().cloned().collect::<Vec<_>>(),
            )
        };
        let (read, initial) = match intent {
            SessionCreationIntent::Ordinary(initial) => (
                resources.begin_register_new_session(&workspace, &occupied, initial.clone())?,
                initial,
            ),
            SessionCreationIntent::Agent(agent) => (
                resources.begin_register_agent_session(&workspace, &occupied, agent)?,
                None,
            ),
        };
        let sessions = features.sessions.clone();
        let scope = self.selected_scope.clone();
        let serial = self.navigation_serial;
        let job = cx.background_executor().spawn(read);
        cx.spawn_in(window, async move |weak, cx| {
            let result = job.await;
            let _ = weak.update_in(cx, |root, window, cx| {
                let origin_current = match &origin {
                    SessionCreationOrigin::Workspace => true,
                    SessionCreationOrigin::Page(token) => root.pending_creation.as_ref().and_then(|pending| pending.admission.as_ref()).is_some_and(|current| std::rc::Rc::ptr_eq(current, token)),
                    SessionCreationOrigin::Source(id, entity) => root.selected.as_ref().is_some_and(|features| {
                        features.sessions.panel(id).is_some_and(|panel| panel.entity_id() == *entity)
                            && features.sessions.read().observe_resource(id, cx, |resource| matches!(resource.close_phase(), octarium_ui_sessions::ClosePhase::Open) && !resource.transition_prepared()) == Some(true)
                            && octarium_ui_sessions::session_key(features.dock.registry().scope(), id).ok().and_then(|key| features.registrations.get(&key)).is_some_and(|registration| features.dock.is_mounted(registration, cx))
                            && features.dock.mount().downcast::<gpui_kit::component::dock::DockArea>().ok().and_then(|area| area.read(cx).layout(gpui_kit::component::dock::DockPlacement::Center).and_then(|tree| tree.find_panel_node((*entity).into()))) == Some(target)
                    }),
                };
                let current = origin_current && serial == root.navigation_serial && !root.closing && !root.switching
                    && match (&scope, &root.selected_scope) { (Some(a), Some(b)) => std::rc::Rc::ptr_eq(a, b), _ => false }
                    && root.selected.as_ref().is_some_and(|features| features.sessions.same_owner(&sessions) && features.dock.has_target(target, cx));
                if !current {
                    done(root, Err("Session admission completed after its workspace or dock target changed; no tab was opened".into()), window, cx);
                    return;
                }
                let result = result.and_then(|summary| {
                    let id = summary.id.clone();
                    if root.catalog.sessions.contains_key(&id) { return Err("Session identity is already in the catalog".into()); }
                    root.startup.as_mut().and_then(|publication| publication.resources_mut()).and_then(|owner| owner.resources.as_mut())
                        .ok_or("Session creation owner unavailable")?.adopt_registered_session(&workspace, &summary)?;
                    let features = root.selected.as_mut().expect("validated selection");
                    root.catalog.insert_new(summary.clone());
                    features.sessions.open_retained(summary, initial, window, cx).map_err(|error| format!("Could not open session: {error:?}"))?;
                    features.open_session(&id, Some(target), window, cx)?;
                    if let Some(scope) = &scope {
                        root.capture_admitted_session(scope, &id, cx);
                    }
                    Ok(id)
                });
                done(root, result, window, cx);
            });
        }).detach();
        Ok(())
    }
    pub fn begin_startup<S: crate::ports::StartupPort<Resources = R>>(
        &mut self,
        request_id: u64,
        startup: S,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.removal.is_some() {
            return;
        }
        self.diagnostic_tick = Some(Self::poll_diagnostic_capture);
        self.startup_phase = "resolving";
        let startup_started = std::time::Instant::now();
        let startup_context = octarium_logging::LogScope::capture()
            .map(|scope| scope.context().clone())
            .unwrap_or_else(|| self.evidence.operation());
        self.switching = false;
        self.navigation_owner = std::rc::Rc::new(());
        self.navigation_subscription = None;
        self.queued_navigation = None;
        if let Some(features) = &self.selected {
            features.files.set_active(false, window, cx);
        }
        for resident in self.residents.values() {
            resident.features.files.set_active(false, window, cx);
        }
        self.residents.clear();
        self.restore_selected_terminals = Some(Self::restore_terminals);
        self.create_selected = Some(Self::create_selected_session);
        self.native_create_at = Some(Self::create_session_initialized_at);
        self.selected_scope = None;
        self.discovery = None;
        self.pending_creation = None;
        self.startup.take();
        self.terminals = Default::default();
        self.terminal_active = None;
        self.terminal_closes.clear();
        self.selected = None;
        self.startup = Some(crate::startup::StartupPublication::pending(request_id));
        let executor = cx.background_executor().clone();
        let cleanup_executor = executor.clone();
        let resolver_scope =
            self.evidence.logger.as_ref().map(|logger| {
                octarium_logging::LogScope::new(logger.clone(), startup_context.clone())
            });
        let resolve = executor.spawn(async move {
            let future = startup.into_future(request_id);
            let resources = if let Some(scope) = resolver_scope {
                scope.instrument(future).await
            } else {
                future.await
            };
            let syntax = resources.syntax_resource_directory().map(|directory| {
                octarium_ui_syntax::ResourceRegistry::bundled()
                    .map(|registry| (registry, directory))
            });
            (
                StartupOwner {
                    resources: Some(resources),
                    executor: cleanup_executor,
                    retire: R::retire,
                    terminals: Vec::new(),
                },
                syntax,
            )
        });
        let startup_logger = self.evidence.logger.clone();
        cx.spawn_in(window, async move |this, cx| {
            let (resources, syntax) = resolve.await;
            let mut resources = Some(resources);
            let adopted = this.update_in(cx, |view, window, cx| {
                let resolved = resources.take().expect("single startup delivery");
                let id = resolved.resources.as_ref().unwrap().request_id();
                if view.switching || id != request_id {
                    view.log_startup_discarded(&startup_context, startup_started, "superseded");
                    return;
                }
                let Some(publication) = view.startup.as_mut() else {
                    view.log_startup_discarded(&startup_context, startup_started, "superseded");
                    return;
                };
                match publication.publish(request_id, resolved) {
                    Ok(()) => {
                        let mut startup_degraded = view
                            .startup
                            .as_ref()
                            .and_then(|p| p.resources())
                            .and_then(|o| o.resources.as_ref())
                            .is_some_and(|r| r.startup_degraded());
                        let loaded = view
                            .startup
                            .as_ref()
                            .unwrap()
                            .resources()
                            .unwrap()
                            .resources
                            .as_ref()
                            .unwrap()
                            .preferences()
                            .clone();
                        startup_degraded |= loaded.diagnostic.is_some();
                        view.adopt_startup_preferences(&loaded, cx);
                        match syntax {
                            Some(Ok((registry, directory))) => {
                                use gpui_kit::AppContext as _;
                                let resources = cx.new(|cx| {
                                    octarium_ui_syntax::SyntaxResources::new(
                                        registry, directory, window, cx,
                                    )
                                });
                                view.settings.update(cx, |settings, cx| {
                                    settings.set_resources(resources.clone(), cx)
                                });
                                view.syntax_resources = Some(resources);
                                view.refresh_files_syntax(window, cx);
                            }
                            Some(Err(error)) => {
                                startup_degraded = true;
                                view.shell.update(cx, |shell, cx| {
                                    shell.show_notice(
                                        octarium_ui_shell::NoticeKind::Error,
                                        error,
                                        cx,
                                    )
                                });
                            }
                            None => {}
                        }
                        let _resources = view
                            .startup
                            .as_ref()
                            .unwrap()
                            .resources()
                            .unwrap()
                            .resources
                            .as_ref()
                            .unwrap();
                        if view.navigation_request.is_some() {
                            view.install_navigator(window, cx);
                        }
                        let resources = view
                            .startup
                            .as_ref()
                            .unwrap()
                            .resources()
                            .unwrap()
                            .resources
                            .as_ref()
                            .unwrap();
                        let startup_owner_present = resources.startup_owner_present();
                        view.dependencies_known = resources.dependency_resolution_known();
                        if let Some((workspace, binding)) = resources.selected_binding() {
                            if let Some(restored) = resources.restored_workspace(workspace) {
                                let panels = octarium_ui_shell::ShellPanelPreferences {
                                    session_width: restored.layout.session_width,
                                    session_visible: restored.layout.session_visible,
                                    workspace_width: restored.layout.files_width,
                                    workspace_visible: restored.layout.files_visible,
                                };
                                view.shell.update(cx, |shell, cx| {
                                    shell.adopt_panel_preferences(panels, cx)
                                });
                            }
                            let scope = std::rc::Rc::new(());
                            let captured = scope.clone();
                            let weak = cx.weak_entity();
                            let callbacks = crate::client::MaterialCallbacks(std::rc::Rc::new(
                                move |intent, window, cx| {
                                    let _ = weak.update(cx, |root, cx| {
                                        root.material_intent(&captured, intent, window, cx)
                                    });
                                },
                            ));
                            let catalog = Self::catalog_sink(scope.clone(), cx);
                            match binding.construct_selected(
                                resources,
                                resources.restored_workspace(workspace),
                                callbacks,
                                catalog,
                                window,
                                cx,
                            ) {
                                Ok(mut features) => {
                                    view.configure_feature_syntax(
                                        &mut features,
                                        binding.workspace_root(),
                                        window,
                                        cx,
                                    );
                                    // The navigator belongs to the window, independently of this
                                    // scope.
                                    if view.navigation_request.is_some() {
                                        features.navigation_subscription.take();
                                        if let Some(nav) = &view.navigator {
                                            features.navigator = nav.clone().into();
                                        }
                                    } else {
                                        view.navigator = features.navigator.clone().downcast().ok();
                                        if let Some(subscription) =
                                            features.navigation_subscription.take()
                                        {
                                            view._subscriptions.push(subscription);
                                        }
                                    }
                                    let initial_seeds = resources
                                        .restored_workspace(workspace)
                                        .map(|saved| saved.sessions.clone())
                                        .unwrap_or_default();
                                    let slots = octarium_ui_shell::ShellSlots {
                                        navigator: features.navigator.clone(),
                                        center: features.dock.mount_surface(),
                                        workspace: Some(features.files.mount()),
                                    };
                                    view.shell.update(cx, |shell, cx| {
                                        shell.hydrate_slots(slots, cx);
                                        shell.set_center_tabs(None, cx);
                                    });
                                    features.files.set_visible(
                                        view.shell.read(cx).files_visible(),
                                        window,
                                        cx,
                                    );
                                    features.files.set_active(true, window, cx);
                                    view.selected = Some(features);
                                    view.catalog = octarium_domain::SessionCatalog::default();
                                    view.unowned_sessions.clear();
                                    view.pending_eligible.push((scope.clone(), initial_seeds));
                                    view.selected_scope = Some(scope);
                                    view.restore_terminals(window, cx);
                                    view.drain_eligible(window, cx);
                                    view.begin_selected_discovery(window, cx);
                                }
                                Err(error) => {
                                    startup_degraded = true;
                                    view.shell.update(cx, |shell, cx| {
                                        shell.show_notice(
                                            octarium_ui_shell::NoticeKind::Error,
                                            error,
                                            cx,
                                        )
                                    });
                                }
                            }
                        }
                        view.startup_phase = if startup_degraded {
                            "degraded"
                        } else {
                            "ready"
                        };
                        if let Some(logger) = &view.evidence.logger {
                            let owner_present = startup_owner_present;
                            let selection_present = view.selected.is_some();
                            let rejected = view
                                .selected
                                .as_ref()
                                .map(|features| features.restore_report.rejected.len())
                                .unwrap_or(0);
                            let admission_errors = view
                                .selected
                                .as_ref()
                                .map(|features| features.restore_report.admission_errors.len())
                                .unwrap_or(0);
                            logger.emit(
                                if startup_degraded {
                                    &crate::instrumentation::STARTUP_DEGRADED
                                } else {
                                    &crate::instrumentation::STARTUP_READY
                                },
                                &startup_context,
                                |f| {
                                    f.boolean("owner_present", owner_present);
                                    f.boolean("selection_present", selection_present);
                                    f.unsigned("rejected_restore_count", rejected as u64);
                                    f.unsigned(
                                        "restore_admission_error_count",
                                        admission_errors as u64,
                                    );
                                    f.unsigned(
                                        "duration_ms",
                                        startup_started.elapsed().as_millis().min(u64::MAX as u128)
                                            as u64,
                                    );
                                },
                            );
                        }
                        view.poll_diagnostic_capture(cx);
                        cx.notify();
                    }
                    Err(stale) => {
                        view.log_startup_discarded(&startup_context, startup_started, "superseded");
                        drop(stale);
                    }
                }
            });
            if adopted.is_err()
                && let Some(logger) = &startup_logger
            {
                logger.emit(
                    &crate::instrumentation::STARTUP_DISCARDED,
                    &startup_context,
                    |f| {
                        f.boolean("committed", false);
                        f.label("reason", "view_retired");
                        f.label("phase", "publication");
                        f.label("effect", "none");
                        f.unsigned(
                            "duration_ms",
                            startup_started.elapsed().as_millis().min(u64::MAX as u128) as u64,
                        );
                    },
                );
            }
            if let Some(resources) = resources {
                drop(resources);
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests;
