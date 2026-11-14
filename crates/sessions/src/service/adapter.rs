//! Backend scheduling compatibility name for the neutral live-session host.
use std::{sync::Arc, thread};

pub use octarium_agent_protocol::AgentRuntimeHost as RuntimeAdapter;
#[cfg(any(test, feature = "test-support"))]
use octarium_sync::PoisonExt;

/// A unit of background work. Production runs it on its own OS thread; tests
/// inject a queue so the worker path is deterministic.
pub type WorkerJob = Box<dyn FnOnce() + Send + 'static>;

/// Off-thread job runner for runtime polling and bounded shutdown.
#[derive(Clone)]
pub struct WorkerSpawner(Arc<dyn Fn(WorkerJob) + Send + Sync>);

impl WorkerSpawner {
    /// Selects an executor for owned jobs, such as a thread pool or bounded queue.
    pub fn new(spawn: impl Fn(WorkerJob) + Send + Sync + 'static) -> Self {
        Self(Arc::new(spawn))
    }
    pub fn threaded() -> Self {
        Self(Arc::new(|job| {
            let _ = thread::spawn(job);
        }))
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[cfg(any(test, feature = "test-support"))]
    pub fn queued(queue: Arc<std::sync::Mutex<std::collections::VecDeque<WorkerJob>>>) -> Self {
        Self(Arc::new(move |job| {
            queue.lock_or_recover().push_back(job);
        }))
    }

    pub fn spawn(&self, job: WorkerJob) {
        (self.0)(job);
    }
}
