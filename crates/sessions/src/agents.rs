//! The agent-directory seam the session runtime composes.
//!
//! Session scheduling needs catalog, profile and binding answers for a session,
//! but the directory owns registrations and durable bindings that belong to the
//! backend. The runtime therefore stores a [`SessionAgentDirectory`] and the
//! backend supplies its implementation.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use octarium_agent_protocol::{
    AgentCatalog, AgentCatalogError, AgentKey, AgentProfile, ModelCatalog,
};
use octarium_api::{
    BackendError,
    snapshots::{AgentOption, ProjectAgentSettings},
};
use octarium_domain::{SessionId, workspace::ProjectId};
use octarium_store::workspaces::WorkspaceRegistryAdapter;

/// Agent answers the session runtime and its host need for one session.
pub trait SessionAgentDirectory: Send + Sync {
    /// The profile bound to `id`, if the directory resolves one.
    fn profile(&self, id: &SessionId) -> Option<Arc<dyn AgentProfile>>;
    /// The storage root the bound agent uses for `id` inside `workspace`.
    fn session_root(&self, id: &SessionId, workspace: &Path) -> Result<PathBuf, AgentCatalogError>;
    /// The catalog of the agent bound to `id`.
    fn bound_catalog(&self, id: &SessionId) -> Result<Arc<dyn AgentCatalog>, AgentCatalogError>;
    /// Capture the confirmed history owner and identity together.
    fn history_catalog(
        &self,
        id: &SessionId,
    ) -> Result<
        (
            Arc<dyn AgentCatalog>,
            octarium_agent_protocol::NativeSessionIdentity,
        ),
        AgentCatalogError,
    >;
    /// The agent `id` would bind, resolving provenance before any durable write.
    fn candidate_key(
        &self,
        id: &SessionId,
        requested: Option<&str>,
    ) -> Result<AgentKey, BackendError>;
    /// The catalog of the candidate agent, before binding it.
    fn candidate_catalog(
        &self,
        id: &SessionId,
        requested: Option<&str>,
    ) -> Result<Arc<dyn AgentCatalog>, BackendError>;
    /// Static registration lookup for an already preselected fresh owner. No
    /// session/project lookup, binding or discovery is permitted here.
    fn preselected_registration(
        &self,
        _agent: &str,
    ) -> Result<octarium_agent_protocol::AgentRegistration, BackendError> {
        Err(BackendError::new(
            octarium_api::ErrorCode::Unsupported,
            "preselected registration unavailable",
        ))
    }
    /// Permanently binds `id` to the candidate agent.
    /// Optional slow connection preparation. The default keeps the synchronous
    /// start path for adapters without a two-phase handshake.
    fn prepare_start(
        &self,
        _request: &octarium_agent_protocol::AgentLaunchRequest,
        _preparation: octarium_agent_protocol::StartPreparation,
    ) -> Option<
        Result<octarium_agent_protocol::PreparedStart, octarium_agent_protocol::AgentStartError>,
    > {
        None
    }

    fn bind_selected(
        &self,
        id: &SessionId,
        requested: Option<&str>,
    ) -> Result<AgentKey, BackendError>;
    /// Creates a fresh immutable owner and updates its project default in one
    /// durable transaction. Implementations must never compose separate writes.
    fn bind_new_with_project_agent(
        &self,
        _id: &SessionId,
        _agent: &str,
    ) -> Result<AgentKey, BackendError> {
        Err(BackendError::new(
            octarium_api::ErrorCode::Unsupported,
            "atomic project agent creation unavailable",
        ))
    }
    /// The agent bound to `id`.
    fn key(&self, id: &SessionId) -> Result<AgentKey, BackendError>;
    /// Every registered agent, as published to snapshots.
    fn descriptors(&self) -> Vec<AgentOption>;
    /// The directory's fallback agent.
    fn default_key(&self) -> AgentKey;
    /// The project-scoped model catalog of the fallback agent.
    fn project_catalog(
        &self,
        registry: &WorkspaceRegistryAdapter,
        project: &ProjectId,
    ) -> Result<ModelCatalog, String>;
    /// Project-scoped agent settings for `agent` or the selected project agent.
    fn project_settings(
        &self,
        registry: &WorkspaceRegistryAdapter,
        project: &ProjectId,
        agent: Option<&str>,
    ) -> Result<ProjectAgentSettings, String>;
    /// Persists the project's agent selection.
    fn choose_project(
        &self,
        registry: &WorkspaceRegistryAdapter,
        project: &ProjectId,
        key: &str,
    ) -> Result<(), BackendError>;
}

impl SessionAgentDirectory for octarium_agents::AgentDirectory {
    fn profile(&self, id: &SessionId) -> Option<Arc<dyn AgentProfile>> {
        octarium_agents::AgentDirectory::profile(self, id)
    }

    fn session_root(&self, id: &SessionId, workspace: &Path) -> Result<PathBuf, AgentCatalogError> {
        octarium_agents::AgentDirectory::session_root(self, id, workspace)
    }

    fn bound_catalog(&self, id: &SessionId) -> Result<Arc<dyn AgentCatalog>, AgentCatalogError> {
        octarium_agents::AgentDirectory::bound_catalog(self, id)
    }

    fn history_catalog(
        &self,
        id: &SessionId,
    ) -> Result<
        (
            Arc<dyn AgentCatalog>,
            octarium_agent_protocol::NativeSessionIdentity,
        ),
        AgentCatalogError,
    > {
        octarium_agents::AgentDirectory::history_catalog(self, id)
    }

    fn candidate_key(
        &self,
        id: &SessionId,
        requested: Option<&str>,
    ) -> Result<AgentKey, BackendError> {
        octarium_agents::AgentDirectory::candidate_key(self, id, requested)
    }

    fn candidate_catalog(
        &self,
        id: &SessionId,
        requested: Option<&str>,
    ) -> Result<Arc<dyn AgentCatalog>, BackendError> {
        octarium_agents::AgentDirectory::candidate_catalog(self, id, requested)
    }

    fn preselected_registration(
        &self,
        agent: &str,
    ) -> Result<octarium_agent_protocol::AgentRegistration, BackendError> {
        self.registration(agent)
    }

    fn bind_selected(
        &self,
        id: &SessionId,
        requested: Option<&str>,
    ) -> Result<AgentKey, BackendError> {
        octarium_agents::AgentDirectory::bind_selected(self, id, requested)
    }
    fn prepare_start(
        &self,
        request: &octarium_agent_protocol::AgentLaunchRequest,
        preparation: octarium_agent_protocol::StartPreparation,
    ) -> Option<
        Result<octarium_agent_protocol::PreparedStart, octarium_agent_protocol::AgentStartError>,
    > {
        octarium_agents::AgentDirectory::prepare_start(self, request, preparation)
    }

    fn bind_new_with_project_agent(
        &self,
        id: &SessionId,
        agent: &str,
    ) -> Result<AgentKey, BackendError> {
        octarium_agents::AgentDirectory::bind_new_with_project_agent(self, id, agent)
    }

    fn key(&self, id: &SessionId) -> Result<AgentKey, BackendError> {
        octarium_agents::AgentDirectory::key(self, id)
    }

    fn descriptors(&self) -> Vec<AgentOption> {
        octarium_agents::AgentDirectory::descriptors(self)
    }

    fn default_key(&self) -> AgentKey {
        octarium_agents::AgentDirectory::default_key(self)
    }

    fn project_catalog(
        &self,
        registry: &WorkspaceRegistryAdapter,
        project: &ProjectId,
    ) -> Result<ModelCatalog, String> {
        octarium_agents::AgentDirectory::project_catalog(self, registry, project)
    }

    fn project_settings(
        &self,
        registry: &WorkspaceRegistryAdapter,
        project: &ProjectId,
        agent: Option<&str>,
    ) -> Result<ProjectAgentSettings, String> {
        octarium_agents::AgentDirectory::project_settings(self, registry, project, agent)
    }

    fn choose_project(
        &self,
        registry: &WorkspaceRegistryAdapter,
        project: &ProjectId,
        key: &str,
    ) -> Result<(), BackendError> {
        octarium_agents::AgentDirectory::choose_project(self, registry, project, key)
    }
}
