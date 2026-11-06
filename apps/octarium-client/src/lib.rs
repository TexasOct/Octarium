//! Client side of a remote Octarium backend.
//!
//! This crate owns the connection: it performs the opening handshake and moves
//! frames under the negotiated bounds. The typed `Backend` implementation that
//! turns those frames into `octarium-api` requests, events and snapshots is built
//! on top of [`Connection`]; it is not part of the envelope work here.
//!
//! Boundary rules:
//! - The caller owns the thread it receives on. `Connection` never spawns, so a future adapter
//!   decides where the blocking read runs.
//! - Frames are encoded and decoded with the *negotiated* limits, never with a local default, so a
//!   peer cannot widen its own bound after the handshake.
//! - Protocol values stay wire values: `octarium-api` types are mapped before they reach this crate
//!   and after they leave it.
mod connection;

pub use connection::{Connection, ConnectionError};
