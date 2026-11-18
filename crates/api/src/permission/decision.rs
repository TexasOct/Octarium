//! Host-local response custody for one authenticated permission grant.
use std::sync::{Arc, Mutex};

/// Independent of the aggregate responding epoch: another client's continued
/// interest must not keep this grant's queued or unsent decisions authorized.
/// Never serialized or accepted from an untrusted client.
#[derive(Clone, Debug, Default)]
pub struct PermissionDecisionOwner(Arc<Mutex<bool>>);

impl PermissionDecisionOwner {
    /// Irreversibly withdraw unsent response authority. Already accepted work
    /// retains its original receipt and must not be recalled or replayed.
    pub fn revoke(&self) {
        *self.0.lock().unwrap_or_else(|poison| poison.into_inner()) = true;
    }

    /// Serialize bounded, nonblocking publication or execution admission with
    /// withdrawal. Do not perform I/O, wait or reenter this owner in `admission`.
    pub fn admit<T>(&self, admission: impl FnOnce() -> T) -> Option<T> {
        let revoked = self.0.lock().unwrap_or_else(|poison| poison.into_inner());
        (!*revoked).then(admission)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revoked_grant_cannot_borrow_another_grants_authority() {
        let first = PermissionDecisionOwner::default();
        let retained = first.clone();
        let other = PermissionDecisionOwner::default();
        assert_eq!(first.admit(|| 1), Some(1));
        first.revoke();
        first.revoke();
        assert_eq!(
            retained.admit(|| panic!("withdrawn admission ran")),
            None::<()>
        );
        assert_eq!(other.admit(|| 2), Some(2));
    }
}
