mod configured;
mod runtime_dependencies;

use std::{path::PathBuf, time::Duration};

use super::*;
use crate::persistence::{SplitStorePaths, UiStateV3, load_activation};

#[test]
fn configured_services_share_the_store_used_by_the_persistence_worker() {
    let dir = tempfile::tempdir().unwrap();
    let metadata_path = dir.path().join("ui-metadata.json");
    let session_root_override = Some(PathBuf::from("/sessions"));
    let services = AppServices::from_config(
        StartupConfig {
            session_root_override: session_root_override.clone(),
            metadata_path: metadata_path.clone(),
        },
        crate::app::RuntimeDependencies::default(),
    );

    assert_eq!(services.session_root_override, session_root_override);
    assert_eq!(services.metadata_store.path(), metadata_path.as_path());
    // The legacy draft tree sits beside the retained v3 document: it is the
    // migration input, so it is built from the metadata path rather than an
    // independent root.
    let expected_draft_root = metadata_path.with_file_name("drafts-v1");
    assert_eq!(services.draft_store.root(), expected_draft_root.as_path());

    let mut persistence = services.persistence;
    let metadata = UiStateV3::default();
    let revision = persistence.schedule(metadata.clone()).unwrap();
    assert_eq!(persistence.flush(Duration::from_secs(2)), Ok(revision));
    assert_eq!(services.metadata_store.load().unwrap(), metadata);
    persistence.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn opening_the_backend_activates_the_split_store_beside_the_legacy_document() {
    let dir = tempfile::tempdir().unwrap();
    let metadata_path = dir.path().join("ui-metadata.json");
    let services = AppServices::from_config(
        StartupConfig {
            session_root_override: None,
            metadata_path: metadata_path.clone(),
        },
        crate::app::RuntimeDependencies::default(),
    );

    // Seed a valid legacy document so the rollback input exists on disk.
    let legacy = UiStateV3::default();
    services.metadata_store.save(&legacy).unwrap();
    let legacy_bytes = std::fs::read(&metadata_path).unwrap();

    // No workspace: the migration still runs and publishes the pair.
    let mut host = services.open_backend(None).unwrap();
    assert!(host.handle().is_none());
    let paths = SplitStorePaths::new(metadata_path.parent().unwrap());
    let activation = load_activation(&paths)
        .unwrap()
        .expect("activation published");
    assert_eq!(activation.backend_id, *host.backend_id());
    // The legacy document path is preserved byte-for-byte as the rollback
    // input; migration never rewrites it.
    assert_eq!(std::fs::read(&metadata_path).unwrap(), legacy_bytes);
    host.shutdown(Duration::from_secs(2)).unwrap();
}
