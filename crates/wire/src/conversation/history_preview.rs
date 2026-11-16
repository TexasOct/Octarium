//! Preview of a saved session file: its source fingerprint, recorded selections
//! and the owned conversation observed before the session is opened.
//!
//! The preview is read-only. It grants no live session or execution authority.

use octarium_api as api;
use serde::{Deserialize, Serialize};

use crate::{
    conversation::{WireConversationSnapshot, WireHistoryBatch},
    error::WireBackendError,
    files::WireFileFingerprint,
    ids::WirePath,
    lifecycle::{WireModelChoice, WireThinkingChoice},
    subagents::WireRetainedObservation,
};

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
mod tests;
