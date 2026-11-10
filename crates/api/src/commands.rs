use std::{path::PathBuf, sync::Arc};

use octarium_domain::workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition};

use crate::{
    files::{FileFingerprint, LineEnding, SaveTarget},
    identity::*,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelChoice {
    pub provider: String,
    pub id: String,
}

impl ModelChoice {
    pub fn new(provider: impl Into<String>, id: impl Into<String>) -> Self {
        Self {
            provider: provider.into(),
            id: id.into(),
        }
    }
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

/// Authority captured with the displayed session-discovered option inventory.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct SessionSettingsFence {
    pub lease: RuntimeLease,
    pub revision: u64,
}

impl SessionSettingsFence {
    pub fn new(lease: RuntimeLease, revision: u64) -> Self {
        Self { lease, revision }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SettingsChange {
    Model(ModelChoice),
    Thinking(ThinkingChoice),
    Option(octarium_domain::session::settings::SessionOptionChange),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SettingsIntent {
    Refresh,
    Retry,
    Model(ModelChoice),
    Thinking(ThinkingChoice),
    /// Only legal inside `Fenced`; there is no dormant/local form.
    Option(octarium_domain::session::settings::SessionOptionChange),
    /// Session-only choices must retain their original lease and inventory.
    Fenced {
        fence: SessionSettingsFence,
        change: SettingsChange,
    },
}

/// Client-owned history provenance for restoration. A saved file stays saved
/// when unavailable; it never falls back to a new pathless Session.
#[derive(Clone, Debug)]
pub enum SessionOpenSource {
    /// Exact candidate returned by this workspace's successful discovery.
    /// Missing or changed staged provenance is rejected, never opened fresh.
    Discovered(octarium_domain::SessionSummary),
    Pathless,
    SavedFile(PathBuf),
}

/// Cached dormant display identity. Capacity is always learned from Backend's
/// actual model sources, independently of client restoration.
#[derive(Clone, Debug)]
pub struct InitialModel {
    pub identity: ModelChoice,
    pub name: String,
    pub reasoning: bool,
}

/// Initialization supplied on a fresh opening, before offline reads begin.
/// An already retained Session keeps its current state.
#[derive(Clone, Debug, Default)]
pub struct SessionInitialState {
    /// Immutable adapter identity requested only for a new opening.
    pub agent: Option<String>,
    pub name: Option<String>,
    pub model: Option<InitialModel>,
    pub thinking: Option<ThinkingChoice>,
}

#[derive(Clone, Debug)]
pub enum Command {
    /// Claims the immutable batch for one live recovery consumer.
    ClaimQueueRecovery {
        key: QueueRecoveryKey,
    },
    /// Acknowledges only the exact claimed batch after client import.
    AcknowledgeQueueRecovery {
        key: QueueRecoveryKey,
        claim: RequestId,
    },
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
    OpenSessionInitialized {
        session: SessionKey,
        source: SessionOpenSource,
        workspace_root: PathBuf,
        initial: SessionInitialState,
    },
    CreateSession {
        workspace: WorkspaceKey,
    },
    /// Backend atomically admits membership and immutable agent ownership
    /// before client snapshots or a mounted panel can publish the session.
    CreateSessionInitialized {
        workspace: WorkspaceKey,
        initial: SessionInitialState,
    },
    /// Creates a fresh session and changes its project's default agent in the
    /// same durable registry transaction. Existing sessions never change agents.
    CreateSessionWithProjectAgent {
        workspace: WorkspaceKey,
        agent: String,
    },
    /// Explicitly starts or joins the runtime of an already open session,
    /// without submitting a prompt or changing its native name. Admission does
    /// not establish attachment: the original request remains pending until
    /// `RuntimeAttached` or a terminal refusal. Opening selection is settled
    /// before a start is reserved; native settings confirmation is separate.
    EnsureSessionRuntime {
        session: SessionKey,
    },
    /// Starts or joins the exact open runtime and discovers its command catalog
    /// under one original request. Dropping the UI observer does not cancel the
    /// admitted continuation; legacy catalog queries remain attached-only reads.
    DiscoverSessionCommands {
        session: SessionKey,
    },
    Prompt {
        session: SessionKey,
        text: String,
        mode: PromptMode,
    },
    PromptWithImages {
        session: SessionKey,
        text: String,
        images: Vec<octarium_domain::session::PromptImage>,
        mode: PromptMode,
    },
    /// Persistent rename with one retained original outcome. Backend validates
    /// before startup, waits for opening reads and exact runtime attachment under
    /// the original deadline, then revalidates and dispatches once. UI must not
    /// split this into EnsureSessionRuntime followed by a second rename request.
    RenameSession {
        session: SessionKey,
        name: String,
    },
    /// Updates retained dormant display metadata without Pi or history-file IO.
    /// History must be settled and runtime/start/close/preparation ownership absent.
    /// None or blank uses the existing implicit-title fallback. Later native or
    /// history observations may refresh this cache; client persistence is separate.
    SetSessionTitle {
        session: SessionKey,
        name: Option<String>,
    },
    Settings {
        session: SessionKey,
        intent: SettingsIntent,
    },
    /// Manual compaction is sent through Pi RPC `compact` and admitted only
    /// while the exact runtime is idle.
    CompactSession {
        lease: RuntimeLease,
        custom_instructions: Option<String>,
    },
    /// Answers one exact agent permission request. Admission is not completion;
    /// the original handle settles when the adapter enqueues its exact reply.
    DecidePermission {
        lease: RuntimeLease,
        request: String,
        decision: octarium_domain::session::permission::PermissionDecision,
    },
    ClearQueue {
        lease: RuntimeLease,
    },
    ChangeQueueItem {
        lease: RuntimeLease,
        item: QueueItemId,
        action: QueueItemAction,
    },
    /// Clear queue acknowledgement precedes abort; does not release the process.
    StopWork {
        lease: RuntimeLease,
    },
    InspectSubagentObservation {
        lease: RuntimeLease,
        request: octarium_domain::session::subagents::observation::ObservationInspectRequest,
    },
    /// Explicit read-only rediscovery on an already running exact lease.
    /// Completes after dispatch AND adoption of a current-owner observation
    /// received after admission, under one backend-owned deadline.
    RefreshSubagentObservation {
        lease: RuntimeLease,
    },
    SteerSubagentObservation {
        lease: RuntimeLease,
        request: octarium_domain::session::subagents::observation::ObservationSteerRequest,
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
    /// Changes the project default for future sessions, never existing ownership.
    SetProjectAgent {
        project: ProjectId,
        agent: String,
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

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct QueueRecoveryKey {
    pub operation: RequestId,
    pub lease: RuntimeLease,
}

#[derive(Clone, Debug)]
pub struct QueueRecoverySnapshot {
    pub key: QueueRecoveryKey,
    pub payloads: Vec<QueuePayload>,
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
    pub session_epochs: std::collections::HashMap<octarium_domain::SessionId, u64>,
    pub projects: std::collections::HashMap<
        octarium_domain::workspace::ProjectId,
        octarium_domain::workspace::ProjectMetadata,
    >,
    pub workspaces: std::collections::HashMap<
        octarium_domain::workspace::WorkspaceId,
        octarium_domain::workspace::WorkspaceDefinition,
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QueueItemAction {
    Edit,
    Delete,
    Priority,
    /// Rebuild the unchanged queue and explicitly authorize known-unsent items
    /// under the current confirmed settings. The target must be its head.
    Resume,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QueueItemDisposition {
    Applied,
    Recovered,
    Stopped,
}

/// An exact original, including whitespace and duplicate image multiplicity.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QueuePayload {
    pub text: String,
    pub images: Vec<octarium_domain::session::PromptImage>,
    pub mode: PromptMode,
}

/// Terminal item-operation evidence, retained nondestructively by RequestOutcome.
/// Apply `recovery` once per operation/lease, independently of observer reads.
/// A StopWork takeover shares the operation with its QueueControlReceipt. In
/// that case this item receipt is the canonical recovery batch; do not also
/// restore the Stop receipt's clear payload. A stopped disposition describes
/// takeover, not successful abort: inspect `error` as well.
#[derive(Clone, Debug)]
pub struct QueueItemReceipt {
    pub request: RequestId,
    pub operation: RequestId,
    pub lease: RuntimeLease,
    pub item: QueueItemId,
    pub action: QueueItemAction,
    pub disposition: QueueItemDisposition,
    pub recovery: Vec<QueuePayload>,
    /// Clear/rebuild/lifecycle/abort failure, if any. Refusal before admission
    /// instead completes the command with an ordinary outer BackendError.
    pub error: Option<crate::BackendError>,
}

/// Original queued strings in Pi order; clients own draft restoration.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct QueuedText {
    pub steering: Vec<String>,
    pub follow_up: Vec<String>,
    pub steering_images: Vec<octarium_domain::session::PromptImage>,
    pub follow_up_images: Vec<octarium_domain::session::PromptImage>,
}

/// Which original receipt owns client draft recovery. Observer request IDs can
/// differ from the stable operation even without a queue-item takeover.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QueueControlRecovery {
    /// `clear` is the control operation's recoverable batch. Import once per
    /// operation/full lease, independently of an abort error.
    ControlClear,
    /// The original QueueItemReceipt owns the canonical batch, including any
    /// never-sent work. Stop observers must not also import their clear payload.
    QueueItem,
}

/// Terminal operation evidence. Inspect each phase: this result can contain errors.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QueueControlReceipt {
    pub kind: QueueControlKind,
    pub recovery: QueueControlRecovery,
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
    /// A fresh Stop observed an existing physical owner without issuing a
    /// second clear. Returned work remains with that original recovery key.
    StopAfterQueueReconciliation {
        request: RequestId,
        operation: RequestId,
        lease: RuntimeLease,
        observed: QueueRecoveryKey,
        abort: Option<Result<(), crate::BackendError>>,
        error: Option<crate::BackendError>,
    },
    QueueRecoveryClaimed {
        request: RequestId,
        key: QueueRecoveryKey,
        claim: RequestId,
        payloads: Vec<QueuePayload>,
    },
    QueueRecoveryAcknowledged {
        request: RequestId,
        key: QueueRecoveryKey,
        claim: RequestId,
    },
    Applied {
        revision: u64,
    },
    SessionOpened(SessionKey),
    SessionCreated(SessionKey),
    /// The exact runtime generation owned at completion. This is an attachment
    /// receipt, not semantic Running, settings confirmation or agent completion.
    RuntimeAttached {
        lease: RuntimeLease,
    },
    SessionCommandsDiscovered {
        lease: RuntimeLease,
        commands: Vec<crate::queries::SessionCommand>,
    },
    Delivered(DeliveryReceipt),
    QueueControlled(QueueControlReceipt),
    QueueItemChanged(QueueItemReceipt),
    ObservationInspectionDispatched {
        lease: RuntimeLease,
        request: octarium_domain::session::subagents::observation::ObservationInspectRequest,
    },
    ChildSteeringDispatched {
        lease: RuntimeLease,
        request: octarium_domain::session::subagents::observation::ObservationSteerRequest,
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
