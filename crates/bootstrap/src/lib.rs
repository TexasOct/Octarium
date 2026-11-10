//! Daemon bootstrap profiles shared by the client and its daemons.
//!
//! The crate keeps both endpoint families in one place:
//! - [`local`] owns the private Unix endpoint profile: runtime directory, socket and owner-only
//!   token.
//! - [`remote`] owns the client-side remote profile data: host/port and the pinned server SPKI.
//!   TLS/QUIC identity, enrollment and transport remain in `octarium-quic`; process lifecycle
//!   remains in `octarium-daemon-manager`.
//!
//! This is the common seam where a future remote bootstrap resolves its endpoint
//! and trust inputs before the QUIC link is opened. It performs no business
//! operations and does not start a daemon by itself.
pub mod local;
pub mod remote;

pub use local::{LocalPaths, read_token, token_path};
pub use remote::{RemoteEndpoint, RemoteProfile, RemoteProfileError, ServerPin};
