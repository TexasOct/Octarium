//! Process configuration captured before constructing the window's services.

use std::path::PathBuf;

/// The metadata store owns the platform-specific default path policy.
pub struct StartupConfig {
    pub session_root_override: Option<PathBuf>,
    pub metadata_path: PathBuf,
}

impl StartupConfig {
    pub fn from_environment() -> Self {
        Self {
            session_root_override: std::env::var_os("OCTARIUM_SESSION_DIR").map(PathBuf::from),
            metadata_path: crate::persistence::UiMetadataStore::default_path(),
        }
    }
}
