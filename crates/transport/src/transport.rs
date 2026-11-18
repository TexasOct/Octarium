//! The lane contract: one complete frame per call.
//!
//! Concrete implementations live in [`crate::lanes`] (Unix and in-memory). This
//! module defines only the trait and its error; it does not perform IO, own a
//! runtime or know a credential store.
use std::{error::Error, fmt, time::Duration};

/// Why a frame could not move.
#[derive(Debug)]
pub enum TransportError {
    /// The peer is gone or the lane is shut down.
    Closed,
    /// The lane has no room; the caller decides whether to shed or retry.
    Backpressure,
    /// The underlying IO failed.
    Io(std::io::Error),
    /// The read deadline elapsed with no frame available.
    Timeout,
}

impl fmt::Display for TransportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => formatter.write_str("transport is closed"),
            Self::Backpressure => formatter.write_str("transport is full"),
            Self::Io(error) => write!(formatter, "transport io failed: {error}"),
            Self::Timeout => formatter.write_str("transport read timed out"),
        }
    }
}

impl Error for TransportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for TransportError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// Write `frame` completely, waiting for writable progress instead of treating
/// temporary backpressure as a terminal IO error.
///
/// A frame may be partially written by a transport that reports progress. The
/// helper resumes at the returned offset, so callers never retry a whole frame
/// after bytes have already reached the peer.
pub fn send_frame(
    transport: &mut dyn Transport,
    frame: &[u8],
    wait: Duration,
) -> Result<(), TransportError> {
    let mut offset = 0;
    while offset < frame.len() {
        match transport.send_from(frame, offset) {
            Ok(0) => return Err(TransportError::Closed),
            Ok(written) => offset += written.min(frame.len() - offset),
            Err(TransportError::Backpressure) => match transport.wait_writable(wait) {
                Ok(()) | Err(TransportError::Timeout) => {}
                Err(error) => return Err(error),
            },
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

// Borrowing a lane keeps cancellation ownership with the caller during setup.
impl<T: Transport + ?Sized> Transport for &mut T {
    fn send(&mut self, frame: &[u8]) -> Result<(), TransportError> {
        (**self).send(frame)
    }
    fn send_from(&mut self, frame: &[u8], offset: usize) -> Result<usize, TransportError> {
        (**self).send_from(frame, offset)
    }
    fn wait_writable(&mut self, timeout: Duration) -> Result<(), TransportError> {
        (**self).wait_writable(timeout)
    }
    fn receive(&mut self) -> Result<Vec<u8>, TransportError> {
        (**self).receive()
    }
    fn receive_timeout(&mut self, timeout: Duration) -> Result<Vec<u8>, TransportError> {
        (**self).receive_timeout(timeout)
    }
    fn shutdown(&mut self) -> Result<(), TransportError> {
        (**self).shutdown()
    }
    fn set_write_timeout(&mut self, timeout: Option<Duration>) -> Result<(), TransportError> {
        (**self).set_write_timeout(timeout)
    }
}

/// One logical lane.
///
/// `receive` returns exactly one frame, including its header. A transport never
/// splits or merges frames, so the protocol layer alone decides framing.
pub trait Transport: Send {
    /// Send one complete frame.
    fn send(&mut self, frame: &[u8]) -> Result<(), TransportError>;

    /// Write as much of `frame[offset..]` as the native lane accepts without
    /// blocking, returning the number of bytes written.
    ///
    /// [`TransportError::Backpressure`] means no byte was accepted. Implementations
    /// that can write a frame partially must override this; the default only
    /// supports the first attempt.
    fn send_from(&mut self, frame: &[u8], offset: usize) -> Result<usize, TransportError> {
        if offset != 0 {
            return Err(TransportError::Backpressure);
        }
        self.send(frame)?;
        Ok(frame.len())
    }

    /// Wait until the lane can accept more bytes or `timeout` elapses.
    ///
    /// `Timeout` means the caller should retry. A closed lane returns
    /// [`TransportError::Closed`] rather than waiting for the full deadline.
    fn wait_writable(&mut self, timeout: Duration) -> Result<(), TransportError> {
        std::thread::sleep(timeout);
        Ok(())
    }

    /// Receive one complete frame, blocking until one arrives or the lane closes.
    fn receive(&mut self) -> Result<Vec<u8>, TransportError>;

    /// Receive one complete frame or report [`TransportError::Timeout`] when
    /// the deadline elapses first. A transport that cannot wait honestly may
    /// use the default, which blocks like [`Transport::receive`].
    fn receive_timeout(&mut self, _timeout: Duration) -> Result<Vec<u8>, TransportError> {
        self.receive()
    }

    /// Close both directions so a blocked reader and writer wake up.
    fn shutdown(&mut self) -> Result<(), TransportError> {
        Ok(())
    }

    /// Bound how long a single write may block. `None` restores blocking IO.
    fn set_write_timeout(&mut self, _timeout: Option<Duration>) -> Result<(), TransportError> {
        Ok(())
    }
}
