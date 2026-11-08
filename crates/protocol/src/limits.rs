//! Numeric limits exchanged in the handshake.
//!
//! Every peer states the limits it is willing to honor. The connection then uses
//! the field-wise minimum, so neither side has to assume a value it did not
//! receive. A value of zero is invalid: it would forbid the feature instead of
//! bounding it.
use std::{
    fmt,
    num::{NonZeroU16, NonZeroU32},
};

use serde::{Deserialize, Serialize};

use crate::{chunk::MAX_CHUNKED_BYTES, frame::ChannelId};

/// Largest control-lane payload this build accepts.
pub const MAX_CONTROL_FRAME: u32 = 1 << 20;

/// Largest payload on a dedicated bulk lane this build accepts.
pub const MAX_BULK_FRAME: u32 = 16 << 20;

/// Most requests a peer may have in flight at once.
pub const MAX_IN_FLIGHT: u16 = 64;

/// Most events a subscriber may fall behind before delivery is refused.
pub const MAX_EVENT_BACKLOG: u32 = 1024;

/// Most events replayable after a cursor.
pub const MAX_REPLAY_EVENTS: u32 = 4096;

/// Most resources one subscription may name.
pub const MAX_SUBSCRIPTIONS: u16 = 256;

/// Most request outcomes retained for lookup after completion.
pub const MAX_REQUEST_HISTORY: u32 = 4096;

/// Which limit misbehaved.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LimitField {
    /// See [`MAX_CONTROL_FRAME`].
    ControlFrame,
    /// See [`MAX_BULK_FRAME`].
    BulkFrame,
    /// See [`MAX_CHUNKED_BYTES`].
    ChunkedBytes,
    /// See [`MAX_IN_FLIGHT`].
    InFlight,
    /// See [`MAX_EVENT_BACKLOG`].
    EventBacklog,
    /// See [`MAX_REPLAY_EVENTS`].
    ReplayEvents,
    /// See [`MAX_SUBSCRIPTIONS`].
    Subscriptions,
    /// See [`MAX_REQUEST_HISTORY`].
    RequestHistory,
}

impl LimitField {
    /// Field name as it appears on the wire.
    pub const fn name(self) -> &'static str {
        match self {
            Self::ControlFrame => "max_control_frame",
            Self::BulkFrame => "max_bulk_frame",
            Self::ChunkedBytes => "max_chunked_bytes",
            Self::InFlight => "max_in_flight",
            Self::EventBacklog => "max_event_backlog",
            Self::ReplayEvents => "max_replay_events",
            Self::Subscriptions => "max_subscriptions",
            Self::RequestHistory => "max_request_history",
        }
    }
}

/// A limits value a peer cannot honor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LimitsError {
    /// A zero would forbid the feature rather than bound it.
    Zero(LimitField),
    /// A value above this build's ceiling.
    AboveCeiling {
        /// Offending field.
        field: LimitField,
        /// Value the peer sent.
        value: u64,
        /// Largest value this build accepts.
        ceiling: u64,
    },
}

impl fmt::Display for LimitsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Zero(field) => write!(formatter, "limit {} must be positive", field.name()),
            Self::AboveCeiling {
                field,
                value,
                ceiling,
            } => write!(
                formatter,
                "limit {} is {value}, above the supported ceiling {ceiling}",
                field.name()
            ),
        }
    }
}

impl std::error::Error for LimitsError {}

/// Limits one peer offers; the connection uses the minimum of both offers.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    /// See [`MAX_CONTROL_FRAME`].
    pub max_control_frame: u32,
    /// See [`MAX_BULK_FRAME`].
    pub max_bulk_frame: u32,
    /// Largest reassembled object, independent of the per-frame limits. Peers
    /// predating this field only support the original 16 MiB object ceiling.
    #[serde(default = "legacy_chunked_bytes")]
    pub max_chunked_bytes: u32,
    /// See [`MAX_IN_FLIGHT`].
    pub max_in_flight: u16,
    /// See [`MAX_EVENT_BACKLOG`].
    pub max_event_backlog: u32,
    /// See [`MAX_REPLAY_EVENTS`].
    pub max_replay_events: u32,
    /// See [`MAX_SUBSCRIPTIONS`].
    pub max_subscriptions: u16,
    /// See [`MAX_REQUEST_HISTORY`].
    pub max_request_history: u32,
}

impl Limits {
    /// This build's own offer, also the ceiling [`Self::validate`] enforces.
    pub const CEILING: Self = Self {
        max_control_frame: MAX_CONTROL_FRAME,
        max_bulk_frame: MAX_BULK_FRAME,
        max_chunked_bytes: MAX_CHUNKED_BYTES as u32,
        max_in_flight: MAX_IN_FLIGHT,
        max_event_backlog: MAX_EVENT_BACKLOG,
        max_replay_events: MAX_REPLAY_EVENTS,
        max_subscriptions: MAX_SUBSCRIPTIONS,
        max_request_history: MAX_REQUEST_HISTORY,
    };

    /// Payload limit for a channel: control lanes use the smaller bound.
    pub const fn frame_limit(&self, channel: ChannelId) -> u32 {
        if channel.is_control() {
            self.max_control_frame
        } else {
            self.max_bulk_frame
        }
    }

    /// Reject zeroes and values above this build's ceiling.
    pub fn validate(&self) -> Result<(), LimitsError> {
        let ceiling = Self::CEILING;
        check_u32(
            LimitField::ControlFrame,
            self.max_control_frame,
            ceiling.max_control_frame,
        )?;
        check_u32(
            LimitField::BulkFrame,
            self.max_bulk_frame,
            ceiling.max_bulk_frame,
        )?;
        check_u32(
            LimitField::ChunkedBytes,
            self.max_chunked_bytes,
            ceiling.max_chunked_bytes,
        )?;
        check_u16(
            LimitField::InFlight,
            self.max_in_flight,
            ceiling.max_in_flight,
        )?;
        check_u32(
            LimitField::EventBacklog,
            self.max_event_backlog,
            ceiling.max_event_backlog,
        )?;
        check_u32(
            LimitField::ReplayEvents,
            self.max_replay_events,
            ceiling.max_replay_events,
        )?;
        check_u16(
            LimitField::Subscriptions,
            self.max_subscriptions,
            ceiling.max_subscriptions,
        )?;
        check_u32(
            LimitField::RequestHistory,
            self.max_request_history,
            ceiling.max_request_history,
        )
    }
}

const fn legacy_chunked_bytes() -> u32 {
    16 * 1024 * 1024
}

impl Default for Limits {
    fn default() -> Self {
        Self::CEILING
    }
}

fn check_u32(field: LimitField, value: u32, ceiling: u32) -> Result<(), LimitsError> {
    let value = NonZeroU32::new(value).ok_or(LimitsError::Zero(field))?;
    if value.get() > ceiling {
        return Err(LimitsError::AboveCeiling {
            field,
            value: u64::from(value.get()),
            ceiling: u64::from(ceiling),
        });
    }
    Ok(())
}

fn check_u16(field: LimitField, value: u16, ceiling: u16) -> Result<(), LimitsError> {
    let value = NonZeroU16::new(value).ok_or(LimitsError::Zero(field))?;
    if value.get() > ceiling {
        return Err(LimitsError::AboveCeiling {
            field,
            value: u64::from(value.get()),
            ceiling: u64::from(ceiling),
        });
    }
    Ok(())
}

/// The field-wise minimum of two validated offers.
pub fn negotiate(client: Limits, server: Limits) -> Result<Limits, LimitsError> {
    client.validate()?;
    server.validate()?;
    Ok(Limits {
        max_control_frame: client.max_control_frame.min(server.max_control_frame),
        max_bulk_frame: client.max_bulk_frame.min(server.max_bulk_frame),
        max_chunked_bytes: client.max_chunked_bytes.min(server.max_chunked_bytes),
        max_in_flight: client.max_in_flight.min(server.max_in_flight),
        max_event_backlog: client.max_event_backlog.min(server.max_event_backlog),
        max_replay_events: client.max_replay_events.min(server.max_replay_events),
        max_subscriptions: client.max_subscriptions.min(server.max_subscriptions),
        max_request_history: client.max_request_history.min(server.max_request_history),
    })
}

#[cfg(test)]
mod tests;
