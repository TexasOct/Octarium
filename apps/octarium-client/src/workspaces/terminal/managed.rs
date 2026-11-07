//! Backend custody of a prepared observation adapter and its physical PTY cleanup.
use std::{
    ffi::OsString,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use octarium_api::terminal_agents::{
    TerminalAgentObservation as Observation, TerminalAgentSnapshot,
};
use octarium_service::TerminalAgentReporter;

use super::TerminalRuntime;

/// Native configuration and decoding stay adapter-owned. The backend retains the
/// adapter until physical cleanup, even if observation fails or the view disappears.
pub trait PreparedTerminalAgent: Send + 'static {
    fn executable(&self) -> &Path;
    fn arguments(&self) -> &[OsString];
    fn environment(&self) -> &[(OsString, OsString)];
    fn supported(&self) -> bool;
    fn drain(&mut self) -> Vec<Observation>;
}

pub struct ManagedTerminalAgent {
    runtime: Arc<TerminalRuntime>,
    reporter: TerminalAgentReporter,
    revision: AtomicU64,
    observer: Mutex<Option<JoinHandle<()>>>,
}
impl ManagedTerminalAgent {
    /// Runs off the foreground thread. Observer admission precedes child launch,
    /// so observer-spawn failure can never discard configuration of a live child.
    pub fn spawn(
        root: &Path,
        reporter: TerminalAgentReporter,
        prepare: impl FnOnce() -> Result<Box<dyn PreparedTerminalAgent>, String>,
        logger: Option<octarium_logging::Logger>,
        context: octarium_logging::LogContext,
    ) -> anyhow::Result<Self> {
        Self::spawn_with_observer(root, reporter, prepare, logger, context, |observe| {
            thread::Builder::new()
                .name("terminal-agent-observer".into())
                .spawn(observe)
        })
    }

    fn spawn_with_observer(
        root: &Path,
        reporter: TerminalAgentReporter,
        prepare: impl FnOnce() -> Result<Box<dyn PreparedTerminalAgent>, String>,
        logger: Option<octarium_logging::Logger>,
        context: octarium_logging::LogContext,
        spawn_observer: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>>,
    ) -> anyhow::Result<Self> {
        let result = (|| {
            let prepared = std::panic::catch_unwind(std::panic::AssertUnwindSafe(prepare))
                .map_err(|_| anyhow::anyhow!("terminal adapter preparation panicked"))?
                .map_err(anyhow::Error::msg)?;
            // All adapter getters run before child launch. A faulty adapter must
            // never unwind live configuration out of the custody handoff.
            let (executable, arguments, environment, supported) =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    (
                        prepared.executable().to_path_buf(),
                        prepared.arguments().to_vec(),
                        prepared.environment().to_vec(),
                        prepared.supported(),
                    )
                }))
                .map_err(|_| anyhow::anyhow!("terminal adapter configuration panicked"))?;
            let (send, receive) =
                mpsc::sync_channel::<(Box<dyn PreparedTerminalAgent>, Arc<TerminalRuntime>)>(1);
            let monitor = reporter.clone();
            let observer = spawn_observer(Box::new(move || {
                let Ok((mut prepared, runtime)) = receive.recv() else {
                    return;
                };
                let observations = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    loop {
                        for event in prepared.drain() {
                            if matches!(event, Observation::StartFailed) {
                                runtime.request_shutdown();
                            }
                            monitor.observe(event);
                        }
                        if runtime.cleanup_finished() {
                            break;
                        }
                        thread::sleep(Duration::from_millis(20));
                    }
                }));
                if observations.is_err() {
                    monitor.observe(Observation::StartFailed);
                    runtime.request_shutdown();
                }
                // The adapter owns sockets/configuration that the child may still
                // need. A decoder panic is not permission to release them early.
                while !runtime.cleanup_finished() {
                    thread::sleep(Duration::from_millis(5));
                }
                drop(prepared);
                monitor.observe(Observation::Exited {
                    code: runtime.exit_code(),
                });
            }))?;
            let runtime = match TerminalRuntime::spawn_program_logged(
                root,
                &executable,
                &arguments,
                &environment,
                logger,
                context,
            ) {
                Ok(runtime) => runtime,
                Err(error) => {
                    drop(send);
                    let _ = observer.join();
                    return Err(error);
                }
            };
            reporter.observe(Observation::Started);
            if !supported {
                reporter.observe(Observation::Unsupported);
            }
            if let Err(error) = send.send((prepared, runtime.clone())) {
                let (prepared, retained) = error.0;
                retained.request_shutdown();
                while !retained.cleanup_finished() {
                    thread::sleep(Duration::from_millis(5));
                }
                drop(prepared);
                let _ = observer.join();
                anyhow::bail!("terminal observation startup handoff failed");
            }
            Ok(Self {
                runtime,
                reporter: reporter.clone(),
                revision: AtomicU64::new(0),
                observer: Mutex::new(Some(observer)),
            })
        })();
        if result.is_err() {
            reporter.observe(Observation::StartFailed);
        }
        result
    }
    pub fn runtime(&self) -> Arc<TerminalRuntime> {
        self.runtime.clone()
    }
    pub fn snapshot(&self) -> Arc<TerminalAgentSnapshot> {
        self.reporter.snapshot()
    }
    pub fn take_changed(&self) -> bool {
        let revision = self.snapshot().revision;
        self.revision.swap(revision, Ordering::AcqRel) != revision
    }
    pub fn request_shutdown(&self) {
        self.reporter.observe(Observation::Stopping);
        self.runtime.request_shutdown();
    }
    pub fn cleanup_finished(&self) -> bool {
        self.runtime.cleanup_finished()
            && self
                .observer
                .try_lock()
                .is_ok_and(|worker| worker.as_ref().is_none_or(JoinHandle::is_finished))
    }
    /// A single absolute deadline covers PTY cleanup, observer cleanup and lock
    /// contention. On timeout the observer retains the adapter and PTY custody.
    pub fn shutdown_until(&self, deadline: Instant) -> Result<(), String> {
        self.request_shutdown();
        self.runtime.shutdown_until(deadline)?;
        loop {
            if let Ok(mut worker) = self.observer.try_lock()
                && worker.as_ref().is_none_or(JoinHandle::is_finished)
            {
                if let Some(worker) = worker.take() {
                    worker
                        .join()
                        .map_err(|_| "Terminal observer panicked".to_owned())?;
                }
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("Terminal observer did not stop before the close deadline".into());
            }
            thread::sleep(
                deadline
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(5)),
            );
        }
    }
}
impl Drop for ManagedTerminalAgent {
    fn drop(&mut self) {
        self.request_shutdown();
    }
}

#[cfg(test)]
mod tests;
