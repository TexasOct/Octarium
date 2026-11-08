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
        crate::ClientControl::connect_default("octarium-ui", env!("CARGO_PKG_VERSION"))
            .map_err(|error| error.to_string())?
            .validate_project(&self.path)
            .map_err(|error| error.to_string())
    }
}
