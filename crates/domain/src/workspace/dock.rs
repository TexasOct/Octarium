//! Panel identity and payload validation; no recursive layout state lives here.
use super::{WorkspaceFileId, WorkspaceTabKey, WorkspaceTerminalId};
use crate::SessionId;
use serde_json::Value;
use std::fmt;

#[cfg(test)]
mod agent_tests;
mod payload_wire;
use payload_wire::{FuturePanelFieldsWire, PanelKindWire};
pub use payload_wire::{KnownPanelPayloadWire, PanelPayloadWire};

pub const MAX_LAYOUT_DEPTH: usize = 32;
pub const MAX_LAYOUT_NODES: usize = 2048;
pub const MAX_OPEN_TABS: usize = 256;
pub const MAX_EXPANDED_PATHS: usize = 4096;
pub const MAX_PANEL_PAYLOAD_BYTES: usize = 16 * 1024;
pub const SESSION_PANEL_NAME: &str = "MiniPiSessionPanel";
pub const SUBAGENTS_BROWSER_PANEL_NAME: &str = "MiniPiSubagentsBrowserPanel";
pub const SUBAGENTS_PANEL_NAME: &str = "MiniPiSubagentsPanel";
pub const AGENT_PANEL_NAME: &str = "MiniPiAgentPanel";
pub const FILE_PANEL_NAME: &str = "MiniPiFilePanel";
pub const TERMINAL_PANEL_NAME: &str = "MiniPiTerminalPanel";

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WorkspacePanelPayload {
    Session(SessionId),
    Subagents(SessionId),
    /// One browser in the containing workspace, independent of session membership.
    SubagentsBrowser,
    Agent {
        session_id: SessionId,
        identity: crate::session::subagents::observation::ObservationIdentity,
    },
    File(WorkspaceFileId),
    Terminal(WorkspaceTerminalId),
}

impl WorkspacePanelPayload {
    pub fn key(&self) -> WorkspaceTabKey {
        match self {
            Self::Session(session_id) => WorkspaceTabKey::session(session_id.clone()),
            Self::Subagents(session_id) => WorkspaceTabKey::subagents(session_id.clone()),
            Self::SubagentsBrowser => WorkspaceTabKey::SubagentsBrowser,
            Self::Agent {
                session_id,
                identity,
            } => WorkspaceTabKey::agent(session_id.clone(), identity.clone()),
            Self::File(path) => WorkspaceTabKey::file(path.clone()),
            Self::Terminal(id) => WorkspaceTabKey::terminal(id.clone()),
        }
    }

    pub fn panel_name(&self) -> &'static str {
        match self {
            Self::Session(_) => SESSION_PANEL_NAME,
            Self::Subagents(_) => SUBAGENTS_PANEL_NAME,
            Self::SubagentsBrowser => SUBAGENTS_BROWSER_PANEL_NAME,
            Self::Agent { .. } => AGENT_PANEL_NAME,
            Self::File(_) => FILE_PANEL_NAME,
            Self::Terminal(_) => TERMINAL_PANEL_NAME,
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
    InvalidAgentIdentity,
    InvalidTerminalId,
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
            Self::InvalidAgentIdentity => {
                formatter.write_str("panel payload has an invalid agent execution identity")
            }
            Self::InvalidTerminalId => {
                formatter.write_str("panel payload has an invalid terminal id")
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
    let wire = match payload {
        WorkspacePanelPayload::SubagentsBrowser => KnownPanelPayloadWire::SubagentsBrowser,
        WorkspacePanelPayload::Session(session_id) => KnownPanelPayloadWire::Session {
            session_id: serde_json::to_value(session_id).expect("session id serializes"),
        },
        WorkspacePanelPayload::Subagents(session_id) => KnownPanelPayloadWire::Subagents {
            session_id: serde_json::to_value(session_id).expect("session id serializes"),
        },
        WorkspacePanelPayload::Agent {
            session_id,
            identity,
        } => KnownPanelPayloadWire::Agent {
            session_id: serde_json::to_value(session_id).expect("session id serializes"),
            identity: serde_json::to_value(identity).expect("agent identity serializes"),
        },
        WorkspacePanelPayload::File(path) => KnownPanelPayloadWire::File {
            path: serde_json::to_value(path).expect("workspace file id serializes"),
        },
        WorkspacePanelPayload::Terminal(id) => KnownPanelPayloadWire::Terminal {
            terminal_id: serde_json::to_value(id).expect("terminal id serializes"),
        },
    };
    serde_json::to_value(wire).expect("panel payload contains only JSON values")
}

pub fn decode_panel_payload(value: &Value) -> Result<DecodedPanelPayload, PanelPayloadError> {
    if serde_json::to_vec(value).map_or(true, |bytes| bytes.len() > MAX_PANEL_PAYLOAD_BYTES) {
        return Err(PanelPayloadError::TooLarge);
    }
    let object = value.as_object().ok_or(PanelPayloadError::NotAnObject)?;
    let header: PanelKindWire = serde_json::from_value(value.clone())
        .expect("object fields are represented as JSON values");
    let kind = header.kind.as_str().ok_or(PanelPayloadError::MissingKind)?;
    if kind.is_empty() || kind.len() > 64 || kind.chars().any(char::is_control) {
        return Err(PanelPayloadError::MissingKind);
    }
    let wire: PanelPayloadWire = serde_json::from_value(value.clone())
        .expect("unknown panel payloads retain any JSON value");
    match wire {
        PanelPayloadWire::Known(KnownPanelPayloadWire::SubagentsBrowser) => {
            reject_unexpected_fields(object.keys(), &["kind"])?;
            Ok(DecodedPanelPayload::Known(
                WorkspacePanelPayload::SubagentsBrowser,
            ))
        }
        PanelPayloadWire::Known(KnownPanelPayloadWire::Agent {
            session_id,
            identity,
        }) => {
            reject_unexpected_fields(object.keys(), &["kind", "sessionId", "identity"])?;
            let session_id = session_id
                .as_str()
                .filter(|id| !id.is_empty() && id.len() <= 512 && !id.chars().any(char::is_control))
                .ok_or(PanelPayloadError::InvalidSessionId)?;
            let fields = identity
                .as_object()
                .ok_or(PanelPayloadError::InvalidAgentIdentity)?;
            reject_unexpected_fields(
                fields.keys(),
                &["ownerSessionUuid", "providerId", "runId", "nodeId"],
            )?;
            let identity: crate::session::subagents::observation::ObservationIdentity =
                serde_json::from_value(identity)
                    .map_err(|_| PanelPayloadError::InvalidAgentIdentity)?;
            if identity.owner_session_uuid != session_id {
                return Err(PanelPayloadError::InvalidAgentIdentity);
            }
            if [
                &identity.owner_session_uuid,
                &identity.provider_id,
                &identity.run_id,
                &identity.node_id,
            ]
            .iter()
            .any(|value| {
                value.is_empty()
                    || value.encode_utf16().count() > 256
                    || value.chars().any(char::is_control)
            }) {
                return Err(PanelPayloadError::InvalidAgentIdentity);
            }
            Ok(DecodedPanelPayload::Known(WorkspacePanelPayload::Agent {
                session_id: SessionId::new(session_id),
                identity,
            }))
        }
        PanelPayloadWire::Known(KnownPanelPayloadWire::Subagents { session_id }) => {
            reject_unexpected_fields(object.keys(), &["kind", "sessionId"])?;
            let session_id = session_id
                .as_str()
                .filter(|id| !id.is_empty() && id.len() <= 512 && !id.chars().any(char::is_control))
                .ok_or(PanelPayloadError::InvalidSessionId)?;
            Ok(DecodedPanelPayload::Known(
                WorkspacePanelPayload::Subagents(SessionId::new(session_id)),
            ))
        }
        PanelPayloadWire::Known(KnownPanelPayloadWire::Session { session_id }) => {
            reject_unexpected_fields(object.keys(), &["kind", "sessionId"])?;
            let session_id = session_id
                .as_str()
                .filter(|id| !id.is_empty() && id.len() <= 512 && !id.chars().any(char::is_control))
                .ok_or(PanelPayloadError::InvalidSessionId)?;
            Ok(DecodedPanelPayload::Known(WorkspacePanelPayload::Session(
                SessionId::new(session_id),
            )))
        }
        PanelPayloadWire::Known(KnownPanelPayloadWire::File { path }) => {
            reject_unexpected_fields(object.keys(), &["kind", "path"])?;
            if !path.is_string() {
                return Err(PanelPayloadError::InvalidFilePath(
                    "path is not a string".into(),
                ));
            }
            let path = serde_json::from_value::<WorkspaceFileId>(path)
                .map_err(|error| PanelPayloadError::InvalidFilePath(error.to_string()))?;
            Ok(DecodedPanelPayload::Known(WorkspacePanelPayload::File(
                path,
            )))
        }
        PanelPayloadWire::Known(KnownPanelPayloadWire::Terminal { terminal_id }) => {
            reject_unexpected_fields(object.keys(), &["kind", "id"])?;
            let id = terminal_id
                .as_str()
                .ok_or(PanelPayloadError::InvalidTerminalId)?;
            let id =
                WorkspaceTerminalId::parse(id).map_err(|_| PanelPayloadError::InvalidTerminalId)?;
            Ok(DecodedPanelPayload::Known(WorkspacePanelPayload::Terminal(
                id,
            )))
        }
        PanelPayloadWire::Unknown(_) => {
            reject_unexpected_fields(object.keys(), &["kind", "id", "path"])?;
            let fields: FuturePanelFieldsWire = serde_json::from_value(value.clone())
                .expect("object fields are represented as JSON values");
            if object.contains_key("id")
                && !fields.id.as_str().is_some_and(|id| {
                    !id.is_empty() && id.len() <= 512 && !id.chars().any(char::is_control)
                })
            {
                return Err(PanelPayloadError::InvalidSessionId);
            }
            if object.contains_key("path") {
                let path = fields.path.as_str().ok_or_else(|| {
                    PanelPayloadError::InvalidFilePath("path is not a string".into())
                })?;
                WorkspaceFileId::new(path)
                    .map_err(|error| PanelPayloadError::InvalidFilePath(error.to_string()))?;
            }
            Ok(DecodedPanelPayload::Unknown {
                kind: kind.to_owned(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn panel_payload_wire_preserves_known_encoding_and_path_normalization() {
        for (payload, expected) in [
            (
                WorkspacePanelPayload::Session(SessionId::new("s-1")),
                json!({"kind": "session", "sessionId": "s-1"}),
            ),
            (
                WorkspacePanelPayload::Subagents(SessionId::new("s-1")),
                json!({"kind": "subagents", "sessionId": "s-1"}),
            ),
            (
                WorkspacePanelPayload::File(WorkspaceFileId::new("./src/main.rs").unwrap()),
                json!({"kind": "file", "path": "src/main.rs"}),
            ),
            (
                WorkspacePanelPayload::File(
                    WorkspaceFileId::from_absolute_path(std::env::temp_dir().join("outside.log"))
                        .unwrap(),
                ),
                json!({"kind": "file", "path": std::env::temp_dir().join("outside.log")}),
            ),
            (
                WorkspacePanelPayload::Terminal(
                    WorkspaceTerminalId::parse("terminal-one").unwrap(),
                ),
                json!({"kind": "terminal", "id": "terminal-one"}),
            ),
        ] {
            assert_eq!(encode_panel_payload(&payload), expected);
            assert_eq!(
                decode_panel_payload(&expected),
                Ok(DecodedPanelPayload::Known(payload))
            );
            let wire: PanelPayloadWire = serde_json::from_value(expected.clone()).unwrap();
            assert!(matches!(wire, PanelPayloadWire::Known(_)));
            assert_eq!(serde_json::to_value(wire).unwrap(), expected);
        }
    }

    #[test]
    fn panel_payload_errors_keep_wrong_types_extras_and_precedence() {
        for invalid in [Value::Null, json!(42), json!([])] {
            assert_eq!(
                decode_panel_payload(&invalid),
                Err(PanelPayloadError::NotAnObject)
            );
        }
        for kind in [
            Value::Null,
            json!(42),
            json!(""),
            json!("\n"),
            json!("x".repeat(65)),
        ] {
            assert_eq!(
                decode_panel_payload(&json!({"kind": kind, "extra": 1})),
                Err(PanelPayloadError::MissingKind)
            );
        }
        for invalid in [
            Value::Null,
            json!(false),
            json!(1),
            json!([]),
            json!({}),
            json!(""),
            json!("\n"),
            json!("x".repeat(513)),
        ] {
            assert_eq!(
                decode_panel_payload(&json!({"kind": "session", "sessionId": invalid})),
                Err(PanelPayloadError::InvalidSessionId)
            );
            assert_eq!(
                decode_panel_payload(&json!({"kind": "future", "id": invalid})),
                Err(PanelPayloadError::InvalidSessionId)
            );
        }
        for kind in ["session", "file", "future"] {
            assert_eq!(
                decode_panel_payload(&json!({"kind": kind, "extra": null})),
                Err(PanelPayloadError::UnexpectedField("extra".into()))
            );
        }
        for kind in ["file", "future"] {
            assert_eq!(
                decode_panel_payload(&json!({"kind": kind, "path": null})),
                Err(PanelPayloadError::InvalidFilePath(
                    "path is not a string".into()
                ))
            );
            let error = WorkspaceFileId::new("../escape").unwrap_err().to_string();
            assert_eq!(
                decode_panel_payload(&json!({"kind": kind, "path": "../escape"})),
                Err(PanelPayloadError::InvalidFilePath(error))
            );
        }
        assert_eq!(
            decode_panel_payload(&json!({"kind": "future", "id": null, "path": null})),
            Err(PanelPayloadError::InvalidSessionId)
        );
        assert_eq!(
            decode_panel_payload(&json!({"kind": "session"})),
            Err(PanelPayloadError::InvalidSessionId)
        );
        assert_eq!(
            decode_panel_payload(&json!({"kind": "file"})),
            Err(PanelPayloadError::InvalidFilePath(
                "path is not a string".into()
            ))
        );
    }

    #[test]
    fn panel_payload_future_leaf_retains_original_value_and_absence() {
        for raw in [
            json!({"kind": "future"}),
            json!({"kind": "future", "id": "42", "path": "./src//main.rs"}),
        ] {
            assert_eq!(
                decode_panel_payload(&raw),
                Ok(DecodedPanelPayload::Unknown {
                    kind: "future".into(),
                    raw: raw.clone()
                })
            );
            let wire: PanelPayloadWire = serde_json::from_value(raw.clone()).unwrap();
            assert_eq!(wire, PanelPayloadWire::Unknown(raw.clone()));
            assert_eq!(serde_json::to_value(wire).unwrap(), raw);
        }
        for raw in [
            json!({}),
            json!({"kind": null}),
            json!({"kind": 42}),
            json!([]),
        ] {
            let wire: PanelPayloadWire = serde_json::from_value(raw.clone()).unwrap();
            assert_eq!(wire, PanelPayloadWire::Unknown(raw));
        }
    }

    #[test]
    fn panel_payload_size_limit_precedes_kind_and_object_checks() {
        let raw = json!("x".repeat(MAX_PANEL_PAYLOAD_BYTES - 2));
        assert_eq!(
            serde_json::to_vec(&raw).unwrap().len(),
            MAX_PANEL_PAYLOAD_BYTES
        );
        assert_eq!(
            decode_panel_payload(&raw),
            Err(PanelPayloadError::NotAnObject)
        );
        let oversized = json!("x".repeat(MAX_PANEL_PAYLOAD_BYTES - 1));
        assert_eq!(
            decode_panel_payload(&oversized),
            Err(PanelPayloadError::TooLarge)
        );
    }

    #[test]
    fn terminal_payload_rejects_missing_invalid_identity_and_unexpected_fields() {
        for id in [
            Value::Null,
            json!(42),
            json!(""),
            json!("with space"),
            json!("\n"),
            json!("x".repeat(129)),
        ] {
            assert_eq!(
                decode_panel_payload(&json!({"kind": "terminal", "id": id})),
                Err(PanelPayloadError::InvalidTerminalId)
            );
        }
        assert_eq!(
            decode_panel_payload(&json!({"kind": "terminal"})),
            Err(PanelPayloadError::InvalidTerminalId)
        );
        assert_eq!(
            decode_panel_payload(&json!({"kind": "terminal", "id": "one", "shell": "/bin/zsh"})),
            Err(PanelPayloadError::UnexpectedField("shell".into()))
        );
    }
}
