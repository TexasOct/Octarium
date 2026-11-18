//! Read-only append-order pages. Not a full history, active branch or execution authority.
use octarium_domain::session::history::SessionEntry;

use crate::identity::{ServiceId, SessionKey};

/// Service-issued reader-local continuation. Clients must not interpret it.
/// Expiration or source mutation requires a fresh tail, never silent exhaustion.
#[derive(Clone, Debug)]
pub struct SessionHistoryPage {
    pub session: SessionKey,
    pub service: ServiceId,
    pub incarnation: u64,
    pub view: String,
    pub entries: Vec<SessionEntry>,
    pub next_older: Option<String>,
    /// Source input accounting, not decoded heap or serialized output size.
    pub source_bytes: u64,
    pub scanned_bytes: u64,
}
