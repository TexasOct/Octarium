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

use minipi_agent_protocol::{
    AgentCatalog, AgentCatalogError, AgentKey, AgentProfile, ModelCatalog,
};
use minipi_api::{
    BackendError,
    snapshots::{AgentOption, ProjectAgentSettings},
};
use minipi_domain::{SessionId, workspace::ProjectId};
use minipi_store::workspaces::WorkspaceRegistryAdapter;

/// Agent answers the session runtime and its host need for one session.
pub trait SessionAgentDirectory: Send + Sync {
    /// The profile bound to `id`, if the directory resolves one.
    fn profile(&self, id: &SessionId) -> Option<Arc<dyn AgentProfile>>;
    /// The storage root the bound agent uses for `id` inside `workspace`.
    fn session_root(&self, id: &SessionId, workspace: &Path) -> Result<PathBuf, AgentCatalogError>;
    /// The catalog of the agent bound to `id`.
    fn bound_catalog(&self, id: &SessionId) -> Result<Arc<dyn AgentCatalog>, AgentCatalogError>;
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
    /// Permanently binds `id` to the candidate agent.
    fn bind_selected(
        &self,
        id: &SessionId,
        requested: Option<&str>,
    ) -> Result<AgentKey, BackendError>;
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
