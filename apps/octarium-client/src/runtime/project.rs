//! Registry actions against a captured project, independent of selected workspace.
use octarium_api::{Command, ServiceId};

use super::{rename::validate_registry_name, snapshot};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProjectCapture {
    pub(crate) request: u64,
    pub(crate) service: ServiceId,
    pub(crate) project: octarium_domain::workspace::ProjectId,
    pub(crate) title: String,
    pub(crate) version: octarium_api::snapshots::RegistryVersion,
}

impl ProjectCapture {
    pub(crate) fn current(
        &self,
        matches_registry: bool,
        projects: &[snapshot::ProjectRow],
    ) -> bool {
        let mut matching = projects.iter().filter(|row| row.id == self.project);
        matches_registry
            && matching.next().is_some_and(|row| {
                row.title == self.title && row.version.as_ref() == Some(&self.version)
            })
            && matching.next().is_none()
    }
}

impl ProjectCapture {
    pub(super) fn rename(
        &self,
        registry_matches: bool,
        rows: &[snapshot::ProjectRow],
        name: &str,
    ) -> Result<Command, String> {
        if !self.current(registry_matches, rows) {
            return Err("The captured project changed; reopen Rename".into());
        }
        validate_registry_name(name).map_err(|e| e.to_string())?;
        Ok(Command::RenameProject {
            backend: self.service.backend.clone(),
            project: self.project.clone(),
            expected_generation: self.version.generation.clone(),
            expected_revision: self.version.revision,
            name: name.into(),
        })
    }
}
