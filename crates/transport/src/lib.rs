//! Framed lanes between a Octarium client and a backend process.
//!
//! A transport moves one complete frame per call. Framing, version and limits
//! stay in `octarium-protocol`; a TCP or QUIC implementation only adds IO and
//! credential checks. This crate adds the handshake every lane must complete
//! before an operation frame is legal.
//!
//! Boundary rules:
//! - Transports block. Callers run them off the UI thread and publish results through their own
//!   wake mechanism.
//! - Send never blocks for capacity: a full lane reports backpressure so the caller can shed or
//!   queue work instead of stalling its thread.
//! - The handshake is bounded by the transport, not by a timer here. A caller that needs a deadline
//!   applies it to the transport.
mod local;
mod memory;
mod session;
mod transport;
mod unix;

pub use local::{LocalPaths, read_token, token_path};
pub use memory::{MemoryTransport, duplex};
pub use session::{HandshakeError, Session, accept, accept_with, connect, connect_with};
pub use transport::{Transport, TransportError};
pub use unix::{UnixAcceptor, UnixTransport, connect as connect_unix};
