//! Identity and path vocabulary that crosses the socket.
//!
//! Every type here is plain owned data. Conversion into `octarium-api` validates
//! the bytes a peer sent; conversion out of it cannot fail.

use std::path::{Path, PathBuf};

use octarium_api as api;
use octarium_domain::{
    SessionId,
    workspace::{TerminalAgentKind, WorkspaceFileId, WorkspaceId},
};

use crate::error::WireBackendError;

/// Serializes a `u128` as a decimal string. JSON numbers stop at `u64`, while a
/// service epoch packs a 64-bit clock/process prefix and a 64-bit sequence.
pub(crate) mod u128_text {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(value: &u128, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&value.to_string())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u128, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse()
            .map_err(|error| D::Error::custom(format!("service epoch: {error}")))
    }
}

/// One backend process, as reported by the daemon's bootstrap answer.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct WireBackendId {
    pub value: String,
}

impl WireBackendId {
    pub fn from_api(value: &api::BackendId) -> Self {
        Self {
            value: value.as_str().to_owned(),
        }
    }

    /// Parse the bytes a peer sent, with the backend's own rules.
    pub fn to_api(&self) -> Result<api::BackendId, WireBackendError> {
        api::BackendId::parse(self.value.clone())
            .map_err(|reason| WireBackendError::invalid(format!("backend id: {reason}")))
    }
}

/// One backend incarnation. A cache keyed by an older epoch is void.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct WireServiceId {
    pub backend: WireBackendId,
    #[serde(with = "u128_text")]
    pub epoch: u128,
}

impl WireServiceId {
    pub fn to_api(&self) -> Result<api::ServiceId, WireBackendError> {
        Ok(api::ServiceId {
            backend: self.backend.to_api()?,
            epoch: self.epoch,
        })
    }
}

impl From<&api::ServiceId> for WireServiceId {
    fn from(value: &api::ServiceId) -> Self {
        Self {
            backend: WireBackendId::from_api(&value.backend),
            epoch: value.epoch,
        }
    }
}

/// A user-visible path, always UTF-8. The daemon owns the filesystem.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize)]
#[serde(transparent)]
pub struct WirePath(String);

impl<'de> serde::Deserialize<'de> for WirePath {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = <String as serde::Deserialize>::deserialize(deserializer)?;
        Self::new(value).map_err(serde::de::Error::custom)
    }
}

impl WirePath {
    pub fn new(value: impl Into<String>) -> Result<Self, WireBackendError> {
        let value = value.into();
        if value.is_empty() {
            return Err(WireBackendError::invalid("path is empty"));
        }
        if value.chars().any(char::is_control) {
            return Err(WireBackendError::invalid(
                "path contains a control character",
            ));
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn as_path(&self) -> &Path {
        Path::new(&self.0)
    }

    pub fn to_path_buf(&self) -> PathBuf {
        PathBuf::from(&self.0)
    }

    pub fn from_path(path: &Path) -> Result<Self, WireBackendError> {
        let value = path
            .to_str()
            .ok_or_else(|| WireBackendError::invalid("path is not UTF-8"))?;
        Self::new(value)
    }
}

/// One registered workspace: a backend plus the workspace's local id.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct WireWorkspaceKey {
    pub backend: String,
    pub workspace: String,
}

impl WireWorkspaceKey {
    pub fn to_api(&self) -> Result<api::WorkspaceKey, WireBackendError> {
        let backend = api::BackendId::parse(self.backend.clone())
            .map_err(|reason| WireBackendError::invalid(format!("backend id: {reason}")))?;
        let workspace = WorkspaceId::parse(self.workspace.clone())
            .map_err(|error| WireBackendError::invalid(format!("workspace id: {error}")))?;
        Ok(api::WorkspaceKey { backend, workspace })
    }
}

impl From<&api::WorkspaceKey> for WireWorkspaceKey {
    fn from(value: &api::WorkspaceKey) -> Self {
        Self {
            backend: value.backend.as_str().to_owned(),
            workspace: value.workspace.as_str().to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct WireSessionKey {
    pub workspace: WireWorkspaceKey,
    pub session: String,
}

impl WireSessionKey {
    pub fn to_api(&self) -> Result<api::SessionKey, WireBackendError> {
        Ok(api::SessionKey {
            workspace: self.workspace.to_api()?,
            session: SessionId::new(self.session.clone()),
        })
    }
}

impl From<&api::SessionKey> for WireSessionKey {
    fn from(value: &api::SessionKey) -> Self {
        Self {
            workspace: WireWorkspaceKey::from(&value.workspace),
            session: value.session.0.clone(),
        }
    }
}

#[derive(serde::Serialize)]
pub(crate) struct BorrowedBackendId<'a> {
    value: &'a str,
}

impl<'a> From<&'a api::BackendId> for BorrowedBackendId<'a> {
    fn from(value: &'a api::BackendId) -> Self {
        Self {
            value: value.as_str(),
        }
    }
}

#[derive(serde::Serialize)]
pub(crate) struct BorrowedServiceId<'a> {
    backend: BorrowedBackendId<'a>,
    #[serde(with = "u128_text")]
    epoch: u128,
}

impl<'a> From<&'a api::ServiceId> for BorrowedServiceId<'a> {
    fn from(value: &'a api::ServiceId) -> Self {
        Self {
            backend: (&value.backend).into(),
            epoch: value.epoch,
        }
    }
}

#[derive(serde::Serialize)]
pub(crate) struct BorrowedWorkspaceKey<'a> {
    backend: &'a str,
    workspace: &'a str,
}

impl<'a> From<&'a api::WorkspaceKey> for BorrowedWorkspaceKey<'a> {
    fn from(value: &'a api::WorkspaceKey) -> Self {
        Self {
            backend: value.backend.as_str(),
            workspace: value.workspace.as_str(),
        }
    }
}

#[derive(serde::Serialize)]
pub(crate) struct BorrowedSessionKey<'a> {
    workspace: BorrowedWorkspaceKey<'a>,
    session: &'a str,
}

impl<'a> From<&'a api::SessionKey> for BorrowedSessionKey<'a> {
    fn from(value: &'a api::SessionKey) -> Self {
        Self {
            workspace: (&value.workspace).into(),
            session: value.session.0.as_str(),
        }
    }
}

/// A workspace-relative file id. Never an absolute host path.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize)]
#[serde(transparent)]
pub struct WireWorkspaceFileId(String);

impl<'de> serde::Deserialize<'de> for WireWorkspaceFileId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = <String as serde::Deserialize>::deserialize(deserializer)?;
        Self::new(value).map_err(serde::de::Error::custom)
    }
}

impl WireWorkspaceFileId {
    pub fn new(value: impl Into<String>) -> Result<Self, WireBackendError> {
        let value = value.into();
        if value.is_empty() {
            return Err(WireBackendError::invalid("file id is empty"));
        }
        if value.chars().any(char::is_control) {
            return Err(WireBackendError::invalid(
                "file id contains a control character",
            ));
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn to_api(&self) -> Result<WorkspaceFileId, WireBackendError> {
        WorkspaceFileId::new(&self.0)
            .map_err(|error| WireBackendError::invalid(format!("file id: {error}")))
    }

    pub fn from_api(value: &WorkspaceFileId) -> Result<Self, WireBackendError> {
        let value = value
            .as_path()
            .to_str()
            .ok_or_else(|| WireBackendError::invalid("file id is not UTF-8"))?;
        Self::new(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct WireFileKey {
    pub workspace: WireWorkspaceKey,
    pub file: WireWorkspaceFileId,
}

impl WireFileKey {
    pub fn to_api(&self) -> Result<api::FileKey, WireBackendError> {
        Ok(api::FileKey {
            workspace: self.workspace.to_api()?,
            file: self.file.to_api()?,
        })
    }
}

impl From<&api::FileKey> for WireFileKey {
    fn from(value: &api::FileKey) -> Self {
        Self {
            workspace: WireWorkspaceKey::from(&value.workspace),
            file: WireWorkspaceFileId::from_api(&value.file).expect("workspace file ids are UTF-8"),
        }
    }
}

/// Identity of one accepted request. The daemon retains its outcome under it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct WireRequestId {
    pub service: WireServiceId,
    pub sequence: u64,
}

impl WireRequestId {
    pub fn to_api(&self) -> Result<api::RequestId, WireBackendError> {
        Ok(api::RequestId {
            service: self.service.to_api()?,
            sequence: self.sequence,
        })
    }
}

impl From<&api::RequestId> for WireRequestId {
    fn from(value: &api::RequestId) -> Self {
        Self {
            service: WireServiceId::from(&value.service),
            sequence: value.sequence,
        }
    }
}

/// The daemon's own handle for a prepared release or close. Opaque to clients.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct WirePreparationToken {
    pub service: WireServiceId,
    pub sequence: u64,
    pub revision: u64,
}

impl WirePreparationToken {
    pub fn to_api(&self) -> Result<api::identity::PreparationToken, WireBackendError> {
        Ok(api::identity::PreparationToken {
            service: self.service.to_api()?,
            sequence: self.sequence,
            revision: self.revision,
        })
    }
}

impl From<&api::identity::PreparationToken> for WirePreparationToken {
    fn from(value: &api::identity::PreparationToken) -> Self {
        Self {
            service: WireServiceId::from(&value.service),
            sequence: value.sequence,
            revision: value.revision,
        }
    }
}

/// A backend resource an error or subscription names.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WireResourceKey {
    Backend { backend: WireBackendId },
    Workspace { workspace: WireWorkspaceKey },
    Session { session: WireSessionKey },
    File { file: WireFileKey },
}

impl WireResourceKey {
    pub fn to_api(&self) -> Result<api::identity::ResourceKey, WireBackendError> {
        Ok(match self {
            Self::Backend { backend } => api::identity::ResourceKey::Backend(backend.to_api()?),
            Self::Workspace { workspace } => {
                api::identity::ResourceKey::Workspace(workspace.to_api()?)
            }
            Self::Session { session } => api::identity::ResourceKey::Session(session.to_api()?),
            Self::File { file } => api::identity::ResourceKey::File(file.to_api()?),
        })
    }
}

impl From<&api::identity::ResourceKey> for WireResourceKey {
    fn from(value: &api::identity::ResourceKey) -> Self {
        match value {
            api::identity::ResourceKey::Backend(backend) => Self::Backend {
                backend: WireBackendId::from_api(backend),
            },
            api::identity::ResourceKey::Workspace(workspace) => Self::Workspace {
                workspace: WireWorkspaceKey::from(workspace),
            },
            api::identity::ResourceKey::Session(session) => Self::Session {
                session: WireSessionKey::from(session),
            },
            api::identity::ResourceKey::File(file) => Self::File {
                file: WireFileKey::from(file),
            },
        }
    }
}

/// Adapter-owned terminal evidence. `run` is kept as plain fields.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireTerminalAgentSnapshot {
    pub service: WireServiceId,
    pub terminal: String,
    pub generation: u64,
    pub workspace: WireWorkspaceKey,
    pub kind: String,
    pub lifecycle: String,
    pub work: String,
    pub coverage: String,
    pub last_turn: String,
    pub revision: u64,
    pub exit_code: Option<u32>,
    pub session_name: Option<String>,
    pub resume_locator: Option<String>,
    pub resume_observed: bool,
}

impl WireTerminalAgentSnapshot {
    pub fn from_api(
        value: &api::terminal_agents::TerminalAgentSnapshot,
    ) -> Result<Self, WireBackendError> {
        Ok(Self {
            service: WireServiceId::from(&value.run.service),
            terminal: value.run.terminal.as_str().to_owned(),
            generation: value.run.generation,
            workspace: WireWorkspaceKey::from(&value.workspace),
            kind: terminal_kind(&value.kind)?,
            lifecycle: terminal_lifecycle_name(&value.lifecycle)?,
            work: terminal_work_name(&value.work)?,
            coverage: terminal_coverage_name(&value.coverage)?,
            last_turn: terminal_turn_name(&value.last_turn)?,
            revision: value.revision,
            exit_code: value.exit_code,
            session_name: value.session_name.clone(),
            resume_locator: value.resume_locator.clone(),
            resume_observed: value.resume_observed,
        })
    }

    pub fn to_api(&self) -> Result<api::terminal_agents::TerminalAgentSnapshot, WireBackendError> {
        use api::terminal_agents::TerminalAgentRunId;
        let mut snapshot = api::terminal_agents::TerminalAgentSnapshot::starting(
            TerminalAgentRunId::new(
                self.service.to_api()?,
                octarium_domain::workspace::WorkspaceTerminalId::parse(self.terminal.clone())
                    .map_err(|error| WireBackendError::invalid(format!("terminal id: {error}")))?,
                self.generation,
            ),
            self.workspace.to_api()?,
            terminal_kind_from_wire(&self.kind)?,
        );
        snapshot.lifecycle = terminal_lifecycle_from_wire(&self.lifecycle)?;
        snapshot.work = terminal_work_from_wire(&self.work)?;
        snapshot.coverage = terminal_coverage_from_wire(&self.coverage)?;
        snapshot.last_turn = terminal_turn_from_wire(&self.last_turn)?;
        snapshot.revision = self.revision;
        snapshot.exit_code = self.exit_code;
        snapshot.session_name = self.session_name.clone();
        snapshot.resume_locator = self.resume_locator.clone();
        snapshot.resume_observed = self.resume_observed;
        Ok(snapshot)
    }
}

/// Stable snake_case spellings for the non-serde domain enums. The boundary
/// spells every variant explicitly so adding one is a compile error here.
pub fn terminal_lifecycle_name(
    value: &api::terminal_agents::TerminalAgentLifecycle,
) -> Result<String, WireBackendError> {
    use api::terminal_agents::TerminalAgentLifecycle as L;
    Ok(match value {
        L::Starting => "starting",
        L::Alive => "alive",
        L::Stopping => "stopping",
        L::Exited => "exited",
        L::StartFailed => "start_failed",
    }
    .to_owned())
}

pub fn terminal_lifecycle_from_wire(
    value: &str,
) -> Result<api::terminal_agents::TerminalAgentLifecycle, WireBackendError> {
    use api::terminal_agents::TerminalAgentLifecycle as L;
    Ok(match value {
        "starting" => L::Starting,
        "alive" => L::Alive,
        "stopping" => L::Stopping,
        "exited" => L::Exited,
        "start_failed" => L::StartFailed,
        other => {
            return Err(WireBackendError::invalid(format!(
                "terminal lifecycle {other}"
            )));
        }
    })
}

pub fn terminal_work_name(
    value: &api::terminal_agents::TerminalAgentWork,
) -> Result<String, WireBackendError> {
    use api::terminal_agents::TerminalAgentWork as W;
    Ok(match value {
        W::Unknown => "unknown",
        W::Ready => "ready",
        W::Working => "working",
        W::WaitingForInput => "waiting_for_input",
        W::WaitingForPermission => "waiting_for_permission",
    }
    .to_owned())
}

pub fn terminal_work_from_wire(
    value: &str,
) -> Result<api::terminal_agents::TerminalAgentWork, WireBackendError> {
    use api::terminal_agents::TerminalAgentWork as W;
    Ok(match value {
        "unknown" => W::Unknown,
        "ready" => W::Ready,
        "working" => W::Working,
        "waiting_for_input" => W::WaitingForInput,
        "waiting_for_permission" => W::WaitingForPermission,
        other => return Err(WireBackendError::invalid(format!("terminal work {other}"))),
    })
}

pub fn terminal_coverage_name(
    value: &api::terminal_agents::TerminalAgentCoverage,
) -> Result<String, WireBackendError> {
    use api::terminal_agents::TerminalAgentCoverage as C;
    Ok(match value {
        C::Healthy => "healthy",
        C::Partial => "partial",
        C::Disconnected => "disconnected",
        C::Unsupported => "unsupported",
    }
    .to_owned())
}

pub fn terminal_coverage_from_wire(
    value: &str,
) -> Result<api::terminal_agents::TerminalAgentCoverage, WireBackendError> {
    use api::terminal_agents::TerminalAgentCoverage as C;
    Ok(match value {
        "healthy" => C::Healthy,
        "partial" => C::Partial,
        "disconnected" => C::Disconnected,
        "unsupported" => C::Unsupported,
        other => {
            return Err(WireBackendError::invalid(format!(
                "terminal coverage {other}"
            )));
        }
    })
}

pub fn terminal_turn_name(
    value: &api::terminal_agents::TerminalAgentTurn,
) -> Result<String, WireBackendError> {
    use api::terminal_agents::TerminalAgentTurn as T;
    Ok(match value {
        T::Unknown => "unknown",
        T::InProgress => "in_progress",
        T::Ended => "ended",
        T::Failed => "failed",
        T::Interrupted => "interrupted",
    }
    .to_owned())
}

pub fn terminal_turn_from_wire(
    value: &str,
) -> Result<api::terminal_agents::TerminalAgentTurn, WireBackendError> {
    use api::terminal_agents::TerminalAgentTurn as T;
    Ok(match value {
        "unknown" => T::Unknown,
        "in_progress" => T::InProgress,
        "ended" => T::Ended,
        "failed" => T::Failed,
        "interrupted" => T::Interrupted,
        other => return Err(WireBackendError::invalid(format!("terminal turn {other}"))),
    })
}

/// Stable names for [`TerminalAgentKind`]. The wire boundary spells the variants
/// explicitly and refuses anything else.
pub fn terminal_kind(kind: &TerminalAgentKind) -> Result<String, WireBackendError> {
    let name = match kind {
        TerminalAgentKind::Pi => "pi",
        TerminalAgentKind::Codex => "codex",
        TerminalAgentKind::ClaudeCode => "claude_code",
        TerminalAgentKind::OpenCode => "open_code",
        TerminalAgentKind::Antigravity => "antigravity",
        TerminalAgentKind::Kilo => "kilo",
        TerminalAgentKind::Cursor => "cursor",
        TerminalAgentKind::Copilot => "copilot",
        TerminalAgentKind::Droid => "droid",
    };
    Ok(name.to_owned())
}

pub fn terminal_kind_from_wire(kind: &str) -> Result<TerminalAgentKind, WireBackendError> {
    match kind {
        "pi" => Ok(TerminalAgentKind::Pi),
        "codex" => Ok(TerminalAgentKind::Codex),
        "claude_code" => Ok(TerminalAgentKind::ClaudeCode),
        "open_code" => Ok(TerminalAgentKind::OpenCode),
        "antigravity" => Ok(TerminalAgentKind::Antigravity),
        "kilo" => Ok(TerminalAgentKind::Kilo),
        "cursor" => Ok(TerminalAgentKind::Cursor),
        "copilot" => Ok(TerminalAgentKind::Copilot),
        "droid" => Ok(TerminalAgentKind::Droid),
        other => Err(WireBackendError::invalid(format!(
            "terminal agent kind {other}"
        ))),
    }
}
