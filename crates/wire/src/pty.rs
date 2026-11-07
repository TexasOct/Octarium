//! Daemon-owned PTY byte streams. Cursors are byte offsets, never VT snapshots.
//! A reader behind `first` must reset its parser explicitly; lost bytes are not
//! silently presented as a contiguous terminal stream.
use serde::{Deserialize, Serialize};

use crate::WireWorkspaceKey;

pub const OPERATION_PTY_OPEN: &str = "pty.open";
pub const OPERATION_PTY_MAPPING: &str = "pty.mapping";
pub const OPERATION_PTY_READ: &str = "pty.read";
pub const OPERATION_PTY_WRITE: &str = "pty.write";
pub const OPERATION_PTY_RESIZE: &str = "pty.resize";
pub const OPERATION_PTY_CLOSE: &str = "pty.close";

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct WirePtySize {
    pub rows: u16,
    pub columns: u16,
    pub pixel_width: u16,
    pub pixel_height: u16,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WirePtyOpen {
    pub schema: u32,
    pub workspace: WireWorkspaceKey,
    pub size: WirePtySize,
    /// Stable client terminal identity. Reopening the same identity attaches to
    /// the original process in this daemon epoch; it never spawns a duplicate.
    #[serde(default)]
    pub terminal: Option<String>,
    #[serde(default)]
    pub agent: Option<WirePtyAgent>,
}

/// A daemon-known adapter choice, never peer-supplied executable or flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WirePtyAgentKind {
    ClaudeCode,
    OpenCode,
    Codex,
    Pi,
}
impl From<octarium_api::terminal_agents::TerminalAgentKind> for WirePtyAgentKind {
    fn from(value: octarium_api::terminal_agents::TerminalAgentKind) -> Self {
        use octarium_api::terminal_agents::TerminalAgentKind as K;
        match value {
            K::ClaudeCode => Self::ClaudeCode,
            K::OpenCode => Self::OpenCode,
            K::Codex => Self::Codex,
            K::Pi => Self::Pi,
        }
    }
}
impl From<WirePtyAgentKind> for octarium_api::terminal_agents::TerminalAgentKind {
    fn from(value: WirePtyAgentKind) -> Self {
        match value {
            WirePtyAgentKind::ClaudeCode => Self::ClaudeCode,
            WirePtyAgentKind::OpenCode => Self::OpenCode,
            WirePtyAgentKind::Codex => Self::Codex,
            WirePtyAgentKind::Pi => Self::Pi,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WirePtyAgent {
    pub terminal: String,
    pub kind: WirePtyAgentKind,
    /// An exact opaque native locator. Omission means a fresh run, never Last.
    pub restore: Option<String>,
}
impl WirePtyAgent {
    pub fn validate(&self) -> Result<(), crate::WireBackendError> {
        octarium_domain::workspace::WorkspaceTerminalId::parse(&self.terminal)
            .map_err(|e| crate::WireBackendError::invalid(e.to_string()))?;
        if self
            .restore
            .as_ref()
            .is_some_and(|s| s.is_empty() || s.len() > 8192 || s.chars().any(char::is_control))
        {
            return Err(crate::WireBackendError::invalid(
                "invalid terminal resume locator",
            ));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WirePtyTarget {
    pub schema: u32,
    pub workspace: WireWorkspaceKey,
    pub terminal: u64,
}
/// Client-facing mapping for one daemon-owned terminal.
///
/// `first` is the oldest byte still retained by the daemon and is the safe
/// cursor for a new observer. `next` is the producer head at mapping time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WirePtyMapping {
    pub schema: u32,
    pub workspace: WireWorkspaceKey,
    pub terminal: u64,
    pub first: u64,
    pub next: u64,
}
impl WirePtyMapping {
    pub fn target(&self) -> WirePtyTarget {
        WirePtyTarget {
            schema: self.schema,
            workspace: self.workspace.clone(),
            terminal: self.terminal,
        }
    }
    pub fn validate(&self) -> Result<(), crate::WireBackendError> {
        if self.first > self.next {
            return Err(crate::WireBackendError::invalid(
                "PTY mapping cursor range is reversed",
            ));
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping_roundtrips_with_its_retained_cursor_range() {
        let workspace = octarium_api::WorkspaceKey {
            backend: octarium_api::BackendId::parse("mapping-backend").unwrap(),
            workspace: octarium_domain::workspace::WorkspaceId::parse("mapping-workspace").unwrap(),
        };
        let mapping = WirePtyMapping {
            schema: crate::WIRE_SCHEMA_VERSION,
            workspace: WireWorkspaceKey::from(&workspace),
            terminal: 7,
            first: 32,
            next: 96,
        };
        let encoded = serde_json::to_string(&mapping).unwrap();
        let decoded: WirePtyMapping = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, mapping);
        assert_eq!(decoded.target().terminal, 7);
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WirePtyRead {
    pub target: WirePtyTarget,
    pub cursor: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WirePtyWrite {
    pub target: WirePtyTarget,
    pub bytes: Vec<u8>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WirePtyResize {
    pub target: WirePtyTarget,
    pub size: WirePtySize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum WirePtyStatus {
    Starting,
    Running,
    Exited { code: u32 },
    Failed { detail: String },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WirePtyOutput {
    pub schema: u32,
    /// First retained byte. `gap` requires an explicit client parser reset.
    pub first: u64,
    pub next: u64,
    pub gap: bool,
    pub bytes: Vec<u8>,
    pub status: WirePtyStatus,
    /// Semantic adapter evidence; ANSI output never supplies these states.
    #[serde(default)]
    pub agent: Option<crate::WireTerminalAgentSnapshot>,
}
