//! Pi's static identity as an agent implementation.
//!
//! This is the contract-facing side of Pi: what it can do, whether it can run,
//! and how its tool names should be presented. Everything Pi-shaped that is not
//! a capability — argv, JSONL, session directories, the SDK probe — stays in the
//! rest of this crate.

use octarium_agent_protocol::{
    AgentAvailability, AgentCapabilities, AgentIdentity, AgentKey, AgentProfile, AgentUnavailable,
    AgentVersion, Capability, ToolDisplayProfile, UnavailableReason,
};

/// Stable configuration key. Not a product version: upgrades keep it.
pub const KEY: &str = "pi";

/// What the user can do when Pi cannot be resolved.
const RESOLUTION_HINT: &str = "Install Node and Pi together, or set OCTARIUM_NODE_PATH, \
     OCTARIUM_PI_PATH and OCTARIUM_PI_SDK_PATH in the launch environment.";

/// The Pi implementation, described to the product without any wire detail.
#[derive(Clone, Copy, Debug, Default)]
pub struct PiAgent;

impl AgentProfile for PiAgent {
    fn identity(&self) -> AgentIdentity {
        AgentIdentity {
            key: AgentKey::new(KEY),
            display_name: "Pi".to_owned(),
            version: resolved_version(),
        }
    }

    fn capabilities(&self) -> AgentCapabilities {
        // Declared from observed behaviour only. `Approvals` stays absent: Pi has
        // no approval channel, so a caller must be able to see that difference.
        AgentCapabilities::none()
            .with(Capability::StreamingDeltas)
            .with(Capability::ToolEvents)
            .with(Capability::QueueSteering)
            .with(Capability::QueueFollowUp)
            .with(Capability::QueueControl)
            .with(Capability::Compaction)
            .with(Capability::SessionRename)
            .with(Capability::ModelSwitch)
            .with(Capability::ThinkingLevels)
            .with(Capability::ExtensionUi)
            .with(Capability::Bash)
            .with(Capability::SavedHistory)
            .with(Capability::OfflineModelCatalog)
            .with(Capability::SubagentEvents)
            .with(Capability::SubagentControl)
            .with(Capability::UsageReporting)
    }

    fn availability(&self) -> AgentAvailability {
        availability_from(crate::runtime::cached())
    }

    fn new_subagent_inspection(
        &self,
        target: octarium_domain::session::subagents::SubagentInspectionTarget,
        limit: usize,
    ) -> Result<octarium_domain::session::subagents::SubagentInspectionRequest, String> {
        use octarium_domain::session::subagents::{
            SubagentInspectionRequest as R, SubagentInspectionTarget as T,
        };
        match target {
            T::Observation(target) => {
                crate::protocol::subagents::observation::new_inspection_request(target, limit)
                    .map(R::Observation)
            }
        }
    }
    fn new_subagent_steering(
        &self,
        target: octarium_domain::session::subagents::observation::ObservationTarget,
        text: String,
    ) -> Result<octarium_domain::session::subagents::observation::ObservationSteerRequest, String>
    {
        crate::protocol::subagents::observation::new_steer_request(target, text)
    }

    fn tool_profile(&self) -> ToolDisplayProfile {
        crate::tools::profile()
    }
}

/// Version facts from the shared resolver, when it has already run.
fn resolved_version() -> AgentVersion {
    match crate::runtime::cached() {
        Some(Ok(runtime)) => AgentVersion {
            agent: Some(runtime.pi_version.clone()),
            runtime: Some(runtime.node_version.clone()),
            sdk: Some(runtime.pi_ai_version.clone()),
        },
        _ => AgentVersion::default(),
    }
}
fn availability_from(
    cached: Option<Result<&crate::runtime::ResolvedRuntime, &crate::runtime::ResolutionError>>,
) -> AgentAvailability {
    use crate::runtime::ResolutionError as E;
    match cached {
        None => AgentAvailability::Unknown,
        Some(Ok(_)) => AgentAvailability::Ready,
        Some(Err(error)) => AgentAvailability::Unavailable(AgentUnavailable {
            reason: match error {
                E::NotInstalled(_) => UnavailableReason::NotInstalled,
                E::Incompatible(detail) => UnavailableReason::Incompatible {
                    detail: detail.clone(),
                },
                E::Other(detail) => UnavailableReason::Other {
                    detail: detail.clone(),
                },
            },
            hint: Some(RESOLUTION_HINT.into()),
        }),
    }
}

#[cfg(test)]
mod tests;

pub mod catalog;
pub mod child;
pub mod commands;
pub mod runtime;
pub mod subagents;

mod values;

/// Lazy per-session construction; registration never resolves Node or an SDK.
impl octarium_agent_protocol::AgentFactory for PiAgent {
    fn host(&self) -> Box<dyn octarium_agent_protocol::AgentRuntimeHost> {
        Box::new(crate::process::RuntimeSupervisor::with_shared_runtime())
    }
}

pub fn registration() -> octarium_agent_protocol::AgentRegistration {
    use std::sync::Arc;
    octarium_agent_protocol::AgentRegistration::new(Arc::new(PiAgent), Arc::new(PiAgent))
        .with_catalog(Arc::new(catalog::PiCatalog::default()))
}
