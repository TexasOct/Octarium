//! Workspace file identities and media types for links rendered in the client.
use octarium_domain::workspace::WorkspaceFileId;

/// Resolve a link's path to a workspace file. Relative paths resolve against
/// the workspace root and reject any escape above it.
pub fn resolve_image_file_id(
    path: &std::path::Path,
    workspace_root: Option<&std::path::Path>,
) -> Result<WorkspaceFileId, String> {
    if path.is_absolute() {
        return WorkspaceFileId::from_absolute_path(path).map_err(|error| error.to_string());
    }
    if let Ok(relative) = WorkspaceFileId::new(path) {
        return Ok(relative);
    }
    let root = workspace_root.ok_or_else(|| "Workspace root is unavailable".to_owned())?;
    let mut normalized = std::path::PathBuf::new();
    for component in root.join(path).components() {
        match component {
            std::path::Component::ParentDir => {
                if !normalized.pop() {
                    return Err("Invalid image path".to_owned());
                }
            }
            std::path::Component::CurDir => {}
            other => normalized.push(other.as_os_str()),
        }
    }
    WorkspaceFileId::from_absolute_path(normalized).map_err(|error| error.to_string())
}

/// The media type of an image path, or `application/octet-stream` when the
/// extension is not a supported image.
pub fn mime_for_image_path(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        Some("tif" | "tiff") => "image/tiff",
        _ => "application/octet-stream",
    }
}
