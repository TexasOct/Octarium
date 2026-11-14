//! A permission lease retains its original connection until release.
use super::*;

/// A connection-scoped permission interest that releases on drop.
pub struct PermissionLease {
    pub(super) client: Arc<RemoteClient>,
    pub(super) grant: WirePermissionGrant,
    pub(super) released: bool,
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
