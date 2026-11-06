//! Original navigator folder validation, executed by the caller's background job.
use std::path::PathBuf;

use octarium_domain::workspace::{ProjectId, ProjectMetadata};
use octarium_store::workspaces::registry::ProjectIdExt as _;

/// Owns only the chosen path. Construction performs no filesystem work.
pub struct ProjectValidationJob {
    path: PathBuf,
}

pub fn validate_project_directory(path: PathBuf) -> ProjectValidationJob {
    ProjectValidationJob { path }
}

impl ProjectValidationJob {
    /// Background-only. Root retains chooser cancellation/publication fences.
    pub fn run(self) -> Result<ProjectMetadata, String> {
        let path = self.path;
        let canonical = std::fs::canonicalize(&path).map_err(|error| error.to_string())?;
        if !canonical.is_dir() {
            return Err("selected path is not a directory".into());
        }
        let id = ProjectId::from_canonical_root(&canonical).map_err(|error| error.to_string())?;
        let display_name = canonical
            .file_name()
            .unwrap_or(canonical.as_os_str())
            .to_string_lossy()
            .trim()
            .to_owned();
        Ok(ProjectMetadata {
            id,
            display_name,
            description: None,
        })
    }
}
