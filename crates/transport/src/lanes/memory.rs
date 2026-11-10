//! In-process duplex lane used by the loopback proof and by tests.
use std::{
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError},
    },
    time::Duration,
};

use crate::{Transport, TransportError};

/// Two connected ends with `bound` frames of capacity in each direction.
///
/// # Panics
/// Panics when `bound` is zero: a lane without capacity cannot make progress.
pub fn duplex(bound: usize) -> (MemoryTransport, MemoryTransport) {
    assert!(bound > 0, "a duplex lane needs capacity");
    let (client_out, server_in) = mpsc::sync_channel(bound);
    let (server_out, client_in) = mpsc::sync_channel(bound);
    (
        MemoryTransport {
            outbox: client_out,
            inbox: Arc::new(Mutex::new(client_in)),
        },
        MemoryTransport {
            outbox: server_out,
            inbox: Arc::new(Mutex::new(server_in)),
        },
    )
}

/// One end of an in-process duplex.
#[derive(Debug, Clone)]
pub struct MemoryTransport {
    outbox: SyncSender<Vec<u8>>,
    inbox: Arc<Mutex<Receiver<Vec<u8>>>>,
}

impl Transport for MemoryTransport {
    fn send(&mut self, frame: &[u8]) -> Result<(), TransportError> {
        self.outbox
            .try_send(frame.to_vec())
            .map_err(|error| match error {
                TrySendError::Full(_) => TransportError::Backpressure,
                TrySendError::Disconnected(_) => TransportError::Closed,
            })
    }

    fn receive(&mut self) -> Result<Vec<u8>, TransportError> {
        self.inbox
            .lock()
            .map_err(|_| TransportError::Closed)?
            .recv()
            .map_err(|_| TransportError::Closed)
    }

    fn receive_timeout(&mut self, timeout: Duration) -> Result<Vec<u8>, TransportError> {
        self.inbox
            .lock()
            .map_err(|_| TransportError::Closed)?
            .recv_timeout(timeout)
            .map_err(|error| match error {
                RecvTimeoutError::Timeout => TransportError::Timeout,
                RecvTimeoutError::Disconnected => TransportError::Closed,
            })
    }

    fn try_clone(&self) -> Option<Box<dyn Transport>> {
        Some(Box::new(self.clone()))
    }
}

#[cfg(test)]
mod tests;
