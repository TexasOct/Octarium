//! The handshake every lane completes before an operation frame is legal.
//!
//! This is contract-level code: it works over any [`Transport`](crate::Transport)
//! implementation and does not know whether the bytes travel over a Unix socket,
//! TCP, an in-memory duplex or QUIC.
//!
//! The client sends `Hello` with its limits and payload-schema range; the server
//! answers `Ready` with its identity, epoch, limits and range, or `Refuse`. Both
//! sides then use the field-wise minimum and the highest common schema. The server
//! decides admission through a caller-supplied closure, so credential and workspace
//! policy stay outside this crate.
use std::{error::Error, fmt, time::Duration};

use octarium_protocol::{
    ChannelId, CodecError, FrameKind, Hello, Limits, PROTOCOL_VERSION, Ready, Refusal,
    ServerIdentity, WireSchemaRange, decode_payload, deserialize, encode, encode_payload,
    negotiate, serialize,
};

use crate::{Transport, TransportError};

/// What both peers agreed on after a completed handshake.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Session {
    /// Backend identity and epoch.
    pub server: ServerIdentity,
    /// Negotiated limits; the field-wise minimum of both offers.
    pub limits: Limits,
    /// Highest payload schema both peers can decode.
    pub wire_schema: u32,
}

/// Why a handshake did not complete.
#[derive(Debug)]
pub enum HandshakeError {
    /// The lane failed before the exchange finished.
    Transport(TransportError),
    /// A frame was malformed, oversized or outside this version.
    Protocol(CodecError),
    /// The peer sent an operation frame where the handshake required another.
    UnexpectedFrame {
        /// Frame the exchange required next.
        expected: FrameKind,
        /// Frame the peer sent instead.
        received: FrameKind,
    },
    /// The server refused the connection.
    Refused(Refusal),
}

impl fmt::Display for HandshakeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(error) => write!(formatter, "handshake transport failed: {error}"),
            Self::Protocol(error) => write!(formatter, "handshake frame failed: {error}"),
            Self::UnexpectedFrame { expected, received } => write!(
                formatter,
                "handshake expected {expected:?}, received {received:?}"
            ),
            Self::Refused(refusal) => write!(formatter, "handshake refused: {refusal:?}"),
        }
    }
}

impl Error for HandshakeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Transport(error) => Some(error),
            Self::Protocol(error) => Some(error),
            Self::UnexpectedFrame { .. } | Self::Refused(_) => None,
        }
    }
}

impl From<TransportError> for HandshakeError {
    fn from(error: TransportError) -> Self {
        Self::Transport(error)
    }
}

impl From<CodecError> for HandshakeError {
    fn from(error: CodecError) -> Self {
        Self::Protocol(error)
    }
}

/// Client side of the handshake.
///
/// Returns the server identity and the negotiated limits, or the server's
/// refusal. A refusal is a completed exchange, not a transport failure.
pub fn connect(transport: impl Transport, hello: &Hello) -> Result<Session, HandshakeError> {
    connect_with(transport, hello).map(|(session, _)| session)
}

/// Client side of the handshake that keeps the lane open for operation frames.
pub fn connect_with<T: Transport>(
    transport: T,
    hello: &Hello,
) -> Result<(Session, T), HandshakeError> {
    connect_with_reply_timeout(transport, hello, None)
}

/// As in `connect_with`, with an optional limit on waiting for Ready.
pub fn connect_with_reply_timeout<T: Transport>(
    mut transport: T,
    hello: &Hello,
    timeout: Option<Duration>,
) -> Result<(Session, T), HandshakeError> {
    hello.check().map_err(HandshakeError::Refused)?;
    let frame = encode(FrameKind::Hello, ChannelId::CONTROL, hello, &hello.limits)?;
    transport.send(&frame)?;

    let reply = match timeout {
        Some(timeout) => transport.receive_timeout(timeout)?,
        None => transport.receive()?,
    };
    let (header, payload) = decode_payload(&reply, &hello.limits)?;
    match header.kind {
        FrameKind::Ready => {
            let ready: Ready = deserialize(payload)?;
            let limits = ready
                .check(&hello.limits)
                .map_err(HandshakeError::Refused)?;
            let wire_schema = ready
                .negotiate_wire_schema(hello.wire_schema())
                .map_err(HandshakeError::Refused)?;
            let session = Session {
                server: ready.server,
                limits,
                wire_schema,
            };
            Ok((session, transport))
        }
        FrameKind::Refuse => Err(HandshakeError::Refused(deserialize(payload)?)),
        received => Err(HandshakeError::UnexpectedFrame {
            expected: FrameKind::Ready,
            received,
        }),
    }
}

/// Server side of the handshake.
///
/// `admission` runs after the hello validates and before `Ready`; returning a
/// refusal sends it to the client and fails the handshake. The returned session
/// is the same one the client received.
pub fn accept(
    transport: impl Transport,
    server: ServerIdentity,
    offer: Limits,
    wire_schema: WireSchemaRange,
    admission: impl FnOnce(&Hello) -> Result<(), Refusal>,
) -> Result<Session, HandshakeError> {
    accept_with(transport, server, offer, wire_schema, admission).map(|(session, _)| session)
}

/// Server side of the handshake that keeps the lane open for operation frames.
pub fn accept_with<T: Transport>(
    mut transport: T,
    server: ServerIdentity,
    offer: Limits,
    wire_schema: WireSchemaRange,
    admission: impl FnOnce(&Hello) -> Result<(), Refusal>,
) -> Result<(Session, T), HandshakeError> {
    let frame = transport.receive()?;
    accept_first_frame(transport, &frame, server, offer, wire_schema, admission)
}

/// Complete a business handshake after a listener classified its first frame.
/// Output lanes must be dispatched separately and never acquire an origin here.
pub fn accept_first_frame<T: Transport>(
    mut transport: T,
    frame: &[u8],
    server: ServerIdentity,
    offer: Limits,
    wire_schema: WireSchemaRange,
    admission: impl FnOnce(&Hello) -> Result<(), Refusal>,
) -> Result<(Session, T), HandshakeError> {
    let (reply, session) = prepare_accept(frame, server, offer, wire_schema, admission)?;
    transport.send(&reply)?;
    Ok((session.map_err(HandshakeError::Refused)?, transport))
}

/// Validate an opening business frame and prepare the Ready or Refuse reply.
/// The carrier must send the reply before returning the negotiated session or
/// reporting the refusal. Malformed frames that cannot be answered fail here.
pub fn prepare_accept(
    frame: &[u8],
    server: ServerIdentity,
    offer: Limits,
    wire_schema: WireSchemaRange,
    admission: impl FnOnce(&Hello) -> Result<(), Refusal>,
) -> Result<(Vec<u8>, Result<Session, Refusal>), HandshakeError> {
    offer
        .validate()
        .map_err(|error| HandshakeError::Refused(Refusal::invalid_request(error)))?;
    wire_schema
        .validate()
        .map_err(|error| HandshakeError::Refused(Refusal::invalid_request(error)))?;
    let ceiling = Limits::default();

    let (header, payload) = decode_payload(frame, &ceiling)?;
    if header.kind != FrameKind::Hello {
        return Err(HandshakeError::UnexpectedFrame {
            expected: FrameKind::Hello,
            received: header.kind,
        });
    }
    let hello: Hello = deserialize(payload)?;
    let decision = hello
        .check()
        .and_then(|()| admission(&hello))
        .and_then(|()| {
            let limits = negotiate(hello.limits, offer).map_err(Refusal::invalid_request)?;
            let negotiated = hello
                .wire_schema()
                .negotiated(wire_schema)
                .ok_or_else(|| Refusal::wire_schema_mismatch(hello.wire_schema(), wire_schema))?;
            Ok((limits, negotiated))
        });

    let reply = match &decision {
        Ok((limits, _)) => encode(
            FrameKind::Ready,
            ChannelId::CONTROL,
            &Ready {
                version: PROTOCOL_VERSION,
                wire_schema_min: wire_schema.min,
                wire_schema_max: wire_schema.max,
                server: server.clone(),
                limits: *limits,
            },
            &ceiling,
        )?,
        Err(refusal) => encode_payload(
            FrameKind::Refuse,
            ChannelId::CONTROL,
            &serialize(refusal)?,
            &ceiling,
        )?,
    };
    let session = decision.map(|(limits, wire_schema)| Session {
        server,
        limits,
        wire_schema,
    });
    Ok((reply, session))
}

#[cfg(test)]
mod tests;
