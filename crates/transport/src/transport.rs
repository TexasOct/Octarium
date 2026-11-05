//! A lane that moves one complete frame per call.
use std::{error::Error, fmt};

/// Why a frame could not move.
#[derive(Debug)]
pub enum TransportError {
    /// The peer is gone or the lane is shut down.
    Closed,
    /// The lane has no room; the caller decides whether to shed or retry.
    Backpressure,
    /// The underlying IO failed.
    Io(std::io::Error),
}

impl fmt::Display for TransportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => formatter.write_str("transport is closed"),
            Self::Backpressure => formatter.write_str("transport is full"),
            Self::Io(error) => write!(formatter, "transport io failed: {error}"),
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

/// One logical lane.
///
/// `receive` returns exactly one frame, including its header. A transport never
/// splits or merges frames, so the protocol layer alone decides framing.
pub trait Transport: Send {
    /// Send one complete frame.
    fn send(&mut self, frame: &[u8]) -> Result<(), TransportError>;

    /// Receive one complete frame, blocking until one arrives or the lane closes.
    fn receive(&mut self) -> Result<Vec<u8>, TransportError>;
}
