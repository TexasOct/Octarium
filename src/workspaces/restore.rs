use super::dock::{
    ValidatedWorkspaceSnapshot, WorkspaceRestoreError, WorkspaceSnapshot, WorkspaceSnapshotAdapter,
};
use crate::domain::SessionId;
use crate::domain::workspace::WorkspaceRestoreResolver;

/// Validate the entire stored layout before handing its descriptors to a UI mount.
pub fn validate_restore(
    snapshot: &WorkspaceSnapshot,
    resolver: &dyn WorkspaceRestoreResolver,
    session_available: impl Fn(&SessionId) -> bool,
) -> Result<ValidatedWorkspaceSnapshot, WorkspaceRestoreError> {
    WorkspaceSnapshotAdapter::validate_for_restore(snapshot, resolver, session_available)
}
