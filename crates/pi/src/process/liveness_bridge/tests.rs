use std::sync::Arc;

use super::*;

#[test]
fn bridge_source_is_private_and_owned_until_the_last_process_lease() {
    let bridge = Arc::new(LivenessBridge::create().unwrap());
    let extension = bridge.path().to_path_buf();
    let directory = bridge.directory.clone();
    assert!(extension.is_file());
    assert_eq!(
        std::fs::read_dir(&directory).unwrap().count(),
        crate::assets::BRIDGE.len()
    );
    for (name, bytes) in crate::assets::BRIDGE {
        let file = directory.join(name);
        assert_eq!(std::fs::read(&file).unwrap(), *bytes, "{name}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(
                std::fs::metadata(file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }
    assert!(directory.join("liveness.mjs").is_file());
    assert!(directory.join("subagents_bridge.mjs").is_file());
    assert!(directory.join("observer-parent.mjs").is_file());
    let observer = directory.join("observer-child.mjs");
    assert!(observer.is_file());
    assert!(!directory.join("subagents_preload.mjs").exists());
    assert!(!directory.join("pi-subagents-monitoring.mjs").exists());
    assert!(
        !directory
            .join("pi-subagents-monitoring-current.patch.json")
            .exists()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(
            std::fs::metadata(&directory).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            std::fs::metadata(&extension).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let process_lease = Arc::clone(&bridge);
    drop(bridge);
    assert!(extension.is_file());
    assert!(observer.is_file());
    drop(process_lease);
    assert!(!extension.exists());
    assert!(!observer.exists());
    assert!(!directory.exists());
}
