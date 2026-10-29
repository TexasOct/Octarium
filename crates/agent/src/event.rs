//! Everything an implementation may report upward.
//!
//! The payload of a normal event is a [`minipi_domain::session::event::SessionEvent`]
//! plus correlated typed results. Decoding stays below this type; malformed
//! source text is retained only for the existing transcript diagnostic surface.

use minipi_domain::{SessionId, session::event::SessionEvent};

use crate::Generation;

/// One thing that happened, in product vocabulary.
#[derive(Clone, Debug, PartialEq)]
pub enum AgentEvent {
    /// A normalized session fact: messages, deltas, tools, queue, compaction,
    /// extension dialogs, subagent observations, liveness.
    Session(SessionEvent),
    /// Keep the large correlated result out of every streamed event's inline
    /// storage. The box transfers unchanged through Backend response routing.
    Response(Box<crate::AgentResponse>),
    /// A source owner did not match its enclosing session. Never projected.
    ForeignSession,
    MalformedRecord {
        line: String,
        error: String,
    },
    /// A record the implementation does not model. Retained for diagnostics and
    /// future projection work; never silently reinterpreted.
    Unknown {
        origin: String,
        raw: serde_json::Value,
    },
    /// The transport degraded without ending the session.
    Diagnostic(AgentDiagnostic),
    /// Opaque stderr-equivalent text. Displayed only in diagnostics surfaces.
    Stderr(String),
    /// The session's runtime is gone. The generation is finished; restart is a
    /// new start, never a resume of the same generation.
    Exited {
        code: Option<i32>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentDiagnostic {
    /// A frame could not be decoded. Decoding continues with the next frame.
    MalformedFrame { detail: String },
    /// The stream ended mid-frame. Already-decoded frames stay valid.
    TruncatedTail,
    /// Unsent or dropped output; `count` is a lower bound when unknown.
    DroppedOutput { count: u64 },
    /// A forward-compatibility notice from the implementation.
    Advisory { code: String, detail: String },
}

pub use crate::observation::{AgentObservation, ObservationOrigin};

/// One event bound to the exact start and immutable producer identity.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentEnvelope {
    pub session_id: SessionId,
    pub generation: Generation,
    pub observation: AgentObservation,
    pub kind: AgentEvent,
}
