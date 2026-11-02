//! Executable-owned take-once guard. Handles never initialize a writer.
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct LoggingLifetime(Arc<Mutex<Option<minipi_logging::LoggingGuard>>>);
impl LoggingLifetime {
    pub fn new(guard: Option<minipi_logging::LoggingGuard>) -> Self {
        Self(Arc::new(Mutex::new(guard)))
    }
    /// Worker-only: the short lock is released before the one bounded wait.
    pub fn shutdown(&self) -> Option<minipi_logging::ShutdownReport> {
        let guard = self.0.lock().unwrap_or_else(|p| p.into_inner()).take();
        guard.map(|guard| guard.shutdown(std::time::Duration::from_millis(500)))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn final_close_and_fallback_share_one_guard() {
        let root = tempfile::tempdir().unwrap();
        let guard = minipi_logging::start(
            minipi_logging::LoggingOptions::new()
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
}
