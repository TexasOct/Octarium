//! All new business lanes share one lifecycle authority and backend binding.
//! This adapter keeps business authentication/schema handling out of the manager.
//!
//! Discovery lives here too: the daemon and the client share
//! `octarium_bootstrap::LocalPaths`, so both derive the same default socket
//! without duplicating runtime-directory rules. Discovery only locates and
//! connects; it never starts a daemon implicitly.
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

#[cfg(not(any(target_os = "ios", target_os = "android")))]
use crate::management::{Connector, DaemonManager, FailureKind, LocalProfile, ManagementError};
use octarium_protocol::ClientIdentity;
use octarium_transport::{TcpOutputConnector, TransportError, connect_tcp, connect_unix};

use crate::ipc::{BusinessConnection, BusinessConnector, RemoteClient, RemoteError, hello};

/// The socket a daemon started without `--listen` binds.
pub fn default_socket_path() -> PathBuf {
    octarium_bootstrap::LocalPaths::discover()
        .socket()
        .to_path_buf()
}

/// Capture the normal local launch policy without connecting or touching disk.
/// Every toolkit uses this same profile; explicit external sockets use attach.
/// A mobile client has no companion executables and never starts one, so this
/// exists only where the client may manage the bundled daemon.
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub fn managed_profile_from_environment() -> LocalProfile {
    let paths = octarium_paths::UserPaths::discover();
    // The daemon and the supervisor are part of this installation, not user
    // configuration: they are resolved beside the running executable on every
    // launch, so an upgrade, a moved app or a copied home keeps working and no
    // environment variable can redirect which binary the client starts.
    let launch = crate::management::LocalLaunch::new(
        crate::management::bundled_daemon(),
        crate::management::bundled_supervisor(),
        paths.data(),
        paths.sessions(),
    )
    .capture_environment()
    // A packaged app inherits the launcher's minimal `PATH`; everything the user
    // installed lives on their login shell's path instead.
    .with_path(octarium_bootstrap::launch_path());
    LocalProfile::managed(default_socket_path(), launch)
}

/// Build local authentication only at the native dialing boundary.
pub fn hello_for_socket(
    socket: &Path,
    client_name: &str,
    client_version: &str,
) -> Result<octarium_protocol::Hello, RemoteError> {
    let credential = octarium_bootstrap::read_token(socket).map_err(|error| {
        RemoteError::Unauthorized(format!(
            "cannot read the daemon token beside {}: {error}; start the daemon or remove a stale socket",
            socket.display()
        ))
    })?;
    let mut hello = hello(client_name, client_version);
    hello.credential = Some(credential);
    Ok(hello)
}

fn connect_local(
    socket: &Path,
    identity: &ClientIdentity,
) -> Result<BusinessConnection, RemoteError> {
    let transport =
        connect_unix(socket).map_err(|e| RemoteError::Transport(TransportError::Io(e)))?;
    let hello = hello_for_socket(socket, &identity.name, &identity.version)?;
    let output = Arc::new(octarium_transport::UnixOutputConnector::new(
        socket.to_path_buf(),
        hello.credential.clone().unwrap_or_default(),
    ));
    let (client, bootstrap) = RemoteClient::connect_with_output(transport, &hello, Some(output))?;
    Ok(BusinessConnection { client, bootstrap })
}

fn connect_remote(
    host: &str,
    port: u16,
    expected_backend: Option<&str>,
    identity: &ClientIdentity,
) -> Result<BusinessConnection, RemoteError> {
    let transport = connect_tcp(host, port).map_err(RemoteError::Transport)?;
    // Remote authentication is intentionally an empty stub for now.
    let hello = hello(&identity.name, &identity.version);
    let output = Arc::new(TcpOutputConnector::new(host.to_owned(), port));
    let (client, bootstrap) = RemoteClient::connect_with_output(transport, &hello, Some(output))?;
    if let Some(expected) = expected_backend
        && client.server().backend_id != expected
    {
        return Err(RemoteError::Operation(octarium_api::BackendError::new(
            octarium_api::ErrorCode::WrongBackend,
            format!(
                "remote endpoint {host}:{port} is backend {}, expected {expected}",
                client.server().backend_id
            ),
        )));
    }
    Ok(BusinessConnection { client, bootstrap })
}

/// Remote `scheme://host:port` attachment over TCP (with empty auth stub).
pub(crate) struct RemoteSocketConnector {
    pub host: String,
    pub port: u16,
    pub expected_backend: Option<String>,
    pub identity: ClientIdentity,
}
impl BusinessConnector for RemoteSocketConnector {
    fn connect(&self) -> Result<BusinessConnection, RemoteError> {
        let connection = connect_remote(
            &self.host,
            self.port,
            self.expected_backend.as_deref(),
            &self.identity,
        )?;
        crate::logging::connected();
        Ok(connection)
    }
}

/// Explicit local attachment, preserving the original typed connection errors.
/// Unlike a managed profile, this factory never launches a process.
pub(crate) struct LocalSocketConnector {
    pub socket: PathBuf,
    pub identity: ClientIdentity,
}
impl BusinessConnector for LocalSocketConnector {
    fn connect(&self) -> Result<BusinessConnection, RemoteError> {
        connect_local(&self.socket, &self.identity)
    }
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
struct LocalBusinessConnector {
    identity: ClientIdentity,
}
#[cfg(not(any(target_os = "ios", target_os = "android")))]
impl Connector for LocalBusinessConnector {
    type Connection = BusinessConnection;
    fn connect(&self, socket: &Path) -> Result<(Self::Connection, String), ManagementError> {
        let result = connect_local(socket, &self.identity);
        match result {
            Ok(connection) => {
                let backend = connection.client.server().backend_id.clone();
                Ok((connection, backend))
            }
            Err(error) => {
                let kind = match &error {
                    RemoteError::Transport(TransportError::Io(e))
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
                        ) =>
                    {
                        FailureKind::Unavailable
                    }
                    RemoteError::Unauthorized(_) => FailureKind::Denied,
                    RemoteError::Operation(e) if e.code == octarium_api::ErrorCode::Unsupported => {
                        FailureKind::Incompatible
                    }
                    RemoteError::Handshake(_)
                    | RemoteError::Protocol(_)
                    | RemoteError::Unsupported(_) => FailureKind::Incompatible,
                    _ => FailureKind::Io,
                };
                Err(ManagementError::new(
                    kind,
                    "business connection",
                    error.to_string(),
                ))
            }
        }
    }
}
/// A managed local endpoint: the desktop factory can start the bundled daemon
/// when nothing answers. Mobile builds attach only (`LocalSocketConnector`).
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub(crate) struct LocalConnectionFactory {
    manager: DaemonManager<LocalBusinessConnector>,
}
#[cfg(not(any(target_os = "ios", target_os = "android")))]
impl LocalConnectionFactory {
    pub fn new(profile: LocalProfile, identity: ClientIdentity) -> Self {
        Self {
            manager: DaemonManager::new(profile, LocalBusinessConnector { identity }),
        }
    }
}
#[cfg(not(any(target_os = "ios", target_os = "android")))]
impl BusinessConnector for LocalConnectionFactory {
    fn connect(&self) -> Result<BusinessConnection, RemoteError> {
        match self.manager.connect() {
            Ok(connection) => {
                crate::logging::connected();
                Ok(connection)
            }
            Err(error) => {
                crate::logging::connect_failed(error.kind());
                Err(RemoteError::Management(error))
            }
        }
    }
}
