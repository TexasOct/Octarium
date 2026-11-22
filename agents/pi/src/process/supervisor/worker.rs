use std::{
    io,
    process::{Child, ExitStatus},
    sync::mpsc::{Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

use super::{GRACEFUL_STOP_TIMEOUT, MAX_KILL_AFTER, WORKER_POLL_INTERVAL};

/// Control messages from the supervisor to one runtime's process worker.
#[derive(Debug)]
pub(super) enum ProcessControl {
    /// Command input is closing; kill the child if it outlives this grace period.
    Stop { kill_after: Duration },
    /// Kill the child immediately.
    Kill,
}

/// How the worker observed a confirmed, reaped process exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExitReport {
    Exited { code: Option<i32> },
    Killed { code: Option<i32> },
}

impl ExitReport {
    pub(super) fn code(self) -> Option<i32> {
        match self {
            Self::Exited { code } | Self::Killed { code } => code,
        }
    }
}

pub(super) trait ProcessObservation {
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>>;
    fn kill(&mut self) -> io::Result<()>;
}

impl ProcessObservation for Child {
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        Child::try_wait(self)
    }

    fn kill(&mut self) -> io::Result<()> {
        Child::kill(self)
    }
}

/// Own the child process: detect exit, honor a graceful stop, and force a kill
/// once the graceful window lapses.
pub(super) fn run_process_worker(
    child: &mut impl ProcessObservation,
    control_rx: &Receiver<ProcessControl>,
) -> ExitReport {
    let mut graceful_deadline: Option<Instant> = None;
    let mut control_disconnected = false;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return ExitReport::Exited {
                    code: status.code(),
                };
            }
            Ok(None) => {}
            Err(_) => {
                // Observation failed, not exit. Keep the child owned and retry
                // termination; never report an unconfirmed successful exit.
                return kill_now(child);
            }
        }

        if graceful_deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return kill_now(child);
        }

        let wait = if control_disconnected {
            WORKER_POLL_INTERVAL
        } else {
            graceful_deadline
                .map(|deadline| {
                    deadline
                        .saturating_duration_since(Instant::now())
                        .min(WORKER_POLL_INTERVAL)
                })
                .unwrap_or(WORKER_POLL_INTERVAL)
        };

        match control_rx.recv_timeout(wait) {
            Ok(ProcessControl::Stop { kill_after }) => {
                graceful_deadline = Some(Instant::now() + kill_after.min(MAX_KILL_AFTER));
            }
            Ok(ProcessControl::Kill) => return kill_now(child),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                // The supervisor is gone and never asked for a stop, but a
                // dropped runtime still must not leak a child process.
                control_disconnected = true;
                graceful_deadline.get_or_insert_with(|| Instant::now() + GRACEFUL_STOP_TIMEOUT);
            }
        }
    }
}

fn kill_now(child: &mut impl ProcessObservation) -> ExitReport {
    loop {
        // A failed kill can mean the child just exited, or an OS error. Only
        // try_wait confirms exit; do not block indefinitely in child.wait().
        let _ = child.kill();
        match child.try_wait() {
            Ok(Some(status)) => {
                return ExitReport::Killed {
                    code: status.code(),
                };
            }
            Ok(None) | Err(_) => thread::sleep(WORKER_POLL_INTERVAL),
        }
    }
}
