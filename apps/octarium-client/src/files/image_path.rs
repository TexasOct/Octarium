//! Lexical image references only. The daemon still resolves filesystem identity
//! and enforces containment; this module never opens or canonicalizes a path.
use std::path::{Component, Path, PathBuf};

use octarium_domain::workspace::WorkspaceFileId;

pub(super) fn image_reference(path: &Path) -> Result<WorkspaceFileId, String> {
    if path.is_absolute() {
        // Absolute references are the existing explicit external-file policy.
        return WorkspaceFileId::from_absolute_path(path).map_err(|error| error.to_string());
    }
    let mut relative = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => relative.push(part),
            Component::CurDir => {}
            Component::ParentDir if relative.pop() => {}
            _ => return Err("image reference escapes the workspace root".into()),
        }
    }
    WorkspaceFileId::new(relative).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_references_stay_workspace_relative_without_filesystem_access() {
        for (input, expected) in [
            ("docs/../shot.png", "shot.png"),
            ("docs/nested/../../shot.png", "shot.png"),
            ("docs/./images/../shot λ.png", "docs/shot λ.png"),
        ] {
            let file = image_reference(Path::new(input)).unwrap();
            assert_eq!(file.as_path(), Path::new(expected));
            assert!(!file.as_path().is_absolute());
        }
    }

    #[test]
    fn relative_references_cannot_be_laundered_into_external_authority() {
        for input in ["../shot.png", "docs/../../shot.png", "docs/..", "./", ""] {
            assert!(image_reference(Path::new(input)).is_err(), "{input}");
        }
        assert!(
            image_reference(Path::new("/explicit/image.png"))
                .unwrap()
                .as_path()
                .is_absolute()
        );
    }
}
