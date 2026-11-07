//! Session snapshot and lifecycle payloads.
//!
//! The transcript, conversation, history and settings snapshot are mirrored as
//! explicit owned DTOs; decoding validates each field instead of accepting an
//! opaque JSON envelope. Identity, leases, flags and lifecycle decisions stay
//! typed here.

use std::num::NonZeroU64;

use octarium_api as api;
use octarium_api::{
    identity::EditorTextVersion,
    snapshots::{EditorTextObservation, InputCapabilities, QueueItemSnapshot},
};
use octarium_domain::session::catalog::RuntimeState;

use crate::{
    catalog::{WireRuntimeState, WireSessionCommand, WireSessionSummary},
    conversation::{WireConversationSnapshot, WireTranscriptSnapshot},
    error::WireBackendError,
    ids::WireSessionKey,
    payload::{WireCapturedRegistryAuthority, WirePreparedOpening},
};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireQueueItemId {
    pub lease: crate::lifecycle::WireRuntimeLease,
    pub sequence: u64,
}

impl TryFrom<&api::identity::QueueItemId> for WireQueueItemId {
    type Error = WireBackendError;

    fn try_from(value: &api::identity::QueueItemId) -> Result<Self, Self::Error> {
        Ok(Self {
            lease: crate::lifecycle::WireRuntimeLease::from(value.lease()),
            sequence: value.sequence().get(),
        })
    }
}

impl TryFrom<WireQueueItemId> for api::identity::QueueItemId {
    type Error = WireBackendError;

    fn try_from(value: WireQueueItemId) -> Result<Self, Self::Error> {
        let sequence = NonZeroU64::new(value.sequence)
            .ok_or_else(|| WireBackendError::invalid("queue item sequence must be non-zero"))?;
        Ok(Self::new(value.lease.to_api()?, sequence))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WirePromptMode {
    Prompt,
    Steer,
    FollowUp,
}

impl From<api::commands::PromptMode> for WirePromptMode {
    fn from(value: api::commands::PromptMode) -> Self {
        match value {
            api::commands::PromptMode::Prompt => Self::Prompt,
            api::commands::PromptMode::Steer => Self::Steer,
            api::commands::PromptMode::FollowUp => Self::FollowUp,
        }
    }
}

impl From<WirePromptMode> for api::commands::PromptMode {
    fn from(value: WirePromptMode) -> Self {
        match value {
            WirePromptMode::Prompt => Self::Prompt,
            WirePromptMode::Steer => Self::Steer,
            WirePromptMode::FollowUp => Self::FollowUp,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WireQueueItemAction {
    Edit,
    Delete,
    Priority,
    Resume,
}

impl From<api::commands::QueueItemAction> for WireQueueItemAction {
    fn from(value: api::commands::QueueItemAction) -> Self {
        match value {
            api::commands::QueueItemAction::Edit => Self::Edit,
            api::commands::QueueItemAction::Delete => Self::Delete,
            api::commands::QueueItemAction::Priority => Self::Priority,
            api::commands::QueueItemAction::Resume => Self::Resume,
        }
    }
}

impl From<WireQueueItemAction> for api::commands::QueueItemAction {
    fn from(value: WireQueueItemAction) -> Self {
        match value {
            WireQueueItemAction::Edit => Self::Edit,
            WireQueueItemAction::Delete => Self::Delete,
            WireQueueItemAction::Priority => Self::Priority,
            WireQueueItemAction::Resume => Self::Resume,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WirePermissionDecision {
    Select(WireSelection),
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct WireSelection(pub String);

impl From<&octarium_domain::session::permission::PermissionDecision> for WirePermissionDecision {
    fn from(value: &octarium_domain::session::permission::PermissionDecision) -> Self {
        match value {
            octarium_domain::session::permission::PermissionDecision::Select(choice) => {
                Self::Select(WireSelection(choice.clone()))
            }
            octarium_domain::session::permission::PermissionDecision::Cancel => Self::Cancel,
        }
    }
}

impl From<WirePermissionDecision> for octarium_domain::session::permission::PermissionDecision {
    fn from(value: WirePermissionDecision) -> Self {
        match value {
            WirePermissionDecision::Select(WireSelection(choice)) => Self::Select(choice),
            WirePermissionDecision::Cancel => Self::Cancel,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WireExtensionAnswer {
    Text(String),
    Confirm(bool),
    Cancel,
}

impl From<&api::commands::ExtensionAnswer> for WireExtensionAnswer {
    fn from(value: &api::commands::ExtensionAnswer) -> Self {
        match value {
            api::commands::ExtensionAnswer::Text(text) => Self::Text(text.clone()),
            api::commands::ExtensionAnswer::Confirm(confirmed) => Self::Confirm(*confirmed),
            api::commands::ExtensionAnswer::Cancel => Self::Cancel,
        }
    }
}

impl From<WireExtensionAnswer> for api::commands::ExtensionAnswer {
    fn from(value: WireExtensionAnswer) -> Self {
        match value {
            WireExtensionAnswer::Text(text) => Self::Text(text),
            WireExtensionAnswer::Confirm(confirmed) => Self::Confirm(confirmed),
            WireExtensionAnswer::Cancel => Self::Cancel,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireQueueRecoveryKey {
    pub operation: crate::ids::WireRequestId,
    pub lease: crate::lifecycle::WireRuntimeLease,
}

impl TryFrom<&api::commands::QueueRecoveryKey> for WireQueueRecoveryKey {
    type Error = WireBackendError;

    fn try_from(value: &api::commands::QueueRecoveryKey) -> Result<Self, Self::Error> {
        Ok(Self {
            operation: crate::ids::WireRequestId::from(&value.operation),
            lease: crate::lifecycle::WireRuntimeLease::from(&value.lease),
        })
    }
}

impl TryFrom<WireQueueRecoveryKey> for api::commands::QueueRecoveryKey {
    type Error = WireBackendError;

    fn try_from(value: WireQueueRecoveryKey) -> Result<Self, Self::Error> {
        Ok(Self {
            operation: value.operation.to_api()?,
            lease: value.lease.to_api()?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireDeliveryReceipt {
    pub lease: crate::lifecycle::WireRuntimeLease,
    pub request: crate::ids::WireRequestId,
    pub prompt_version: Option<u64>,
}

impl From<&api::commands::DeliveryReceipt> for WireDeliveryReceipt {
    fn from(value: &api::commands::DeliveryReceipt) -> Self {
        Self {
            lease: crate::lifecycle::WireRuntimeLease::from(&value.lease),
            request: crate::ids::WireRequestId::from(&value.request),
            prompt_version: value.prompt_version,
        }
    }
}

impl TryFrom<WireDeliveryReceipt> for api::commands::DeliveryReceipt {
    type Error = WireBackendError;

    fn try_from(value: WireDeliveryReceipt) -> Result<Self, Self::Error> {
        Ok(Self {
            lease: value.lease.to_api()?,
            request: value.request.to_api()?,
            prompt_version: value.prompt_version,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireReleaseProgress {
    pub pending: Vec<crate::lifecycle::WireRuntimeLease>,
    pub released: Vec<crate::lifecycle::WireRuntimeLease>,
    pub failures: Vec<crate::error::WireBackendError>,
}

impl TryFrom<&api::snapshots::ReleaseProgress> for WireReleaseProgress {
    type Error = WireBackendError;

    fn try_from(value: &api::snapshots::ReleaseProgress) -> Result<Self, Self::Error> {
        Ok(Self {
            pending: value
                .pending
                .iter()
                .map(crate::lifecycle::WireRuntimeLease::from)
                .collect(),
            released: value
                .released
                .iter()
                .map(crate::lifecycle::WireRuntimeLease::from)
                .collect(),
            failures: value
                .failures
                .iter()
                .map(crate::error::WireBackendError::from)
                .collect(),
        })
    }
}

impl TryFrom<WireReleaseProgress> for api::snapshots::ReleaseProgress {
    type Error = WireBackendError;

    fn try_from(value: WireReleaseProgress) -> Result<Self, Self::Error> {
        Ok(Self {
            pending: value
                .pending
                .into_iter()
                .map(|lease| lease.to_api())
                .collect::<Result<_, _>>()?,
            released: value
                .released
                .into_iter()
                .map(|lease| lease.to_api())
                .collect::<Result<_, _>>()?,
            failures: value
                .failures
                .into_iter()
                .map(|error| error.to_api())
                .collect(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireReleasePreparation {
    pub token: crate::ids::WirePreparationToken,
    pub leases: Vec<crate::lifecycle::WireRuntimeLease>,
    pub openings: Vec<WirePreparedOpening>,
    pub registry: WireCapturedRegistryAuthority,
}

impl TryFrom<&api::commands::ReleasePreparation> for WireReleasePreparation {
    type Error = WireBackendError;

    fn try_from(value: &api::commands::ReleasePreparation) -> Result<Self, Self::Error> {
        Ok(Self {
            token: crate::ids::WirePreparationToken::from(&value.token),
            leases: value
                .leases
                .iter()
                .map(crate::lifecycle::WireRuntimeLease::from)
                .collect(),
            openings: value
                .openings
                .iter()
                .map(WirePreparedOpening::from)
                .collect(),
            registry: (&value.registry).into(),
        })
    }
}

impl TryFrom<WireReleasePreparation> for api::commands::ReleasePreparation {
    type Error = WireBackendError;

    fn try_from(value: WireReleasePreparation) -> Result<Self, Self::Error> {
        Ok(Self {
            token: value.token.to_api()?,
            leases: value
                .leases
                .into_iter()
                .map(|lease| lease.to_api())
                .collect::<Result<_, _>>()?,
            openings: value
                .openings
                .into_iter()
                .map(|opening| opening.to_api())
                .collect::<Result<_, _>>()?,
            registry: value.registry.to_api()?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireOpeningSnapshot {
    pub incarnation: u64,
    pub history_loading: bool,
    pub history_error: Option<crate::error::WireBackendError>,
    pub source_revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireInputCapabilities {
    pub queue_steering: bool,
    pub queue_follow_up: bool,
    pub compaction: bool,
    pub command_targets: bool,
    pub queue_resume: bool,
    pub model_switch: bool,
    pub thinking_levels: bool,
}

impl From<&InputCapabilities> for WireInputCapabilities {
    fn from(value: &InputCapabilities) -> Self {
        Self {
            queue_steering: value.queue_steering,
            queue_follow_up: value.queue_follow_up,
            compaction: value.compaction,
            command_targets: value.command_targets,
            queue_resume: value.queue_resume,
            model_switch: value.model_switch,
            thinking_levels: value.thinking_levels,
        }
    }
}

impl From<WireInputCapabilities> for InputCapabilities {
    fn from(value: WireInputCapabilities) -> Self {
        InputCapabilities::new(
            value.queue_steering,
            value.queue_follow_up,
            value.compaction,
        )
        .with_command_targets(value.command_targets)
        .with_queue_resume(value.queue_resume)
        .with_settings(value.model_switch, value.thinking_levels)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireSessionCommandInventory {
    pub version: u64,
    pub commands: Vec<WireSessionCommand>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireEditorTextObservation {
    pub lease: crate::lifecycle::WireRuntimeLease,
    pub version: u64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireQueueItemSnapshot {
    pub item: WireQueueItemId,
    pub mode: WirePromptMode,
    pub text: String,
    pub image_count: u64,
    pub mutable: bool,
}

impl TryFrom<&QueueItemSnapshot> for WireQueueItemSnapshot {
    type Error = WireBackendError;

    fn try_from(value: &QueueItemSnapshot) -> Result<Self, Self::Error> {
        Ok(Self {
            item: WireQueueItemId::try_from(&value.item)?,
            mode: value.mode.into(),
            text: value.text.clone(),
            image_count: value.image_count as u64,
            mutable: value.mutable,
        })
    }
}

impl TryFrom<WireQueueItemSnapshot> for QueueItemSnapshot {
    type Error = WireBackendError;

    fn try_from(value: WireQueueItemSnapshot) -> Result<Self, Self::Error> {
        Ok(Self {
            item: value.item.try_into()?,
            mode: value.mode.into(),
            text: value.text,
            image_count: usize::try_from(value.image_count)
                .map_err(|_| WireBackendError::invalid("queue image count is too large"))?,
            mutable: value.mutable,
        })
    }
}

/// A permission request is a wire value, not a domain or UI object.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WirePermissionRequest {
    pub id: String,
    pub tool: String,
    pub title: String,
    pub options: Vec<WirePermissionOption>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WirePermissionOption {
    pub id: String,
    pub label: String,
    pub kind: WirePermissionOptionKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WirePermissionOptionKind {
    AllowOnce,
    AllowAlways,
    RejectOnce,
    RejectAlways,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireQueuePauseReason {
    Cancelled,
    TurnFailed,
    SettingsChanged,
    InputRefused,
    Stopped,
}

/// Queue state is explicit; no domain enum or `Value` crosses the wire.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireQueueState {
    pub pause: Option<WireQueuePauseReason>,
}

impl From<&octarium_domain::session::permission::PermissionRequest> for WirePermissionRequest {
    fn from(value: &octarium_domain::session::permission::PermissionRequest) -> Self {
        Self {
            id: value.id.clone(),
            tool: value.tool.clone(),
            title: value.title.clone(),
            options: value
                .options
                .iter()
                .map(WirePermissionOption::from)
                .collect(),
        }
    }
}

impl From<&octarium_domain::session::permission::PermissionOption> for WirePermissionOption {
    fn from(value: &octarium_domain::session::permission::PermissionOption) -> Self {
        Self {
            id: value.id.clone(),
            label: value.label.clone(),
            kind: value.kind.into(),
        }
    }
}

impl From<octarium_domain::session::permission::PermissionOptionKind> for WirePermissionOptionKind {
    fn from(value: octarium_domain::session::permission::PermissionOptionKind) -> Self {
        match value {
            octarium_domain::session::permission::PermissionOptionKind::AllowOnce => {
                Self::AllowOnce
            }
            octarium_domain::session::permission::PermissionOptionKind::AllowAlways => {
                Self::AllowAlways
            }
            octarium_domain::session::permission::PermissionOptionKind::RejectOnce => {
                Self::RejectOnce
            }
            octarium_domain::session::permission::PermissionOptionKind::RejectAlways => {
                Self::RejectAlways
            }
        }
    }
}

impl From<WirePermissionOptionKind> for octarium_domain::session::permission::PermissionOptionKind {
    fn from(value: WirePermissionOptionKind) -> Self {
        match value {
            WirePermissionOptionKind::AllowOnce => Self::AllowOnce,
            WirePermissionOptionKind::AllowAlways => Self::AllowAlways,
            WirePermissionOptionKind::RejectOnce => Self::RejectOnce,
            WirePermissionOptionKind::RejectAlways => Self::RejectAlways,
        }
    }
}

impl TryFrom<WirePermissionRequest> for octarium_domain::session::permission::PermissionRequest {
    type Error = WireBackendError;
    fn try_from(value: WirePermissionRequest) -> Result<Self, Self::Error> {
        Ok(Self::new(
            value.id,
            value.tool,
            value.title,
            value
                .options
                .into_iter()
                .map(octarium_domain::session::permission::PermissionOption::try_from)
                .collect::<Result<_, _>>()?,
        ))
    }
}

impl TryFrom<WirePermissionOption> for octarium_domain::session::permission::PermissionOption {
    type Error = WireBackendError;
    fn try_from(value: WirePermissionOption) -> Result<Self, Self::Error> {
        Ok(Self::new(value.id, value.label, value.kind.into()))
    }
}

impl From<octarium_domain::session::queue::QueueState> for WireQueueState {
    fn from(value: octarium_domain::session::queue::QueueState) -> Self {
        Self {
            pause: value.pause.map(Into::into),
        }
    }
}

impl From<octarium_domain::session::queue::QueuePauseReason> for WireQueuePauseReason {
    fn from(value: octarium_domain::session::queue::QueuePauseReason) -> Self {
        match value {
            octarium_domain::session::queue::QueuePauseReason::Cancelled => Self::Cancelled,
            octarium_domain::session::queue::QueuePauseReason::TurnFailed => Self::TurnFailed,
            octarium_domain::session::queue::QueuePauseReason::SettingsChanged => {
                Self::SettingsChanged
            }
            octarium_domain::session::queue::QueuePauseReason::InputRefused => Self::InputRefused,
            octarium_domain::session::queue::QueuePauseReason::Stopped => Self::Stopped,
        }
    }
}

impl From<WireQueuePauseReason> for octarium_domain::session::queue::QueuePauseReason {
    fn from(value: WireQueuePauseReason) -> Self {
        match value {
            WireQueuePauseReason::Cancelled => Self::Cancelled,
            WireQueuePauseReason::TurnFailed => Self::TurnFailed,
            WireQueuePauseReason::SettingsChanged => Self::SettingsChanged,
            WireQueuePauseReason::InputRefused => Self::InputRefused,
            WireQueuePauseReason::Stopped => Self::Stopped,
        }
    }
}

impl From<WireQueueState> for octarium_domain::session::queue::QueueState {
    fn from(value: WireQueueState) -> Self {
        Self::new(value.pause.map(Into::into))
    }
}

/// Complete observable session state at one revision.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WireSessionSnapshot {
    pub key: WireSessionKey,
    pub summary: WireSessionSummary,
    pub opening: Option<WireOpeningSnapshot>,
    pub generation: Option<u64>,
    pub input_capabilities: Option<WireInputCapabilities>,
    pub permissions: Vec<WirePermissionRequest>,
    pub permission_timeout: Option<(u64, String)>,
    pub commands: Option<WireSessionCommandInventory>,
    pub transition_prepared: bool,
    pub extension_request_version: Option<u64>,
    pub editor_text: Option<WireEditorTextObservation>,
    pub revision: u64,
    pub transcript: WireTranscriptSnapshot,
    pub conversation: WireConversationSnapshot,
    pub settings: crate::lifecycle::WireSettingsSnapshot,
    pub runtime: WireRuntimeState,
    pub queue: Vec<WireQueueItemSnapshot>,
    pub queue_state: Option<WireQueueState>,
}

impl TryFrom<&api::snapshots::SessionSnapshot> for WireSessionSnapshot {
    type Error = WireBackendError;

    fn try_from(value: &api::snapshots::SessionSnapshot) -> Result<Self, Self::Error> {
        Ok(Self {
            key: WireSessionKey::from(&value.key),
            summary: WireSessionSummary::from(&value.summary),
            opening: value.opening.as_ref().map(|opening| WireOpeningSnapshot {
                incarnation: opening.incarnation,
                history_loading: opening.history_loading,
                history_error: opening
                    .history_error
                    .as_ref()
                    .map(crate::error::WireBackendError::from),
                source_revision: opening.source_revision,
            }),
            generation: value.generation,
            input_capabilities: value.input_capabilities.as_ref().map(Into::into),
            permissions: value
                .permissions
                .iter()
                .map(WirePermissionRequest::from)
                .collect(),
            permission_timeout: value.permission_timeout.clone(),
            commands: value
                .commands
                .as_ref()
                .map(|inventory| WireSessionCommandInventory {
                    version: inventory.version,
                    commands: inventory
                        .commands
                        .iter()
                        .map(WireSessionCommand::from)
                        .collect(),
                }),
            transition_prepared: value.transition_prepared,
            extension_request_version: value.extension_request_version.map(|version| version.get()),
            editor_text: value
                .editor_text
                .as_ref()
                .map(|editor| WireEditorTextObservation {
                    lease: crate::lifecycle::WireRuntimeLease::from(&editor.lease),
                    version: editor.version.get(),
                    text: editor.text.clone(),
                }),
            revision: value.revision,
            transcript: WireTranscriptSnapshot::from(&value.transcript),
            conversation: WireConversationSnapshot::try_from(&value.conversation)?,
            settings: crate::lifecycle::WireSettingsSnapshot::from(&value.settings),
            runtime: WireRuntimeState::from(&value.runtime),
            queue: value
                .queue
                .iter()
                .map(WireQueueItemSnapshot::try_from)
                .collect::<Result<_, _>>()?,
            queue_state: value.queue_state.map(WireQueueState::from),
        })
    }
}

impl TryFrom<WireSessionSnapshot> for api::snapshots::SessionSnapshot {
    type Error = WireBackendError;

    fn try_from(value: WireSessionSnapshot) -> Result<Self, Self::Error> {
        Ok(Self {
            key: value.key.to_api()?,
            summary: octarium_domain::session::catalog::SessionSummary::from(&value.summary),
            opening: value
                .opening
                .map(|opening| {
                    Ok::<_, WireBackendError>(api::snapshots::OpeningSnapshot {
                        incarnation: opening.incarnation,
                        history_loading: opening.history_loading,
                        history_error: opening.history_error.map(|error| error.to_api()),
                        source_revision: opening.source_revision,
                    })
                })
                .transpose()?,
            generation: value.generation,
            input_capabilities: value.input_capabilities.map(Into::into),
            permissions: value
                .permissions
                .into_iter()
                .map(octarium_domain::session::permission::PermissionRequest::try_from)
                .collect::<Result<_, _>>()?,
            permission_timeout: value.permission_timeout,
            commands: value.commands.map(|inventory| {
                api::snapshots::SessionCommandInventory::new(
                    inventory.version,
                    inventory
                        .commands
                        .into_iter()
                        .map(api::queries::SessionCommand::from)
                        .collect(),
                )
            }),
            transition_prepared: value.transition_prepared,
            extension_request_version: value
                .extension_request_version
                .map(|sequence| {
                    NonZeroU64::new(sequence)
                        .map(api::identity::ExtensionRequestVersion::new)
                        .ok_or_else(|| {
                            WireBackendError::invalid("extension request version must be non-zero")
                        })
                })
                .transpose()?,
            editor_text: value
                .editor_text
                .map(|editor| {
                    Ok::<_, WireBackendError>(EditorTextObservation {
                        lease: editor.lease.to_api()?,
                        version: EditorTextVersion::new(
                            NonZeroU64::new(editor.version).ok_or_else(|| {
                                WireBackendError::invalid("editor version must be non-zero")
                            })?,
                        ),
                        text: editor.text,
                    })
                })
                .transpose()?,
            revision: value.revision,
            transcript: value.transcript.into(),
            conversation: value.conversation.try_into()?,
            settings: value.settings.to_api()?,
            runtime: RuntimeState::from(&value.runtime),
            queue: value
                .queue
                .into_iter()
                .map(QueueItemSnapshot::try_from)
                .collect::<Result<_, _>>()?,
            queue_state: value.queue_state.map(Into::into),
        })
    }
}

impl crate::lifecycle::WireRuntimeLease {
    pub fn to_api(&self) -> Result<api::identity::RuntimeLease, WireBackendError> {
        Ok(api::identity::RuntimeLease {
            service: self.service.to_api()?,
            session: self.session.to_api()?,
            generation: self.generation,
        })
    }
}
