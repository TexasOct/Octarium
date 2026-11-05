//! In-process duplex lane used by the loopback proof and by tests.
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};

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
            inbox: client_in,
        },
        MemoryTransport {
            outbox: server_out,
            inbox: server_in,
        },
    )
}

/// One end of an in-process duplex.
#[derive(Debug)]
pub struct MemoryTransport {
    outbox: SyncSender<Vec<u8>>,
    inbox: Receiver<Vec<u8>>,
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
        self.inbox.recv().map_err(|_| TransportError::Closed)
    }
}

#[cfg(test)]
mod tests;
