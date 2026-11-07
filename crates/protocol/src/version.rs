//! Wire version and ALPN identity for the framed connection.

/// Highest wire version this build speaks.
///
/// Version 2 adds `FrameKind::Chunk`, which is not understood by version 1
/// peers. Bump both bounds so a mixed-version pair is refused during the
/// handshake instead of losing the lane on the first large payload.
pub const PROTOCOL_VERSION: u16 = 2;

/// Lowest wire version this build still accepts.
pub const MIN_PROTOCOL_VERSION: u16 = 2;

/// TLS ALPN protocol identifier negotiated before the first frame.
pub const ALPN: &[u8] = b"octarium/2";

/// Whether `received` falls inside the accepted version window.
///
/// This build accepts exactly version 2. Adding a frame kind or reinterpreting
/// a field requires a version bump; adding an optional payload field alone does
/// not.
pub const fn compatible(received: u16) -> bool {
    received >= MIN_PROTOCOL_VERSION && received <= PROTOCOL_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_one_is_refused_after_the_chunk_frame_bump() {
        assert!(!compatible(1));
        assert!(compatible(PROTOCOL_VERSION));
        assert!(!compatible(PROTOCOL_VERSION + 1));
    }

    #[test]
    fn alpn_identifies_the_same_wire_version() {
        assert_eq!(ALPN, b"octarium/2");
    }
}
