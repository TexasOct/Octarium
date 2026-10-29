use std::sync::Arc;

use super::*;

#[test]
fn bridge_source_is_private_and_owned_until_the_last_process_lease() {
    let bridge = Arc::new(LivenessBridge::create().unwrap());
    let extension = bridge.path().to_path_buf();
    let directory = bridge.directory.clone();
    assert!(extension.is_file());
    assert!(directory.join("liveness.ts").is_file());
    assert!(directory.join("subagents_bridge.ts").is_file());
    assert!(bridge.preload().is_file());
    assert!(directory.join("pi-subagents-monitoring.mjs").is_file());
    assert!(
        directory
            .join("pi-subagents-monitoring-current.patch.json")
            .is_file()
    );
    let preload = bridge.preload();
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
    assert!(preload.is_file());
    drop(process_lease);
    assert!(!extension.exists());
    assert!(!preload.exists());
    assert!(!directory.exists());
}
