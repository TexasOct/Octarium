use std::sync::Arc;

use minipi_domain::{
    ConversationSnapshot, SessionSummary,
    workspace::{ProjectMetadata, WorkspaceDefinition},
};

use crate::{
    commands::{ModelChoice, ThinkingChoice},
    events::Subscription,
    identity::*,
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelOption {
    pub identity: ModelChoice,
    pub name: String,
    pub reasoning: bool,
    /// Originating model capacity; zero is known, None is unknown.
    pub context_window: Option<u64>,
    pub levels: Vec<ThinkingChoice>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub model: Option<ModelChoice>,
    /// Metadata from this selection, independently of the current catalog.
    pub selected_model: Option<SelectedModel>,
    pub thinking: Option<ThinkingChoice>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectedModel {
    pub identity: ModelChoice,
    pub name: String,
    pub reasoning: bool,
    /// Selected model capacity, independently of the current catalog.
    pub context_window: Option<u64>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsStage {
    Loading,
    Setting,
    Synchronizing,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsProgress {
    pub stage: SettingsStage,
    pub state_done: bool,
    pub levels_done: bool,
    pub history_done: bool,
}
#[derive(Clone, Debug, Default)]
pub struct SettingsSnapshot {
    pub local: Option<Selection>,
    pub recorded: Option<Selection>,
    /// Backend-resolved display identity, including a registered virtual marker.
    /// The original recorded selection remains separate and unchanged.
    pub recorded_model: Option<ModelChoice>,
    pub confirmed: Option<Selection>,
    pub confirmed_lease: Option<RuntimeLease>,
    pub context: u64,
    pub models: Vec<ModelOption>,
    pub levels_model: Option<ModelChoice>,
    pub levels: Vec<ThinkingChoice>,
    pub operation: Option<SettingsProgress>,
    pub local_explicit: bool,
    pub catalog_loading: bool,
    pub catalog_loaded: bool,
    pub catalog_error: Option<String>,
    pub pending: bool,
    pub failure: Option<crate::BackendError>,
}

impl SettingsSnapshot {
    /// Runtime confirmation is eligible only with its observed lease. Dormant
    /// presentation uses the independent local selection instead.
    pub fn displayed(&self) -> Option<&Selection> {
        if self.confirmed_lease.is_some() {
            self.confirmed.as_ref()
        } else {
            self.local.as_ref()
        }
    }
}
#[derive(Clone, Debug)]
pub struct OpeningSnapshot {
    pub incarnation: u64,
    pub history_loading: bool,
    pub history_error: Option<crate::BackendError>,
    pub source_revision: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorTextObservation {
    pub lease: RuntimeLease,
    pub version: EditorTextVersion,
    pub text: String,
}
#[derive(Clone, Debug)]
pub struct SessionSnapshot {
    pub key: SessionKey,
    pub summary: SessionSummary,
    pub opening: Option<OpeningSnapshot>,
    pub generation: Option<u64>,
    /// A canonical session-close or nonterminal workspace-release capture is
    /// retained. This is an observation; mutations still validate authority.
    pub transition_prepared: bool,
    /// Eligibility token for the conversation's current blocking dialog.
    pub extension_request_version: Option<ExtensionRequestVersion>,
    /// Latest accepted editor intent; Some(empty) is an observed clear.
    pub editor_text: Option<EditorTextObservation>,
    pub revision: u64,
    pub transcript: minipi_domain::session::provenance::TranscriptSnapshot,
    /// Backend projection excludes unsubmitted client drafts.
    pub conversation: ConversationSnapshot,
    pub settings: SettingsSnapshot,
    pub runtime: minipi_domain::RuntimeState,
    pub queue: Vec<QueueItemSnapshot>,
}
#[derive(Clone, Debug)]
pub struct QueueItemSnapshot {
    pub item: QueueItemId,
    pub mode: crate::commands::PromptMode,
    pub text: String,
    pub image_count: usize,
    /// Observed full-inventory/lifecycle eligibility; commands revalidate it.
    pub mutable: bool,
}
#[derive(Clone, Debug)]
pub struct BackendSnapshot {
    pub queue_recoveries: Vec<crate::commands::QueueRecoverySnapshot>,
    pub cursor: EventCursor,
    pub registry: RegistrySnapshot,
    /// Immutable versions shared by bootstrap, events and retained clients.
    pub sessions: Vec<Arc<SessionSnapshot>>,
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
