//! An explicitly injected output endpoint, independent of the business writer.
use std::{
    path::PathBuf,
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

use octarium_protocol::{OutputGrant, OutputMessage};

use crate::{DuplexTransport, Transport, TransportError, connect_tcp, connect_unix};

#[cfg(test)]
mod tests;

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

/// PTY endpoint name for the shared framed-lane ownership contract.
/// Authentication and PTY flow control belong to the connector and its driver,
/// not to a second I/O representation.
pub use crate::FrameLane as OutputLane;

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
        let frame = OutputMessage::Bind {
            grant,
            credential: self.credential.as_bytes().to_vec(),
        }
        .encode()
        .map_err(|_| TransportError::Closed)?;
        let lane = connect_unix(&self.path)?.into_lane(Duration::from_secs(2))?;
        send_bind(lane, &frame)
    }
}

/// Remote TCP PTY output connector (no-op auth stub until remote pairing lands).
pub struct TcpOutputConnector {
    host: String,
    port: u16,
}

impl TcpOutputConnector {
    pub fn new(host: String, port: u16) -> Self {
        Self { host, port }
    }
}

impl OutputConnector for TcpOutputConnector {
    fn connect(&self, grant: OutputGrant) -> Result<OutputLane, TransportError> {
        let frame = OutputMessage::Bind {
            grant,
            credential: Vec::new(),
        }
        .encode()
        .map_err(|_| TransportError::Closed)?;
        let lane = connect_tcp(&self.host, self.port)?.into_lane(Duration::from_secs(2))?;
        send_bind(lane, &frame)
    }
}

fn send_bind(mut lane: OutputLane, frame: &[u8]) -> Result<OutputLane, TransportError> {
    if let Err(error) = lane.send(frame) {
        // A prefix may already have reached the peer. Cancel the original lane;
        // never retry a one-redemption grant or wait for its writer to close.
        let _ = lane.shutdown();
        return Err(error);
    }
    Ok(lane)
}
