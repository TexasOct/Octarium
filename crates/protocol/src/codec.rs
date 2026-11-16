//! Bounded frame encoding and decoding.
//!
//! `encode`/`decode` carry a serde payload; `encode_payload`/`decode_payload`
//! wrap or unwrap already-encoded bytes. Both directions reject a payload above
//! the limit negotiated in the handshake, so no caller has to remember it.
use std::fmt;

use serde::{Serialize, de::DeserializeOwned};

use crate::{
    frame::{FrameHeader, FrameKind, HEADER_BYTES},
    limits::Limits,
};

/// A frame that cannot be produced or interpreted under this build and its
/// negotiated limits.
#[derive(Debug)]
pub enum CodecError {
    /// Fewer bytes than a fixed header.
    ShortHeader { received: usize },
    /// The peer speaks a version outside the accepted window.
    UnsupportedVersion {
        supported_min: u16,
        supported_max: u16,
        received: u16,
    },
    /// The frame kind is not part of this version.
    UnknownKind(u8),
    /// Reserved flags were set; this version defines none.
    ReservedFlags(u8),
    /// A handshake or keepalive frame arrived on a stream lane.
    MisplacedControlFrame { kind: FrameKind },
    /// The payload exceeds the limit for its channel.
    FrameTooLarge { length: u32, limit: u32 },
    /// The payload is longer than a frame can describe.
    PayloadTooLong { length: usize },
    /// Fewer payload bytes than the header declares.
    TruncatedPayload { declared: u32, available: usize },
    /// Bytes follow the declared payload; this version has no trailing data.
    TrailingBytes { declared: u32, available: usize },
    /// A binary Chunk envelope failed bounded structural validation.
    InvalidChunk,
    /// The payload could not be serialized.
    Encode(serde_json::Error),
    /// The payload is not valid JSON for the expected type.
    Decode(serde_json::Error),
}

impl fmt::Display for CodecError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ShortHeader { received } => write!(
                formatter,
                "frame header needs {HEADER_BYTES} bytes, received {received}"
            ),
            Self::UnsupportedVersion {
                supported_min,
                supported_max,
                received,
            } => write!(
                formatter,
                "protocol version {received} is outside {supported_min}..={supported_max}"
            ),
            Self::UnknownKind(code) => write!(formatter, "unknown frame kind {code}"),
            Self::ReservedFlags(flags) => {
                write!(
                    formatter,
                    "reserved frame flags must be zero, got {flags:#04x}"
                )
            }
            Self::MisplacedControlFrame { kind } => write!(
                formatter,
                "control frame {kind:?} must use the control channel"
            ),
            Self::FrameTooLarge { length, limit } => {
                write!(formatter, "frame payload {length} exceeds limit {limit}")
            }
            Self::PayloadTooLong { length } => {
                write!(formatter, "payload of {length} bytes does not fit a frame")
            }
            Self::TruncatedPayload {
                declared,
                available,
            } => write!(
                formatter,
                "frame declares {declared} payload bytes, only {available} follow"
            ),
            Self::TrailingBytes {
                declared,
                available,
            } => write!(
                formatter,
                "frame declares {declared} payload bytes, {available} follow"
            ),
            Self::InvalidChunk => formatter.write_str("invalid binary chunk envelope"),
            Self::Encode(error) => write!(formatter, "cannot encode frame payload: {error}"),
            Self::Decode(error) => write!(formatter, "cannot decode frame payload: {error}"),
        }
    }
}

impl std::error::Error for CodecError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Encode(error) | Self::Decode(error) => Some(error),
            _ => None,
        }
    }
}

/// Serialize `value` and wrap it in one complete frame.
pub fn encode<T: Serialize>(
    kind: FrameKind,
    channel: crate::ChannelId,
    value: &T,
    limits: &Limits,
) -> Result<Vec<u8>, CodecError> {
    // Serialize behind the header instead of retaining a JSON buffer while
    // copying it into a second allocation for the complete frame.
    let mut frame = Vec::with_capacity(HEADER_BYTES + 128);
    frame.resize(HEADER_BYTES, 0);
    serde_json::to_writer(&mut frame, value).map_err(CodecError::Encode)?;
    let payload_length = frame.len() - HEADER_BYTES;
    let length = u32::try_from(payload_length).map_err(|_| CodecError::PayloadTooLong {
        length: payload_length,
    })?;
    let header = FrameHeader::new(kind, channel, length);
    header.check_length(limits)?;
    frame[..HEADER_BYTES].copy_from_slice(&header.encode());
    // Writer queues budget frame lengths. Do not retain geometric growth's
    // spare capacity outside that budget while a slow peer holds the frame.
    Ok(frame.into_boxed_slice().into_vec())
}

/// Serialize a payload without framing it.
pub fn serialize<T: Serialize>(value: &T) -> Result<Vec<u8>, CodecError> {
    serde_json::to_vec(value).map_err(CodecError::Encode)
}

/// Deserialize a payload already split from its frame.
pub fn deserialize<T: DeserializeOwned>(payload: &[u8]) -> Result<T, CodecError> {
    serde_json::from_slice(payload).map_err(CodecError::Decode)
}

/// Wrap an already-serialized payload in one complete frame.
pub fn encode_payload(
    kind: FrameKind,
    channel: crate::ChannelId,
    payload: &[u8],
    limits: &Limits,
) -> Result<Vec<u8>, CodecError> {
    let length = u32::try_from(payload.len()).map_err(|_| CodecError::PayloadTooLong {
        length: payload.len(),
    })?;
    let header = FrameHeader::new(kind, channel, length);
    header.check_length(limits)?;
    let mut frame = Vec::with_capacity(HEADER_BYTES + payload.len());
    frame.extend_from_slice(&header.encode());
    frame.extend_from_slice(payload);
    Ok(frame)
}

/// Parse one complete frame and deserialize its payload.
pub fn decode<T: DeserializeOwned>(
    bytes: &[u8],
    limits: &Limits,
) -> Result<(FrameHeader, T), CodecError> {
    let (header, payload) = decode_payload(bytes, limits)?;
    let value = deserialize(payload)?;
    Ok((header, value))
}

/// Parse one complete frame and return its header with the undecoded payload.
pub fn decode_payload<'a>(
    bytes: &'a [u8],
    limits: &Limits,
) -> Result<(FrameHeader, &'a [u8]), CodecError> {
    let header = FrameHeader::decode(bytes)?;
    header.check_length(limits)?;
    let declared = header.length as usize;
    let available = bytes.len() - HEADER_BYTES;
    if available < declared {
        return Err(CodecError::TruncatedPayload {
            declared: header.length,
            available,
        });
    }
    if available > declared {
        return Err(CodecError::TrailingBytes {
            declared: header.length,
            available,
        });
    }
    Ok((header, &bytes[HEADER_BYTES..]))
}

#[cfg(test)]
mod tests;
