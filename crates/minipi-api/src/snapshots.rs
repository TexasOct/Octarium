use crate::{
    commands::{ModelChoice, ThinkingChoice},
    events::Subscription,
    identity::*,
};
use minipi_domain::{
    ConversationSnapshot, SessionSummary,
    workspace::{ProjectMetadata, WorkspaceDefinition},
};

#[derive(Clone, Debug, Default)]
pub struct RegistrySnapshot {
    pub projects: Vec<ProjectMetadata>,
    pub workspaces: Vec<WorkspaceDefinition>,
}
#[derive(Clone, Debug)]
pub struct SessionRecord {
    pub key: SessionKey,
    pub summary: SessionSummary,
}
#[derive(Clone, Debug)]
pub struct ModelOption {
    pub identity: ModelChoice,
    pub name: String,
    pub reasoning: bool,
    pub levels: Vec<ThinkingChoice>,
}
#[derive(Clone, Debug, Default)]
pub struct Selection {
    pub model: Option<ModelChoice>,
    pub thinking: Option<ThinkingChoice>,
}
#[derive(Clone, Debug, Default)]
pub struct SettingsSnapshot {
    pub local: Option<Selection>,
    pub recorded: Option<Selection>,
    pub confirmed: Option<Selection>,
    pub confirmed_lease: Option<RuntimeLease>,
    pub context: u64,
    pub models: Vec<ModelOption>,
    pub levels_model: Option<ModelChoice>,
    pub levels: Vec<ThinkingChoice>,
    pub pending: bool,
    pub failure: Option<crate::BackendError>,
}
#[derive(Clone, Debug)]
pub struct SessionSnapshot {
    pub key: SessionKey,
    pub generation: Option<u64>,
    pub revision: u64,
    pub transcript: minipi_domain::session::provenance::TranscriptSnapshot,
    /// Backend projection excludes unsubmitted client drafts.
    pub conversation: ConversationSnapshot,
    pub settings: SettingsSnapshot,
    pub runtime: minipi_domain::RuntimeState,
}
#[derive(Clone, Debug)]
pub struct BackendSnapshot {
    pub cursor: EventCursor,
    pub registry: RegistrySnapshot,
    pub sessions: Vec<SessionSnapshot>,
}
#[derive(Clone, Debug)]
pub struct ReleaseProgress {
    pub pending: Vec<RuntimeLease>,
    pub released: Vec<RuntimeLease>,
    pub failures: Vec<crate::BackendError>,
}
pub struct SnapshotSubscription {
    pub snapshot: BackendSnapshot,
    pub subscription: Subscription<crate::events::BackendEvent>,
}
