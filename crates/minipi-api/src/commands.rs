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
#[derive(Clone, Debug)]
pub enum Command {
    /// Registers/loads history and catalogs without starting Pi.
    OpenSession {
        session: SessionKey,
    },
    CreateSession {
        workspace: WorkspaceKey,
    },
    Prompt {
        session: SessionKey,
        text: String,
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
    /// Stop/drain completion must match this exact generation.
    ReleaseSession {
        lease: RuntimeLease,
    },
    PrepareSessionClose {
        session: SessionKey,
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
