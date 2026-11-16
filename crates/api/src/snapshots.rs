mod controls;
use std::sync::Arc;

pub use controls::{
    SettingAction, SettingChoice, SettingConnection, SettingControl, SettingsControls,
};
use octarium_domain::{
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
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct AgentOption {
    pub key: String,
    pub name: String,
    pub available: bool,
    pub unavailable_reason: Option<String>,
}
impl AgentOption {
    pub fn new(
        key: impl Into<String>,
        name: impl Into<String>,
        available: bool,
        unavailable_reason: Option<String>,
    ) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            available,
            unavailable_reason,
        }
    }
}

#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ProjectAgentSettings {
    pub agents: Vec<AgentOption>,
    pub selected_agent: String,
    pub settings: SettingsSnapshot,
}

impl ProjectAgentSettings {
    pub fn new(
        agents: Vec<AgentOption>,
        selected_agent: impl Into<String>,
        settings: SettingsSnapshot,
    ) -> Self {
        Self {
            agents,
            selected_agent: selected_agent.into(),
            settings,
        }
    }
}

/// Availability discovered in the exact confirmed runtime, not an offline
/// catalog or permission to execute a stale picker choice.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SessionSettingsAvailability {
    pub revision: u64,
    pub model_available: bool,
    pub thinking_available: bool,
    pub input: Option<octarium_domain::session::prompt::PromptInputPolicy>,
    pub options: Vec<octarium_domain::session::settings::SessionOption>,
    pub model_choices: Vec<octarium_domain::session::settings::SessionOptionChoice>,
    pub thinking_choices: Vec<octarium_domain::session::settings::SessionOptionChoice>,
}

impl SessionSettingsAvailability {
    pub fn new(revision: u64, model_available: bool, thinking_available: bool) -> Self {
        Self {
            revision,
            model_available,
            thinking_available,
            input: None,
            options: Vec::new(),
            model_choices: Vec::new(),
            thinking_choices: Vec::new(),
        }
    }

    pub fn with_choices(
        mut self,
        models: Vec<octarium_domain::session::settings::SessionOptionChoice>,
        thinking: Vec<octarium_domain::session::settings::SessionOptionChoice>,
    ) -> Self {
        self.model_choices = models;
        self.thinking_choices = thinking;
        self
    }

    pub fn with_options(
        mut self,
        options: Vec<octarium_domain::session::settings::SessionOption>,
    ) -> Self {
        self.options = options;
        self
    }

    pub fn with_input(
        mut self,
        input: Option<octarium_domain::session::prompt::PromptInputPolicy>,
    ) -> Self {
        self.input = input;
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingsSnapshot {
    /// Complete backend-owned presentation and submission inventory.
    pub controls: SettingsControls,
    /// Session ownership is independent of the mutable project default.
    pub agent: Option<String>,
    pub project_agent: Option<String>,
    pub project: Option<octarium_domain::workspace::ProjectId>,
    pub agents: Vec<AgentOption>,
    pub local: Option<Selection>,
    pub recorded: Option<Selection>,
    /// Backend-resolved display identity, including a registered virtual marker.
    /// The original recorded selection remains separate and unchanged.
    pub recorded_model: Option<ModelChoice>,
    pub confirmed: Option<Selection>,
    pub confirmed_lease: Option<RuntimeLease>,
    pub context: u64,
    /// This agent discovers settings only after explicit connection or a prompt.
    /// Inspecting an empty offline catalog must not implicitly start it.
    pub session_settings_required: bool,
    /// None preserves the adapter's session-free settings contract.
    pub session_settings: Option<SessionSettingsAvailability>,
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
#[derive(Clone, Debug, PartialEq)]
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
/// Implemented input operations of this session's immutable agent owner.
/// These observations drive presentation; Backend revalidates every operation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct InputCapabilities {
    pub queue_steering: bool,
    pub queue_follow_up: bool,
    pub compaction: bool,
    pub command_targets: bool,
    pub queue_resume: bool,
    pub model_switch: bool,
    pub thinking_levels: bool,
}

impl InputCapabilities {
    pub fn new(queue_steering: bool, queue_follow_up: bool, compaction: bool) -> Self {
        Self {
            queue_steering,
            queue_follow_up,
            compaction,
            command_targets: false,
            queue_resume: false,
            model_switch: false,
            thinking_levels: false,
        }
    }
    pub fn with_settings(mut self, model_switch: bool, thinking_levels: bool) -> Self {
        self.model_switch = model_switch;
        self.thinking_levels = thinking_levels;
        self
    }
    pub fn with_queue_resume(mut self, supported: bool) -> Self {
        self.queue_resume = supported;
        self
    }
    pub fn with_command_targets(mut self, supported: bool) -> Self {
        self.command_targets = supported;
        self
    }
}

/// Complete current-lease command replacement. Version is observation order,
/// not authority to execute a command or a settings revision.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SessionCommandInventory {
    pub version: u64,
    pub commands: Vec<crate::queries::SessionCommand>,
}
impl SessionCommandInventory {
    pub fn new(version: u64, commands: Vec<crate::queries::SessionCommand>) -> Self {
        Self { version, commands }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SessionSnapshot {
    pub key: SessionKey,
    pub summary: SessionSummary,
    pub opening: Option<OpeningSnapshot>,
    pub generation: Option<u64>,
    /// None means no profile evidence, not permission to use optional operations.
    pub input_capabilities: Option<InputCapabilities>,
    /// Pending requests belong only to this snapshot's exact runtime generation.
    pub permissions: Vec<octarium_domain::session::permission::PermissionRequest>,
    /// Last expired permission request in this generation, retained through exit
    /// so coalesced observers can display timeout feedback exactly once.
    pub permission_timeout: Option<(u64, String)>,
    /// None is undiscovered, distinct from a known empty command list.
    pub commands: Option<SessionCommandInventory>,
    /// A canonical session-close or nonterminal workspace-release capture is
    /// retained. This is an observation; mutations still validate authority.
    pub transition_prepared: bool,
    /// Eligibility token for the conversation's current blocking dialog.
    pub extension_request_version: Option<ExtensionRequestVersion>,
    /// Latest accepted editor intent; Some(empty) is an observed clear.
    pub editor_text: Option<EditorTextObservation>,
    pub revision: u64,
    pub transcript: octarium_domain::session::provenance::TranscriptSnapshot,
    /// Backend projection excludes unsubmitted client drafts.
    pub conversation: ConversationSnapshot,
    pub settings: SettingsSnapshot,
    pub runtime: octarium_domain::RuntimeState,
    pub queue: Vec<QueueItemSnapshot>,
    /// None is unobserved/remote-owned, not proof that a paused queue is running.
    pub queue_state: Option<octarium_domain::session::queue::QueueState>,
}
#[derive(Clone, Debug, PartialEq)]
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
    pub terminal_agents: crate::terminal_agents::TerminalAgentStates,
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
