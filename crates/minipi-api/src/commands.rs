use crate::{
    files::{FileFingerprint, LineEnding, SaveTarget},
    identity::*,
};
use minipi_domain::workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelChoice {
    pub provider: String,
    pub id: String,
}
/// Future level names remain verbatim. Capability validation is backend-owned.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ThinkingChoice(pub String);
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PromptMode {
    Prompt,
    Steer,
    FollowUp,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ExtensionAnswer {
    Text(String),
    Confirm(bool),
    Cancel,
}
#[derive(Clone, Debug)]
pub enum SettingsIntent {
    Refresh,
    Retry,
    Model(ModelChoice),
    Thinking(ThinkingChoice),
}
/// Client-owned history provenance for restoration. A saved file stays saved
/// when unavailable; it never falls back to a new pathless Session.
#[derive(Clone, Debug)]
pub enum SessionOpenSource {
    Pathless,
    SavedFile(PathBuf),
}
#[derive(Clone, Debug)]
pub enum Command {
    /// Registers/loads history and catalogs without starting Pi.
    OpenSession {
        session: SessionKey,
    },
    /// Retains explicit history provenance independently of the creation root.
    OpenSessionAt {
        session: SessionKey,
        source: SessionOpenSource,
        workspace_root: PathBuf,
    },
    CreateSession {
        workspace: WorkspaceKey,
    },
    Prompt {
        session: SessionKey,
        text: String,
        mode: PromptMode,
    },
    PromptWithImages {
        session: SessionKey,
        text: String,
        images: Vec<minipi_domain::session::PromptImage>,
        mode: PromptMode,
    },
    RenameSession {
        session: SessionKey,
        name: String,
    },
    Settings {
        session: SessionKey,
        intent: SettingsIntent,
    },
    ClearQueue {
        lease: RuntimeLease,
    },
    /// Clear queue acknowledgement precedes abort; does not release the process.
    StopWork {
        lease: RuntimeLease,
    },
    InspectSubagent {
        lease: RuntimeLease,
        request: minipi_domain::session::subagents::SubagentInspectRequest,
    },
    InspectSubagentObservation {
        lease: RuntimeLease,
        request: minipi_domain::session::subagents::observation::ObservationInspectRequest,
    },
    SteerSubagentObservation {
        lease: RuntimeLease,
        request: minipi_domain::session::subagents::observation::ObservationSteerRequest,
    },
    CancelSubagentInspection {
        lease: RuntimeLease,
        request_id: String,
    },
    /// Stop/drain completion must match this exact generation.
    ReleaseSession {
        lease: RuntimeLease,
    },
    PrepareSessionClose {
        session: SessionKey,
    },
    /// Refuse before preparation if the observed opening or runtime changed.
    PrepareSessionCloseAt {
        session: SessionKey,
        incarnation: u64,
        lease: Option<RuntimeLease>,
    },
    /// Local bounded admission; retains this original request while runtime
    /// ownership is temporarily contended, before any preparation effects.
    PrepareSessionCloseAtBy {
        session: SessionKey,
        incarnation: u64,
        lease: Option<RuntimeLease>,
        admission_deadline: std::time::Instant,
    },
    CancelSessionClose {
        token: PreparationToken,
    },
    CommitSessionClose {
        token: PreparationToken,
    },
    RespondToExtension {
        lease: RuntimeLease,
        request: String,
        version: ExtensionRequestVersion,
        answer: ExtensionAnswer,
    },
    ArchiveSession {
        session: SessionKey,
        archived_at: u64,
    },
    RestoreSession {
        session: SessionKey,
    },
    SaveFile {
        file: FileKey,
        generation: u64,
        text: Arc<String>,
        line_ending: LineEnding,
        target: SaveTarget,
    },
    RegisterProject {
        root: PathBuf,
        display_name: String,
        description: Option<String>,
    },
    UpdateProject {
        project: ProjectMetadata,
    },
    RemoveProject {
        project: ProjectId,
    },
    RegisterWorkspace {
        definition: WorkspaceDefinition,
    },
    UpdateWorkspace {
        definition: WorkspaceDefinition,
    },
    RemoveWorkspace {
        workspace: WorkspaceKey,
    },
    PrepareWorkspaceRelease {
        workspace: WorkspaceKey,
    },
    PrepareWorkspaceReleaseBy {
        workspace: WorkspaceKey,
        admission_deadline: std::time::Instant,
    },
    ApproveWorkspaceRelease {
        token: PreparationToken,
        leases: Vec<RuntimeLease>,
    },
    CancelWorkspaceRelease {
        token: PreparationToken,
    },
    CommitWorkspaceRelease {
        token: PreparationToken,
    },
    FlushPersistence,
}
#[derive(Clone, Debug)]
pub struct DeliveryReceipt {
    pub lease: RuntimeLease,
    /// Backend correlation, never a Pi envelope. Acceptance is not agent completion.
    pub request: RequestId,
    pub prompt_version: Option<u64>,
}
#[derive(Clone, Debug)]
pub struct ReleasePreparation {
    pub token: PreparationToken,
    pub leases: Vec<RuntimeLease>,
    pub openings: Vec<PreparedOpening>,
    pub registry: CapturedRegistryAuthority,
}

/// Actual immutable registry observation. Missing rows are observed absence,
/// including genuine headless releases, rather than an authority bypass.
#[derive(Clone, Debug, PartialEq)]
pub struct CapturedRegistryAuthority {
    pub backend_id: crate::BackendId,
    pub generation: String,
    pub revision: u64,
    pub projects: std::collections::HashMap<
        minipi_domain::workspace::ProjectId,
        minipi_domain::workspace::ProjectMetadata,
    >,
    pub workspaces: std::collections::HashMap<
        minipi_domain::workspace::WorkspaceId,
        minipi_domain::workspace::WorkspaceDefinition,
    >,
}

/// Immutable logical transition owned by this workspace preparation.
/// `None` is observed absence, never permission to accept an arbitrary epoch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedOpening {
    pub session: SessionKey,
    pub lease: Option<RuntimeLease>,
    pub before: Option<u64>,
    pub after: Option<u64>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QueueControlKind {
    ClearQueue,
    StopWork,
}
/// Original queued strings in Pi order; clients own draft restoration.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct QueuedText {
    pub steering: Vec<String>,
    pub follow_up: Vec<String>,
    pub steering_images: Vec<minipi_domain::session::PromptImage>,
    pub follow_up_images: Vec<minipi_domain::session::PromptImage>,
}
/// Terminal operation evidence. Inspect each phase: this result can contain errors.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QueueControlReceipt {
    pub kind: QueueControlKind,
    pub lease: RuntimeLease,
    pub request: RequestId,
    /// First admitted original request, shared by coalesced observers.
    pub operation: RequestId,
    pub clear: Result<QueuedText, crate::BackendError>,
    /// None means no abort was issued or intended. See kind and clear outcome.
    pub abort: Option<Result<(), crate::BackendError>>,
}
#[derive(Clone, Debug)]
pub enum CommandResult {
    Applied {
        revision: u64,
    },
    SessionOpened(SessionKey),
    SessionCreated(SessionKey),
    Delivered(DeliveryReceipt),
    QueueControlled(QueueControlReceipt),
    InspectionDispatched {
        lease: RuntimeLease,
        request: minipi_domain::session::subagents::SubagentInspectRequest,
    },
    ObservationInspectionDispatched {
        lease: RuntimeLease,
        request: minipi_domain::session::subagents::observation::ObservationInspectRequest,
    },
    ChildSteeringDispatched {
        lease: RuntimeLease,
        request: minipi_domain::session::subagents::observation::ObservationSteerRequest,
    },
    Released {
        lease: RuntimeLease,
    },
    FileSaved {
        file: FileKey,
        generation: u64,
        fingerprint: FileFingerprint,
    },
    ProjectRegistered(ProjectMetadata),
    WorkspaceRegistered(WorkspaceKey),
    Prepared(ReleasePreparation),
    SessionClosePrepared {
        token: PreparationToken,
        session: SessionKey,
        lease: Option<RuntimeLease>,
    },
    PersistenceFlushed {
        revision: u64,
    },
}
