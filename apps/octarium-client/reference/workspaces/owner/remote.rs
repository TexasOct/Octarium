//! Client-only owner: tokens and shutdown apply to observations, never daemon execution.
use std::{path::Path, sync::Arc, time::Instant};

use octarium_api::{BackendError, BackendHandle, BackendId, WorkspaceKey};

use super::super::registry::Registry;
pub type AcquireToken = crate::WorkspaceAcquireToken;
pub type AdmissionToken = crate::OwnerAdmissionToken;
pub type Binding = crate::WorkspaceBinding;
pub type AcquirePoll = crate::WorkspaceAcquirePoll;
pub enum Owner {
    Remote {
        client: crate::WorkspaceClient,
        registry: Registry,
    },
}
impl Owner {
    pub fn remote(control: crate::ClientControl) -> Result<Self, BackendError> {
        let registry = Registry::remote(control.clone())?;
        let client =
            crate::WorkspaceClient::new(control).map_err(crate::ipc::backend::remote_failed)?;
        Ok(Self::Remote { client, registry })
    }
    pub fn remote_client(&self) -> Option<&crate::WorkspaceClient> {
        let Self::Remote { client, .. } = self;
        Some(client)
    }
    fn client(&self) -> &crate::WorkspaceClient {
        let Self::Remote { client, .. } = self;
        client
    }
    fn client_mut(&mut self) -> &mut crate::WorkspaceClient {
        let Self::Remote { client, .. } = self;
        client
    }
    pub fn backend_id(&self) -> &BackendId {
        self.client().backend_id()
    }
    pub fn registry(&self) -> Registry {
        let Self::Remote { registry, .. } = self;
        registry.clone()
    }
    pub fn workspace_tokens(&self) -> Vec<AcquireToken> {
        self.client().workspace_tokens()
    }
    pub fn acquire_workspace(&mut self, key: WorkspaceKey) -> Result<AcquireToken, BackendError> {
        self.client_mut().acquire_workspace(key)
    }
    pub fn poll_workspace(&mut self, token: &AcquireToken) -> Result<AcquirePoll, BackendError> {
        self.client_mut().poll_workspace(token)
    }
    pub fn workspace_handle(&self, key: &WorkspaceKey) -> Result<BackendHandle, BackendError> {
        self.client().workspace_handle(key)
    }
    pub fn hold_shutdown_admission(
        &mut self,
        deadline: Instant,
    ) -> Result<AdmissionToken, BackendError> {
        self.client_mut().hold_shutdown_admission(deadline)
    }
    pub fn cancel_shutdown_admission(&mut self, token: &AdmissionToken) -> bool {
        self.client_mut().cancel_shutdown_admission(token)
    }
    pub fn begin_workspace_retirement(
        &mut self,
        token: &AcquireToken,
        deadline: Instant,
    ) -> Result<(), BackendError> {
        self.client_mut()
            .begin_workspace_retirement(token, deadline)
    }
    pub fn poll_workspace_retirement(
        &mut self,
        token: &AcquireToken,
    ) -> Result<crate::OwnerShutdownPoll, BackendError> {
        self.client_mut().poll_workspace_retirement(token)
    }
    pub fn begin_shutdown_until(&mut self, deadline: Instant) -> Result<(), BackendError> {
        self.client_mut().begin_shutdown_until(deadline)
    }
    pub fn poll_shutdown(&mut self) -> Result<crate::OwnerShutdownPoll, BackendError> {
        self.client_mut().poll_shutdown()
    }
    pub fn shutdown_workers_pending(&self) -> bool {
        self.client().shutdown_workers_pending()
    }
    pub fn dependency_resolution_known(&self, _key: Option<&WorkspaceKey>) -> bool {
        true
    }
    pub fn project_agent_selection(
        &self,
    ) -> Arc<
        dyn Fn(octarium_domain::workspace::ProjectId, String) -> Result<(), String> + Send + Sync,
    > {
        let control = self.client().control().clone();
        Arc::new(move |project, agent| {
            control
                .select_project_agent(project.as_path(), agent)
                .map(|_| ())
                .map_err(|error| error.to_string())
        })
    }
    pub fn project_agent_settings_reader(
        &self,
    ) -> Arc<
        dyn Fn(
                octarium_domain::workspace::ProjectId,
                Option<String>,
            ) -> Result<octarium_api::snapshots::ProjectAgentSettings, String>
            + Send
            + Sync,
    > {
        let control = self.client().control().clone();
        Arc::new(move |project, agent| {
            control
                .project_settings(project.as_path(), agent)
                .map_err(|error| error.to_string())?
                .to_api()
                .map_err(|error| error.to_string())
        })
    }
    pub fn session_storage_root(&self, _root: &Path) -> Result<Option<std::path::PathBuf>, String> {
        Ok(None)
    }
}
