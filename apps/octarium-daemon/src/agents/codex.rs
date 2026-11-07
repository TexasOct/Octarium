//! Native Codex product identity and launch selection.
use std::sync::Arc;

use octarium_agent_protocol::{
    AgentCapabilities, AgentFactory, AgentIdentity, AgentKey, AgentProfile, AgentRegistration,
    AgentRuntimeHost, AgentVersion, Capability,
};
use octarium_codex::{CodexCatalog, CodexConfig, CodexHost};

struct Profile;
impl AgentProfile for Profile {
    fn identity(&self) -> AgentIdentity {
        AgentIdentity {
            key: AgentKey::new(octarium_codex::KEY),
            display_name: "Codex".into(),
            version: AgentVersion::default(),
        }
    }
    fn capabilities(&self) -> AgentCapabilities {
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
}
struct Factory(CodexConfig);
impl AgentFactory for Factory {
    fn host(&self) -> Box<dyn AgentRuntimeHost> {
        Box::new(CodexHost::new(self.0.clone()))
    }
}
pub(super) fn registration(config: CodexConfig) -> AgentRegistration {
    AgentRegistration::new(Arc::new(Profile), Arc::new(Factory(config.clone())))
        .with_catalog(Arc::new(CodexCatalog::new(config)))
}
