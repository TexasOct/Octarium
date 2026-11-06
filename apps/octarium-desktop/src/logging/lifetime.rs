//! Executable-owned take-once guard. Handles never initialize a writer.
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct LoggingLifetime(Arc<Mutex<Option<octarium_logging::LoggingGuard>>>);
impl LoggingLifetime {
    pub fn new(guard: Option<octarium_logging::LoggingGuard>) -> Self {
        Self(Arc::new(Mutex::new(guard)))
    }
    /// Worker-only: the short lock is released before the one bounded wait.
    pub fn shutdown(&self) -> Option<octarium_logging::ShutdownReport> {
        let guard = self.0.lock().unwrap_or_else(|p| p.into_inner()).take();
        guard.map(|guard| guard.shutdown(std::time::Duration::from_millis(500)))
    }
}

#[cfg(test)]
mod tests;
