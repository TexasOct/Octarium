//! Workspace display-name commands never move the project root.
use octarium_api::{Command, ServiceId, WorkspaceKey};
use octarium_domain::workspace::WorkspaceNaming;

use crate::runtime::{
    rename::{NameError, validate_registry_name},
    snapshot,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Capture {
    pub(crate) request: u64,
    pub(crate) service: ServiceId,
    pub(crate) workspace: WorkspaceKey,
    pub(crate) naming: WorkspaceNaming,
}

impl Capture {
    pub(crate) fn current(&self, registry_matches: bool, rows: &[snapshot::WorkspaceRow]) -> bool {
        let mut targets = rows.iter().filter(|row| row.key == self.workspace);
        registry_matches
            && self.workspace.backend == self.service.backend
            && targets
                .next()
                .is_some_and(|row| row.naming.as_ref() == Some(&self.naming))
            && targets.next().is_none()
    }
    pub(crate) fn command(
        &self,
        registry_matches: bool,
        rows: &[snapshot::WorkspaceRow],
        name: &str,
    ) -> Result<Command, String> {
        if !self.current(registry_matches, rows) {
            return Err("The workspace naming revision changed; reopen Rename".into());
        }
        validate_name(rows, &self.workspace, name).map_err(|e| e.to_string())?;
        Ok(Command::RenameWorkspace {
            workspace: self.workspace.clone(),
            expected_revision: self.naming.revision,
            name: name.into(),
        })
    }
}

pub(crate) fn validate_name(
    workspaces: &[snapshot::WorkspaceRow],
    workspace: &WorkspaceKey,
    name: &str,
) -> Result<(), NameError> {
    validate_registry_name(name)?;
    let row = workspaces
        .iter()
        .find(|row| &row.key == workspace)
        .ok_or(NameError::Unavailable)?;
    if workspaces.iter().any(|other| {
        other.key != row.key
            && other.key.backend == row.key.backend
            && other.project_id == row.project_id
            && other.title.to_lowercase() == name.to_lowercase()
    }) {
        return Err(NameError::Duplicate);
    }
    Ok(())
}
