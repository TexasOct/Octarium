//! Process configuration captured before constructing the window's services.

use std::path::PathBuf;

/// Capture the shared per-user paths once before constructing backend owners.
pub struct StartupConfig {
    pub session_root_override: Option<PathBuf>,
    pub metadata_path: PathBuf,
}

impl StartupConfig {
    pub fn from_environment() -> Self {
        let paths = octarium_paths::UserPaths::discover();
        Self {
            session_root_override: Some(paths.sessions().to_path_buf()),
            metadata_path: paths.metadata(),
        }
    }
}
