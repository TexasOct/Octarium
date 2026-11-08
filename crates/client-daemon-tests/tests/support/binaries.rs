//! Built application artifacts supplied by the common-suite runner.
use std::path::PathBuf;

pub fn daemon_binary() -> PathBuf {
    let path = std::env::var_os("OCTARIUM_TEST_DAEMON")
        .map(PathBuf::from)
        .expect("run scripts/test_client_daemon.py or set OCTARIUM_TEST_DAEMON to a built daemon");
    assert!(
        path.is_absolute() && path.is_file(),
        "invalid daemon artifact: {}",
        path.display()
    );
    path
}
