//! Typed failures at the QUIC boundary.
use std::{error::Error, fmt};

/// Why a QUIC endpoint, connection or lane could not be used.
#[derive(Debug)]
pub enum QuicError {
    /// The endpoint or transport configuration was rejected.
    Configuration(String),
    /// The server identity, client CA or certificate material is invalid.
    Identity(String),
    /// A certificate could not be parsed or verified.
    Certificate(String),
    /// The QUIC endpoint could not be created or reached.
    Endpoint(String),
    /// The connection failed after the endpoint accepted it.
    Connection(String),
    /// A stream operation failed.
    Stream(String),
    /// The peer closed the connection or stream.
    Closed,
    /// A bounded operation exceeded its deadline.
    Timeout,
}

impl fmt::Display for QuicError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configuration(detail) => write!(formatter, "QUIC configuration: {detail}"),
            Self::Identity(detail) => write!(formatter, "QUIC identity: {detail}"),
            Self::Certificate(detail) => write!(formatter, "QUIC certificate: {detail}"),
            Self::Endpoint(detail) => write!(formatter, "QUIC endpoint: {detail}"),
            Self::Connection(detail) => write!(formatter, "QUIC connection: {detail}"),
            Self::Stream(detail) => write!(formatter, "QUIC stream: {detail}"),
            Self::Closed => formatter.write_str("the QUIC peer closed the lane"),
            Self::Timeout => formatter.write_str("the QUIC operation timed out"),
        }
    }
}

impl Error for QuicError {}

impl From<std::io::Error> for QuicError {
    fn from(error: std::io::Error) -> Self {
        Self::Endpoint(error.to_string())
    }
}

impl From<rustls::Error> for QuicError {
    fn from(error: rustls::Error) -> Self {
        Self::Configuration(error.to_string())
    }
}
