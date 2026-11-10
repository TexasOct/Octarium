//! Root routing fixture; registration is a spy, not canonical persistence proof.
use std::sync::{Arc, Mutex};

use gpui_kit::{AppContext, ParentElement, Styled, TestAppContext, div, test::TestWindowExt as _};
use octarium_api::{identity::ResourceKey, *};

use crate::{app::*, client::*};
mod agent_selection;
mod diagnostic_capture;
mod diagnostic_composition;
mod dock_commands;
mod file_controls;
mod git_controls;
mod logging_shutdown;
mod material_lifecycle;
mod native_close;
mod navigation_controls;
mod navigator_removal;
mod restore_logging;
mod session_lifecycle;
mod subagents;
mod terminal_close;
mod workspace_subagents;

struct Controlled(ServiceId);
impl Backend for Controlled {
    fn identity(&self) -> ServiceId {
        self.0.clone()
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            sessions: true,
            settings: true,
            extensions: false,
            files: false,
            file_save: false,
            workspace_registry: true,
            request_capacity: std::num::NonZeroUsize::new(32).unwrap(),
            subscription_capacity: std::num::NonZeroUsize::new(32).unwrap(),
            lifetime: LocalLifetimePolicy::desktop(),
        }
    }
    fn command(&self, _: Command) -> Result<RequestHandle<CommandResult>, BackendError> {
        Err(BackendError::new(
            ErrorCode::Busy,
            "controlled pending service",
        ))
    }
    fn query(&self, _: Query) -> Result<RequestHandle<QueryResult>, BackendError> {
        Err(BackendError::new(
            ErrorCode::Busy,
            "controlled pending service",
        ))
    }
    fn snapshot_subscribe(
        &self,
        _: Vec<ResourceKey>,
        _: Option<Wake>,
    ) -> Result<SnapshotSubscription, BackendError> {
        Err(BackendError::new(
            ErrorCode::Busy,
            "controlled pending service",
        ))
    }
    fn cancel(&self, _: &RequestId) -> Result<Cancellation, BackendError> {
        Ok(Cancellation::AlreadyCompleted)
    }
}
struct Files;
impl octarium_ui_files::client::FilePolicyFactory for Files {
    fn resolve(
        &self,
        _: &octarium_domain::workspace::WorkspaceId,
        _: &octarium_domain::workspace::WorkspaceFileId,
    ) -> Result<Box<dyn octarium_ui_files::client::ResolveFileJob>, String> {
        Err("unused file".into())
    }
    fn bind(
        &self,
        _: &octarium_domain::workspace::WorkspaceId,
        _: &octarium_domain::workspace::WorkspaceFileId,
    ) -> Result<Box<dyn octarium_ui_files::client::FilePolicy>, String> {
        Err("unused file".into())
    }
}
#[derive(Default)]
struct Spy {
    workspace_captures: Vec<WorkspaceCapture>,
    preferences: Vec<Preferences>,
    fail_preferences: bool,
    retirement_deadline: Option<std::time::Instant>,
    syntax_directory: Option<std::path::PathBuf>,
    files: Option<Arc<dyn octarium_ui_files::client::FilePolicyFactory>>,
    empty_sessions: bool,
    initial_summary: Option<octarium_domain::SessionSummary>,
    diagnostic_writer: Option<Arc<Mutex<octarium_store::persistence::ClientPreferenceCoordinator>>>,
    navigation_removals: usize,
    navigation_removal_failure: Option<bool>,
    backend: Option<BackendHandle>,
    terminal: Option<Arc<TerminalFixture>>,
    retired: usize,
    terminal_calls: usize,
    inputs: Vec<(WorkspaceKey, Vec<octarium_domain::SessionId>)>,
    held_admission: Option<Arc<Mutex<PendingSessionRead>>>,
    fail: bool,
    fail_native_admission: bool,
    classified_retirement_failure: bool,
    native_deadline: Option<std::time::Instant>,
    native_cancelled: usize,
    native_retired: usize,
    readback: Option<DiscoveryReadback>,
}
struct TerminalFixture {
    term: Mutex<alacritty_terminal::Term<super::startup_controls::Events>>,
    writes: Mutex<Vec<Vec<u8>>>,
    requests: std::sync::atomic::AtomicUsize,
    starts: std::sync::atomic::AtomicUsize,
    exited: std::sync::atomic::AtomicBool,
    reaped: std::sync::atomic::AtomicBool,
    restore_requests: Mutex<Vec<octarium_api::terminal_agents::TerminalAgentRestore>>,
    agent: Mutex<Option<Arc<octarium_api::terminal_agents::TerminalAgentSnapshot>>>,
    agent_revision: std::sync::atomic::AtomicU64,
}
struct FixtureFactory(Arc<TerminalFixture>);
impl octarium_ui_terminal::runtime::TerminalFactory for FixtureFactory {
    type Runtime = TerminalFixture;
    fn with_restore(
        self,
        restore: octarium_api::terminal_agents::TerminalAgentRestore,
    ) -> Result<Self, String> {
        self.0.restore_requests.lock().unwrap().push(restore);
        Ok(self)
    }
    fn with_agent(
        self,
        _: octarium_api::terminal_agents::TerminalAgentKind,
    ) -> Result<Self, String> {
        Ok(self)
    }
    fn spawn(self, _: &std::path::Path) -> Result<Arc<Self::Runtime>, String> {
        self.0
            .starts
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(self.0)
    }
}
impl octarium_ui_terminal::runtime::TerminalRuntime for TerminalFixture {
    type Events = super::startup_controls::Events;
    fn with_term<V>(&self, f: impl FnOnce(&mut alacritty_terminal::Term<Self::Events>) -> V) -> V {
        f(&mut self.term.lock().unwrap())
    }
    fn take_changed(&self) -> bool {
        let revision = self
            .agent
            .lock()
            .unwrap()
            .as_ref()
            .map_or(0, |state| state.revision);
        self.agent_revision
            .swap(revision, std::sync::atomic::Ordering::SeqCst)
            != revision
    }
    fn title(&self) -> String {
        "Controlled terminal".into()
    }
    fn agent_snapshot(&self) -> Option<Arc<octarium_api::terminal_agents::TerminalAgentSnapshot>> {
        self.agent.lock().unwrap().clone()
    }
    fn set_default_colors(
        &self,
        _: alacritty_terminal::vte::ansi::Rgb,
        _: alacritty_terminal::vte::ansi::Rgb,
    ) {
    }
    fn default_color(
        _: usize,
        defaults: [alacritty_terminal::vte::ansi::Rgb; 2],
    ) -> alacritty_terminal::vte::ansi::Rgb {
        defaults[0]
    }
    fn error(&self) -> Option<String> {
        None
    }
    fn exited(&self) -> bool {
        self.exited.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn cleanup_finished(&self) -> bool {
        self.reaped.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn write(&self, bytes: Vec<u8>) -> Result<(), String> {
        self.writes.lock().unwrap().push(bytes);
        Ok(())
    }
    fn resize(&self, _: octarium_ui_terminal::runtime::TerminalSize) -> Result<(), String> {
        Ok(())
    }
    fn request_shutdown(&self) {
        self.requests
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
    fn shutdown_until(&self, _: std::time::Instant) -> Result<(), String> {
        if self.cleanup_finished() {
            Ok(())
        } else {
            Err("not reaped".into())
        }
    }
}
struct Binding {
    key: WorkspaceKey,
}
impl SelectedBinding<Resources> for Binding {
    type TerminalFactory = FixtureFactory;
    fn workspace_root(&self) -> &std::path::Path {
        std::path::Path::new("/selected")
    }
    fn terminal_factory(
        &self,
        resources: &Resources,
        _: &octarium_domain::workspace::WorkspaceTerminalId,
    ) -> Result<Self::TerminalFactory, String> {
        assert!(std::ptr::eq(self, &resources.binding));
        resources.spy.lock().unwrap().terminal_calls += 1;
        resources
            .spy
            .lock()
            .unwrap()
            .terminal
            .clone()
            .map(FixtureFactory)
            .ok_or("unused terminal".into())
    }
    fn construct_selected(
        &self,
        resources: &Resources,
        restored: Option<&RestoredWorkspace>,
        callbacks: crate::client::MaterialCallbacks,
        catalog: CatalogSink,
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) -> Result<SelectedFeatures, String> {
        assert!(std::ptr::eq(self, &resources.binding));
        let sessions = octarium_ui_sessions::SessionsHandle::from_backend(
            resources
                .spy
                .lock()
                .unwrap()
                .backend
                .clone()
                .unwrap_or_else(|| {
                    Arc::new(Controlled(ServiceId {
                        backend: self.key.backend.clone(),
                        epoch: 1,
                    }))
                }),
            self.key.clone(),
            None,
        )
        .map_err(|e| e.to_string())?;
        let files = octarium_ui_files::FilesSurface::new(
            octarium_ui_files::WorkspaceService::new(self.key.workspace.clone(), |_| Ok(vec![])),
            resources
                .spy
                .lock()
                .unwrap()
                .files
                .clone()
                .unwrap_or_else(|| Arc::new(Files)),
            "Files".into(),
            vec![],
            window,
            cx,
        )
        .map_err(|e| e.to_string())?;
        catalog(
            DiscoveredCatalog {
                owned: vec![summary("closed")],
                unowned: vec![],
            },
            cx,
        );
        let navigator = cx.new(|_| ButtonPane(None));
        let mut features = SelectedFeatures::new(
            sessions,
            files,
            navigator.clone().into(),
            octarium_ui_framework::PanelRegistry::default(),
            callbacks.clone(),
            window,
            cx,
        )?;
        if !resources.spy.lock().unwrap().empty_sessions {
            features
                .sessions
                .open_retained(
                    resources
                        .spy
                        .lock()
                        .unwrap()
                        .initial_summary
                        .clone()
                        .unwrap_or_else(|| summary("anchor")),
                    None,
                    window,
                    cx,
                )
                .map_err(|error| format!("{error:?}"))?;
            features.open_session(&octarium_domain::SessionId::new("anchor"), None, window, cx)?;
        }
        if let Some(restored) = restored {
            let report = features
                .dock
                .restore(&restored.layout.dock, |_| Ok(()), window, cx)?;
            assert!(report.rejected.is_empty());
            assert!(report.admission_errors.is_empty());
        }
        let area = features
            .dock
            .mount()
            .downcast::<gpui_kit::component::dock::DockArea>()
            .ok()
            .unwrap();
        if !resources.spy.lock().unwrap().empty_sessions {
            let target = current_target(&area, cx);
            navigator.update(cx, |pane, _| pane.0 = Some((callbacks, target, area)));
        }
        Ok(features)
    }
}
struct ButtonPane(
    Option<(
        crate::client::MaterialCallbacks,
        gpui_kit::component::dock::NodeId,
        Entity<gpui_kit::component::dock::DockArea>,
    )>,
);
impl Render for ButtonPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            gpui_kit::component::button::Button::new("fixture-new-session")
                .label("Create")
                .on_click(cx.listener(|view, _, window, cx| {
                    let (callback, _, area) = view.0.as_ref().unwrap();
                    let before = area
                        .read(cx)
                        .layout(gpui_kit::component::dock::DockPlacement::Center)
                        .unwrap();
                    let target = before
                        .node_ids()
                        .into_iter()
                        .find(|node| {
                            matches!(
                                before.find_node(*node).unwrap().kind(),
                                gpui_kit::component::dock::PaneRef::Tabs { .. }
                            )
                        })
                        .unwrap();
                    (callback.0)(
                        crate::client::MaterialIntent::NewSession { target },
                        window,
                        cx,
                    );
                    // Registration now completes asynchronously; assertions
                    // belong after the original admission future is observed.
                })),
        )
    }
}
fn summary(id: &str) -> octarium_domain::SessionSummary {
    octarium_domain::SessionSummary {
        id: octarium_domain::SessionId::new(id),
        session_file: None,
        workspace_root: "/selected".into(),
        name: None,
        name_display: None,
        first_message: None,
        last_activity: 1,
        runtime_state: Default::default(),
        unread_activity: false,
    }
}
struct Resources {
    binding: Binding,
    spy: Arc<Mutex<Spy>>,
    preferences: StartupPreferences,
    workspaces: StartupWorkspaces,
    restored: Option<RestoredWorkspace>,
}
impl StartupView for Resources {
    fn syntax_resource_directory(&self) -> Option<std::path::PathBuf> {
        self.spy.lock().unwrap().syntax_directory.clone()
    }
    fn preferences(&self) -> &StartupPreferences {
        &self.preferences
    }
    fn workspaces(&self) -> &StartupWorkspaces {
        &self.workspaces
    }
    fn restored_workspace(
        &self,
        workspace: &octarium_domain::workspace::WorkspaceId,
    ) -> Option<&RestoredWorkspace> {
        self.restored
            .as_ref()
            .filter(|restored| &restored.layout.workspace == workspace)
    }
}
#[derive(Default)]
struct PendingSessionRead {
    result: Option<Result<octarium_domain::SessionSummary, String>>,
    waker: Option<std::task::Waker>,
}
impl PendingSessionRead {
    fn complete(&mut self, result: Result<octarium_domain::SessionSummary, String>) {
        self.result = Some(result);
        if let Some(waker) = self.waker.take() {
            waker.wake();
        }
    }
}
impl SessionRegistration for Resources {
    fn begin_register_new_session(
        &mut self,
        key: &WorkspaceKey,
        ids: &[octarium_domain::SessionId],
        _: Option<octarium_api::commands::SessionInitialState>,
    ) -> Result<SessionRegistrationRead, String> {
        let held = self.spy.lock().unwrap().held_admission.clone();
        if let Some(held) = held {
            self.spy
                .lock()
                .unwrap()
                .inputs
                .push((key.clone(), ids.to_vec()));
            Ok(Box::pin(std::future::poll_fn(move |cx| {
                let mut pending = held.lock().unwrap();
                if let Some(result) = pending.result.take() {
                    std::task::Poll::Ready(result)
                } else {
                    pending.waker = Some(cx.waker().clone());
                    std::task::Poll::Pending
                }
            })))
        } else {
            let result = self.register_new_session(key, ids);
            Ok(Box::pin(async move { result }))
        }
    }
    fn begin_register_agent_session(
        &mut self,
        key: &WorkspaceKey,
        ids: &[octarium_domain::SessionId],
        agent: String,
    ) -> Result<SessionRegistrationRead, String> {
        let backend = {
            let mut spy = self.spy.lock().unwrap();
            spy.inputs.push((key.clone(), ids.to_vec()));
            spy.backend
                .clone()
                .ok_or("atomic creation backend unavailable")?
        };
        let handle = backend
            .command(Command::CreateSessionWithProjectAgent {
                workspace: key.clone(),
                agent,
            })
            .map_err(|error| error.to_string())?;
        let key = key.clone();
        Ok(Box::pin(async move {
            match handle
                .completed()
                .await
                .map_err(|error| error.to_string())?
            {
                CommandResult::SessionCreated(session)
                    if session.workspace == key
                        && session.session == octarium_domain::SessionId::new("created") =>
                {
                    Ok(summary("created"))
                }
                _ => Err("unexpected atomic creation receipt".into()),
            }
        }))
    }
    fn register_new_session(
        &mut self,
        key: &WorkspaceKey,
        ids: &[octarium_domain::SessionId],
    ) -> Result<octarium_domain::SessionSummary, String> {
        let mut spy = self.spy.lock().unwrap();
        spy.inputs.push((key.clone(), ids.to_vec()));
        if spy.fail {
            Err("original admission error".into())
        } else {
            Ok(summary("created"))
        }
    }
}
impl SessionDiscovery for Resources {
    fn begin_discovery(&self) -> Result<Option<Box<dyn DiscoveryRequest<Self>>>, String> {
        Ok(Some(Box::new(LateRequest(self.spy.clone()))))
    }
}
struct LateRequest(Arc<Mutex<Spy>>);
impl DiscoveryRequest<Resources> for LateRequest {
    fn poll(&mut self, _: &Resources) -> Result<Option<DiscoveryReadback>, String> {
        Ok(self.0.lock().unwrap().readback.take())
    }
    fn cancel(&mut self) -> Result<Cancellation, String> {
        Ok(Cancellation::AlreadyCompleted)
    }
}
impl RootStartupResources for Resources {
    type Binding = Binding;
    fn log_diagnostic_snapshot(
        &self,
        logger: &octarium_logging::Logger,
        observation: &octarium_logging::DiagnosticObservation,
    ) {
        if !logger.diagnostic_is_current(observation) {
            return;
        }
        if let Some(writer) = &self.spy.lock().unwrap().diagnostic_writer {
            writer
                .lock()
                .unwrap()
                .log_diagnostic_snapshot(logger, &observation.context());
        }
    }
    fn request_id(&self) -> u64 {
        1
    }
    fn retire(self, _: gpui_kit::BackgroundExecutor) {
        self.spy.lock().unwrap().retired += 1;
    }
    fn selected_binding(&self) -> Option<(&octarium_domain::workspace::WorkspaceId, &Binding)> {
        Some((&self.binding.key.workspace, &self.binding))
    }
}
struct Startup(Resources);
impl crate::ports::StartupPort for Startup {
    type Resources = Resources;
    fn resolve(self, _: u64) -> Resources {
        self.0
    }
}

fn current_target(
    area: &Entity<gpui_kit::component::dock::DockArea>,
    cx: &gpui_kit::App,
) -> gpui_kit::component::dock::NodeId {
    let tree = area
        .read(cx)
        .layout(gpui_kit::component::dock::DockPlacement::Center)
        .unwrap();
    tree.node_ids()
        .into_iter()
        .find(|id| {
            matches!(
                tree.find_node(*id).unwrap().kind(),
                gpui_kit::component::dock::PaneRef::Tabs { .. }
            )
        })
        .unwrap()
}
fn contains_slot(
    host: &octarium_ui_framework::DockHost,
    key: &octarium_domain::workspace::WorkspaceTabKey,
    cx: &gpui_kit::App,
) -> bool {
    fn contains(
        state: &gpui_kit::component::dock::PanelState,
        key: &octarium_domain::workspace::WorkspaceTabKey,
    ) -> bool {
        if let gpui_kit::component::dock::PanelInfo::Panel(value) = &state.info
            && let Ok(octarium_domain::workspace::DecodedPanelPayload::Known(payload)) =
                octarium_domain::workspace::decode_panel_payload(value)
        {
            return &payload.key() == key;
        }
        state.children.iter().any(|child| contains(child, key))
    }
    contains(&host.capture(cx).center, key)
}

/// The retained feature controller owns every close intent. This service fixture
/// supplies original asynchronous receipts, including a live opening snapshot;
/// it never substitutes a controller or resolves a Dock request itself.
struct ClosingBackend {
    service: ServiceId,
    workspace: WorkspaceKey,
    hub: octarium_api::events::EventHub<BackendSnapshot, octarium_api::events::BackendEvent>,
    queue: octarium_api::requests::RequestQueue<Command, CommandResult>,
    receiver: Mutex<octarium_api::requests::RequestReceiver<Command, CommandResult>>,
    opens: std::sync::atomic::AtomicUsize,
    initial_agents: Mutex<Vec<Option<String>>>,
    pending: Mutex<
        std::collections::VecDeque<octarium_api::requests::AdmittedRequest<Command, CommandResult>>,
    >,
}
impl ClosingBackend {
    fn new(active: bool) -> Arc<Self> {
        use octarium_api::{identity::EventCursor, snapshots::*};
        let workspace = WorkspaceKey {
            backend: BackendId::parse("close-integration").unwrap(),
            workspace: octarium_domain::workspace::WorkspaceId::parse("selected").unwrap(),
        };
        let service = ServiceId {
            backend: workspace.backend.clone(),
            epoch: 4,
        };
        let session = SessionSnapshot {
            key: SessionKey {
                workspace: workspace.clone(),
                session: octarium_domain::SessionId::new("anchor"),
            },
            generation: None,
            input_capabilities: None,
            permissions: Vec::new(),
            permission_timeout: None,
            commands: None,
            transition_prepared: false,
            summary: summary("anchor"),
            opening: Some(OpeningSnapshot {
                incarnation: 1,
                history_loading: false,
                history_error: None,
                source_revision: 0,
            }),
            extension_request_version: None,
            editor_text: None,
            queue: vec![],
            queue_state: None,
            revision: 0,
            transcript: octarium_domain::session::provenance::TranscriptSnapshot {
                sources: 0,
                stream: 0,
                active: None,
                retained: None,
                completed: vec![],
            },
            conversation: (&octarium_domain::ConversationState::default()).into(),
            settings: SettingsSnapshot {
                catalog_loaded: true,
                ..Default::default()
            },
            runtime: if active {
                octarium_domain::RuntimeState::Running
            } else {
                octarium_domain::RuntimeState::Idle
            },
        };
        let state = BackendSnapshot {
            terminal_agents: Vec::new(),
            queue_recoveries: Vec::new(),
            cursor: EventCursor {
                service: service.clone(),
                revision: 0,
            },
            registry: RegistrySnapshot {
                projects: vec![],
                workspaces: vec![octarium_domain::workspace::WorkspaceDefinition {
                    id: workspace.workspace.clone(),
                    project_id: octarium_domain::workspace::ProjectId::from_persisted_path(
                        std::path::Path::new("/selected"),
                    )
                    .unwrap(),
                    name: "Fixture workspace".into(),
                    session_ids: vec![],
                }],
            },
            sessions: vec![Arc::new(session)],
        };
        let (queue, receiver) = octarium_api::requests::RequestQueue::bounded(
            service.clone(),
            std::num::NonZeroUsize::new(32).unwrap(),
        );
        Arc::new(Self {
            hub: octarium_api::events::EventHub::new(service.clone(), state),
            service,
            workspace,
            queue,
            receiver: Mutex::new(receiver),
            opens: Default::default(),
            initial_agents: Default::default(),
            pending: Default::default(),
        })
    }
    fn next(&self) -> octarium_api::requests::AdmittedRequest<Command, CommandResult> {
        self.pending
            .lock()
            .unwrap()
            .pop_front()
            .expect("original owner admitted a command")
    }
    fn prepare(&self) -> octarium_api::identity::PreparationToken {
        let request = self.next();
        let Command::PrepareSessionCloseAtBy { session, .. } = request.payload else {
            panic!("expected original preparation")
        };
        let token = octarium_api::identity::PreparationToken {
            service: self.service.clone(),
            sequence: request.completion.id().sequence,
            revision: 1,
        };
        let state = self
            .hub
            .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
            .unwrap()
            .snapshot;
        let lease = state
            .sessions
            .iter()
            .find(|observed| observed.key == session)
            .and_then(|observed| observed.generation)
            .map(|generation| octarium_api::identity::RuntimeLease {
                service: self.service.clone(),
                session: session.clone(),
                generation,
            });
        request
            .completion
            .complete(Ok(CommandResult::SessionClosePrepared {
                token: token.clone(),
                session,
                lease,
            }))
            .unwrap();
        token
    }
}
impl Backend for ClosingBackend {
    fn new_subagent_inspection(
        &self,
        target: octarium_domain::session::subagents::SubagentInspectionTarget,
        lines: usize,
    ) -> Result<octarium_domain::session::subagents::SubagentInspectionRequest, BackendError> {
        use octarium_domain::session::subagents::*;
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let SubagentInspectionTarget::Observation(target) = target;
        Ok(SubagentInspectionRequest::Observation(
            observation::ObservationInspectRequest {
                request_id: format!(
                    "fixture-inspect-{}",
                    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                ),
                target,
                limit: lines,
            },
        ))
    }
    fn new_subagent_steering(
        &self,
        target: octarium_domain::session::subagents::observation::ObservationTarget,
        message: String,
    ) -> Result<
        octarium_domain::session::subagents::observation::ObservationSteerRequest,
        BackendError,
    > {
        static NEXT_CONTROL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Ok(
            octarium_domain::session::subagents::observation::ObservationSteerRequest {
                request_id: format!(
                    "fixture-control-{}",
                    NEXT_CONTROL.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                ),
                target,
                message,
                receipt_only: false,
            },
        )
    }
    fn identity(&self) -> ServiceId {
        self.service.clone()
    }
    fn capabilities(&self) -> Capabilities {
        Controlled(self.service.clone()).capabilities()
    }
    fn command(&self, command: Command) -> Result<RequestHandle<CommandResult>, BackendError> {
        let handle = self.queue.submit(command)?;
        let request = self.receiver.lock().unwrap().try_recv().unwrap();
        assert!(request.completion.begin_execution()?);
        match &request.payload {
            Command::OpenSession { session, .. }
            | Command::OpenSessionAt { session, .. }
            | Command::OpenSessionInitialized { session, .. } => {
                self.opens.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if let Command::OpenSessionInitialized { initial, .. } = &request.payload {
                    self.initial_agents
                        .lock()
                        .unwrap()
                        .push(initial.agent.clone());
                }
                request
                    .completion
                    .complete(Ok(CommandResult::SessionOpened(session.clone())))?;
                // A real OpenSession receipt is accompanied by its owning service
                // observation, including a previously unvisited eligible session.
                let state = self
                    .hub
                    .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)?
                    .snapshot;
                if let Some(observed) = state
                    .sessions
                    .iter()
                    .find(|observed| &observed.key == session)
                    .cloned()
                {
                    self.hub.publish(|_| {
                        octarium_api::events::BackendEvent::SessionChanged(observed)
                    })?;
                }
            }
            Command::Settings {
                intent: octarium_api::commands::SettingsIntent::Refresh,
                ..
            } => {
                request
                    .completion
                    .complete(Ok(CommandResult::Applied { revision: 0 }))?;
            }
            Command::InspectSubagentObservation {
                lease,
                request: inspect,
            } => {
                let mut snapshot = self
                    .hub
                    .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)?
                    .snapshot;
                let session = snapshot
                    .sessions
                    .iter_mut()
                    .find(|session| session.key == lease.session)
                    .unwrap();
                let reply = serde_json::json!({
                    "kind":"octarium.subagents.inspect-reply", "version":1,
                    "requestId":inspect.request_id,"target":inspect.target,"revision":1,
                    "fields":{"task":"available","transcript":"available","output":"absent"},
                    "truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false},
                    "task":"observed task", "messages":[{"role":"assistant", "kind":"text", "text":format!("stream {} {}", inspect.target.identity.run_id, inspect.target.identity.node_id)}]
                });
                Arc::make_mut(session)
                    .conversation
                    .subagent_observation
                    .inspections
                    .push_back(
                        octarium_domain::session::subagents::observation::ObservationInspection {
                            history: None,
                            source: reply.to_string(),
                            reply: serde_json::from_value(reply).unwrap(),
                        },
                    );
                self.hub.replace_snapshot_and_require_resync(|cursor| {
                    snapshot.cursor = cursor.clone();
                    snapshot
                })?;
                request.completion.complete(Ok(
                    CommandResult::ObservationInspectionDispatched {
                        lease: lease.clone(),
                        request: inspect.clone(),
                    },
                ))?;
            }
            Command::CancelSubagentInspection { .. } => {
                request
                    .completion
                    .complete(Ok(CommandResult::Applied { revision: 0 }))?;
            }
            Command::SetProjectAgent { .. }
            | Command::CreateSessionWithProjectAgent { .. }
            | Command::PrepareSessionCloseAtBy { .. }
            | Command::CancelSessionClose { .. }
            | Command::CommitSessionClose { .. }
            | Command::PromptWithImages { .. }
            | Command::SteerSubagentObservation { .. } => {
                self.pending.lock().unwrap().push_back(request)
            }
            _ => panic!("unexpected service command: {:?}", request.payload),
        }
        Ok(handle)
    }
    fn query(&self, _: Query) -> Result<RequestHandle<QueryResult>, BackendError> {
        Err(BackendError::new(
            ErrorCode::Busy,
            "original completion remains pending",
        ))
    }
    fn snapshot_subscribe(
        &self,
        _: Vec<ResourceKey>,
        wake: Option<Wake>,
    ) -> Result<SnapshotSubscription, BackendError> {
        let bootstrap = self
            .hub
            .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), wake)?;
        let mut snapshot = bootstrap.snapshot;
        snapshot.cursor = bootstrap.cursor;
        Ok(SnapshotSubscription {
            snapshot,
            subscription: bootstrap.subscription,
        })
    }
    fn cancel(&self, _: &RequestId) -> Result<Cancellation, BackendError> {
        Ok(Cancellation::TooLate)
    }
}

type MountedApp<'a> = (
    Entity<AppView<Resources, TerminalFixture>>,
    Arc<Mutex<Spy>>,
    &'a mut gpui_kit::VisualTestContext,
);

fn mounted_app(
    cx: &mut TestAppContext,
    backend: Arc<ClosingBackend>,
    terminal: Option<Arc<TerminalFixture>>,
) -> MountedApp<'_> {
    mounted_app_with_empty(cx, backend, terminal, false)
}
fn mounted_app_with_empty(
    cx: &mut TestAppContext,
    backend: Arc<ClosingBackend>,
    terminal: Option<Arc<TerminalFixture>>,
    empty_sessions: bool,
) -> MountedApp<'_> {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let spy = Arc::new(Mutex::new(Spy {
        empty_sessions,
        backend: Some(backend.clone()),
        terminal,
        ..Default::default()
    }));
    let resources = Resources {
        binding: Binding {
            key: backend.workspace.clone(),
        },
        spy: spy.clone(),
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
            projects: vec![],
            workspaces: vec![],
            navigation: Navigation {
                project_order: vec![],
                workspace_order: vec![],
                active_workspace: Some(backend.workspace.workspace.clone()),
            },
        },
    };
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let pane = cx.new(|_| ButtonPane(None));
        let settings = cx.new(|_| SettingsView::new(|_, _, _| {}));
        let shell = cx.new(|cx| {
            ShellView::new(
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
        let root = cx.new(|cx| {
            AppView::<Resources, TerminalFixture>::new(
                shell,
                settings,
                || octarium_domain::settings::locale::SupportedLocale::EnUs,
                window,
                cx,
            )
        });
        root.update(cx, |root, cx| {
            root.begin_startup(1, Startup(resources), window, cx)
        });
        *slot.borrow_mut() = Some(root.clone());
        gpui_kit::component::Root::new(root, window, cx)
    });
    cx.run_until_parked();
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(1000.)));
    let root = slot.borrow().as_ref().unwrap().clone();
    root.update_in(cx, |root, window, cx| root.poll_hosting(window, cx));
    (root, spy, cx)
}
/// The dock title control reveals its close command on pointer entry; tests
/// must enter the tab before clicking, exactly like an operator moving the
/// pointer onto the tab.
fn click_tab_close(
    window: &mut gpui_kit::Window,
    panel: gpui_kit::EntityId,
    cx: &mut gpui_kit::App,
) {
    use gpui_kit::test::TestWindowExt as _;
    window.render_frame(cx);
    window.hover(("framework-tab-title", panel), cx);
    window.render_frame(cx);
    window.click(("framework-tab-close", panel), cx);
}

fn poll_app(
    root: &Entity<AppView<Resources, TerminalFixture>>,
    cx: &mut gpui_kit::VisualTestContext,
) {
    root.update_in(cx, |root, _, cx| root.poll_terminals(cx));
    root.update_in(cx, |root, window, cx| root.poll_hosting(window, cx));
    cx.update(|window, cx| window.render_frame(cx));
}

fn terminal_runtime() -> Arc<TerminalFixture> {
    Arc::new(TerminalFixture {
        writes: Default::default(),
        term: Mutex::new(alacritty_terminal::Term::new(
            alacritty_terminal::term::Config::default(),
            &octarium_ui_terminal::runtime::TerminalSize::default(),
            super::startup_controls::Events,
        )),
        requests: Default::default(),
        starts: Default::default(),
        exited: Default::default(),
        reaped: Default::default(),
        restore_requests: Default::default(),
        agent: Default::default(),
        agent_revision: Default::default(),
    })
}
fn mount_test_terminal(
    root: &Entity<AppView<Resources, TerminalFixture>>,
    id: &octarium_domain::workspace::WorkspaceTerminalId,
    cx: &mut gpui_kit::VisualTestContext,
) {
    root.update_in(cx, |root, window, cx| {
        let area = root
            .selected
            .as_ref()
            .unwrap()
            .dock
            .mount()
            .downcast::<gpui_kit::component::dock::DockArea>()
            .ok()
            .unwrap();
        let target = current_target(&area, cx);
        root.mount_terminal(id.clone(), terminals::Placement::New(target), window, cx)
            .unwrap();
    });
    cx.run_until_parked();
    poll_app(root, cx);
}

struct PendingSessionCommit {
    command: octarium_api::requests::AdmittedRequest<Command, CommandResult>,
    intent: octarium_ui_sessions::CloseIntentKey,
    host_request: octarium_ui_framework::CloseRequest,
    registration: octarium_ui_framework::PanelRegistration,
}

/// Enter the production painted Close/Confirm path and hold the original
/// service receipt. Tests below vary placement only after commit admission.
fn pending_session_commit(
    root: &Entity<AppView<Resources, TerminalFixture>>,
    backend: &ClosingBackend,
    cx: &mut gpui_kit::VisualTestContext,
) -> PendingSessionCommit {
    let id = octarium_domain::SessionId::new("anchor");
    let panel = root.read_with(cx, |root, _| {
        root.selected.as_ref().unwrap().sessions.panel(&id).unwrap()
    });
    cx.update(|window, cx| {
        click_tab_close(window, panel.entity_id(), cx);
    });
    poll_app(root, cx);
    let token = backend.prepare();
    poll_app(root, cx);
    cx.update(|window, cx| window.click("session-close-confirm", cx));
    // Capture the original registration before the next hosting pass dismisses
    // it. The tests can then race layout changes with local UI retirement.
    let command = backend.next();
    assert!(
        matches!(&command.payload, Command::CommitSessionClose { token: original } if original == &token)
    );
    let (intent, host_request, registration) = root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert_eq!(features.session_closes.len(), 1);
        let close = &features.session_closes[0];
        assert!(!close.decision);
        assert!(
            !features
                .sessions
                .read()
                .backend_close_completed(&close.intent)
        );
        assert!(features.dock.is_close_current(&close.request, cx));
        assert!(features.dock.is_mounted(&close.registration, cx));
        (
            close.intent.clone(),
            close.request.clone(),
            close.registration.clone(),
        )
    });
    PendingSessionCommit {
        command,
        intent,
        host_request,
        registration,
    }
}

// Review rework: these fixtures enter through the real captured WindowHost request.
impl ClientPreferencesWriter for Resources {
    fn schedule_preferences(&mut self, preferences: Preferences) -> Result<u64, String> {
        let mut spy = self.spy.lock().unwrap();
        spy.preferences.push(preferences);
        if spy.fail_preferences {
            Err("final preferences refused".into())
        } else {
            Ok(1)
        }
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
impl ClientWriteEvents for Resources {
    fn drain_client_events(&mut self) -> Vec<ClientWriteEvent> {
        Vec::new()
    }
}
impl WorkspaceCaptureWriter for Resources {
    fn schedule_workspace_capture(&mut self, capture: WorkspaceCapture) -> Result<u64, String> {
        self.spy.lock().unwrap().workspace_captures.push(capture);
        Ok(1)
    }
}
impl NativeWindowResources for Resources {
    fn remove_navigation(
        &mut self,
        request: &NavigationRemoval,
        _: std::time::Instant,
    ) -> Result<(), crate::client::NavigationRemovalFailure> {
        self.spy.lock().unwrap().navigation_removals += 1;
        if let Some(effect_uncertain) = self.spy.lock().unwrap().navigation_removal_failure {
            return Err(crate::client::NavigationRemovalFailure {
                error: "injected removal failure".into(),
                effect_uncertain,
            });
        }
        self.workspaces
            .workspaces
            .retain(|w| !request.workspaces.iter().any(|r| r.id == w.id));
        self.workspaces
            .navigation
            .workspace_order
            .retain(|id| !request.workspaces.iter().any(|w| &w.id == id));
        Ok(())
    }
    fn hold_close_admission(&mut self, deadline: std::time::Instant) -> Result<(), String> {
        let mut spy = self.spy.lock().unwrap();
        spy.native_deadline = Some(deadline);
        if spy.fail_native_admission {
            Err("controlled precommit refusal".into())
        } else {
            Ok(())
        }
    }
    fn hold_close_admission_classified(
        &mut self,
        deadline: std::time::Instant,
    ) -> Result<(), crate::client::CloseFailure> {
        self.hold_close_admission(deadline).map_err(|detail| {
            crate::client::CloseFailure::new(
                ClosePhase::Admission,
                CloseFailureReason::Busy,
                detail,
            )
        })
    }
    fn retire_window_classified(
        self,
        executor: gpui_kit::BackgroundExecutor,
        deadline: std::time::Instant,
    ) -> std::sync::mpsc::Receiver<Result<(), crate::client::CloseFailure>> {
        let fail = self.spy.lock().unwrap().classified_retirement_failure;
        let original = self.retire_window(executor, deadline);
        let result = original.try_recv().unwrap();
        let (send, receive) = std::sync::mpsc::channel();
        send.send(if fail {
            Err(crate::client::CloseFailure::new(
                ClosePhase::Writers,
                CloseFailureReason::FinalizationFailed,
                "PRIVATE_FINALIZATION_SENTINEL".into(),
            ))
        } else {
            result.map_err(|detail| {
                crate::client::CloseFailure::new(
                    ClosePhase::Retirement,
                    CloseFailureReason::Unknown,
                    detail,
                )
            })
        })
        .unwrap();
        receive
    }
    fn cancel_close_admission(&mut self) {
        self.spy.lock().unwrap().native_cancelled += 1;
    }
    fn retire_window(
        self,
        _: gpui_kit::BackgroundExecutor,
        deadline: std::time::Instant,
    ) -> std::sync::mpsc::Receiver<Result<(), String>> {
        let mut spy = self.spy.lock().unwrap();
        spy.retirement_deadline = Some(deadline);
        assert!(deadline >= spy.native_deadline.unwrap());
        spy.native_retired += 1;
        let (send, receive) = std::sync::mpsc::channel();
        send.send(Ok(())).unwrap();
        receive
    }
}
type MountedNativeApp = (
    Entity<AppView<Resources, TerminalFixture>>,
    octarium_ui_framework::WindowHost,
    Arc<Mutex<Spy>>,
    gpui_kit::VisualTestContext,
);
fn mounted_native_app(
    cx: &mut TestAppContext,
    backend: Arc<ClosingBackend>,
    terminal: Option<Arc<TerminalFixture>>,
) -> MountedNativeApp {
    mounted_native_app_with_files(cx, backend, terminal, None)
}
fn mounted_native_app_with_files(
    cx: &mut TestAppContext,
    backend: Arc<ClosingBackend>,
    terminal: Option<Arc<TerminalFixture>>,
    files: Option<Arc<dyn octarium_ui_files::client::FilePolicyFactory>>,
) -> MountedNativeApp {
    mounted_native_app_with_syntax(cx, backend, terminal, files, None)
}
fn mounted_native_app_with_syntax(
    cx: &mut TestAppContext,
    backend: Arc<ClosingBackend>,
    terminal: Option<Arc<TerminalFixture>>,
    files: Option<Arc<dyn octarium_ui_files::client::FilePolicyFactory>>,
    syntax_directory: Option<std::path::PathBuf>,
) -> MountedNativeApp {
    mounted_native_app_logged(cx, backend, terminal, files, syntax_directory, None)
}
fn mounted_native_app_logged(
    cx: &mut TestAppContext,
    backend: Arc<ClosingBackend>,
    terminal: Option<Arc<TerminalFixture>>,
    files: Option<Arc<dyn octarium_ui_files::client::FilePolicyFactory>>,
    syntax_directory: Option<std::path::PathBuf>,
    logger: Option<octarium_logging::Logger>,
) -> MountedNativeApp {
    mounted_native_app_composed(
        cx,
        backend,
        terminal,
        files,
        syntax_directory,
        logger,
        None,
        None,
    )
}
#[allow(clippy::too_many_arguments)]
fn mounted_native_app_composed(
    cx: &mut TestAppContext,
    backend: Arc<ClosingBackend>,
    terminal: Option<Arc<TerminalFixture>>,
    files: Option<Arc<dyn octarium_ui_files::client::FilePolicyFactory>>,
    syntax_directory: Option<std::path::PathBuf>,
    logger: Option<octarium_logging::Logger>,
    actual_backend: Option<BackendHandle>,
    diagnostic_writer: Option<Arc<Mutex<octarium_store::persistence::ClientPreferenceCoordinator>>>,
) -> MountedNativeApp {
    use std::{cell::RefCell, rc::Rc};
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        cx.set_reduce_motion(true);
    });
    let initial_summary = actual_backend
        .as_ref()
        .and_then(|backend| backend.snapshot_subscribe(vec![], None).ok())
        .and_then(|snapshot| {
            snapshot
                .snapshot
                .sessions
                .first()
                .map(|session| session.summary.clone())
        });
    let spy = Arc::new(Mutex::new(Spy {
        initial_summary,
        backend: Some(actual_backend.unwrap_or_else(|| backend.clone())),
        diagnostic_writer,
        terminal,
        files,
        syntax_directory,
        ..Default::default()
    }));
    let resources = Resources {
        binding: Binding {
            key: backend.workspace.clone(),
        },
        spy: spy.clone(),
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
            projects: vec![],
            workspaces: vec![],
            navigation: Navigation {
                project_order: vec![],
                workspace_order: vec![],
                active_workspace: Some(backend.workspace.workspace.clone()),
            },
        },
    };
    let captured = Rc::new(RefCell::new(
        None::<(
            octarium_ui_framework::WindowHost,
            gpui_kit::WeakEntity<AppView<Resources, TerminalFixture>>,
        )>,
    ));
    let sink = captured.clone();
    let (host, root) = cx.update(|cx| {
        crate::launch::open_app(
            cx,
            Rc::new(move |request, window, cx| {
                let state = sink.borrow();
                let (host, root) = state.as_ref().unwrap();
                root.update(cx, |root, cx| {
                    root.request_native_close(host.clone(), request, window, cx)
                })
                .unwrap();
            }),
            move |_, window, cx| {
                let pane = cx.new(|_| ButtonPane(None));
                let settings = cx.new(|_| SettingsView::new(|_, _, _| {}));
                let shell = cx.new(|cx| {
                    ShellView::new(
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
                let root = cx.new(|cx| {
                    AppView::<Resources, TerminalFixture>::new(
                        shell,
                        settings,
                        || octarium_domain::settings::locale::SupportedLocale::EnUs,
                        window,
                        cx,
                    )
                });
                root.update(cx, |root, cx| {
                    root.set_logger(logger.clone());
                    root.begin_startup(1, Startup(resources), window, cx)
                });
                root
            },
        )
        .unwrap()
    });
    *captured.borrow_mut() = Some((host.clone(), root.downgrade()));
    cx.run_until_parked();
    let mut visual = gpui_kit::VisualTestContext::from_window(host.window(), cx);
    visual.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(1000.)));
    poll_app(&root, &mut visual);
    (root, host, spy, visual)
}
fn poll_native_root(
    root: &Entity<AppView<Resources, TerminalFixture>>,
    cx: &mut gpui_kit::VisualTestContext,
) {
    root.update_in(cx, |root, window, cx| {
        root.poll_hosting(window, cx);
        if let Some(tick) = root.native_tick {
            tick(root, window, cx);
        }
    });
}

fn rework_identity(
    id: &octarium_domain::SessionId,
) -> octarium_domain::session::subagents::observation::ObservationIdentity {
    octarium_domain::session::subagents::observation::ObservationIdentity {
        owner_session_uuid: id.0.clone(),
        provider_id: "p".into(),
        run_id: "r".into(),
        node_id: "opaque".into(),
    }
}
fn rework_publish_tree(backend: &ClosingBackend, id: &str, label: &str) {
    use octarium_domain::session::subagents::{SubagentState, observation::*};
    let id = octarium_domain::SessionId::new(id);
    let mut snapshot = backend
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
        .unwrap()
        .snapshot;
    let mut session = snapshot
        .sessions
        .iter()
        .find(|s| s.key.session == id)
        .unwrap_or(&snapshot.sessions[0])
        .clone();
    let value = Arc::make_mut(&mut session);
    value.key.session = id.clone();
    value.summary = summary(&id.0);
    value.conversation.subagent_observation.snapshot = Some(ObservationSnapshot {
        inventory_mode: None,
        kind: OBSERVATION_KIND.into(),
        version: 1,
        owner_session_uuid: id.0.clone(),
        epoch: "captured".into(),
        revision: 1,
        coverage: ObservationCoverage {
            complete: true,
            modes: vec![],
            limitations: vec![],
        },
        roots: vec![ObservationNode {
            identity: rework_identity(&id),
            parent: None,
            kind: ObservationNodeKind::Agent,
            label: label.into(),
            state: SubagentState::Complete,
            mode: None,
            execution: None,
            detached: false,
            workflow_key: None,
            predecessor: None,
            context: None,
            runner: None,
            freshness: Some(ObservationFreshness::LastKnown),
            controls: None,
            started_at: None,
            updated_at: None,
            ended_at: None,
            activity: None,
            host_step: None,
            children: vec![],
        }],
        active_executions: 0,
        omitted: ObservationOmitted {
            roots: 0,
            nodes: 0,
            history: 0,
        },
        history_error: None,
    });
    value.conversation.subagent_observation.connected = false;
    snapshot.sessions.retain(|s| s.key.session != id);
    snapshot.sessions.push(session);
    backend
        .hub
        .replace_snapshot_and_require_resync(|cursor| {
            snapshot.cursor = cursor.clone();
            snapshot
        })
        .unwrap();
}

type ReworkBrowser<'a> = (
    Entity<AppView<Resources, TerminalFixture>>,
    Entity<octarium_ui_subagents::SubagentsBrowser>,
    Arc<ClosingBackend>,
    &'a mut gpui_kit::VisualTestContext,
);
fn rework_browser_with_b(cx: &mut TestAppContext) -> ReworkBrowser<'_> {
    let backend = ClosingBackend::new(false);
    rework_publish_tree(&backend, "anchor", "A child");
    rework_publish_tree(&backend, "B", "B child");
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let browser = root.update_in(cx, |root, window, cx| {
        let scope = root.selected_scope.clone().unwrap();
        root.pending_eligible.push((
            scope,
            vec![SessionCapture {
                id: octarium_domain::SessionId::new("B"),
                summary: summary("B"),
                prompt: "B original draft".into(),
                displayed: None,
            }],
        ));
        root.drain_eligible(window, cx);
        let f = root.selected.as_mut().unwrap();
        f.open_workspace_subagents(window, cx).unwrap();
        assert!(
            !f.subagents
                .overviews
                .contains_key(&octarium_domain::SessionId::new("B"))
        );
        f.subagents.browser.as_ref().unwrap().clone()
    });
    (root, browser, backend, cx)
}
