//! Host-local custody of uncommitted session-close preparations; never a wire identity.
use std::sync::{Arc, Mutex};

#[cfg(test)]
mod tests;

/// One authenticated connection's close custody, shared across its workspaces.
/// Revocation is not a stop decision. The service discards only preparations
/// which have not crossed execution admission of their original commit.
#[derive(Clone, Debug, Default)]
pub struct SessionCloseOwner(Arc<Mutex<bool>>);

impl SessionCloseOwner {
    /// Mark the connection gone. Safe to repeat, including after commit admission.
    pub fn revoke(&self) {
        *self.0.lock().unwrap_or_else(|p| p.into_inner()) = true;
    }

    pub fn is_revoked(&self) -> bool {
        *self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Identity is allocation identity, not equality of connection state.
    pub fn same_owner(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Serialize execution admission with revocation. The callback must only
    /// perform bounded, nonblocking admission, never physical work or I/O.
    pub fn admit<T>(&self, admission: impl FnOnce() -> T) -> Option<T> {
        let revoked = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if *revoked {
            return None;
        }
        Some(admission())
    }
}
