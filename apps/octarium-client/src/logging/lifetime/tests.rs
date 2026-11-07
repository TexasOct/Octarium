#[test]
fn final_close_and_fallback_share_one_guard() {
    let root = tempfile::tempdir().unwrap();
    let guard = octarium_logging::start(
        octarium_logging::LoggingOptions::new()
            .with_directory(root.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let lifetime = super::LoggingLifetime::new(Some(guard));
    let callback = lifetime.clone();
    assert!(
        std::thread::spawn(move || callback.shutdown().unwrap().is_completed())
            .join()
            .unwrap()
    );
    assert!(logger.health().is_closed());
    assert!(lifetime.shutdown().is_none());
}
