//! Experimental Codex ACP registration for the neutral runtime.
mod catalog;
mod controls;
mod host;
mod queue;
mod runtime;

use std::sync::Arc;

use catalog::Catalog;
pub use host::AcpHost;
use octarium_agent_protocol::*;

use crate::protocol::AcpAgentConfig;

pub const KEY: &str = "codex-acp";
pub const DISPLAY_NAME: &str = "Codex ACP（实验）";

pub fn registration(config: AcpAgentConfig) -> AgentRegistration {
    let catalog = Catalog::new(config.clone());
    AgentRegistration::new(
        Arc::new(Profile),
        Arc::new(Factory(config, catalog.clone())),
    )
    .with_catalog(Arc::new(catalog))
}

struct Profile;
impl AgentProfile for Profile {
    fn identity(&self) -> AgentIdentity {
        AgentIdentity {
            key: AgentKey::new(KEY),
            display_name: DISPLAY_NAME.into(),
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
    fn settings_discovery(&self) -> SettingsDiscovery {
        SettingsDiscovery::Session
    }
}
struct Factory(AcpAgentConfig, Catalog);
impl AgentFactory for Factory {
    fn host(&self) -> Box<dyn AgentRuntimeHost> {
        Box::new(AcpHost::with_catalog(self.0.clone(), self.1.clone()))
    }
}
