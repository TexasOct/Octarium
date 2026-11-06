//! Wire version and ALPN identity for the framed connection.

/// Highest wire version this build speaks.
pub const PROTOCOL_VERSION: u16 = 1;

/// Lowest wire version this build still accepts.
pub const MIN_PROTOCOL_VERSION: u16 = 1;

/// TLS ALPN protocol identifier negotiated before the first frame.
pub const ALPN: &[u8] = b"octarium/1";

/// Whether `received` falls inside the accepted version window.
///
/// Version 1 accepts exactly version 1. Additive payload fields are tolerated
/// instead of bumping the version; removing or reinterpreting a field is not.
pub const fn compatible(received: u16) -> bool {
    received >= MIN_PROTOCOL_VERSION && received <= PROTOCOL_VERSION
}
