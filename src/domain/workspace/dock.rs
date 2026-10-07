//! Panel identity and payload validation; no recursive layout state lives here.
use super::{WorkspaceFileId, WorkspaceTabKey};
use crate::domain::SessionId;
use serde_json::{Value, json};
use std::fmt;

pub const MAX_LAYOUT_DEPTH: usize = 32;
pub const MAX_LAYOUT_NODES: usize = 2048;
pub const MAX_OPEN_TABS: usize = 256;
pub const MAX_EXPANDED_PATHS: usize = 4096;
pub const MAX_PANEL_PAYLOAD_BYTES: usize = 16 * 1024;
pub const SESSION_PANEL_NAME: &str = "MiniPiSessionPanel";
pub const FILE_PANEL_NAME: &str = "MiniPiFilePanel";

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WorkspacePanelPayload {
    Session(SessionId),
    File(WorkspaceFileId),
}

impl WorkspacePanelPayload {
    pub fn key(&self) -> WorkspaceTabKey {
        match self {
            Self::Session(session_id) => WorkspaceTabKey::session(session_id.clone()),
            Self::File(path) => WorkspaceTabKey::file(path.clone()),
        }
    }

    pub fn panel_name(&self) -> &'static str {
        match self {
            Self::Session(_) => SESSION_PANEL_NAME,
            Self::File(_) => FILE_PANEL_NAME,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum DecodedPanelPayload {
    Known(WorkspacePanelPayload),
    Unknown { kind: String, raw: Value },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PanelPayloadError {
    TooLarge,
    NotAnObject,
    MissingKind,
    InvalidSessionId,
    InvalidFilePath(String),
    UnexpectedField(String),
    PanelNameMismatch,
}

impl fmt::Display for PanelPayloadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => formatter.write_str("panel payload exceeds the size limit"),
            Self::NotAnObject => formatter.write_str("panel payload is not an object"),
            Self::MissingKind => formatter.write_str("panel payload has no string kind"),
            Self::InvalidSessionId => {
                formatter.write_str("panel payload has an invalid session id")
            }
            Self::InvalidFilePath(error) => {
                write!(formatter, "panel payload path is invalid: {error}")
            }
            Self::UnexpectedField(field) => {
                write!(formatter, "panel payload contains unexpected field {field}")
            }
            Self::PanelNameMismatch => {
                formatter.write_str("panel name does not match its payload kind")
            }
        }
    }
}

impl std::error::Error for PanelPayloadError {}

pub fn encode_panel_payload(payload: &WorkspacePanelPayload) -> Value {
    match payload {
        WorkspacePanelPayload::Session(session_id) => {
            json!({"kind": "session", "sessionId": session_id})
        }
        WorkspacePanelPayload::File(path) => json!({"kind": "file", "path": path}),
    }
}

pub fn decode_panel_payload(value: &Value) -> Result<DecodedPanelPayload, PanelPayloadError> {
    if serde_json::to_vec(value).map_or(true, |bytes| bytes.len() > MAX_PANEL_PAYLOAD_BYTES) {
        return Err(PanelPayloadError::TooLarge);
    }
    let object = value.as_object().ok_or(PanelPayloadError::NotAnObject)?;
    let kind = object
        .get("kind")
        .and_then(Value::as_str)
        .ok_or(PanelPayloadError::MissingKind)?;
    if kind.is_empty() || kind.len() > 64 || kind.chars().any(char::is_control) {
        return Err(PanelPayloadError::MissingKind);
    }
    match kind {
        "session" => {
            reject_unexpected_fields(object.keys(), &["kind", "sessionId"])?;
            let session_id = object
                .get("sessionId")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty() && id.len() <= 512 && !id.chars().any(char::is_control))
                .ok_or(PanelPayloadError::InvalidSessionId)?;
            Ok(DecodedPanelPayload::Known(WorkspacePanelPayload::Session(
                SessionId::new(session_id),
            )))
        }
        "file" => {
            reject_unexpected_fields(object.keys(), &["kind", "path"])?;
            let path = object
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| PanelPayloadError::InvalidFilePath("path is not a string".into()))?;
            let path = WorkspaceFileId::new(path)
                .map_err(|error| PanelPayloadError::InvalidFilePath(error.to_string()))?;
            Ok(DecodedPanelPayload::Known(WorkspacePanelPayload::File(
                path,
            )))
        }
        unknown => {
            reject_unexpected_fields(object.keys(), &["kind", "id", "path"])?;
            if let Some(id) = object.get("id")
                && !id.as_str().is_some_and(|id| {
                    !id.is_empty() && id.len() <= 512 && !id.chars().any(char::is_control)
                })
            {
                return Err(PanelPayloadError::InvalidSessionId);
            }
            if let Some(path) = object.get("path") {
                let path = path.as_str().ok_or_else(|| {
                    PanelPayloadError::InvalidFilePath("path is not a string".into())
                })?;
                WorkspaceFileId::new(path)
                    .map_err(|error| PanelPayloadError::InvalidFilePath(error.to_string()))?;
            }
            Ok(DecodedPanelPayload::Unknown {
                kind: unknown.to_owned(),
                raw: value.clone(),
            })
        }
    }
}

fn reject_unexpected_fields<'a>(
    fields: impl Iterator<Item = &'a String>,
    expected: &[&str],
) -> Result<(), PanelPayloadError> {
    for field in fields {
        if !expected.contains(&field.as_str()) {
            return Err(PanelPayloadError::UnexpectedField(field.clone()));
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum UnavailableResourceReason {
    MissingSession,
    MissingFile,
    FileIsNotRegular,
    UnknownPanel { panel_name: String, kind: String },
}
