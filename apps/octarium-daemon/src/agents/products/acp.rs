//! Experimental Codex ACP is a daemon product choice, not client policy.
use std::sync::Arc;

use octarium_acp::{
    agent::{AcpHost, Catalog, Product},
    protocol::AcpAgentConfig,
};
use octarium_agent_protocol::{
    AgentCapabilities, AgentFactory, AgentIdentity, AgentKey, AgentProfile, AgentRegistration,
    AgentRuntimeHost, AgentVersion, Capability, SettingsDiscovery,
};

/// Codex ACP keeps its original product key so existing native locators stay
/// valid.
const PRODUCT: Product = Product::new(
    octarium_acp::agent::KEY,
    ".codex",
    Some("CODEX_HOME"),
    &["PATH", "CODEX_PATH", "CODEX_HOME", "HOME"],
);

struct Profile;
impl AgentProfile for Profile {
    fn identity(&self) -> AgentIdentity {
        AgentIdentity {
            key: AgentKey::new(PRODUCT.key()),
            display_name: "Codex ACP（实验）".into(),
            version: AgentVersion {
                sdk: Some("3.6.0".into()),
                ..AgentVersion::default()
            },
        }
    }
    fn capabilities(&self) -> AgentCapabilities {
        AgentCapabilities::none()
            .with(Capability::SavedHistory)
            .with(Capability::StreamingDeltas)
            .with(Capability::ToolEvents)
            .with(Capability::ModelSwitch)
            .with(Capability::ThinkingLevels)
            .with(Capability::SessionOptions)
            .with(Capability::Approvals)
            .with(Capability::CommandTargets)
            .with(Capability::QueueFollowUp)
            .with(Capability::QueueControl)
            .with(Capability::QueueResume)
    }
    /// The session-free catalog answers models and thinking from one probe
    /// session, so the composer never asks for a connection first.
    fn settings_discovery(&self) -> SettingsDiscovery {
        SettingsDiscovery::Offline
    }
}
struct Factory(AcpAgentConfig, Catalog, Option<tokio::runtime::Handle>);
impl AgentFactory for Factory {
    fn host(&self) -> Box<dyn AgentRuntimeHost> {
        let host = AcpHost::with_catalog(self.0.clone(), self.1.clone());
        match &self.2 {
            Some(runtime) => Box::new(host.with_runtime(runtime.clone())),
            None => Box::new(host),
        }
    }
}
pub(crate) fn registration_on(runtime: Option<tokio::runtime::Handle>) -> AgentRegistration {
    let config = AcpAgentConfig::new(
        std::env::var_os("OCTARIUM_CODEX_ACP_PATH")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| "codex-acp".into()),
    );
    let catalog = Catalog::new(PRODUCT, config.clone());
    AgentRegistration::new(
        Arc::new(Profile),
        Arc::new(Factory(config, catalog.clone(), runtime)),
    )
    .with_catalog(Arc::new(catalog))
}
