//! Chosen-folder validation runs on a background job against daemon authority.
use std::path::PathBuf;

use octarium_domain::workspace::ProjectMetadata;

/// Owns a chosen path and, optionally, the already-connected daemon capability.
/// Construction performs neither filesystem nor transport work.
pub struct ProjectValidationJob {
    path: PathBuf,
    control: Option<crate::ClientControl>,
}
pub fn validate_project_directory(path: PathBuf) -> ProjectValidationJob {
    ProjectValidationJob {
        path,
        control: None,
    }
}
impl ProjectValidationJob {
    pub fn with_control(mut self, control: crate::ClientControl) -> Self {
        self.control = Some(control);
        self
    }
    /// Background-only. Root retains chooser cancellation/publication fences.
    pub fn run(self) -> Result<ProjectMetadata, String> {
        if let Some(control) = self.control {
            return control
                .validate_project(&self.path)
                .map_err(|error| error.to_string());
        }
        #[cfg(feature = "legacy-test-support")]
        return legacy_validate(self.path);
        #[cfg(not(feature = "legacy-test-support"))]
        crate::ClientControl::connect_default("octarium-ui", env!("CARGO_PKG_VERSION"))
            .map_err(|error| error.to_string())?
            .validate_project(&self.path)
            .map_err(|error| error.to_string())
    }
}

#[cfg(feature = "legacy-test-support")]
fn legacy_validate(path: PathBuf) -> Result<ProjectMetadata, String> {
    use octarium_domain::workspace::ProjectId;
    use octarium_store::workspaces::registry::ProjectIdExt as _;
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
