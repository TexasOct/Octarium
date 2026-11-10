//! Wire-schema range carried by the handshake.
//!
//! The protocol version covers framing and frame kinds. This range covers the
//! payload schema owned by `octarium-wire`. Both fields are part of the current
//! handshake; there is no legacy peer to infer a range for.
use serde::{Deserialize, Serialize};

/// Inclusive payload-schema range one peer can speak.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WireSchemaRange {
    /// Lowest schema this peer can decode.
    pub min: u32,
    /// Highest schema this peer can decode.
    pub max: u32,
}

impl WireSchemaRange {
    /// Wrap an inclusive range.
    pub const fn new(min: u32, max: u32) -> Self {
        Self { min, max }
    }

    /// Whether `schema` is inside this range.
    pub const fn contains(self, schema: u32) -> bool {
        schema >= self.min && schema <= self.max
    }

    /// Reject zero or inverted ranges before they reach a peer.
    pub fn validate(self) -> Result<(), &'static str> {
        if self.min == 0 {
            return Err("wire schema minimum must be positive");
        }
        if self.min > self.max {
            return Err("wire schema minimum is above its maximum");
        }
        Ok(())
    }

    /// The overlapping range, if the peers can speak one common schema.
    pub fn intersect(self, other: Self) -> Option<Self> {
        let min = self.min.max(other.min);
        let max = self.max.min(other.max);
        (min <= max).then_some(Self { min, max })
    }

    /// The highest schema both peers can decode.
    pub fn negotiated(self, other: Self) -> Option<u32> {
        self.intersect(other).map(|range| range.max)
    }
}

/// Structured detail for a handshake that could not agree on a payload schema.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct WireSchemaRefusal {
    /// Lowest schema the refusing peer accepts.
    pub supported_min: u32,
    /// Highest schema the refusing peer accepts.
    pub supported_max: u32,
    /// Lowest schema the peer offered.
    pub received_min: u32,
    /// Highest schema the peer offered.
    pub received_max: u32,
}

impl WireSchemaRefusal {
    /// Describe a server range and the client range it refused.
    pub const fn new(supported: WireSchemaRange, received: WireSchemaRange) -> Self {
        Self {
            supported_min: supported.min,
            supported_max: supported.max,
            received_min: received.min,
            received_max: received.max,
        }
    }
}

/// Highest schema both peers can decode, if any.
pub fn negotiate_wire_schema(client: WireSchemaRange, server: WireSchemaRange) -> Option<u32> {
    client.negotiated(server)
}

#[cfg(test)]
mod tests;
