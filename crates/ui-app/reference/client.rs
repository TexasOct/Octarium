//! UI commands translated by Desktop into its activated client writer.
use octarium_domain::{
    settings::{
        appearance::{AppearancePreference, ThemePreset},
        fonts::FontPreferences,
        syntax::SyntaxThemePatch,
    },
    workspace::{ProjectId, WorkspaceId},
};

/// An ordinary client preference edit, without a persisted document version.
#[derive(Clone, Debug, PartialEq)]
pub struct Preferences {
    pub appearance: AppearancePreference,
    pub theme_preset: ThemePreset,
    pub locale_override: Option<String>,
}

/// Readable startup settings supplied after Desktop's canonical store
/// validation. This view grants no persistence or activation authority.
#[derive(Clone, Debug)]
pub struct StartupPreferences {
    pub preferences: Preferences,
    pub fonts: FontPreferences,
    pub syntax: octarium_domain::settings::syntax::SyntaxThemePreferences,
    pub diagnostic: Option<String>,
    pub metadata_changed: bool,
}

/// Navigation within the writer's captured backend. Desktop supplies identity
/// from that owner rather than accepting a caller-invented generation.
#[derive(Clone, Debug)]
pub struct Navigation {
    pub project_order: Vec<ProjectId>,
    pub workspace_order: Vec<WorkspaceId>,
    pub active_workspace: Option<WorkspaceId>,
}

/// Each call patches only its named preference surface. Missing activated
/// authority is an error, preserving the original settings save-failure path.
pub trait ClientPreferencesWriter {
    fn schedule_preferences(&mut self, preferences: Preferences) -> Result<u64, String>;
    fn schedule_fonts(&mut self, fonts: FontPreferences) -> Result<u64, String>;
    fn schedule_syntax_theme(&mut self, patch: SyntaxThemePatch) -> Result<u64, String>;
    fn schedule_navigation(&mut self, navigation: Navigation) -> Result<u64, String>;
}

/// Completion feedback from the same activated writer. Store paths stay with
/// Desktop; the application uses failures to display the existing save error.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ClientWriteEvent {
    Persisted { revision: u64 },
    Failed { revision: u64, error: String },
}

/// A separate capability keeps ordinary patching usable while requiring the
/// host to retain observable asynchronous persistence failures.
pub trait ClientWriteEvents {
    fn drain_client_events(&mut self) -> Vec<ClientWriteEvent>;
}

/// Live geometry captured from the retained Workspace and Files views. Desktop
/// converts the existing Kit carrier with its canonical dock adapter.
#[derive(Clone)]
pub struct WorkspaceLayoutCapture {
    pub workspace: WorkspaceId,
    pub dock: gpui_kit::component::dock::DockAreaState,
    pub expanded_paths: Vec<octarium_domain::workspace::WorkspaceFileId>,
    pub session_width: f32,
    pub session_visible: bool,
    pub files_width: f32,
    pub files_visible: bool,
}

/// Raw live presentation. Desktop applies the existing canonical bounds and
/// history merge against its prior record; absence here does not delete a tab.
#[derive(Clone, Debug)]
pub struct SessionCapture {
    pub id: octarium_domain::SessionId,
    pub summary: octarium_domain::SessionSummary,
    pub prompt: String,
    pub displayed: Option<octarium_api::snapshots::Selection>,
}

#[derive(Clone)]
pub struct WorkspaceCapture {
    pub layout: WorkspaceLayoutCapture,
    pub sessions: Vec<SessionCapture>,
}

/// Desktop retains canonical prior records and registered session ownership.
/// It derives open IDs from the actual Kit dump, keeps prior open-but-released
/// records, and overlays observations before canonical validation/scheduling.
pub trait WorkspaceCaptureWriter {
    fn schedule_workspace_capture(&mut self, capture: WorkspaceCapture) -> Result<u64, String>;
}

/// Readable validated registry/navigation portion of startup. Activation and
/// one-shot repaired-owner recovery remain capabilities of Desktop's owner.
pub struct StartupWorkspaces {
    pub projects: Vec<octarium_domain::workspace::ProjectMetadata>,
    pub workspaces: Vec<octarium_domain::workspace::WorkspaceDefinition>,
    pub navigation: Navigation,
}

pub trait StartupView {
    /// Application-global resources live beside metadata, independently of a workspace.
    fn syntax_resource_directory(&self) -> Option<std::path::PathBuf> {
        None
    }
    fn preferences(&self) -> &StartupPreferences;
    fn workspaces(&self) -> &StartupWorkspaces;
    fn restored_workspace(&self, workspace: &WorkspaceId) -> Option<&RestoredWorkspace>;
}

/// Validated restore readback; history eligibility remains with Desktop.
pub struct RestoredWorkspace {
    pub layout: WorkspaceLayoutCapture,
    pub sessions: Vec<SessionCapture>,
}

pub use crate::hosting::SelectedFeatures;

#[derive(Clone)]
pub enum MaterialIntent {
    Navigation(octarium_ui_workspace::navigation::NavigationIntent),
    NewSession {
        target: gpui_kit::component::dock::NodeId,
    },
    NewTerminal {
        target: gpui_kit::component::dock::NodeId,
    },
    NewTerminalAgent {
        target: gpui_kit::component::dock::NodeId,
        kind: octarium_api::terminal_agents::TerminalAgentKind,
    },
}

/// Application creation intents; the captured target is revalidated before
/// asking the original resource owner to admit work.
type MaterialIntentSink = dyn Fn(MaterialIntent, &mut gpui_kit::Window, &mut gpui_kit::App);
#[derive(Clone)]
pub struct MaterialCallbacks(pub std::rc::Rc<MaterialIntentSink>);

/// Native partitions actual scoped discovery using canonical ownership; Root
/// retains the full UI index independently of retained/open session resources.
pub struct DiscoveredCatalog {
    pub owned: Vec<octarium_domain::SessionSummary>,
    pub unowned: Vec<octarium_domain::SessionSummary>,
}
pub type CatalogSink = std::rc::Rc<dyn Fn(DiscoveredCatalog, &mut gpui_kit::App)>;

pub struct DiscoveryReadback {
    pub catalog: DiscoveredCatalog,
    pub eligible: Vec<SessionCapture>,
}

/// Finite phases shared by native close owners; raw error text is never metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClosePhase {
    Preparation,
    Admission,
    Files,
    Sessions,
    Publication,
    Terminals,
    Owner,
    Writers,
    Retirement,
}
impl ClosePhase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Preparation => "preparation",
            Self::Admission => "admission",
            Self::Files => "files",
            Self::Sessions => "sessions",
            Self::Publication => "publication",
            Self::Terminals => "terminals",
            Self::Owner => "owner",
            Self::Writers => "writers",
            Self::Retirement => "retirement",
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CloseFailureReason {
    Unknown,
    Busy,
    DeadlineExceeded,
    WorkerFailed,
    Disconnected,
    Rejected,
    Closed,
    FinalizationFailed,
    Unavailable,
    Superseded,
    ReadFailed,
    WriteFailed,
    PartialTeardown,
}
impl CloseFailureReason {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Busy => "busy",
            Self::DeadlineExceeded => "deadline_exceeded",
            Self::WorkerFailed => "worker_failed",
            Self::Disconnected => "disconnected",
            Self::Rejected => "rejected",
            Self::Closed => "closed",
            Self::FinalizationFailed => "finalization_failed",
            Self::Unavailable => "unavailable",
            Self::Superseded => "superseded",
            Self::ReadFailed => "read_failed",
            Self::WriteFailed => "write_failed",
            Self::PartialTeardown => "partial_teardown",
        }
    }
    pub fn from_backend_code(code: octarium_api::ErrorCode) -> Self {
        match code {
            octarium_api::ErrorCode::DeadlineExceeded => Self::DeadlineExceeded,
            octarium_api::ErrorCode::WorkerFailed => Self::WorkerFailed,
            octarium_api::ErrorCode::Busy => Self::Busy,
            octarium_api::ErrorCode::Closed => Self::Closed,
            octarium_api::ErrorCode::StaleService
            | octarium_api::ErrorCode::StaleGeneration
            | octarium_api::ErrorCode::StaleRevision => Self::Superseded,
            octarium_api::ErrorCode::ReadFailed => Self::ReadFailed,
            octarium_api::ErrorCode::WriteFailed => Self::WriteFailed,
            octarium_api::ErrorCode::PartialTeardown => Self::PartialTeardown,
            octarium_api::ErrorCode::Rejected => Self::Rejected,
            _ => Self::Unknown,
        }
    }
}
/// Safe close metadata travels beside unchanged business error text.
#[derive(Clone, Debug)]
pub struct CloseFailure {
    phase: ClosePhase,
    reason: CloseFailureReason,
    detail: String,
}
impl CloseFailure {
    pub fn new(phase: ClosePhase, reason: CloseFailureReason, detail: String) -> Self {
        Self {
            phase,
            reason,
            detail,
        }
    }
    pub fn phase(&self) -> ClosePhase {
        self.phase
    }
    pub fn reason(&self) -> CloseFailureReason {
        self.reason
    }
    pub fn into_detail(self) -> String {
        self.detail
    }
}
/// Native close retains the original resources until all admitted physical
/// cleanup and both writer finalizations settle under one absolute deadline.
pub trait NativeWindowResources:
    crate::RootStartupResources + ClientPreferencesWriter + ClientWriteEvents + WorkspaceCaptureWriter
{
    /// Runs only on the background executor with the original resource bundle.
    fn navigate(&mut self, _operation: NavigationOperation) -> Result<NavigationOutcome, String> {
        Err("Navigation is unavailable for this resource owner".into())
    }
    fn capture_navigation_removal(&self, _request: &mut NavigationRemoval) -> Result<(), String> {
        Ok(())
    }
    fn remove_navigation(
        &mut self,
        _request: &NavigationRemoval,
        _deadline: std::time::Instant,
    ) -> Result<(), NavigationRemovalFailure> {
        Err(NavigationRemovalFailure::before_effect(
            "Workspace removal is unavailable for this resource owner",
        ))
    }
    fn hold_close_admission(&mut self, deadline: std::time::Instant) -> Result<(), String>;
    fn hold_close_admission_classified(
        &mut self,
        deadline: std::time::Instant,
    ) -> Result<(), CloseFailure> {
        self.hold_close_admission(deadline).map_err(|detail| {
            CloseFailure::new(ClosePhase::Admission, CloseFailureReason::Unknown, detail)
        })
    }
    fn cancel_close_admission(&mut self);
    fn retire_window_classified(
        self,
        executor: gpui_kit::BackgroundExecutor,
        deadline: std::time::Instant,
    ) -> std::sync::mpsc::Receiver<Result<(), CloseFailure>>
    where
        Self: Sized,
    {
        let original = self.retire_window(executor.clone(), deadline);
        let (send, receive) = std::sync::mpsc::channel();
        let worker = executor.clone();
        executor
            .spawn(async move {
                loop {
                    match original.try_recv() {
                        Ok(result) => {
                            let _ = send.send(result.map_err(|detail| {
                                CloseFailure::new(
                                    ClosePhase::Retirement,
                                    CloseFailureReason::Unknown,
                                    detail,
                                )
                            }));
                            break;
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            let _ = send.send(Err(CloseFailure::new(
                                ClosePhase::Retirement,
                                CloseFailureReason::Disconnected,
                                "native cleanup disconnected".into(),
                            )));
                            break;
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            worker.timer(std::time::Duration::from_millis(2)).await
                        }
                    }
                }
            })
            .detach();
        receive
    }
    fn retire_window(
        self,
        executor: gpui_kit::BackgroundExecutor,
        deadline: std::time::Instant,
    ) -> std::sync::mpsc::Receiver<Result<(), String>>;
}

#[derive(Clone)]
pub struct NavigationRemoval {
    pub authority: Option<octarium_api::commands::CapturedRegistryAuthority>,
    pub workspaces: Vec<octarium_domain::workspace::WorkspaceDefinition>,
    pub project: Option<octarium_domain::workspace::ProjectMetadata>,
}

#[derive(Debug)]
pub struct NavigationRemovalFailure {
    pub error: String,
    pub effect_uncertain: bool,
}
impl NavigationRemovalFailure {
    pub fn before_effect(error: impl Into<String>) -> Self {
        Self {
            error: error.into(),
            effect_uncertain: false,
        }
    }
}

/// Owns the original producer request; polling validates against the same
/// original resources, without exposing their mutable authority.
pub trait DiscoveryRequest<R>: 'static {
    fn poll(&mut self, resources: &R) -> Result<Option<DiscoveryReadback>, String>;
    fn cancel(&mut self) -> Result<octarium_api::Cancellation, String>;
}

/// Session-free project settings read. The application runs this future on its
/// background executor; constructing it must not acquire/create a workspace.
pub type ProjectSettingsRead = std::pin::Pin<
    Box<
        dyn std::future::Future<Output = Result<octarium_api::snapshots::SettingsSnapshot, String>>
            + Send,
    >,
>;
pub type ProjectSettingsReader =
    std::sync::Arc<dyn Fn(ProjectId) -> ProjectSettingsRead + Send + Sync>;

/// Side-effect-free catalog access for an explicit agent or project default.
/// Work runs on the application background executor, never during rendering.
pub type ProjectAgentSelection = std::sync::Arc<
    dyn Fn(
            ProjectId,
            String,
        )
            -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send>>
        + Send
        + Sync,
>;

pub type ProjectAgentSettingsReader =
    std::sync::Arc<dyn Fn(ProjectId, Option<String>) -> ProjectSettingsRead + Send + Sync>;

pub trait SessionDiscovery: Sized + 'static {
    fn project_agent_selection(&self) -> Option<ProjectAgentSelection> {
        None
    }
    fn project_agent_settings_reader(&self) -> Option<ProjectAgentSettingsReader> {
        let reader = self.project_settings_reader()?;
        Some(std::sync::Arc::new(move |project, _agent| reader(project)))
    }
    fn project_settings_reader(&self) -> Option<ProjectSettingsReader> {
        None
    }

    fn begin_discovery(&self) -> Result<Option<Box<dyn DiscoveryRequest<Self>>>, String>;
}

/// Native supplies the exact scoped services/factories to existing feature
/// constructors. No mutable backend owner is exposed to the root.
pub trait SelectedBinding<R> {
    fn workspace_root(&self) -> &std::path::Path;
    type TerminalFactory: octarium_ui_terminal::runtime::TerminalFactory;
    fn terminal_factory(
        &self,
        resources: &R,
        terminal: &octarium_domain::workspace::WorkspaceTerminalId,
    ) -> Result<Self::TerminalFactory, String>;
    fn construct_selected(
        &self,
        resources: &R,
        restored: Option<&RestoredWorkspace>,
        callbacks: MaterialCallbacks,
        catalog: CatalogSink,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::App,
    ) -> Result<SelectedFeatures, String>;
}

pub type SessionRegistrationRead = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<octarium_domain::SessionSummary, String>> + Send>,
>;

pub trait SessionRegistration {
    /// Adopt only the already admitted identity into the host's presentation cache.
    fn adopt_registered_session(
        &mut self,
        _workspace: &octarium_api::WorkspaceKey,
        _summary: &octarium_domain::SessionSummary,
    ) -> Result<(), String> {
        Ok(())
    }
    /// Capture admission only; production persistence executes off the UI thread.
    fn begin_register_new_session(
        &mut self,
        workspace: &octarium_api::WorkspaceKey,
        occupied: &[octarium_domain::SessionId],
        _initial: Option<octarium_api::commands::SessionInitialState>,
    ) -> Result<SessionRegistrationRead, String> {
        let result = self.register_new_session(workspace, occupied);
        Ok(Box::pin(async move { result }))
    }
    /// Atomically creates a fresh session and changes its project's default
    /// agent. Unsupported hosts must refuse, never fall back to separate writes.
    fn begin_register_agent_session(
        &mut self,
        _workspace: &octarium_api::WorkspaceKey,
        _occupied: &[octarium_domain::SessionId],
        _agent: String,
    ) -> Result<SessionRegistrationRead, String> {
        Err("Atomic project agent creation is unavailable".into())
    }
    fn register_new_session(
        &mut self,
        workspace: &octarium_api::WorkspaceKey,
        occupied: &[octarium_domain::SessionId],
    ) -> Result<octarium_domain::SessionSummary, String>;
}

/// Durable registry work and retained acquisition; ordinary selection never releases.
#[derive(Clone, Debug)]
pub enum NavigationOperation {
    Select(WorkspaceId),
    AddProject(std::path::PathBuf),
    /// Registers the guided draft's workspace under the name the first prompt
    /// resolved, so creation happens only after the user starts a session.
    NewWorkspace {
        project: ProjectId,
        name: String,
    },
    Rename {
        target: octarium_ui_workspace::navigation::NavigationRenameTarget,
        name: String,
    },
}

/// What a completed navigation registered beyond selecting a workspace.
#[derive(Clone, Debug, Default)]
pub struct NavigationOutcome {
    /// A project this operation registered. It owns no workspace yet; the
    /// guided page names and registers the first one.
    pub added_project: Option<ProjectId>,
}

impl NavigationOutcome {
    pub fn added_project(project: ProjectId) -> Self {
        Self {
            added_project: Some(project),
        }
    }
}
