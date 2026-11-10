//! Wire version and ALPN identity for the framed connection.

/// Highest wire version this build speaks.
///
/// Version 3 adds the payload-schema range to `Hello`/`Ready`. Version 2 added
/// `FrameKind::Chunk`. The current build accepts only version 3; there is no
/// legacy peer support.
pub const PROTOCOL_VERSION: u16 = 3;

/// Lowest wire version this build still accepts.
pub const MIN_PROTOCOL_VERSION: u16 = 3;

/// TLS ALPN protocol identifier negotiated before the first frame.
pub const ALPN: &[u8] = b"octarium/3";

/// Whether `received` falls inside the accepted version window.
///
/// This build accepts exactly version 3. Adding a frame kind or reinterpreting
/// a handshake field requires a version bump; an additive payload field does
/// not.
pub const fn compatible(received: u16) -> bool {
    received >= MIN_PROTOCOL_VERSION && received <= PROTOCOL_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previous_and_future_versions_are_refused() {
        assert!(!compatible(1));
        assert!(!compatible(2));
        assert!(compatible(PROTOCOL_VERSION));
        assert!(!compatible(PROTOCOL_VERSION + 1));
    }

    #[test]
    fn alpn_identifies_the_same_wire_version() {
        assert_eq!(ALPN, b"octarium/3");
    }
}
