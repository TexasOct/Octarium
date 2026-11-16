//! UI-free daemon control before a workspace is selected.
//!
//! Starting a desktop needs to discover a daemon, list and register projects
//! and workspaces, read project agent settings and hold a permission interest
//! before any workspace backend exists. Those operations live here so the
//! desktop never opens the backend store itself.
use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use octarium_protocol::ClientIdentity;
use octarium_wire::{
    WIRE_SCHEMA_VERSION,
    catalog::{
        OPERATION_REGISTRY_REGISTER_PROJECT, OPERATION_REGISTRY_REGISTER_WORKSPACE,
        WireProjectRegistered, WireRegisterProjectRequest, WireRegisterWorkspaceRequest,
        WireRegistrySnapshot, WireWorkspaceDefinition, WireWorkspaceRegistered,
    },
    ids::{WirePath, WireWorkspaceKey},
    lifecycle::{
        OPERATION_PERMISSION_ACQUIRE, OPERATION_PERMISSION_RELEASE, OPERATION_PROJECT_SELECT_AGENT,
        OPERATION_PROJECT_SETTINGS, OPERATION_REGISTRY_SNAPSHOT, OPERATION_REQUEST_CANCEL,
        OPERATION_REQUEST_OUTCOME, WireCancelReply, WirePermissionAcquireRequest,
        WirePermissionGrant, WirePermissionReleaseRequest, WirePermissionReleased,
        WireProjectAgentSelected, WireProjectAgentSelectionRequest, WireProjectAgentSettings,
        WireProjectSettingsRequest, WireRegistrySnapshotRequest, WireRequestCancelRequest,
        WireRequestOutcomeRequest, WireRetainedOutcome, WireSubscribeReply,
        WireSubscriptionResource, WireUnsubscribed,
    },
};

use super::{RemoteClient, RemoteError, RemoteSubscription};

mod daemon;
mod import;
mod permission;
pub use daemon::LocalDaemon;
pub use permission::PermissionLease;

#[cfg(test)]
mod tests;

/// A daemon connection that exists before any workspace is chosen.
#[derive(Clone)]
pub struct ClientControl {
    client: Arc<RemoteClient>,
    control_lane: Arc<Mutex<Arc<RemoteClient>>>,
    socket: PathBuf,
    identity: ClientIdentity,
    bootstrap: octarium_wire::catalog::WireBootstrap,
    lanes: super::dial::connector::LaneFactory,
}

impl ClientControl {
    /// Connect to an explicit daemon socket.
    pub fn connect_socket(
        socket: impl Into<PathBuf>,
        client_name: impl Into<String>,
        client_version: impl Into<String>,
    ) -> Result<Self, RemoteError> {
        let socket = socket.into();
        Self::connect_profile(
            octarium_daemon_manager::LocalProfile::attach(socket),
            client_name,
            client_version,
        )
    }

    /// All new control/workspace lanes share this captured lifecycle authority.
    /// Only an explicitly managed profile can start a local supervisor/worker.
    pub fn connect_profile(
        profile: octarium_daemon_manager::LocalProfile,
        client_name: impl Into<String>,
        client_version: impl Into<String>,
    ) -> Result<Self, RemoteError> {
        let socket = profile.socket().to_owned();
        let identity = ClientIdentity {
            name: client_name.into(),
            version: client_version.into(),
        };
        let lanes = super::dial::connector::LaneFactory::new(profile, identity.clone());
        let connection = lanes.connect()?;
        Ok(Self {
            control_lane: Arc::new(Mutex::new(connection.client.clone())),
            client: connection.client,
            socket,
            identity,
            bootstrap: connection.bootstrap,
            lanes,
        })
    }

    pub fn bootstrap(&self) -> &octarium_wire::catalog::WireBootstrap {
        &self.bootstrap
    }

    /// Identity of the daemon control lane, not an acquired workspace service.
    pub fn daemon_service_id(&self) -> Result<octarium_api::ServiceId, RemoteError> {
        self.bootstrap
            .service
            .to_api()
            .map_err(|error| RemoteError::Closed(error.to_string()))
    }

    pub fn socket(&self) -> &Path {
        &self.socket
    }

    /// The original lane, retained for connection-scoped request outcomes,
    /// subscriptions and grants. Those identities never migrate to a new epoch.
    pub fn client(&self) -> &Arc<RemoteClient> {
        &self.client
    }

    /// Select a live control lane before admitting a NEW operation. This is a
    /// background-only handshake, shared across clones. No failed call is replayed.
    pub(crate) fn control_client(&self) -> Result<Arc<RemoteClient>, RemoteError> {
        let mut lane = self
            .control_lane
            .lock()
            .map_err(|_| RemoteError::Closed("the control connection state is poisoned".into()))?;
        if lane.closed_reason().is_none() {
            return Ok(lane.clone());
        }
        let replacement = self.lanes.connect()?.client;
        if replacement.server().backend_id != self.client.server().backend_id {
            return Err(RemoteError::Closed(
                "the daemon at this socket belongs to another backend; reopen the client".into(),
            ));
        }
        *lane = replacement.clone();
        Ok(replacement)
    }

    /// List registered projects and workspaces without composing one.
    pub fn registry(&self) -> Result<WireRegistrySnapshot, RemoteError> {
        self.control_client()?.call(
            OPERATION_REGISTRY_SNAPSHOT,
            serde_json::to_value(WireRegistrySnapshotRequest {
                schema: WIRE_SCHEMA_VERSION,
            })?,
        )
    }

    /// Read the registry without exposing its transport representation.
    pub fn registry_snapshot(
        &self,
    ) -> Result<octarium_api::snapshots::RegistrySnapshot, RemoteError> {
        self.registry()?
            .to_api()
            .map_err(|error| RemoteError::Closed(error.to_string()))
    }

    /// Capture daemon registry identity for a background transaction. A UI may
    /// retain this value, but the daemon revalidates it before any mutation.
    pub fn registry_authority(
        &self,
    ) -> Result<octarium_api::commands::CapturedRegistryAuthority, RemoteError> {
        let authority: octarium_wire::registry::WireCapturedRegistryAuthority =
            self.control_client()?.call(
                octarium_wire::registry::OPERATION_REGISTRY_AUTHORITY,
                serde_json::to_value(WireRegistrySnapshotRequest {
                    schema: WIRE_SCHEMA_VERSION,
                })?,
            )?;
        Ok(authority.to_api()?)
    }

    /// Mutate registry definitions before any workspace has been selected.
    /// The daemon rejects runtime and unfenced removal commands here.
    pub fn registry_command(
        &self,
        command: &octarium_api::Command,
    ) -> Result<octarium_api::CommandResult, RemoteError> {
        let request = octarium_wire::catalog::WireRegistryCommandRequest {
            schema: WIRE_SCHEMA_VERSION,
            command: octarium_wire::catalog::WireCommand::try_from(command)?,
        };
        let result: octarium_wire::catalog::WireCommandResult = self.control_client()?.call(
            octarium_wire::catalog::OPERATION_REGISTRY_COMMAND,
            serde_json::to_value(request)?,
        )?;
        Ok(result.to_api()?)
    }

    /// Validate a chosen directory without registering it or reading its files here.
    pub fn validate_project(
        &self,
        path: impl AsRef<Path>,
    ) -> Result<octarium_domain::workspace::ProjectMetadata, RemoteError> {
        let request = octarium_wire::registry::WireProjectValidation {
            schema: WIRE_SCHEMA_VERSION,
            path: WirePath::from_path(path.as_ref())?,
        };
        let project: octarium_wire::catalog::WireProjectMetadata = self.control_client()?.call(
            octarium_wire::registry::OPERATION_PROJECT_VALIDATE,
            serde_json::to_value(request)?,
        )?;
        Ok(project.to_api()?)
    }

    /// Register a project root. The daemon owns the store write.
    pub fn register_project(
        &self,
        root: impl AsRef<Path>,
        display_name: impl Into<String>,
        description: Option<String>,
    ) -> Result<WireProjectRegistered, RemoteError> {
        let request = WireRegisterProjectRequest::new(
            WirePath::from_path(root.as_ref())?,
            display_name,
            description,
        );
        self.control_client()?.call(
            OPERATION_REGISTRY_REGISTER_PROJECT,
            serde_json::to_value(request)?,
        )
    }

    /// Register a workspace inside a registered project.
    pub fn register_workspace(
        &self,
        definition: WireWorkspaceDefinition,
    ) -> Result<WireWorkspaceRegistered, RemoteError> {
        let request = WireRegisterWorkspaceRequest::new(definition);
        self.control_client()?.call(
            OPERATION_REGISTRY_REGISTER_WORKSPACE,
            serde_json::to_value(request)?,
        )
    }

    /// Register a project and decode its authoritative metadata at the IPC seam.
    pub fn register_project_metadata(
        &self,
        root: impl AsRef<Path>,
        display_name: impl Into<String>,
        description: Option<String>,
    ) -> Result<octarium_domain::workspace::ProjectMetadata, RemoteError> {
        self.register_project(root, display_name, description)?
            .project
            .to_api()
            .map_err(|error| RemoteError::Closed(error.to_string()))
    }

    /// Register a domain definition without making callers encode Wire values.
    pub fn register_workspace_definition(
        &self,
        definition: &octarium_domain::workspace::WorkspaceDefinition,
    ) -> Result<octarium_api::WorkspaceKey, RemoteError> {
        self.register_workspace(definition.into())?
            .workspace
            .to_api()
            .map_err(|error| RemoteError::Closed(error.to_string()))
    }

    /// Read the agent settings and available agents of a project.
    pub fn project_settings(
        &self,
        project: impl AsRef<Path>,
        agent: Option<String>,
    ) -> Result<WireProjectAgentSettings, RemoteError> {
        let request = WireProjectSettingsRequest {
            schema: WIRE_SCHEMA_VERSION,
            project: WirePath::from_path(project.as_ref())?,
            agent,
        };
        self.control_client()?
            .call(OPERATION_PROJECT_SETTINGS, serde_json::to_value(request)?)
    }

    /// Choose the agent a project uses. This does not acquire a workspace.
    pub fn select_project_agent(
        &self,
        project: impl AsRef<Path>,
        agent: impl Into<String>,
    ) -> Result<WireProjectAgentSelected, RemoteError> {
        let request = WireProjectAgentSelectionRequest {
            schema: WIRE_SCHEMA_VERSION,
            project: WirePath::from_path(project.as_ref())?,
            agent: agent.into(),
        };
        self.control_client()?.call(
            OPERATION_PROJECT_SELECT_AGENT,
            serde_json::to_value(request)?,
        )
    }

    /// Retain a workspace scope; returns the service that owns it.
    pub fn acquire_workspace(
        &self,
        workspace: &WireWorkspaceKey,
    ) -> Result<octarium_api::ServiceId, RemoteError> {
        self.client.acquire_workspace(workspace)
    }

    /// Release one retained workspace scope.
    pub fn retire_workspace(&self, workspace: &WireWorkspaceKey) -> Result<(), RemoteError> {
        self.client.retire_workspace(workspace)
    }

    /// Open the exact registered workspace, including when roots are shared.
    pub fn open_workspace_key(
        &self,
        key: octarium_api::WorkspaceKey,
    ) -> Result<crate::RemoteWorkspace, RemoteError> {
        crate::RemoteWorkspace::open_key_managed(self.lanes.clone(), key, self.identity.clone())
    }

    /// Hold a permission consumer interest for this connection until released.
    pub fn acquire_permission(
        &self,
        workspace: &WireWorkspaceKey,
    ) -> Result<PermissionLease, RemoteError> {
        let invocation = WirePermissionAcquireRequest {
            schema: WIRE_SCHEMA_VERSION,
            workspace: workspace.clone(),
        };
        let grant: WirePermissionGrant = self.client.call(
            OPERATION_PERMISSION_ACQUIRE,
            serde_json::to_value(invocation)?,
        )?;
        Ok(PermissionLease {
            client: self.client.clone(),
            grant,
            released: false,
        })
    }

    /// Retained outcome of an operation this connection sent earlier.
    pub fn request_outcome(&self, sequence: u64) -> Result<WireRetainedOutcome, RemoteError> {
        let request = WireRequestOutcomeRequest {
            schema: WIRE_SCHEMA_VERSION,
            sequence,
        };
        self.client
            .call(OPERATION_REQUEST_OUTCOME, serde_json::to_value(request)?)
    }

    /// Ask the daemon to cancel an operation this connection sent earlier.
    pub fn cancel(&self, sequence: u64) -> Result<WireCancelReply, RemoteError> {
        let request = WireRequestCancelRequest {
            schema: WIRE_SCHEMA_VERSION,
            sequence,
        };
        self.client
            .call(OPERATION_REQUEST_CANCEL, serde_json::to_value(request)?)
    }

    /// Stream the registry, terminal-agent and queue-recovery resources.
    ///
    /// The reply carries the initial snapshot; the handle drains revisioned
    /// events and resync notifications that arrive later on the same lane.
    pub fn subscribe(
        &self,
        workspace: &WireWorkspaceKey,
        resources: Vec<WireSubscriptionResource>,
    ) -> Result<(WireSubscribeReply, RemoteSubscription), RemoteError> {
        self.client.subscribe(workspace, resources)
    }

    /// Explicitly stop a subscription and wait for its acknowledgement.
    pub fn unsubscribe(
        &self,
        subscription: &mut RemoteSubscription,
    ) -> Result<WireUnsubscribed, RemoteError> {
        subscription.unsubscribe()
    }
}
