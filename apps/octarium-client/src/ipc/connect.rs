//! Carrier-independent connection admission for business adapters.
use std::sync::Arc;

use octarium_wire::catalog::WireBootstrap;

use super::{RemoteClient, RemoteError};

#[cfg(test)]
mod tests;

/// An authenticated, schema-checked application connection.
pub struct BusinessConnection {
    pub client: Arc<RemoteClient>,
    pub bootstrap: WireBootstrap,
}

/// Captured connection authority, including identity and native dialing policy.
///
/// Called only on a background executor. Implementations establish a NEW lane;
/// they never replay operations, move existing grants or migrate subscriptions.
/// Local process startup, if allowed, belongs to the implementation, not to a
/// Workspace or Backend. A native adapter also supplies any PTY connector.
pub trait BusinessConnector: Send + Sync {
    fn connect(&self) -> Result<BusinessConnection, RemoteError>;
}
