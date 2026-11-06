use std::path::PathBuf;

use octarium_domain::{
    SessionId,
    workspace::{WorkspaceId, WorkspaceRestoreResolver},
};

use super::{
    dock::{RestoredTabDescriptor, WorkspaceRestoreError, WorkspaceSnapshot},
    restore::validate_restore,
};

/// Scoped, validated resources prepared off the GPUI thread. The UI consumes
/// this to create FilesSurface, DockArea, and the session controller. It holds
/// no window, panel entity, or second live layout representation.
#[derive(Clone, Debug)]
pub struct WorkspaceMount<R> {
    pub workspace_id: WorkspaceId,
    pub canonical_root: PathBuf,
    pub resolver: R,
    pub tabs: Vec<RestoredTabDescriptor>,
}

impl<R: WorkspaceRestoreResolver> WorkspaceMount<R> {
    pub fn prepare(
        resolver: R,
        snapshot: Option<&WorkspaceSnapshot>,
        session_available: impl Fn(&SessionId) -> bool,
    ) -> Result<Self, WorkspaceRestoreError> {
        let tabs = match snapshot {
            Some(snapshot) => validate_restore(snapshot, &resolver, session_available)?
                .tabs()
                .to_vec(),
            None => Vec::new(),
        };
        Self::from_validated(resolver, tabs)
            .map_err(|_| WorkspaceRestoreError::WorkspaceIdentityMismatch)
    }

    /// Use when an upstream store has already validated the complete snapshot.
    pub fn from_validated(
        resolver: R,
        tabs: Vec<RestoredTabDescriptor>,
    ) -> Result<Self, octarium_domain::workspace::IdentityError> {
        let workspace_id = resolver.workspace_identity()?;
        let canonical_root = resolver.workspace_root().to_path_buf();
        Ok(Self {
            workspace_id,
            canonical_root,
            resolver,
            tabs,
        })
    }
}

#[cfg(test)]
mod tests;
