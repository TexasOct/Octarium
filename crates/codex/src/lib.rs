//! Native Codex App Server implementation of the neutral agent ports.
use std::{path::PathBuf, sync::Arc, time::Duration};

use minipi_agent_protocol::{
    AgentCapabilities, AgentFactory, AgentIdentity, AgentKey, AgentProfile, AgentRegistration,
    AgentRuntimeHost, AgentVersion, Capability,
};

mod catalog;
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
    pub(crate) workspace_write: bool,
}
impl Default for CodexConfig {
    fn default() -> Self {
        Self {
            executable: std::env::var_os("MINIPI_CODEX_PATH")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("codex")),
            startup_timeout: Duration::from_secs(15),
            catalog_only: false,
            workspace_write: false,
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
    /// Allow native writes inside the selected workspace. Escalations require
    /// an explicit confirmation through the existing extension UI channel.
    pub fn with_workspace_write(mut self) -> Self {
        self.workspace_write = true;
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
