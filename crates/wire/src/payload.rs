//! Owned mirrors for command/query payload objects and history previews.
//!
//! The transport still carries [`crate::WireEnvelope`] and catalog types; this
//! module only replaces opaque JSON shortcuts with explicit DTOs.

use octarium_api as api;
use serde::{Deserialize, Serialize};

use crate::{
    catalog::WireSessionSummary,
    conversation::{WireConversationSnapshot, WireHistoryBatch, WirePromptImage},
    error::WireBackendError,
    files::WireFileFingerprint,
    ids::WirePath,
    lifecycle::{WireModelChoice, WireRuntimeLease, WireThinkingChoice},
    session::{WirePromptMode, WireQueueItemAction, WireQueueItemId, WireQueueRecoveryKey},
    subagents::WireRetainedObservation,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum WireSessionOpenSource {
    Discovered(WireSessionSummary),
    Pathless,
    SavedFile(WirePath),
}

impl TryFrom<&api::commands::SessionOpenSource> for WireSessionOpenSource {
    type Error = WireBackendError;

    fn try_from(value: &api::commands::SessionOpenSource) -> Result<Self, Self::Error> {
        Ok(match value {
            api::commands::SessionOpenSource::Discovered(summary) => {
                Self::Discovered(summary.into())
            }
            api::commands::SessionOpenSource::Pathless => Self::Pathless,
            api::commands::SessionOpenSource::SavedFile(path) => {
                Self::SavedFile(WirePath::from_path(path)?)
            }
        })
    }
}

impl TryFrom<WireSessionOpenSource> for api::commands::SessionOpenSource {
    type Error = WireBackendError;

    fn try_from(value: WireSessionOpenSource) -> Result<Self, Self::Error> {
        Ok(match value {
            WireSessionOpenSource::Discovered(summary) => Self::Discovered((&summary).into()),
            WireSessionOpenSource::Pathless => Self::Pathless,
            WireSessionOpenSource::SavedFile(path) => Self::SavedFile(path.to_path_buf()),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireInitialModel {
    pub identity: WireModelChoice,
    pub name: String,
    pub reasoning: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireSessionInitialState {
    pub agent: Option<String>,
    pub name: Option<String>,
    pub model: Option<WireInitialModel>,
    pub thinking: Option<WireThinkingChoice>,
}

impl From<&api::commands::SessionInitialState> for WireSessionInitialState {
    fn from(value: &api::commands::SessionInitialState) -> Self {
        Self {
            agent: value.agent.clone(),
            name: value.name.clone(),
            model: value.model.as_ref().map(|model| WireInitialModel {
                identity: (&model.identity).into(),
                name: model.name.clone(),
                reasoning: model.reasoning,
            }),
            thinking: value.thinking.as_ref().map(Into::into),
        }
    }
}

impl From<WireSessionInitialState> for api::commands::SessionInitialState {
    fn from(value: WireSessionInitialState) -> Self {
        Self {
            agent: value.agent,
            name: value.name,
            model: value.model.map(|model| api::commands::InitialModel {
                identity: api::commands::ModelChoice::new(
                    model.identity.provider,
                    model.identity.id,
                ),
                name: model.name,
                reasoning: model.reasoning,
            }),
            thinking: value
                .thinking
                .map(|thinking| api::commands::ThinkingChoice(thinking.0)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireSessionOptionChange {
    pub id: String,
    pub value: String,
}

impl From<&octarium_domain::session::settings::SessionOptionChange> for WireSessionOptionChange {
    fn from(value: &octarium_domain::session::settings::SessionOptionChange) -> Self {
        Self {
            id: value.id.clone(),
            value: value.value.clone(),
        }
    }
}

impl From<WireSessionOptionChange> for octarium_domain::session::settings::SessionOptionChange {
    fn from(value: WireSessionOptionChange) -> Self {
        Self::new(value.id, value.value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireSessionSettingsFence {
    pub lease: WireRuntimeLease,
    pub revision: u64,
}

impl From<&api::commands::SessionSettingsFence> for WireSessionSettingsFence {
    fn from(value: &api::commands::SessionSettingsFence) -> Self {
        Self {
            lease: (&value.lease).into(),
            revision: value.revision,
        }
    }
}

impl WireSessionSettingsFence {
    pub fn to_api(&self) -> Result<api::commands::SessionSettingsFence, WireBackendError> {
        Ok(api::commands::SessionSettingsFence::new(
            self.lease.to_api()?,
            self.revision,
        ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireSettingsChange {
    Model(WireModelChoice),
    Thinking(WireThinkingChoice),
    Option(WireSessionOptionChange),
}

impl From<&api::commands::SettingsChange> for WireSettingsChange {
    fn from(value: &api::commands::SettingsChange) -> Self {
        match value {
            api::commands::SettingsChange::Model(model) => Self::Model(model.into()),
            api::commands::SettingsChange::Thinking(thinking) => Self::Thinking(thinking.into()),
            api::commands::SettingsChange::Option(change) => Self::Option(change.into()),
        }
    }
}

impl From<WireSettingsChange> for api::commands::SettingsChange {
    fn from(value: WireSettingsChange) -> Self {
        match value {
            WireSettingsChange::Model(model) => {
                Self::Model(api::commands::ModelChoice::new(model.provider, model.id))
            }
            WireSettingsChange::Thinking(thinking) => {
                Self::Thinking(api::commands::ThinkingChoice(thinking.0))
            }
            WireSettingsChange::Option(change) => Self::Option(change.into()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireSettingsIntent {
    Refresh,
    Retry,
    Model(WireModelChoice),
    Thinking(WireThinkingChoice),
    Option(WireSessionOptionChange),
    Fenced {
        fence: WireSessionSettingsFence,
        change: WireSettingsChange,
    },
}

impl TryFrom<&api::commands::SettingsIntent> for WireSettingsIntent {
    type Error = WireBackendError;

    fn try_from(value: &api::commands::SettingsIntent) -> Result<Self, Self::Error> {
        Ok(match value {
            api::commands::SettingsIntent::Refresh => Self::Refresh,
            api::commands::SettingsIntent::Retry => Self::Retry,
            api::commands::SettingsIntent::Model(model) => Self::Model(model.into()),
            api::commands::SettingsIntent::Thinking(thinking) => Self::Thinking(thinking.into()),
            api::commands::SettingsIntent::Option(change) => Self::Option(change.into()),
            api::commands::SettingsIntent::Fenced { fence, change } => Self::Fenced {
                fence: fence.into(),
                change: change.into(),
            },
        })
    }
}

impl TryFrom<WireSettingsIntent> for api::commands::SettingsIntent {
    type Error = WireBackendError;

    fn try_from(value: WireSettingsIntent) -> Result<Self, Self::Error> {
        Ok(match value {
            WireSettingsIntent::Refresh => Self::Refresh,
            WireSettingsIntent::Retry => Self::Retry,
            WireSettingsIntent::Model(model) => {
                Self::Model(api::commands::ModelChoice::new(model.provider, model.id))
            }
            WireSettingsIntent::Thinking(thinking) => {
                Self::Thinking(api::commands::ThinkingChoice(thinking.0))
            }
            WireSettingsIntent::Option(change) => Self::Option(change.into()),
            WireSettingsIntent::Fenced { fence, change } => Self::Fenced {
                fence: fence.to_api()?,
                change: change.into(),
            },
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireQueueControlKind {
    ClearQueue,
    StopWork,
}

impl From<api::commands::QueueControlKind> for WireQueueControlKind {
    fn from(value: api::commands::QueueControlKind) -> Self {
        match value {
            api::commands::QueueControlKind::ClearQueue => Self::ClearQueue,
            api::commands::QueueControlKind::StopWork => Self::StopWork,
        }
    }
}

impl From<WireQueueControlKind> for api::commands::QueueControlKind {
    fn from(value: WireQueueControlKind) -> Self {
        match value {
            WireQueueControlKind::ClearQueue => Self::ClearQueue,
            WireQueueControlKind::StopWork => Self::StopWork,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireQueueControlRecovery {
    ControlClear,
    QueueItem,
}

impl From<api::commands::QueueControlRecovery> for WireQueueControlRecovery {
    fn from(value: api::commands::QueueControlRecovery) -> Self {
        match value {
            api::commands::QueueControlRecovery::ControlClear => Self::ControlClear,
            api::commands::QueueControlRecovery::QueueItem => Self::QueueItem,
        }
    }
}

impl From<WireQueueControlRecovery> for api::commands::QueueControlRecovery {
    fn from(value: WireQueueControlRecovery) -> Self {
        match value {
            WireQueueControlRecovery::ControlClear => Self::ControlClear,
            WireQueueControlRecovery::QueueItem => Self::QueueItem,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireQueueItemDisposition {
    Applied,
    Recovered,
    Stopped,
}

impl From<api::commands::QueueItemDisposition> for WireQueueItemDisposition {
    fn from(value: api::commands::QueueItemDisposition) -> Self {
        match value {
            api::commands::QueueItemDisposition::Applied => Self::Applied,
            api::commands::QueueItemDisposition::Recovered => Self::Recovered,
            api::commands::QueueItemDisposition::Stopped => Self::Stopped,
        }
    }
}

impl From<WireQueueItemDisposition> for api::commands::QueueItemDisposition {
    fn from(value: WireQueueItemDisposition) -> Self {
        match value {
            WireQueueItemDisposition::Applied => Self::Applied,
            WireQueueItemDisposition::Recovered => Self::Recovered,
            WireQueueItemDisposition::Stopped => Self::Stopped,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireQueuePayload {
    pub text: String,
    pub images: Vec<WirePromptImage>,
    pub mode: WirePromptMode,
}

impl From<&api::commands::QueuePayload> for WireQueuePayload {
    fn from(value: &api::commands::QueuePayload) -> Self {
        Self {
            text: value.text.clone(),
            images: value.images.iter().map(Into::into).collect(),
            mode: value.mode.into(),
        }
    }
}

impl From<WireQueuePayload> for api::commands::QueuePayload {
    fn from(value: WireQueuePayload) -> Self {
        Self {
            text: value.text,
            images: value.images.into_iter().map(Into::into).collect(),
            mode: value.mode.into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireQueuedText {
    pub steering: Vec<String>,
    pub follow_up: Vec<String>,
    pub steering_images: Vec<WirePromptImage>,
    pub follow_up_images: Vec<WirePromptImage>,
}

impl From<&api::commands::QueuedText> for WireQueuedText {
    fn from(value: &api::commands::QueuedText) -> Self {
        Self {
            steering: value.steering.clone(),
            follow_up: value.follow_up.clone(),
            steering_images: value.steering_images.iter().map(Into::into).collect(),
            follow_up_images: value.follow_up_images.iter().map(Into::into).collect(),
        }
    }
}

impl From<WireQueuedText> for api::commands::QueuedText {
    fn from(value: WireQueuedText) -> Self {
        Self {
            steering: value.steering,
            follow_up: value.follow_up,
            steering_images: value.steering_images.into_iter().map(Into::into).collect(),
            follow_up_images: value.follow_up_images.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireQueueControlReceipt {
    pub kind: WireQueueControlKind,
    pub recovery: WireQueueControlRecovery,
    pub lease: WireRuntimeLease,
    pub request: crate::ids::WireRequestId,
    pub operation: crate::ids::WireRequestId,
    pub clear: Result<WireQueuedText, WireBackendError>,
    pub abort: Option<Result<(), WireBackendError>>,
}

impl TryFrom<&api::commands::QueueControlReceipt> for WireQueueControlReceipt {
    type Error = WireBackendError;

    fn try_from(value: &api::commands::QueueControlReceipt) -> Result<Self, Self::Error> {
        Ok(Self {
            kind: value.kind.into(),
            recovery: value.recovery.into(),
            lease: (&value.lease).into(),
            request: (&value.request).into(),
            operation: (&value.operation).into(),
            clear: match &value.clear {
                Ok(text) => Ok(text.into()),
                Err(error) => Err(error.into()),
            },
            abort: value.abort.as_ref().map(|result| match result {
                Ok(()) => Ok(()),
                Err(error) => Err(error.into()),
            }),
        })
    }
}

impl TryFrom<WireQueueControlReceipt> for api::commands::QueueControlReceipt {
    type Error = WireBackendError;

    fn try_from(value: WireQueueControlReceipt) -> Result<Self, Self::Error> {
        Ok(Self {
            kind: value.kind.into(),
            recovery: value.recovery.into(),
            lease: value.lease.to_api()?,
            request: value.request.to_api()?,
            operation: value.operation.to_api()?,
            clear: match value.clear {
                Ok(text) => Ok(text.into()),
                Err(error) => Err(error.to_api()),
            },
            abort: value
                .abort
                .map(|result| result.map_err(|error| error.to_api())),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireQueueItemReceipt {
    pub request: crate::ids::WireRequestId,
    pub operation: crate::ids::WireRequestId,
    pub lease: WireRuntimeLease,
    pub item: WireQueueItemId,
    pub action: WireQueueItemAction,
    pub disposition: WireQueueItemDisposition,
    pub recovery: Vec<WireQueuePayload>,
    pub error: Option<WireBackendError>,
}

impl TryFrom<&api::commands::QueueItemReceipt> for WireQueueItemReceipt {
    type Error = WireBackendError;

    fn try_from(value: &api::commands::QueueItemReceipt) -> Result<Self, Self::Error> {
        Ok(Self {
            request: (&value.request).into(),
            operation: (&value.operation).into(),
            lease: (&value.lease).into(),
            item: WireQueueItemId::try_from(&value.item)?,
            action: value.action.into(),
            disposition: value.disposition.into(),
            recovery: value.recovery.iter().map(Into::into).collect(),
            error: value.error.as_ref().map(Into::into),
        })
    }
}

impl TryFrom<WireQueueItemReceipt> for api::commands::QueueItemReceipt {
    type Error = WireBackendError;

    fn try_from(value: WireQueueItemReceipt) -> Result<Self, Self::Error> {
        Ok(Self {
            request: value.request.to_api()?,
            operation: value.operation.to_api()?,
            lease: value.lease.to_api()?,
            item: value.item.try_into()?,
            action: value.action.into(),
            disposition: value.disposition.into(),
            recovery: value.recovery.into_iter().map(Into::into).collect(),
            error: value.error.map(|error| error.to_api()),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireQueueRecoverySnapshot {
    pub key: WireQueueRecoveryKey,
    pub payloads: Vec<WireQueuePayload>,
}

impl TryFrom<&api::commands::QueueRecoverySnapshot> for WireQueueRecoverySnapshot {
    type Error = WireBackendError;

    fn try_from(value: &api::commands::QueueRecoverySnapshot) -> Result<Self, Self::Error> {
        Ok(Self {
            key: WireQueueRecoveryKey::try_from(&value.key)?,
            payloads: value.payloads.iter().map(Into::into).collect(),
        })
    }
}

impl TryFrom<WireQueueRecoverySnapshot> for api::commands::QueueRecoverySnapshot {
    type Error = WireBackendError;

    fn try_from(value: WireQueueRecoverySnapshot) -> Result<Self, Self::Error> {
        Ok(Self {
            key: value.key.try_into()?,
            payloads: value.payloads.into_iter().map(Into::into).collect(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WirePreparedOpening {
    pub session: crate::ids::WireSessionKey,
    pub lease: Option<WireRuntimeLease>,
    pub before: Option<u64>,
    pub after: Option<u64>,
}

impl From<&api::commands::PreparedOpening> for WirePreparedOpening {
    fn from(value: &api::commands::PreparedOpening) -> Self {
        Self {
            session: (&value.session).into(),
            lease: value.lease.as_ref().map(Into::into),
            before: value.before,
            after: value.after,
        }
    }
}

impl WirePreparedOpening {
    pub fn to_api(&self) -> Result<api::commands::PreparedOpening, WireBackendError> {
        Ok(api::commands::PreparedOpening {
            session: self.session.to_api()?,
            lease: self
                .lease
                .as_ref()
                .map(WireRuntimeLease::to_api)
                .transpose()?,
            before: self.before,
            after: self.after,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireCapturedRegistryAuthority {
    pub backend_id: crate::ids::WireBackendId,
    pub generation: String,
    pub revision: u64,
    pub session_epochs: std::collections::HashMap<String, u64>,
    pub projects: std::collections::HashMap<String, crate::catalog::WireProjectMetadata>,
    pub workspaces: std::collections::HashMap<String, crate::catalog::WireWorkspaceDefinition>,
}

impl From<&api::commands::CapturedRegistryAuthority> for WireCapturedRegistryAuthority {
    fn from(value: &api::commands::CapturedRegistryAuthority) -> Self {
        Self {
            backend_id: crate::ids::WireBackendId::from_api(&value.backend_id),
            generation: value.generation.clone(),
            revision: value.revision,
            session_epochs: value
                .session_epochs
                .iter()
                .map(|(session, epoch)| (session.0.clone(), *epoch))
                .collect(),
            projects: value
                .projects
                .iter()
                .map(|(id, metadata)| (id.as_str().to_owned(), metadata.into()))
                .collect(),
            workspaces: value
                .workspaces
                .iter()
                .map(|(id, definition)| (id.as_str().to_owned(), definition.into()))
                .collect(),
        }
    }
}

impl WireCapturedRegistryAuthority {
    pub fn to_api(&self) -> Result<api::commands::CapturedRegistryAuthority, WireBackendError> {
        Ok(api::commands::CapturedRegistryAuthority {
            backend_id: self.backend_id.to_api()?,
            generation: self.generation.clone(),
            revision: self.revision,
            session_epochs: self
                .session_epochs
                .iter()
                .map(|(session, epoch)| (octarium_domain::SessionId::new(session.clone()), *epoch))
                .collect(),
            projects: self
                .projects
                .iter()
                .map(|(id, metadata)| {
                    let id = octarium_domain::workspace::ProjectId::from_persisted_path(
                        std::path::Path::new(id),
                    )
                    .map_err(|error| {
                        WireBackendError::invalid(format!("project id is not canonical: {error}"))
                    })?;
                    Ok((id, metadata.to_api()?))
                })
                .collect::<Result<_, WireBackendError>>()?,
            workspaces: self
                .workspaces
                .iter()
                .map(|(id, definition)| {
                    let id = octarium_domain::workspace::WorkspaceId::parse(id.clone()).map_err(
                        |error| {
                            WireBackendError::invalid(format!("workspace id is invalid: {error}"))
                        },
                    )?;
                    Ok((id, definition.to_api()?))
                })
                .collect::<Result<_, WireBackendError>>()?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireSessionHistoryPreviewSource {
    pub path: WirePath,
    pub fingerprint: WireFileFingerprint,
    pub recorded_cwd: WirePath,
    pub format_version: u32,
}

impl TryFrom<&api::history_preview::SessionHistoryPreviewSource>
    for WireSessionHistoryPreviewSource
{
    type Error = WireBackendError;

    fn try_from(
        value: &api::history_preview::SessionHistoryPreviewSource,
    ) -> Result<Self, Self::Error> {
        Ok(Self {
            path: WirePath::from_path(&value.path)?,
            fingerprint: (&value.fingerprint).into(),
            recorded_cwd: WirePath::from_path(&value.recorded_cwd)?,
            format_version: value.format_version,
        })
    }
}

impl TryFrom<WireSessionHistoryPreviewSource>
    for api::history_preview::SessionHistoryPreviewSource
{
    type Error = WireBackendError;

    fn try_from(value: WireSessionHistoryPreviewSource) -> Result<Self, Self::Error> {
        Ok(Self {
            path: value.path.to_path_buf(),
            fingerprint: (&value.fingerprint).into(),
            recorded_cwd: value.recorded_cwd.to_path_buf(),
            format_version: value.format_version,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireRecordedHistorySelection {
    pub model: Option<WireModelChoice>,
    pub thinking: Option<WireThinkingChoice>,
    pub preceding_model_change: Option<WireModelChoice>,
    pub has_messages: bool,
}

impl From<&api::history_preview::RecordedHistorySelection> for WireRecordedHistorySelection {
    fn from(value: &api::history_preview::RecordedHistorySelection) -> Self {
        Self {
            model: value.model.as_ref().map(Into::into),
            thinking: value.thinking.as_ref().map(Into::into),
            preceding_model_change: value.preceding_model_change.as_ref().map(Into::into),
            has_messages: value.has_messages,
        }
    }
}

impl From<WireRecordedHistorySelection> for api::history_preview::RecordedHistorySelection {
    fn from(value: WireRecordedHistorySelection) -> Self {
        Self {
            model: value
                .model
                .map(|model| api::commands::ModelChoice::new(model.provider, model.id)),
            thinking: value
                .thinking
                .map(|thinking| api::commands::ThinkingChoice(thinking.0)),
            preceding_model_change: value
                .preceding_model_change
                .map(|model| api::commands::ModelChoice::new(model.provider, model.id)),
            has_messages: value.has_messages,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireSessionHistoryPreview {
    pub session: crate::ids::WireSessionKey,
    pub source: WireSessionHistoryPreviewSource,
    pub history: WireHistoryBatch,
    pub conversation: Box<WireConversationSnapshot>,
    pub recorded: WireRecordedHistorySelection,
    pub observation: Box<WireRetainedObservation>,
}

impl TryFrom<&api::history_preview::SessionHistoryPreview> for WireSessionHistoryPreview {
    type Error = WireBackendError;

    fn try_from(value: &api::history_preview::SessionHistoryPreview) -> Result<Self, Self::Error> {
        Ok(Self {
            session: (&value.session).into(),
            source: (&value.source).try_into()?,
            history: (&value.history).into(),
            conversation: Box::new(WireConversationSnapshot::try_from(&*value.conversation)?),
            recorded: (&value.recorded).into(),
            observation: Box::new((&*value.observation).into()),
        })
    }
}

impl TryFrom<WireSessionHistoryPreview> for api::history_preview::SessionHistoryPreview {
    type Error = WireBackendError;

    fn try_from(value: WireSessionHistoryPreview) -> Result<Self, Self::Error> {
        Ok(Self {
            session: value.session.to_api()?,
            source: value.source.try_into()?,
            history: value.history.into(),
            conversation: Box::new((*value.conversation).try_into()?),
            recorded: value.recorded.into(),
            observation: Box::new((*value.observation).into()),
        })
    }
}

#[cfg(test)]
mod tests {
    use octarium_domain::session::PromptImage;

    use super::*;

    fn image() -> PromptImage {
        PromptImage {
            mime_type: "image/png".into(),
            data: "AAAA".into(),
            display_name: Some("shot.png".into()),
        }
    }

    #[test]
    fn queue_control_recovery_owner_is_explicit_and_required() {
        use api::commands::{
            QueueControlKind, QueueControlReceipt, QueueControlRecovery, QueuedText,
        };
        let lease = test_lease();
        let operation = api::RequestId {
            service: lease.service.clone(),
            sequence: 11,
        };
        let request = api::RequestId {
            sequence: 12,
            ..operation.clone()
        };
        for recovery in [
            QueueControlRecovery::ControlClear,
            QueueControlRecovery::QueueItem,
        ] {
            let receipt = QueueControlReceipt {
                kind: QueueControlKind::StopWork,
                recovery,
                lease: lease.clone(),
                request: request.clone(),
                operation: operation.clone(),
                clear: Ok(QueuedText {
                    follow_up: vec![" exact 文 \n".into()],
                    ..Default::default()
                }),
                abort: Some(Ok(())),
            };
            let wire = WireQueueControlReceipt::try_from(&receipt).unwrap();
            let json = serde_json::to_value(&wire).unwrap();
            let decoded: WireQueueControlReceipt = serde_json::from_value(json.clone()).unwrap();
            let restored: QueueControlReceipt = decoded.try_into().unwrap();
            assert_eq!(restored, receipt);
            assert_ne!(
                restored.request, restored.operation,
                "ID inequality is not custody evidence"
            );
            let mut missing = json.clone();
            missing.as_object_mut().unwrap().remove("recovery");
            assert!(serde_json::from_value::<WireQueueControlReceipt>(missing).is_err());
            let mut unknown = json;
            unknown["recovery"] = serde_json::json!("unrecognized_owner");
            assert!(serde_json::from_value::<WireQueueControlReceipt>(unknown).is_err());
        }
    }

    #[test]
    fn queue_payload_keeps_owned_image_bytes() {
        let payload = api::commands::QueuePayload {
            text: "hello".into(),
            images: vec![image()],
            mode: api::commands::PromptMode::Steer,
        };
        let wire = WireQueuePayload::from(&payload);
        let restored: api::commands::QueuePayload = wire.into();
        assert_eq!(restored.images[0].data.as_ref(), "AAAA");
        assert_eq!(restored.mode, api::commands::PromptMode::Steer);
    }

    #[test]
    fn settings_fenced_roundtrips_lease_and_change() {
        let intent = api::commands::SettingsIntent::Fenced {
            fence: api::commands::SessionSettingsFence::new(test_lease(), 7),
            change: api::commands::SettingsChange::Thinking(api::commands::ThinkingChoice(
                "high".into(),
            )),
        };
        let wire = WireSettingsIntent::try_from(&intent).unwrap();
        let json = serde_json::to_value(&wire).unwrap();
        assert_eq!(json["Fenced"]["fence"]["revision"], 7);
        let restored: api::commands::SettingsIntent = wire.try_into().unwrap();
        assert_eq!(restored, intent);
    }

    #[test]
    fn history_preview_source_and_selection_roundtrip() {
        let source = api::history_preview::SessionHistoryPreviewSource {
            path: std::path::PathBuf::from("/tmp/session.jsonl"),
            fingerprint: octarium_domain::files::FileFingerprint {
                size: 12,
                modified_nanos: Some(34),
                identity: Some((1, 2)),
                content_digest: [7; 32],
            },
            recorded_cwd: std::path::PathBuf::from("/tmp"),
            format_version: 1,
        };
        let wire = WireSessionHistoryPreviewSource::try_from(&source).unwrap();
        let json = serde_json::to_value(&wire).unwrap();
        assert_eq!(json["format_version"], 1);
        assert_eq!(json["path"], "/tmp/session.jsonl");
        let restored: api::history_preview::SessionHistoryPreviewSource = wire.try_into().unwrap();
        assert_eq!(restored, source);

        let recorded = api::history_preview::RecordedHistorySelection {
            model: Some(api::commands::ModelChoice::new("provider", "model")),
            thinking: Some(api::commands::ThinkingChoice("high".into())),
            preceding_model_change: None,
            has_messages: true,
        };
        let wire = WireRecordedHistorySelection::from(&recorded);
        let restored: api::history_preview::RecordedHistorySelection = wire.into();
        assert_eq!(restored, recorded);
    }

    fn test_lease() -> api::identity::RuntimeLease {
        api::identity::RuntimeLease {
            service: api::ServiceId {
                backend: api::BackendId::parse("local").unwrap(),
                epoch: 1,
            },
            session: api::SessionKey {
                workspace: api::WorkspaceKey {
                    backend: api::BackendId::parse("local").unwrap(),
                    workspace: octarium_domain::workspace::WorkspaceId::parse("workspace").unwrap(),
                },
                session: octarium_domain::SessionId::new("session-1"),
            },
            generation: 3,
        }
    }
}
