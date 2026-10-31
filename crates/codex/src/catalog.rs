//! Read-only MiniPi descriptor discovery; never guesses native Codex rollout paths.
use std::{
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use minipi_agent_protocol::{
    AgentCatalog, AgentCatalogError, CapturedHistory, ModelCatalog, NativeSessionRef,
    RecordedSelection, SavedHistory, SavedOpening, SavedSession,
    catalog::{ExecutionSource, SavedSourceIdentity},
};
use minipi_domain::{RuntimeState, SessionId, SessionSummary};
use serde_json::Value;

use crate::{
    protocol::Projection,
    storage::{self, Descriptor},
};

pub(crate) struct CodexCatalog(pub(crate) crate::CodexConfig);
fn corrupt(error: impl ToString) -> AgentCatalogError {
    AgentCatalogError::Corrupt {
        detail: error.to_string(),
    }
}
fn file(native: &NativeSessionRef) -> Result<&Path, AgentCatalogError> {
    native
        .as_file()
        .filter(|path| {
            path.extension().is_some_and(|ext| ext == "jsonl")
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().ends_with(".codex.jsonl"))
        })
        .ok_or(AgentCatalogError::Unsupported)
}
fn history(descriptor: &Descriptor, id: &SessionId) -> Result<SavedHistory, AgentCatalogError> {
    let selection = &descriptor.snapshot["selection"];
    let model = selection["model"]["id"].as_str().unwrap_or("unknown");
    let mut projection = Projection::new(&id.0, &serde_json::json!({"thread":{"id":descriptor.thread(),"name":selection["name"]},"model":model,"reasoningEffort":selection["thinking"]})).map_err(corrupt)?;
    projection.restore(&descriptor.snapshot).map_err(corrupt)?;
    Ok(SavedHistory {
        batch: projection.history(None).map_err(corrupt)?,
        selection: RecordedSelection {
            model: serde_json::from_value(selection["model"].clone())
                .ok()
                .map(|model: minipi_agent_protocol::AvailableModel| model.identity()),
            thinking: selection["thinking"].as_str().map(Into::into),
            has_messages: descriptor.snapshot["items"]
                .as_array()
                .is_some_and(|items| !items.is_empty()),
            ..Default::default()
        },
        observation: Default::default(),
    })
}
impl AgentCatalog for CodexCatalog {
    fn storage_root(&self, workspace: &Path) -> Result<PathBuf, AgentCatalogError> {
        Ok(workspace.join(".minipi/codex"))
    }
    fn execution_source(
        &self,
        request: &minipi_agent_protocol::AgentLaunchRequest,
    ) -> Result<Option<ExecutionSource>, AgentCatalogError> {
        request
            .resume
            .as_ref()
            .map(|native| {
                let path = file(native)?;
                let descriptor = storage::read(path, &request.workspace, &request.session)?;
                Ok(ExecutionSource::Opaque {
                    namespace: "codex-app-server".into(),
                    key: serde_json::to_string(&serde_json::json!([
                        descriptor.home(),
                        descriptor.thread()
                    ]))
                    .map_err(corrupt)?,
                })
            })
            .transpose()
    }
    fn source_identity(&self, prefix: &[u8]) -> Result<SavedSourceIdentity, AgentCatalogError> {
        let header: Value = serde_json::from_slice(prefix).map_err(corrupt)?;
        let id = crate::protocol::token(&header["id"])
            .ok_or_else(|| corrupt("missing descriptor session ID"))?;
        let cwd = header["cwd"]
            .as_str()
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or_else(|| corrupt("missing descriptor workspace"))?;
        storage::validate_header(&header, &cwd, &SessionId::new(id))?;
        Ok(SavedSourceIdentity {
            session: SessionId::new(id),
            workspace: cwd,
            format_version: Some(1),
        })
    }
    fn saved_sessions(
        &self,
        workspace: &Path,
        root: &Path,
    ) -> Result<Vec<SavedSession>, AgentCatalogError> {
        let files = match std::fs::read_dir(root) {
            Ok(files) => files,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(error) => {
                return Err(AgentCatalogError::Io {
                    detail: error.to_string(),
                });
            }
        };
        let mut saved = vec![];
        for candidate in files.take(4097) {
            if saved.len() >= 4096 {
                return Err(corrupt("Codex saved session count exceeds bound"));
            }
            let path = candidate
                .map_err(|e| AgentCatalogError::Io {
                    detail: e.to_string(),
                })?
                .path();
            let Some(name) = path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_suffix(".codex.jsonl"))
            else {
                continue;
            };
            let id = SessionId::new(name);
            let descriptor = storage::read(&path, workspace, &id)?;
            let history = history(&descriptor, &id)?;
            let first = history
                .batch
                .entries
                .iter()
                .find_map(|entry| match &entry.kind {
                    minipi_domain::session::history::SessionEntryKind::Message(message)
                        if message.role == minipi_domain::session::message::MessageRole::User =>
                    {
                        Some(message.plain_text())
                    }
                    _ => None,
                });
            let name = descriptor.snapshot["selection"]["name"]
                .as_str()
                .map(str::to_owned);
            let last_activity = std::fs::metadata(&path)
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |time| time.as_secs());
            saved.push(SavedSession {
                native: descriptor.native(),
                summary: SessionSummary {
                    id,
                    session_file: Some(path),
                    workspace_root: workspace.into(),
                    name: name.clone(),
                    name_display: name.map(Into::into),
                    first_message: first.map(Into::into),
                    last_activity,
                    runtime_state: RuntimeState::Dormant,
                    unread_activity: false,
                },
            });
        }
        Ok(saved)
    }
    fn open_saved(
        &self,
        workspace: &Path,
        expected: &SessionId,
        native: &NativeSessionRef,
    ) -> Result<SavedOpening, AgentCatalogError> {
        let descriptor = storage::read(file(native)?, workspace, expected)?;
        Ok(SavedOpening {
            session: expected.clone(),
            native: native.clone(),
            history: history(&descriptor, expected)?,
        })
    }
    fn model_catalog(&self, workspace: &Path) -> Result<ModelCatalog, AgentCatalogError> {
        crate::runtime::model_catalog(self.0.clone(), workspace).map_err(|detail| {
            AgentCatalogError::Unavailable {
                reason: detail,
                hint: None,
            }
        })
    }
    fn read_captured(
        &self,
        workspace: &Path,
        expected: &SessionId,
        native: &NativeSessionRef,
        bytes: &[u8],
    ) -> Result<CapturedHistory, AgentCatalogError> {
        let descriptor = storage::decode(file(native)?, workspace, expected, bytes)?;
        Ok(CapturedHistory {
            recorded_workspace: workspace.into(),
            format_version: 1,
            history: history(&descriptor, expected)?,
        })
    }
    fn native_ref(&self, _: &Path, path: &Path) -> Option<NativeSessionRef> {
        file(&NativeSessionRef::file(path))
            .ok()
            .map(|_| NativeSessionRef::file(path))
    }
}
