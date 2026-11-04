//! What an implementation can do, and whether it can run at all.
//!
//! Capabilities describe implemented agent features; active extension support
//! still requires fresh per-session discovery. A capability that is declared must be honoured by
//! the matching [`crate::SessionIntent`]; one that is absent must be refused with
//! [`crate::AgentCommandError::Unsupported`] rather than silently dropped.

use serde::{Deserialize, Serialize};

/// One independently degradable feature.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    /// Incremental message deltas. Without this the UI still renders complete
    /// messages, just not progressively.
    StreamingDeltas,
    /// Tool call lifecycle events (start/update/end).
    ToolEvents,
    /// Prompts queued for steering at the agent's next supported boundary.
    QueueSteering,
    /// Prompts appended to the queue and delivered after the current turn.
    QueueFollowUp,
    /// Reading and clearing the pending prompt queue.
    QueueControl,
    /// Explicit context compaction.
    Compaction,
    /// Renaming an existing session.
    SessionRename,
    /// Switching the active model within a session.
    ModelSwitch,
    /// Per-model thinking/reasoning effort levels.
    ThinkingLevels,
    /// Extension-driven dialogs, editor intents, notifications and widgets.
    ExtensionUi,
    /// Running shell commands through the agent.
    Bash,
    /// On-disk history that can be listed and re-opened.
    SavedHistory,
    /// A model catalog readable without starting a session.
    OfflineModelCatalog,
    /// Subagent activity reported inside the parent stream: trees, child
    /// transcripts, status. Availability is independent of active control.
    SubagentEvents,
    /// Active inspection and steering of a running subagent. Availability is also validated by
    /// fresh session discovery.
    SubagentControl,
    /// Explicit offered permission decisions with exact request ownership and
    /// fail-closed cancellation. Distinct from extension dialogs; presence alone
    /// never grants a permission or substitutes for live request discovery.
    Approvals,
    /// Token usage and cost reporting.
    UsageReporting,
    /// Mutating an advertised, live session configuration option.
    SessionOptions,
    /// Explicit visible Agent command targets, validated against the current
    /// inventory while retaining the original alias through transcript/recovery.
    CommandTargets,
    /// Explicitly revalidate and resume a paused known-unsent queue.
    QueueResume,
}

impl Capability {
    pub const ALL: [Capability; 20] = [
        Self::StreamingDeltas,
        Self::ToolEvents,
        Self::QueueSteering,
        Self::QueueFollowUp,
        Self::QueueControl,
        Self::Compaction,
        Self::SessionRename,
        Self::ModelSwitch,
        Self::ThinkingLevels,
        Self::ExtensionUi,
        Self::Bash,
        Self::SavedHistory,
        Self::OfflineModelCatalog,
        Self::SubagentEvents,
        Self::SubagentControl,
        Self::Approvals,
        Self::UsageReporting,
        Self::SessionOptions,
        Self::CommandTargets,
        Self::QueueResume,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::StreamingDeltas => "streaming_deltas",
            Self::ToolEvents => "tool_events",
            Self::QueueSteering => "queue_steering",
            Self::QueueFollowUp => "queue_follow_up",
            Self::QueueControl => "queue_control",
            Self::Compaction => "compaction",
            Self::SessionRename => "session_rename",
            Self::ModelSwitch => "model_switch",
            Self::ThinkingLevels => "thinking_levels",
            Self::ExtensionUi => "extension_ui",
            Self::Bash => "bash",
            Self::SavedHistory => "saved_history",
            Self::OfflineModelCatalog => "offline_model_catalog",
            Self::SubagentEvents => "subagent_events",
            Self::SubagentControl => "subagent_control",
            Self::Approvals => "approvals",
            Self::UsageReporting => "usage_reporting",
            Self::SessionOptions => "session_options",
            Self::CommandTargets => "command_targets",
            Self::QueueResume => "queue_resume",
        }
    }

    const fn bit(self) -> u64 {
        1 << (self as u32)
    }
}

/// Bit set over [`Capability`]. Cheap to clone and pass around a view tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AgentCapabilities {
    flags: u64,
}

impl AgentCapabilities {
    pub const fn none() -> Self {
        Self { flags: 0 }
    }

    /// Every capability declared. Intended for conformance tests and fakes;
    /// real implementations declare only what they implement.
    pub const fn full() -> Self {
        let mut flags = 0;
        let mut index = 0;
        while index < Capability::ALL.len() {
            flags |= Capability::ALL[index].bit();
            index += 1;
        }
        Self { flags }
    }

    pub const fn with(mut self, capability: Capability) -> Self {
        self.flags |= capability.bit();
        self
    }

    pub const fn without(mut self, capability: Capability) -> Self {
        self.flags &= !capability.bit();
        self
    }

    pub const fn supports(self, capability: Capability) -> bool {
        self.flags & capability.bit() != 0
    }

    pub const fn is_empty(self) -> bool {
        self.flags == 0
    }

    pub fn iter(self) -> impl Iterator<Item = Capability> {
        Capability::ALL
            .into_iter()
            .filter(move |capability| self.supports(*capability))
    }
}

impl FromIterator<Capability> for AgentCapabilities {
    fn from_iter<T: IntoIterator<Item = Capability>>(iter: T) -> Self {
        iter.into_iter()
            .fold(Self::none(), |set, capability| set.with(capability))
    }
}

/// Why an agent cannot serve requests right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnavailableReason {
    /// The agent or its host runtime is not installed or not discoverable.
    NotInstalled,
    /// Something is installed but outside the supported range or shape.
    Incompatible {
        detail: String,
    },
    /// Installed and compatible, but not authorised to run.
    Unauthorized {
        detail: String,
    },
    Other {
        detail: String,
    },
}

/// Availability plus the actionable hint shown to the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentUnavailable {
    pub reason: UnavailableReason,
    /// What the user can do about it, e.g. an environment variable or install
    /// step. Implementation-specific wording, never parsed by the product.
    pub hint: Option<String>,
}

/// Runtime readiness of one agent implementation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum AgentAvailability {
    Ready,
    /// Not probed yet; treat as neither ready nor failed.
    #[default]
    Unknown,
    Unavailable(AgentUnavailable),
}

impl AgentAvailability {
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }

    pub fn hint(&self) -> Option<&str> {
        match self {
            Self::Unavailable(unavailable) => unavailable.hint.as_deref(),
            Self::Ready | Self::Unknown => None,
        }
    }
}
