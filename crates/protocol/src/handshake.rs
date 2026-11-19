//! Handshake envelopes carried on the control lane.
//!
//! The client sends [`Hello`], the server answers [`Ready`] or [`Refuse`]. The
//! exchange is the only place limits and the backend epoch are established, and
//! no operation frame may precede it.
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::{
    limits::{Limits, LimitsError, negotiate},
    version::{MIN_PROTOCOL_VERSION, PROTOCOL_VERSION, compatible},
    wire_schema::{WireSchemaRange, WireSchemaRefusal},
};

/// A backend epoch wider than a JSON number can carry safely.
///
/// Epochs compare for equality and are never arithmetic on the wire, but they
/// are `u128` locally. They travel as decimal strings so no peer loses precision.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct Epoch(pub u128);

impl fmt::Display for Epoch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

impl Serialize for Epoch {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Epoch {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;

        impl de::Visitor<'_> for Visitor {
            type Value = Epoch;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a decimal epoch string or unsigned integer")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                value.parse::<u128>().map(Epoch).map_err(E::custom)
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
                Ok(Epoch(u128::from(value)))
            }

            fn visit_u128<E: de::Error>(self, value: u128) -> Result<Self::Value, E> {
                Ok(Epoch(value))
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

/// Who is connecting. Diagnostic only; authority comes from the transport.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ClientIdentity {
    /// Product name, e.g. `octarium-desktop`.
    pub name: String,
    /// Product version, for diagnostics.
    pub version: String,
}

/// First frame from the client.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    /// Wire version the client speaks.
    pub version: u16,
    /// Lowest payload schema the client can decode.
    pub wire_schema_min: u32,
    /// Highest payload schema the client can decode.
    pub wire_schema_max: u32,
    /// Client identity, for logs.
    pub client: ClientIdentity,
    /// Limits the client is willing to honor.
    pub limits: Limits,
    /// User token read from the daemon's private runtime directory. `None`
    /// only describes a peer that has no credential; the daemon refuses it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential: Option<String>,
}

impl Hello {
    /// Payload-schema range this client offered.
    pub const fn wire_schema(&self) -> WireSchemaRange {
        WireSchemaRange::new(self.wire_schema_min, self.wire_schema_max)
    }

    /// Refuse a version this build cannot speak or limits it cannot honor.
    pub fn check(&self) -> Result<(), Refusal> {
        if !compatible(self.version) {
            return Err(Refusal::version_mismatch(self.version));
        }
        self.wire_schema()
            .validate()
            .map_err(Refusal::invalid_request)?;
        self.limits.validate().map_err(invalid_request)?;
        Ok(())
    }
}

/// Identity of the running backend process.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ServerIdentity {
    /// Stable backend id; distinguishes processes that share a socket path.
    pub backend_id: String,
    /// Changes whenever retained state is rebuilt; caches keyed by it are void.
    pub epoch: Epoch,
    /// Daemon-reported machine name for display only, never a trust or identity key.
    /// Older peers omit this metadata; absence must not imply the client host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hostname: Option<String>,
}

impl ServerIdentity {
    /// Validate optional display metadata independently of authority checks.
    pub fn check_display_metadata(&self) -> Result<(), Refusal> {
        if let Some(name) = &self.hostname {
            Self::validate_hostname(name)?;
        }
        Ok(())
    }

    /// Shared producer/consumer bound; an unavailable name is represented by None.
    pub fn validate_hostname(name: &str) -> Result<(), Refusal> {
        if name.is_empty()
            || name.len() > 255
            || name.trim() != name
            || name.chars().any(char::is_control)
        {
            return Err(Refusal::invalid_request("invalid server hostname metadata"));
        }
        Ok(())
    }
}

/// First frame from the server after accepting [`Hello`].
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Ready {
    /// Wire version the server speaks.
    pub version: u16,
    /// Lowest payload schema the server can decode.
    pub wire_schema_min: u32,
    /// Highest payload schema the server can decode.
    pub wire_schema_max: u32,
    /// Backend identity and epoch.
    pub server: ServerIdentity,
    /// Limits the server is willing to honor.
    pub limits: Limits,
}

impl Ready {
    /// Payload-schema range this server offered.
    pub const fn wire_schema(&self) -> WireSchemaRange {
        WireSchemaRange::new(self.wire_schema_min, self.wire_schema_max)
    }

    /// Validate the answer and return the limits both peers agreed on.
    pub fn check(&self, client: &Limits) -> Result<Limits, Refusal> {
        if !compatible(self.version) {
            return Err(Refusal::version_mismatch(self.version));
        }
        self.wire_schema()
            .validate()
            .map_err(Refusal::invalid_request)?;
        self.limits.validate().map_err(invalid_request)?;
        self.server.check_display_metadata()?;
        negotiate(*client, self.limits).map_err(invalid_request)
    }

    /// The highest payload schema both peers can decode.
    pub fn negotiate_wire_schema(&self, client: WireSchemaRange) -> Result<u32, Refusal> {
        client
            .negotiated(self.wire_schema())
            .ok_or_else(|| Refusal::wire_schema_mismatch(client, self.wire_schema()))
    }
}

/// Why the server refused the connection before any operation frame.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum RefusalReason {
    /// The peer's version is outside the server's window.
    VersionMismatch {
        /// Lowest version the server accepts.
        supported_min: u16,
        /// Highest version the server accepts.
        supported_max: u16,
        /// Version the client sent.
        received: u16,
    },
    /// The transport credential was missing or wrong.
    Unauthorized,
    /// The backend cannot accept another client right now.
    Busy,
    /// The backend is stopping.
    ShuttingDown,
    /// The handshake itself was malformed or inconsistent.
    InvalidRequest,
}

/// Server refusal with an optional diagnostic message.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Refusal {
    /// Machine-readable cause.
    pub reason: RefusalReason,
    /// Human-readable detail; never parsed by the client.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Structured payload-schema detail for a range mismatch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wire_schema: Option<WireSchemaRefusal>,
}

impl Refusal {
    /// Refuse a version outside this build's window.
    pub fn version_mismatch(received: u16) -> Self {
        Self {
            reason: RefusalReason::VersionMismatch {
                supported_min: MIN_PROTOCOL_VERSION,
                supported_max: PROTOCOL_VERSION,
                received,
            },
            message: Some(format!(
                "protocol version {received} is outside {MIN_PROTOCOL_VERSION}..={PROTOCOL_VERSION}"
            )),
            wire_schema: None,
        }
    }

    /// Refuse a handshake that parsed but cannot be honored.
    pub fn invalid_request(error: impl fmt::Display) -> Self {
        Self {
            reason: RefusalReason::InvalidRequest,
            message: Some(error.to_string()),
            wire_schema: None,
        }
    }

    /// Refuse because the payload-schema ranges do not overlap.
    pub fn wire_schema_mismatch(client: WireSchemaRange, server: WireSchemaRange) -> Self {
        Self {
            reason: RefusalReason::InvalidRequest,
            message: Some(format!(
                "wire schema {}..={} does not overlap {}..={}",
                client.min, client.max, server.min, server.max
            )),
            wire_schema: Some(WireSchemaRefusal::new(server, client)),
        }
    }

    /// Refuse a missing or rejected transport credential.
    pub fn unauthorized() -> Self {
        Self {
            reason: RefusalReason::Unauthorized,
            message: None,
            wire_schema: None,
        }
    }

    /// Refuse because the backend cannot take another client.
    pub fn busy() -> Self {
        Self {
            reason: RefusalReason::Busy,
            message: None,
            wire_schema: None,
        }
    }

    /// Refuse because the backend is stopping.
    pub fn shutting_down() -> Self {
        Self {
            reason: RefusalReason::ShuttingDown,
            message: None,
            wire_schema: None,
        }
    }
}

fn invalid_request(error: LimitsError) -> Refusal {
    Refusal::invalid_request(error)
}

#[cfg(test)]
mod tests;
