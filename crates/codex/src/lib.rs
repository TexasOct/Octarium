//! Native Codex App Server implementation of the neutral agent ports.
use std::{path::PathBuf, sync::Arc, time::Duration};

use octarium_agent_protocol::{
    AgentCapabilities, AgentFactory, AgentIdentity, AgentKey, AgentProfile, AgentRegistration,
    AgentRuntimeHost, AgentVersion, Capability,
};

mod catalog;
mod content;
mod protocol;
mod runtime;
mod storage;
mod tools;

pub use runtime::CodexHost;

pub const KEY: &str = "codex";

/// Captured launch policy. Construction never probes or starts the executable.
#[derive(Clone, Debug)]
pub struct CodexConfig {
    pub(crate) executable: PathBuf,
    pub(crate) startup_timeout: Duration,
    pub(crate) catalog_only: bool,
    pub(crate) native_home: Option<PathBuf>,
    pub(crate) workspace_write: bool,
}
impl Default for CodexConfig {
    fn default() -> Self {
        Self {
            executable: std::env::var_os("OCTARIUM_CODEX_PATH")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("codex")),
            startup_timeout: Duration::from_secs(15),
            catalog_only: false,
            native_home: None,
            workspace_write: true,
        }
    }
}
impl CodexConfig {
    pub fn new(executable: impl Into<PathBuf>) -> Self {
        Self {
            executable: executable.into(),
            ..Self::default()
        }
    }
    /// Use the default native workspace-write policy (not unrestricted access).
    /// No approval is generated automatically; unexpected requests stay scoped
    /// to the existing explicit extension UI channel.
    pub fn with_workspace_write(mut self) -> Self {
        self.workspace_write = true;
        self
    }
    /// Restrict this host to native read-only, including when resuming.
    /// The default permits workspace writes; neither option auto-approves.
    pub fn with_read_only(mut self) -> Self {
        self.workspace_write = false;
        self
    }
    pub fn with_startup_timeout(mut self, timeout: Duration) -> Self {
        self.startup_timeout = timeout;
        self
    }
}

pub(crate) fn capabilities() -> AgentCapabilities {
    AgentCapabilities::none()
        .with(Capability::StreamingDeltas)
        .with(Capability::UsageReporting)
        .with(Capability::SavedHistory)
        .with(Capability::ToolEvents)
        .with(Capability::ModelSwitch)
        .with(Capability::ThinkingLevels)
        .with(Capability::SessionRename)
        .with(Capability::OfflineModelCatalog)
        .with(Capability::ExtensionUi)
}

struct CodexProfile;
impl AgentProfile for CodexProfile {
    fn identity(&self) -> AgentIdentity {
        AgentIdentity {
            key: AgentKey::new(KEY),
            display_name: "Codex".into(),
            version: AgentVersion::default(),
        }
    }
    fn capabilities(&self) -> AgentCapabilities {
        capabilities()
    }
}
struct Factory(CodexConfig);
impl AgentFactory for Factory {
    fn host(&self) -> Box<dyn AgentRuntimeHost> {
        Box::new(CodexHost::new(self.0.clone()))
    }
}

pub fn registration(config: CodexConfig) -> AgentRegistration {
    AgentRegistration::new(Arc::new(CodexProfile), Arc::new(Factory(config.clone())))
        .with_catalog(Arc::new(catalog::CodexCatalog(config)))
}
