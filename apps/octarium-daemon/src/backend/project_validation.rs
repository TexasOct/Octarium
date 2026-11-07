//! Side-effect-free project root validation owned by the filesystem authority.
use std::path::Path;

use octarium_domain::workspace::{ProjectId, ProjectMetadata};
use octarium_store::workspaces::registry::ProjectIdExt as _;
use octarium_wire::{WireBackendError, WireErrorCode};

pub(crate) fn validate(path: &Path) -> Result<ProjectMetadata, WireBackendError> {
    let canonical = std::fs::canonicalize(path)
        .map_err(|error| WireBackendError::new(WireErrorCode::NotFound, error.to_string()))?;
    if !canonical.is_dir() {
        return Err(WireBackendError::invalid(
            "selected path is not a directory",
        ));
    }
    let id = ProjectId::from_canonical_root(&canonical)
        .map_err(|error| WireBackendError::invalid(error.to_string()))?;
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
