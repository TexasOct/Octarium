//! Bounded in-process frames with native cancellation for tests and loopback.
use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};

use crate::{DuplexTransport, FrameLane, Transport, TransportError};

#[derive(Debug, Default)]
struct QueueState {
    frames: VecDeque<Vec<u8>>,
    closed: bool,
}

#[derive(Debug)]
struct Queue {
    state: Mutex<QueueState>,
    ready: Condvar,
    bound: usize,
}

impl Queue {
    fn new(bound: usize) -> Self {
        Self {
            state: Mutex::default(),
            ready: Condvar::new(),
            bound,
        }
    }

    fn close(&self, discard: bool) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.closed = true;
        if discard {
            state.frames.clear();
        }
        self.ready.notify_all();
    }

    fn receive(&self, timeout: Option<Duration>) -> Result<Vec<u8>, TransportError> {
        let state = self.state.lock().map_err(|_| TransportError::Closed)?;
        let ready = |state: &mut QueueState| state.frames.is_empty() && !state.closed;
        let mut state = match timeout {
            Some(timeout) => {
                self.ready
                    .wait_timeout_while(state, timeout, ready)
                    .map_err(|_| TransportError::Closed)?
                    .0
            }
            None => self
                .ready
                .wait_while(state, ready)
                .map_err(|_| TransportError::Closed)?,
        };
        if let Some(frame) = state.frames.pop_front() {
            Ok(frame)
        } else if state.closed {
            Err(TransportError::Closed)
        } else {
            Err(TransportError::Timeout)
        }
    }
}

#[derive(Debug)]
struct Endpoint {
    outbox: Arc<Queue>,
    inbox: Arc<Queue>,
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        // Normal EOF drains frames already sent, as the channel-based adapter
        // did. Explicit shutdown below instead revokes buffered observation.
        self.outbox.close(false);
        self.inbox.close(false);
    }
}

/// Two connected ends with `bound` frames of capacity in each direction.
///
/// # Panics
/// Panics when `bound` is zero: a lane without capacity cannot make progress.
pub fn duplex(bound: usize) -> (MemoryTransport, MemoryTransport) {
    assert!(bound > 0, "a duplex lane needs capacity");
    let left = Arc::new(Queue::new(bound));
    let right = Arc::new(Queue::new(bound));
    (
        MemoryTransport {
            endpoint: Arc::new(Endpoint {
                outbox: left.clone(),
                inbox: right.clone(),
            }),
        },
        MemoryTransport {
            endpoint: Arc::new(Endpoint {
                outbox: right,
                inbox: left,
            }),
        },
    )
}

/// One end of an in-process duplex. Clones share one endpoint lifetime.
#[derive(Debug, Clone)]
pub struct MemoryTransport {
    endpoint: Arc<Endpoint>,
}

impl Transport for MemoryTransport {
    fn send(&mut self, frame: &[u8]) -> Result<(), TransportError> {
        let mut state = self
            .endpoint
            .outbox
            .state
            .lock()
            .map_err(|_| TransportError::Closed)?;
        if state.closed {
            return Err(TransportError::Closed);
        }
        if state.frames.len() == self.endpoint.outbox.bound {
            return Err(TransportError::Backpressure);
        }
        state.frames.push_back(frame.to_vec());
        self.endpoint.outbox.ready.notify_one();
        Ok(())
    }

    fn receive(&mut self) -> Result<Vec<u8>, TransportError> {
        self.endpoint.inbox.receive(None)
    }

    fn receive_timeout(&mut self, timeout: Duration) -> Result<Vec<u8>, TransportError> {
        self.endpoint.inbox.receive(Some(timeout))
    }

    fn shutdown(&mut self) -> Result<(), TransportError> {
        self.endpoint.inbox.close(true);
        self.endpoint.outbox.close(true);
        Ok(())
    }
}

impl DuplexTransport for MemoryTransport {
    fn into_lane(self, _write_timeout: Duration) -> Result<FrameLane, TransportError> {
        // Sends are already nonblocking and bounded by queue capacity.
        Ok(FrameLane {
            writer: Box::new(self.clone()),
            cancel: Box::new(self.clone()),
            reader: Box::new(self),
        })
    }
}

#[cfg(test)]
mod tests;
