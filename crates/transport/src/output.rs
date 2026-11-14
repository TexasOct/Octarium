//! An explicitly injected output endpoint, independent of the business writer.
use std::{
    path::PathBuf,
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

use octarium_protocol::{OutputGrant, OutputMessage};

use crate::{Transport, TransportError, connect_unix};

/// Coalescing readiness with registration-before-check semantics. Notifications
/// remain pending until a waiter consumes them, including before `wait` starts.
#[derive(Default)]
pub struct OutputSignal {
    pending: Mutex<bool>,
    changed: Condvar,
}
impl OutputSignal {
    pub fn notify(&self) {
        *self.pending.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.changed.notify_all();
    }
    pub fn wait(&self, deadline: Option<Instant>) {
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        while !*pending {
            pending = match deadline {
                Some(deadline) => {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        return;
                    }
                    let (guard, timeout) = self
                        .changed
                        .wait_timeout(pending, remaining)
                        .unwrap_or_else(|e| e.into_inner());
                    if timeout.timed_out() {
                        return;
                    }
                    guard
                }
                None => self
                    .changed
                    .wait(pending)
                    .unwrap_or_else(|e| e.into_inner()),
            };
        }
        *pending = false;
    }
}

/// Separate reader, writer and cancellation handles. Adapters must implement
/// bounded writes and cancellation that interrupts a pending read or write.
pub struct OutputLane {
    pub reader: Box<dyn Transport>,
    pub writer: Box<dyn Transport>,
    pub cancel: Box<dyn Transport>,
}

/// Captures the endpoint and its authenticated local credential at connect
/// time; UI and PTY code never infer a socket from a business transport.
pub trait OutputConnector: Send + Sync {
    fn connect(&self, grant: OutputGrant) -> Result<OutputLane, TransportError>;
}

pub struct UnixOutputConnector {
    path: PathBuf,
    credential: Arc<str>,
}

impl UnixOutputConnector {
    pub fn new(path: PathBuf, credential: String) -> Self {
        Self {
            path,
            credential: credential.into(),
        }
    }
}

impl OutputConnector for UnixOutputConnector {
    fn connect(&self, grant: OutputGrant) -> Result<OutputLane, TransportError> {
        let mut lane = connect_unix(&self.path)?;
        lane.set_write_timeout(Some(Duration::from_secs(2)))?;
        let frame = OutputMessage::Bind {
            grant,
            credential: self.credential.as_bytes().to_vec(),
        }
        .encode()
        .map_err(|_| TransportError::Closed)?;
        lane.send(&frame)?;
        let writer = lane.try_clone().ok_or(TransportError::Closed)?;
        let cancel = lane.try_clone().ok_or(TransportError::Closed)?;
        Ok(OutputLane {
            reader: Box::new(lane),
            writer,
            cancel,
        })
    }
}
