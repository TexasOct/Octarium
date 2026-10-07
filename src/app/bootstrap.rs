//! Startup configuration and the public application entry point.

use std::path::PathBuf;

use gpui_kit::App;

/// Process configuration captured before constructing the window's services.
/// The metadata store owns the platform-specific default path policy.
pub(crate) struct StartupConfig {
    pub(crate) session_root_override: Option<PathBuf>,
    pub(crate) metadata_path: PathBuf,
}

impl StartupConfig {
    pub(crate) fn from_environment() -> Self {
        Self {
            session_root_override: std::env::var_os("MINIPI_SESSION_DIR").map(PathBuf::from),
            metadata_path: crate::persistence::UiMetadataStore::default_path(),
        }
    }
}

/// Launch the GPUI window through the stable application entry point.
pub fn open_app(cx: &mut App) {
    crate::ui::open_app(cx);
}
