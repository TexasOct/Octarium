//! Non-GPUI dependencies constructed once for a window.

use std::path::PathBuf;

use super::bootstrap::StartupConfig;
use crate::persistence::{PersistenceCoordinator, UiMetadataStore};

pub(crate) struct AppServices {
    pub(crate) session_root_override: Option<PathBuf>,
    pub(crate) metadata_store: UiMetadataStore,
    pub(crate) persistence: PersistenceCoordinator,
}

impl AppServices {
    pub(crate) fn from_environment() -> Self {
        Self::from_config(StartupConfig::from_environment())
    }

    /// Share one metadata store between background restore and the writer.
    /// An explicit config also allows construction without mutating process env.
    pub(crate) fn from_config(config: StartupConfig) -> Self {
        let metadata_store = UiMetadataStore::new(config.metadata_path);
        let persistence = PersistenceCoordinator::new(metadata_store.clone());
        Self {
            session_root_override: config.session_root_override,
            metadata_store,
            persistence,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use super::*;
    use crate::persistence::UiStateV3;

    #[test]
    fn configured_services_share_the_store_used_by_the_persistence_worker() {
        let dir = tempfile::tempdir().unwrap();
        let metadata_path = dir.path().join("ui-metadata.json");
        let session_root_override = Some(PathBuf::from("/sessions"));
        let AppServices {
            session_root_override: actual_session_root,
            metadata_store,
            mut persistence,
        } = AppServices::from_config(StartupConfig {
            session_root_override: session_root_override.clone(),
            metadata_path: metadata_path.clone(),
        });

        assert_eq!(actual_session_root, session_root_override);
        assert_eq!(metadata_store.path(), metadata_path.as_path());

        let metadata = UiStateV3::default();
        let revision = persistence.schedule(metadata.clone()).unwrap();
        assert_eq!(persistence.flush(Duration::from_secs(2)), Ok(revision));
        assert_eq!(metadata_store.load().unwrap(), metadata);
        persistence.shutdown(Duration::from_secs(2)).unwrap();
    }
}
