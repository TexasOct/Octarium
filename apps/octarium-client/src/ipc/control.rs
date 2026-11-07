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
    OPERATION_PERMISSION_ACQUIRE, OPERATION_PERMISSION_RELEASE, OPERATION_PROJECT_SELECT_AGENT,
    OPERATION_PROJECT_SETTINGS, OPERATION_REGISTRY_REGISTER_PROJECT,
    OPERATION_REGISTRY_REGISTER_WORKSPACE, OPERATION_REGISTRY_SNAPSHOT, OPERATION_REQUEST_CANCEL,
    OPERATION_REQUEST_OUTCOME, WIRE_SCHEMA_VERSION, WireCancelReply, WirePath,
    WirePermissionAcquireRequest, WirePermissionGrant, WirePermissionReleaseRequest,
    WirePermissionReleased, WireProjectAgentSelected, WireProjectAgentSelectionRequest,
    WireProjectAgentSettings, WireProjectRegistered, WireProjectSettingsRequest,
    WireRegisterProjectRequest, WireRegisterWorkspaceRequest, WireRegistrySnapshot,
    WireRegistrySnapshotRequest, WireRequestCancelRequest, WireRequestOutcomeRequest,
    WireRetainedOutcome, WireSubscribeReply, WireSubscriptionResource, WireUnsubscribed,
    WireWorkspaceDefinition, WireWorkspaceKey, WireWorkspaceRegistered,
};

use super::{RemoteClient, RemoteError, RemoteSubscription, remote::SubscriptionFrame};

/// How long an owned daemon gets to drain after SIGTERM before a hard kill.
const DAEMON_STOP_GRACE: Duration = Duration::from_secs(5);

/// A daemon connection that exists before any workspace is chosen.
#[derive(Clone)]
pub struct ClientControl {
    client: Arc<RemoteClient>,
    control_lane: Arc<Mutex<Arc<RemoteClient>>>,
    socket: PathBuf,
    identity: ClientIdentity,
    bootstrap: octarium_wire::WireBootstrap,
    lanes: super::managed::LaneFactory,
}

impl ClientControl {
    /// Connect to the default local daemon socket with an actionable failure.
    pub fn connect_default(
        client_name: impl Into<String>,
        client_version: impl Into<String>,
    ) -> Result<Self, RemoteError> {
        Self::connect_socket(crate::default_socket_path(), client_name, client_version)
    }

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
        let lanes = super::managed::LaneFactory::new(profile, identity.clone());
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

    pub fn bootstrap(&self) -> &octarium_wire::WireBootstrap {
        &self.bootstrap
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

    /// Capture daemon registry identity for a background transaction. A UI may
    /// retain this value, but the daemon revalidates it before any mutation.
    pub fn registry_authority(
        &self,
    ) -> Result<octarium_api::commands::CapturedRegistryAuthority, RemoteError> {
        let authority: octarium_wire::WireCapturedRegistryAuthority = self.control_client()?.call(
            octarium_wire::OPERATION_REGISTRY_AUTHORITY,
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
        let request = octarium_wire::WireRegistryCommandRequest {
            schema: WIRE_SCHEMA_VERSION,
            command: octarium_wire::WireCommand::try_from(command)?,
        };
        let result: octarium_wire::WireCommandResult = self.control_client()?.call(
            octarium_wire::OPERATION_REGISTRY_COMMAND,
            serde_json::to_value(request)?,
        )?;
        Ok(result.to_api()?)
    }

    /// Validate a chosen directory without registering it or reading its files here.
    pub fn validate_project(
        &self,
        path: impl AsRef<Path>,
    ) -> Result<octarium_domain::workspace::ProjectMetadata, RemoteError> {
        let request = octarium_wire::WireProjectValidation {
            schema: WIRE_SCHEMA_VERSION,
            path: WirePath::from_path(path.as_ref())?,
        };
        let project: octarium_wire::WireProjectMetadata = self.control_client()?.call(
            octarium_wire::OPERATION_PROJECT_VALIDATE,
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

    /// Open a workspace handle over a second connection once one is selected.
    pub fn open_workspace(
        &self,
        root: impl AsRef<Path>,
    ) -> Result<crate::RemoteWorkspace, RemoteError> {
        crate::RemoteWorkspace::open_managed(
            self.lanes.clone(),
            root.as_ref(),
            self.identity.clone(),
        )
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

    /// Drain one subscription frame without blocking.
    pub fn next_event(subscription: &RemoteSubscription) -> Option<SubscriptionFrame> {
        subscription.try_next()
    }
}

/// A locally started daemon and the control connection to it.
///
/// Startup is explicit: the caller supplies the binary, socket and isolated
/// data/session roots. Connecting to an already-running daemon uses
/// [`ClientControl::connect_default`] or [`ClientControl::connect_socket`]
/// instead; neither path opens the backend store in this process.
pub struct LocalDaemon {
    control: ClientControl,
    /// `None` when this handle lost the first-start race and connects to the
    /// daemon another caller already owns; dropping it must not kill that one.
    child: Option<Child>,
}

impl LocalDaemon {
    /// Spawn `program` on `socket` with isolated roots and wait until it serves.
    pub fn start(
        program: impl AsRef<Path>,
        socket: impl AsRef<Path>,
        data_dir: impl AsRef<Path>,
        session_dir: Option<&Path>,
        client_name: impl Into<String>,
        client_version: impl Into<String>,
    ) -> Result<Self, RemoteError> {
        Self::start_with_environment(
            program,
            socket,
            data_dir,
            session_dir,
            client_name,
            client_version,
            &[],
        )
    }

    /// Same as [`Self::start`] with extra environment variables for the daemon.
    pub fn start_with_environment(
        program: impl AsRef<Path>,
        socket: impl AsRef<Path>,
        data_dir: impl AsRef<Path>,
        session_dir: Option<&Path>,
        client_name: impl Into<String>,
        client_version: impl Into<String>,
        environment: &[(&str, &str)],
    ) -> Result<Self, RemoteError> {
        let program = program.as_ref();
        let socket = socket.as_ref();
        let data_dir = data_dir.as_ref();
        if let Some(parent) = socket.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                RemoteError::Startup(format!(
                    "creating the socket directory {}: {error}",
                    parent.display()
                ))
            })?;
        }
        let sessions = session_dir
            .map(Path::to_path_buf)
            .unwrap_or_else(|| data_dir.join("sessions"));
        let client_name = client_name.into();
        let client_version = client_version.into();
        let mut command = Command::new(program);
        command
            .arg("--listen")
            .arg(socket)
            .env("OCTARIUM_UI_DATA_DIR", data_dir)
            .env("OCTARIUM_SESSION_DIR", sessions);
        for (name, value) in environment {
            command.env(name, value);
        }
        let mut child = command
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| {
                RemoteError::Startup(format!("running {}: {error}", program.display()))
            })?;
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut last_error = None;
        let mut exit_status = None;
        loop {
            if exit_status.is_none()
                && let Some(status) = child.try_wait().map_err(|error| {
                    RemoteError::Startup(format!("checking the daemon process: {error}"))
                })?
            {
                // A concurrent starter owns the store lock and this child
                // exited; the existing daemon may still be publishing its
                // socket, so keep reconnecting until the deadline.
                exit_status = Some(status);
            }
            if socket.exists() {
                match ClientControl::connect_socket(
                    socket,
                    client_name.clone(),
                    client_version.clone(),
                ) {
                    Ok(control) => {
                        let child = exit_status.is_none().then_some(child);
                        return Ok(Self { control, child });
                    }
                    Err(error) => last_error = Some(error),
                }
            }
            if Instant::now() >= deadline {
                if exit_status.is_none() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                return Err(RemoteError::Startup(format!(
                    "{} did not listen on {} within 10s{}{}",
                    program.display(),
                    socket.display(),
                    exit_status
                        .map(|status| format!("; the started process exited with {status}"))
                        .unwrap_or_default(),
                    last_error
                        .map(|error| format!(": {error}"))
                        .unwrap_or_default()
                )));
            }
            thread::sleep(Duration::from_millis(25));
        }
    }

    pub fn control(&self) -> &ClientControl {
        &self.control
    }

    /// The spawned daemon process id, or `None` when this handle lost the
    /// first-start race and does not own the daemon process.
    pub fn pid(&self) -> Option<u32> {
        self.child.as_ref().map(Child::id)
    }

    /// Stop a daemon this handle owns with a graceful signal and a bounded
    /// drain. If the daemon does not exit within the grace period, fall back to
    /// a hard kill. A handle that lost the spawn race has no child and is a
    /// no-op: it never stops another process's daemon.
    pub fn shutdown(mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        // SIGTERM lets the daemon stop its listener, drain admitted work, and
        // release the store lock. SIGKILL is only the bounded fallback.
        unsafe {
            libc::kill(child.id() as i32, libc::SIGTERM);
        }
        let deadline = Instant::now() + DAEMON_STOP_GRACE;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(25));
                }
                Ok(None) => break,
                Err(_) => break,
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for LocalDaemon {
    fn drop(&mut self) {
        // Dropping a client handle disconnects; it does not own daemon
        // lifetime. Keep the daemon running so other clients and daemon-owned
        // execution survive. Reap it in a detached thread when it eventually
        // exits instead of leaving a zombie for as long as this process lives.
        if let Some(mut child) = self.child.take() {
            let _ = thread::Builder::new()
                .name("octarium-daemon-reaper".to_owned())
                .spawn(move || {
                    let _ = child.wait();
                });
        }
    }
}

/// A connection-scoped permission interest that releases on drop.
pub struct PermissionLease {
    client: Arc<RemoteClient>,
    grant: WirePermissionGrant,
    released: bool,
}

impl PermissionLease {
    pub fn grant(&self) -> &WirePermissionGrant {
        &self.grant
    }

    /// Release synchronously and report the daemon acknowledgement.
    pub fn release(mut self) -> Result<WirePermissionReleased, RemoteError> {
        self.released = true;
        self.client.call(
            OPERATION_PERMISSION_RELEASE,
            serde_json::to_value(WirePermissionReleaseRequest {
                schema: WIRE_SCHEMA_VERSION,
                grant: self.grant.grant,
            })?,
        )
    }
}

impl Drop for PermissionLease {
    fn drop(&mut self) {
        if self.released {
            return;
        }
        // Best effort: the daemon also releases every grant owned by this
        // connection when the lane closes.
        let _ = self.client.send_without_wait(
            OPERATION_PERMISSION_RELEASE,
            serde_json::json!({
                "schema": WIRE_SCHEMA_VERSION,
                "grant": self.grant.grant,
            }),
        );
    }
}
