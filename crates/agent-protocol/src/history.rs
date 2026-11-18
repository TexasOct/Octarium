//! Bounded, read-only history access. No runtime activation or full hydration.
//!
//! A source owns one consistent view. Entries are in source-defined stable order
//! (oldest first within each page), including hidden/unknown records and branches.
//! Parents may lie outside a page: pages are NOT `HistoryBatch` replacements and
//! do not establish the active leaf, settings, ancestry, or execution authority.
use std::sync::Arc;

use octarium_domain::session::history::SessionEntry;

use crate::AgentCatalogError;

/// Per-read input/work budgets, enforced BEFORE unbounded decoding/allocation.
/// Bytes count source representation, not decoded heap or eventual wire bytes.
/// Scan bytes include skipped records, read-ahead and repeated reads. Adapters
/// must refuse this port if they cannot bound their native fetch/parse work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryPageLimits {
    max_entries: usize,
    max_bytes: usize,
    max_scan_bytes: usize,
}
impl HistoryPageLimits {
    pub fn new(entries: usize, bytes: usize, scan_bytes: usize) -> Result<Self, HistoryPageError> {
        if entries == 0
            || entries > 512
            || bytes == 0
            || bytes > 2 * 1024 * 1024
            || scan_bytes == 0
            || scan_bytes > 4 * 1024 * 1024
        {
            return Err(HistoryPageError::InvalidLimits);
        }
        Ok(Self {
            max_entries: entries,
            max_bytes: bytes,
            max_scan_bytes: scan_bytes,
        })
    }
    pub fn max_entries(self) -> usize {
        self.max_entries
    }
    pub fn max_bytes(self) -> usize {
        self.max_bytes
    }
    pub fn max_scan_bytes(self) -> usize {
        self.max_scan_bytes
    }
}
impl Default for HistoryPageLimits {
    fn default() -> Self {
        Self {
            max_entries: 512,
            max_bytes: 512 * 1024,
            max_scan_bytes: 2 * 1024 * 1024,
        }
    }
}

/// Opening may inspect bounded metadata, not scan/hydrate the whole history.
/// The cap includes read-ahead. Index construction is separate bounded work;
/// an adapter without a ready bounded path must refuse rather than build it here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryOpenLimits {
    max_read_bytes: usize,
}
impl HistoryOpenLimits {
    pub fn new(max_read_bytes: usize) -> Result<Self, HistoryPageError> {
        if max_read_bytes == 0 || max_read_bytes > 4 * 1024 * 1024 {
            return Err(HistoryPageError::InvalidLimits);
        }
        Ok(Self { max_read_bytes })
    }
    pub fn max_read_bytes(self) -> usize {
        self.max_read_bytes
    }
}
impl Default for HistoryOpenLimits {
    fn default() -> Self {
        Self {
            max_read_bytes: 64 * 1024 + 1,
        }
    }
}

/// Reader-bound in-process capability, NOT a wire token, file offset, native
/// session identity or service EventCursor. No serde/debug payload exposure.
#[derive(Clone)]
pub struct HistoryContinuation {
    owner: Arc<()>,
    payload: Vec<u8>,
}
impl std::fmt::Debug for HistoryContinuation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HistoryContinuation(..)")
    }
}

/// Adapter-owned scope: create once per opened source view, never globally.
/// Payload encoding is private to the adapter; at most 4 KiB per continuation.
#[derive(Default)]
pub struct HistoryCursorScope {
    owner: Arc<()>,
}
impl HistoryCursorScope {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn continuation(&self, payload: &[u8]) -> Result<HistoryContinuation, HistoryPageError> {
        if payload.len() > 4096 {
            return Err(HistoryPageError::InvalidContinuation);
        }
        Ok(HistoryContinuation {
            owner: self.owner.clone(),
            payload: payload.to_vec(),
        })
    }
    pub fn resolve<'a>(
        &self,
        cursor: &'a HistoryContinuation,
    ) -> Result<&'a [u8], HistoryPageError> {
        if !Arc::ptr_eq(&self.owner, &cursor.owner) {
            return Err(HistoryPageError::ForeignContinuation);
        }
        Ok(&cursor.payload)
    }
}

#[derive(Debug)]
#[non_exhaustive]
pub struct HistoryPage {
    pub entries: Vec<SessionEntry>,
    /// Exclusive older continuation. None alone proves source-order exhaustion;
    /// a budget limit, unavailable source or corrupt record must NOT become None.
    pub next_older: Option<HistoryContinuation>,
    pub source_bytes: usize,
    pub scanned_bytes: usize,
}
impl HistoryPage {
    pub fn new(
        entries: Vec<SessionEntry>,
        next_older: Option<HistoryContinuation>,
        source_bytes: usize,
        scanned_bytes: usize,
    ) -> Self {
        Self {
            entries,
            next_older,
            source_bytes,
            scanned_bytes,
        }
    }
}

/// Optional catalog port, used on worker threads, never under a service writer
/// lock. Dropping releases only read resources, not a session/runtime or custody.
///
/// `None` reads the same pinned tail, not a refreshed live tail. Repeated reads
/// with the same continuation AND limits must be stable, not consume a hidden
/// iterator. Different limits may change boundaries, not entry identity/order.
/// Successful short pages must make progress and preserve an exact continuation.
/// Never skip malformed/oversized records. Format-defined separators (e.g. blank
/// lines) may be skipped, but count against scan work. Record validation is local
/// to the page; this port does not certify global ID uniqueness or ancestry.
/// A valid tail before such an older
/// record may be returned, but reading its continuation must report the error.
/// An adapter may retain an immutable snapshot across append, or reject mutation
/// as ResetRequired; it must never silently combine different source views.
/// Callers still fence session/branch/service/incarnation and request generation;
/// an in-process continuation grants no filesystem or execution authority.
pub trait HistoryPageSource: Send {
    fn read(
        &mut self,
        before: Option<&HistoryContinuation>,
        limits: HistoryPageLimits,
    ) -> Result<HistoryPage, HistoryPageError>;

    /// Tail page strictly older than the native entry `anchor`, for callers that
    /// already hold the entries from a snapshot window. Adapters without native
    /// anchors keep the default, and callers fall back to `read(None, ..)`.
    fn read_tail_before(
        &mut self,
        anchor: &str,
        limits: HistoryPageLimits,
    ) -> Result<HistoryPage, HistoryPageError> {
        let _ = (anchor, limits);
        Err(HistoryPageError::Catalog(AgentCatalogError::Unsupported))
    }
}

#[derive(Debug)]
#[non_exhaustive]
pub enum HistoryPageError {
    Catalog(AgentCatalogError),
    InvalidLimits,
    ForeignContinuation,
    InvalidContinuation,
    ResetRequired,
    InvalidRecord,
    OversizedEntry,
    ScanLimit,
    /// The anchor is absent from the source it was checked against.
    AnchorNotFound,
}
impl From<AgentCatalogError> for HistoryPageError {
    fn from(error: AgentCatalogError) -> Self {
        Self::Catalog(error)
    }
}
impl std::fmt::Display for HistoryPageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Catalog(_) => "history source is not readable",
            Self::InvalidLimits => "history page limits are invalid",
            Self::ForeignContinuation => "history continuation belongs to another source view",
            Self::InvalidContinuation => "history continuation is invalid",
            Self::ResetRequired => "history source view changed; open a new tail",
            Self::InvalidRecord => "history page contains an invalid record",
            Self::OversizedEntry => "history entry exceeds the page byte budget",
            Self::ScanLimit => "history read exceeds its source-work budget",
            Self::AnchorNotFound => "history anchor is not present in the source",
        })
    }
}
impl std::error::Error for HistoryPageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Catalog(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
