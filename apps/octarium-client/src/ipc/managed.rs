//! All new business lanes share one lifecycle authority and backend binding.
//! This adapter keeps business authentication/schema handling out of the manager.
use std::{path::Path, sync::Arc};

use octarium_daemon_manager::{
    Connector, DaemonManager, FailureKind, LocalProfile, ManagementError,
};
use octarium_protocol::ClientIdentity;
use octarium_transport::{TransportError, connect_unix};
use octarium_wire::WireBootstrap;

use super::{RemoteClient, RemoteError, hello_for_socket};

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
            let (client, bootstrap) = RemoteClient::connect(transport, &hello)?;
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
        self.manager.connect().map_err(RemoteError::Management)
    }
}
