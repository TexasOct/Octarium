//! Off-thread captured-source validation; no canonical session registration.
use std::path::PathBuf;

use minipi_api::history_preview::{
    RecordedHistorySelection, SessionHistoryPreview, SessionHistoryPreviewSource,
};

use super::*;
use crate::sessions::service::HistoryPreviewPolicy;

/// Caller must run this on the accounted opening executor after scope admission.
pub(super) fn read_preview(
    session: SessionKey,
    source: PathBuf,
    session_root: PathBuf,
    workspace_root: PathBuf,
    policy: HistoryPreviewPolicy,
) -> Result<QueryResult, BackendError> {
    let relative = source.strip_prefix(&session_root).map_err(|_| {
        BackendError::new(
            ErrorCode::Denied,
            "history source is outside the session root",
        )
    })?;
    // Constructor opens/verifies the existing directory; it creates no store.
    let directory = crate::files::WorkspaceService::for_workspace(
        &session_root,
        session.workspace.workspace.clone(),
    )
    .map_err(|error| BackendError::new(ErrorCode::ReadFailed, error.to_string()))?;
    let (path, bytes, fingerprint) = directory
        .capture_history_preview(relative, policy.max_bytes)
        .map_err(|error| crate::files::api::map_file_error(&session.workspace, error))?;
    let line = bytes
        .split(|byte| *byte == b'\n')
        .next()
        .unwrap_or_default();
    let header: serde_json::Value = serde_json::from_slice(line)
        .map_err(|error| BackendError::new(ErrorCode::ReadFailed, error.to_string()))?;
    if header["type"].as_str() != Some("session")
        || header["id"].as_str() != Some(&session.session.0)
    {
        return Err(BackendError::new(
            ErrorCode::ReadFailed,
            "Pi session header does not match expected identity",
        ));
    }
    let version = match header.get("version") {
        None => 1,
        Some(value) => value.as_u64().ok_or_else(|| {
            BackendError::new(ErrorCode::ReadFailed, "invalid history format version")
        })?,
    };
    if version < 3 {
        return Err(BackendError::new(
            ErrorCode::Unsupported,
            "read-only history requires version 3 or later",
        ));
    }
    let version = u32::try_from(version).map_err(|_| {
        BackendError::new(
            ErrorCode::ReadFailed,
            "history format version is out of range",
        )
    })?;
    let cwd = header["cwd"]
        .as_str()
        .map(PathBuf::from)
        .ok_or_else(|| BackendError::new(ErrorCode::ReadFailed, "history header has no cwd"))?;
    let actual_cwd = cwd
        .canonicalize()
        .map_err(|error| BackendError::new(ErrorCode::ReadFailed, error.to_string()))?;
    let actual_workspace = workspace_root
        .canonicalize()
        .map_err(|error| BackendError::new(ErrorCode::ReadFailed, error.to_string()))?;
    if actual_cwd != actual_workspace {
        return Err(BackendError::new(
            ErrorCode::Denied,
            "history belongs to another workspace",
        ));
    }
    let saved = (policy.reader)(&path, &session.session, &bytes)
        .map_err(|message| BackendError::new(ErrorCode::ReadFailed, message))?;
    let mut conversation = crate::domain::ConversationState::default();
    conversation.apply_history_batch(saved.batch.clone(), crate::domain::HistoryApplyMode::Full);
    conversation.subagent_observation = (*saved.observation).clone();
    let conversation = Box::new(crate::domain::ConversationSnapshot::from(&conversation));
    let model = |identity: crate::pi::protocol::ModelIdentity| minipi_api::commands::ModelChoice {
        provider: identity.provider,
        id: identity.id,
    };
    Ok(QueryResult::SessionHistoryPreview(Arc::new(
        SessionHistoryPreview {
            session,
            source: SessionHistoryPreviewSource {
                path,
                fingerprint,
                recorded_cwd: cwd,
                format_version: version,
            },
            history: saved.batch,
            conversation,
            recorded: RecordedHistorySelection {
                model: saved.selection.model.map(model),
                thinking: saved
                    .selection
                    .thinking
                    .map(|level| minipi_api::commands::ThinkingChoice(level.as_str().into())),
                preceding_model_change: saved.selection.preceding_model_change.map(model),
                has_messages: saved.selection.has_messages,
            },
            observation: saved.observation,
        },
    )))
}
