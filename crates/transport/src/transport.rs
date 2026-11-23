//! The lane contract: one complete frame per call.
//!
//! Concrete implementations live in [`crate::lanes`] (Unix and in-memory). This
//! module defines only the trait and its error; it does not perform IO, own a
//! runtime or know a credential store.
use std::{
    error::Error,
    fmt,
    time::{Duration, Instant},
};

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
    /// The frame deadline elapsed. The peer may already have the prefix.
    WriteTimeout { written: usize, total: usize },
}

impl fmt::Display for TransportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => formatter.write_str("transport is closed"),
            Self::Backpressure => formatter.write_str("transport is full"),
            Self::Io(error) => write!(formatter, "transport io failed: {error}"),
            Self::Timeout => formatter.write_str("transport read timed out"),
            Self::WriteTimeout { written, total } => {
                write!(
                    formatter,
                    "transport write timed out after {written}/{total} frame bytes"
                )
            }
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

/// Time allowed for a single frame on an established business or output lane.
pub const FRAME_WRITE_TIMEOUT: Duration = Duration::from_secs(10);

/// Write one complete frame using one deadline across all partial writes.
///
/// Callers must close the lane on failure because the peer may have read a
/// partial frame. The deadline requires a nonblocking `send_from` adapter.
pub fn send_frame(
    transport: &mut dyn Transport,
    frame: &[u8],
    timeout: Duration,
) -> Result<(), TransportError> {
    send(transport, frame, timeout, None)
}

/// Write a complete frame, checking `cancelled` during backpressure waits.
///
/// A cancelled write returns [`TransportError::Closed`]. The caller must shut
/// down the lane because it may already contain a frame prefix. Use native
/// shutdown when a caller owns an independent cancellation handle.
pub fn send_frame_interruptible(
    transport: &mut dyn Transport,
    frame: &[u8],
    timeout: Duration,
    cancelled: impl Fn() -> bool,
) -> Result<(), TransportError> {
    send(transport, frame, timeout, Some(&cancelled))
}

fn send(
    transport: &mut dyn Transport,
    frame: &[u8],
    timeout: Duration,
    cancelled: Option<&dyn Fn() -> bool>,
) -> Result<(), TransportError> {
    const CANCEL_POLL: Duration = Duration::from_millis(25);
    let started = Instant::now();
    let mut offset = 0;
    while offset < frame.len() {
        let remaining = timeout.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return Err(TransportError::WriteTimeout {
                written: offset,
                total: frame.len(),
            });
        }
        match transport.send_from(frame, offset) {
            Ok(0) => return Err(TransportError::Closed),
            Ok(written) => offset += written.min(frame.len() - offset),
            Err(TransportError::Backpressure) => {
                let wait = if let Some(cancelled) = cancelled {
                    if cancelled() {
                        return Err(TransportError::Closed);
                    }
                    remaining.min(CANCEL_POLL)
                } else {
                    remaining
                };
                match transport.wait_writable(wait) {
                    Ok(()) | Err(TransportError::Timeout) => {}
                    Err(error) => return Err(error),
                }
                if cancelled.is_some_and(|cancelled| cancelled()) {
                    return Err(TransportError::Closed);
                }
            }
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
    #[cfg(unix)]
    fn raw_fd(&self) -> Option<std::os::fd::RawFd> {
        (**self).raw_fd()
    }
    fn try_receive(&mut self) -> Result<Option<Vec<u8>>, TransportError> {
        (**self).try_receive()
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
    /// that require a nonblocking deadline must override this if `send` can
    /// block. The default delegates the first attempt to `send`.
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
        std::thread::sleep(timeout.min(Duration::from_millis(5)));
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

    /// Underlying nonblocking descriptor for evented readers, when this
    /// transport owns a split OS socket.
    #[cfg(unix)]
    fn raw_fd(&self) -> Option<std::os::fd::RawFd> {
        None
    }

    /// Receive one complete frame without blocking when `O_NONBLOCK` is active.
    /// Returns `Ok(None)` when no complete frame is ready yet.
    fn try_receive(&mut self) -> Result<Option<Vec<u8>>, TransportError> {
        match self.receive_timeout(Duration::ZERO) {
            Ok(frame) => Ok(Some(frame)),
            Err(TransportError::Timeout | TransportError::Backpressure) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Bound how long a single write may block. `None` restores blocking IO.
    fn set_write_timeout(&mut self, _timeout: Option<Duration>) -> Result<(), TransportError> {
        Ok(())
    }
}
