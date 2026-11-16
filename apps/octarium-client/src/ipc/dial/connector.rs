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

use octarium_daemon_manager::{
    Connector, DaemonManager, FailureKind, LocalProfile, ManagementError,
};
use octarium_protocol::ClientIdentity;
use octarium_transport::{TransportError, connect_unix};
use octarium_wire::catalog::WireBootstrap;

use crate::ipc::{RemoteClient, RemoteError, hello_for_socket};

/// The socket a daemon started without `--listen` binds.
pub fn default_socket_path() -> PathBuf {
    octarium_bootstrap::LocalPaths::discover()
        .socket()
        .to_path_buf()
}

/// Capture the normal local launch policy without connecting or touching disk.
/// Every toolkit uses this same profile; explicit external sockets use attach.
pub fn managed_profile_from_environment() -> LocalProfile {
    let paths = octarium_paths::UserPaths::discover();
    let companion = |variable: &str, name: &str| {
        std::env::var_os(variable)
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::env::current_exe()
                    .unwrap_or_else(|_| std::path::PathBuf::from("octarium-ui"))
                    .with_file_name(name)
            })
    };
    let launch = octarium_daemon_manager::LocalLaunch::new(
        companion("OCTARIUM_DAEMON_PATH", "octarium-daemon"),
        companion("OCTARIUM_SUPERVISOR_PATH", "octarium-supervisor"),
        paths.data(),
        paths.sessions(),
    )
    .capture_environment();
    LocalProfile::managed(default_socket_path(), launch)
}

pub(crate) struct BusinessConnection {
    pub client: Arc<RemoteClient>,
    pub bootstrap: WireBootstrap,
}
pub(crate) struct BusinessConnector {
    identity: ClientIdentity,
}
impl Connector for BusinessConnector {
    type Connection = BusinessConnection;
    fn connect(&self, socket: &Path) -> Result<(Self::Connection, String), ManagementError> {
        let result = (|| {
            let transport =
                connect_unix(socket).map_err(|e| RemoteError::Transport(TransportError::Io(e)))?;
            let hello = hello_for_socket(socket, &self.identity.name, &self.identity.version)?;
            let output = Arc::new(octarium_transport::UnixOutputConnector::new(
                socket.to_path_buf(),
                hello.credential.clone().unwrap_or_default(),
            ));
            let (client, bootstrap) =
                RemoteClient::connect_with_output(transport, &hello, Some(output))?;
            Ok::<_, RemoteError>(BusinessConnection { client, bootstrap })
        })();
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
#[derive(Clone)]
pub(crate) struct LaneFactory {
    manager: Arc<DaemonManager<BusinessConnector>>,
}
impl LaneFactory {
    pub fn new(profile: LocalProfile, identity: ClientIdentity) -> Self {
        Self {
            manager: Arc::new(DaemonManager::new(profile, BusinessConnector { identity })),
        }
    }
    pub fn connect(&self) -> Result<BusinessConnection, RemoteError> {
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
