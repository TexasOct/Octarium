//! Temporary local-test adapter around the production daemon observation owner.
//! Opaque tokens never change origin or get reconstructed from workspace IDs.
use std::{path::Path, time::Instant};

use octarium_api::{BackendError, BackendHandle, BackendId, ErrorCode, ServiceId, WorkspaceKey};

use super::super::registry::Registry;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AcquireToken {
    Local(octarium_host::WorkspaceAcquireToken),
    Remote(crate::WorkspaceAcquireToken),
}
impl AcquireToken {
    pub fn workspace(&self) -> &WorkspaceKey {
        match self {
            Self::Local(token) => token.workspace(),
            Self::Remote(token) => token.workspace(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdmissionToken {
    Local(octarium_host::OwnerAdmissionToken),
    Remote(crate::OwnerAdmissionToken),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Binding {
    Local(octarium_host::HostBinding),
    Remote(crate::WorkspaceBinding),
}
impl Binding {
    pub fn backend(&self) -> &BackendId {
        match self {
            Self::Local(value) => value.backend(),
            Self::Remote(value) => value.backend(),
        }
    }
    pub fn workspace(&self) -> Option<&WorkspaceKey> {
        match self {
            Self::Local(value) => value.workspace(),
            Self::Remote(value) => value.workspace(),
        }
    }
    pub fn service(&self) -> Option<&ServiceId> {
        match self {
            Self::Local(value) => value.service(),
            Self::Remote(value) => value.service(),
        }
    }
    pub fn revision(&self) -> u64 {
        match self {
            Self::Local(value) => value.revision(),
            Self::Remote(value) => value.revision(),
        }
    }
}
pub enum AcquirePoll {
    Pending,
    Ready {
        binding: Binding,
        handle: BackendHandle,
    },
    Failed(BackendError),
}
pub enum Owner {
    Local(Box<octarium_host::LocalBackendOwner>),
    Remote {
        client: Box<crate::WorkspaceClient>,
        registry: Registry,
    },
}
impl From<octarium_host::LocalBackendOwner> for Owner {
    fn from(owner: octarium_host::LocalBackendOwner) -> Self {
        Self::Local(Box::new(owner))
    }
}
fn foreign() -> BackendError {
    BackendError::new(
        ErrorCode::StaleService,
        "workspace token belongs to another owner",
    )
}
fn shutdown(poll: octarium_host::OwnerShutdownPoll) -> crate::OwnerShutdownPoll {
    match poll {
        octarium_host::OwnerShutdownPoll::Pending => crate::OwnerShutdownPoll::Pending,
        octarium_host::OwnerShutdownPoll::Complete => crate::OwnerShutdownPoll::Complete,
        octarium_host::OwnerShutdownPoll::Failed(error) => crate::OwnerShutdownPoll::Failed(error),
    }
}
impl Owner {
    pub fn remote(control: crate::ClientControl) -> Result<Self, BackendError> {
        let registry = Registry::remote(control.clone())?;
        let client = Box::new(
            crate::WorkspaceClient::new(control).map_err(crate::ipc::backend::remote_failed)?,
        );
        Ok(Self::Remote { client, registry })
    }
    pub fn local(&self) -> Option<&octarium_host::LocalBackendOwner> {
        match self {
            Self::Local(owner) => Some(owner),
            Self::Remote { .. } => None,
        }
    }
    pub fn remote_client(&self) -> Option<&crate::WorkspaceClient> {
        match self {
            Self::Remote { client, .. } => Some(client),
            Self::Local(_) => None,
        }
    }
    pub fn backend_id(&self) -> &BackendId {
        match self {
            Self::Local(owner) => owner.backend_id(),
            Self::Remote { client, .. } => client.backend_id(),
        }
    }
    pub fn registry(&self) -> Registry {
        match self {
            Self::Local(owner) => Registry::Local(owner.registry()),
            Self::Remote { registry, .. } => registry.clone(),
        }
    }
    pub fn workspace_tokens(&self) -> Vec<AcquireToken> {
        match self {
            Self::Local(owner) => owner
                .workspace_tokens()
                .into_iter()
                .map(AcquireToken::Local)
                .collect(),
            Self::Remote { client, .. } => client
                .workspace_tokens()
                .into_iter()
                .map(AcquireToken::Remote)
                .collect(),
        }
    }
    pub fn acquire_workspace(&mut self, key: WorkspaceKey) -> Result<AcquireToken, BackendError> {
        match self {
            Self::Local(owner) => owner.acquire_workspace(key).map(AcquireToken::Local),
            Self::Remote { client, .. } => client.acquire_workspace(key).map(AcquireToken::Remote),
        }
    }
    pub fn poll_workspace(&mut self, token: &AcquireToken) -> Result<AcquirePoll, BackendError> {
        Ok(match (self, token) {
            (Self::Local(owner), AcquireToken::Local(token)) => {
                match owner.poll_workspace(token)? {
                    octarium_host::WorkspaceAcquirePoll::Pending => AcquirePoll::Pending,
                    octarium_host::WorkspaceAcquirePoll::Ready { binding, handle } => {
                        AcquirePoll::Ready {
                            binding: Binding::Local(binding),
                            handle,
                        }
                    }
                    octarium_host::WorkspaceAcquirePoll::Failed(error) => {
                        AcquirePoll::Failed(error)
                    }
                }
            }
            (Self::Remote { client, .. }, AcquireToken::Remote(token)) => {
                match client.poll_workspace(token)? {
                    crate::WorkspaceAcquirePoll::Pending => AcquirePoll::Pending,
                    crate::WorkspaceAcquirePoll::Ready { binding, handle } => AcquirePoll::Ready {
                        binding: Binding::Remote(binding),
                        handle,
                    },
                    crate::WorkspaceAcquirePoll::Failed(error) => AcquirePoll::Failed(error),
                }
            }
            _ => return Err(foreign()),
        })
    }
    pub fn workspace_handle(&self, key: &WorkspaceKey) -> Result<BackendHandle, BackendError> {
        match self {
            Self::Local(owner) => owner.workspace_handle(key),
            Self::Remote { client, .. } => client.workspace_handle(key),
        }
    }
    pub fn hold_shutdown_admission(
        &mut self,
        deadline: Instant,
    ) -> Result<AdmissionToken, BackendError> {
        match self {
            Self::Local(owner) => owner
                .hold_shutdown_admission(deadline)
                .map(AdmissionToken::Local),
            Self::Remote { client, .. } => client
                .hold_shutdown_admission(deadline)
                .map(AdmissionToken::Remote),
        }
    }
    pub fn cancel_shutdown_admission(&mut self, token: &AdmissionToken) -> bool {
        match (self, token) {
            (Self::Local(owner), AdmissionToken::Local(token)) => {
                owner.cancel_shutdown_admission(token)
            }
            (Self::Remote { client, .. }, AdmissionToken::Remote(token)) => {
                client.cancel_shutdown_admission(token)
            }
            _ => false,
        }
    }
    pub fn begin_workspace_retirement(
        &mut self,
        token: &AcquireToken,
        deadline: Instant,
    ) -> Result<(), BackendError> {
        match (self, token) {
            (Self::Local(owner), AcquireToken::Local(token)) => {
                owner.begin_workspace_retirement(token, deadline)
            }
            (Self::Remote { client, .. }, AcquireToken::Remote(token)) => {
                client.begin_workspace_retirement(token, deadline)
            }
            _ => Err(foreign()),
        }
    }
    pub fn poll_workspace_retirement(
        &mut self,
        token: &AcquireToken,
    ) -> Result<crate::OwnerShutdownPoll, BackendError> {
        match (self, token) {
            (Self::Local(owner), AcquireToken::Local(token)) => {
                owner.poll_workspace_retirement(token).map(shutdown)
            }
            (Self::Remote { client, .. }, AcquireToken::Remote(token)) => {
                client.poll_workspace_retirement(token)
            }
            _ => Err(foreign()),
        }
    }
    pub fn begin_shutdown_until(&mut self, deadline: Instant) -> Result<(), BackendError> {
        match self {
            Self::Local(owner) => owner.begin_shutdown_until(deadline),
            Self::Remote { client, .. } => client.begin_shutdown_until(deadline),
        }
    }
    pub fn poll_shutdown(&mut self) -> Result<crate::OwnerShutdownPoll, BackendError> {
        match self {
            Self::Local(owner) => owner.poll_shutdown().map(shutdown),
            Self::Remote { client, .. } => client.poll_shutdown(),
        }
    }
    pub fn shutdown_workers_pending(&self) -> bool {
        match self {
            Self::Local(owner) => owner.shutdown_workers_pending(),
            Self::Remote { client, .. } => client.shutdown_workers_pending(),
        }
    }
    pub fn dependency_resolution_known(&self, key: Option<&WorkspaceKey>) -> bool {
        match self {
            Self::Local(owner) => owner.dependency_resolution_known(key),
            Self::Remote { .. } => true,
        }
    }
    pub fn project_agent_selection(
        &self,
    ) -> std::sync::Arc<
        dyn Fn(octarium_domain::workspace::ProjectId, String) -> Result<(), String> + Send + Sync,
    > {
        match self {
            Self::Local(owner) => owner.project_agent_selection(),
            Self::Remote { client, .. } => {
                let control = client.control().clone();
                std::sync::Arc::new(move |project, agent| {
                    control
                        .select_project_agent(project.as_path(), agent)
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                })
            }
        }
    }
    pub fn project_agent_settings_reader(
        &self,
    ) -> std::sync::Arc<
        dyn Fn(
                octarium_domain::workspace::ProjectId,
                Option<String>,
            ) -> Result<octarium_api::snapshots::ProjectAgentSettings, String>
            + Send
            + Sync,
    > {
        match self {
            Self::Local(owner) => owner.project_agent_settings_reader(),
            Self::Remote { client, .. } => {
                let control = client.control().clone();
                std::sync::Arc::new(move |project, agent| {
                    control
                        .project_settings(project.as_path(), agent)
                        .map_err(|e| e.to_string())?
                        .to_api()
                        .map_err(|e| e.to_string())
                })
            }
        }
    }
    pub fn terminal_agent_admission(
        &self,
        token: &AcquireToken,
    ) -> Result<octarium_service::TerminalAgentAdmission, BackendError> {
        match (self, token) {
            (Self::Local(owner), AcquireToken::Local(token)) => {
                owner.terminal_agent_admission(token)
            }
            _ => Err(foreign()),
        }
    }
    pub fn session_storage_root(&self, root: &Path) -> Result<Option<std::path::PathBuf>, String> {
        match self {
            Self::Local(owner) => owner
                .session_storage_root(root)
                .map(Some)
                .map_err(|e| e.to_string()),
            Self::Remote { .. } => Ok(None),
        }
    }
}
