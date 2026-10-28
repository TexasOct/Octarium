//! Logging-only retirement after business close. A stalled callback cannot retain the window.
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

/// Evidence from the final logging phase, never an outcome of business cleanup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoggingShutdownStatus {
    Completed,
    Incomplete,
    TimedOut,
    WorkerUnavailable,
    WorkerFailed,
}

pub(crate) type ShutdownCallback = Box<dyn FnOnce() -> LoggingShutdownStatus + Send>;
pub(crate) const SHUTDOWN_BUDGET: Duration = Duration::from_millis(500);

pub(crate) struct LoggingShutdown {
    receiver: Receiver<LoggingShutdownStatus>,
    deadline: Instant,
    status: Option<LoggingShutdownStatus>,
}

impl LoggingShutdown {
    pub(crate) fn start(callback: ShutdownCallback) -> Self {
        Self::start_with(callback, |job| {
            std::thread::Builder::new()
                .name("logging-final-shutdown".into())
                .spawn(job)
                .map(|_| ())
        })
    }

    fn start_with(
        callback: ShutdownCallback,
        spawn: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<()>,
    ) -> Self {
        let (sender, receiver) = mpsc::sync_channel(1);
        let deadline = Instant::now() + SHUTDOWN_BUDGET;
        let result = spawn(Box::new(move || {
            let status = callback();
            let _ = sender.send(status);
        }));
        Self {
            receiver,
            deadline,
            status: result
                .err()
                .map(|_| LoggingShutdownStatus::WorkerUnavailable),
        }
    }

    pub(crate) fn poll(&mut self) -> Option<LoggingShutdownStatus> {
        self.poll_at(Instant::now())
    }

    fn poll_at(&mut self, now: Instant) -> Option<LoggingShutdownStatus> {
        if self.status.is_none() {
            // A late callback result is not evidence of timely logging retirement.
            self.status = if now >= self.deadline {
                Some(LoggingShutdownStatus::TimedOut)
            } else {
                match self.receiver.try_recv() {
                    Ok(status) => Some(status),
                    Err(TryRecvError::Disconnected) => Some(LoggingShutdownStatus::WorkerFailed),
                    Err(TryRecvError::Empty) => None,
                }
            };
        }
        self.status
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use super::*;

    #[test]
    fn spawn_failure_and_callback_disconnect_are_not_success() {
        let mut unavailable =
            LoggingShutdown::start_with(Box::new(|| panic!("unspawned callback")), |_| {
                Err(std::io::ErrorKind::Other.into())
            });
        assert_eq!(
            unavailable.poll(),
            Some(LoggingShutdownStatus::WorkerUnavailable)
        );
        let mut disconnected =
            LoggingShutdown::start_with(Box::new(|| panic!("discarded callback")), |job| {
                drop(job);
                Ok(())
            });
        assert_eq!(
            disconnected.poll(),
            Some(LoggingShutdownStatus::WorkerFailed)
        );
    }

    #[test]
    fn deadline_is_independent_of_callback_and_late_result_stays_timed_out() {
        let (release, held) = mpsc::channel();
        let (finished, done) = mpsc::channel();
        let calls = Arc::new(AtomicUsize::new(0));
        let invoked = calls.clone();
        let mut shutdown = LoggingShutdown::start(Box::new(move || {
            invoked.fetch_add(1, Ordering::SeqCst);
            held.recv_timeout(Duration::from_secs(2)).unwrap();
            finished.send(()).unwrap();
            LoggingShutdownStatus::Completed
        }));
        assert_eq!(shutdown.poll(), None);
        assert_eq!(
            shutdown.poll_at(shutdown.deadline),
            Some(LoggingShutdownStatus::TimedOut)
        );
        release.send(()).unwrap();
        done.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(shutdown.poll(), Some(LoggingShutdownStatus::TimedOut));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}
