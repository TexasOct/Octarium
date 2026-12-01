//! Read-only saved history access. Page reads are bounded; explicit full reads
//! are a separate opt-in and never activate a runtime.
//!
//! A source owns one consistent view. Entries are in source-defined stable order
//! (oldest first within each page), including hidden/unknown records and branches.
//! Parents may lie outside a page: pages are NOT `HistoryBatch` replacements and
//! do not establish the active leaf, settings, ancestry, or execution authority.
use std::sync::Arc;

use octarium_domain::session::{
    history::{HistoryBatch, HistoryPageContinuity, SessionEntry},
    subagents::observation::RetainedObservation,
};

use crate::{AgentCatalogError, RecordedSelection};

/// Entry count and optional source-byte budgets, not heap or wire limits.
/// An adapter must enforce requested budgets or refuse the read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryPageLimits {
    max_entries: usize,
    byte_budget: Option<(usize, usize)>,
}
impl HistoryPageLimits {
    pub const MAX_ENTRIES: usize = 512;

    pub fn new(entries: usize) -> Result<Self, HistoryPageError> {
        if entries == 0 || entries > Self::MAX_ENTRIES {
            return Err(HistoryPageError::InvalidLimits);
        }
        Ok(Self {
            max_entries: entries,
            byte_budget: None,
        })
    }

    /// Bound returned native bytes and total input work, including read-ahead
    /// and anchor lookup. Either budget can end a page before its entry limit.
    pub fn with_byte_budget(
        mut self,
        returned: usize,
        scanned: usize,
    ) -> Result<Self, HistoryPageError> {
        if returned == 0 || scanned < returned || scanned > 64 * 1024 * 1024 {
            return Err(HistoryPageError::InvalidLimits);
        }
        self.byte_budget = Some((returned, scanned));
        Ok(self)
    }

    /// `(maximum returned source bytes, maximum scanned source bytes)`.
    pub fn byte_budget(self) -> Option<(usize, usize)> {
        self.byte_budget
    }

    pub fn max_entries(self) -> usize {
        self.max_entries
    }
}
impl Default for HistoryPageLimits {
    fn default() -> Self {
        Self {
            max_entries: Self::MAX_ENTRIES,
            byte_budget: None,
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

/// Separate limits for a one-time read-only index build, not for opening a
/// cheap page reader. Input includes the header and read-ahead; an adapter
/// unable to enforce both limits must refuse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryIndexLimits {
    source_bytes: u64,
    records: usize,
}
impl HistoryIndexLimits {
    pub fn new(source_bytes: u64, records: usize) -> Result<Self, HistoryPageError> {
        if source_bytes == 0
            || source_bytes > 512 * 1024 * 1024
            || records == 0
            || records > 256 * 1024
        {
            return Err(HistoryPageError::InvalidLimits);
        }
        Ok(Self {
            source_bytes,
            records,
        })
    }

    pub fn source_bytes(self) -> u64 {
        self.source_bytes
    }

    pub fn records(self) -> usize {
        self.records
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
    pub continuity: Option<HistoryPageContinuity>,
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
            continuity: None,
            next_older,
            source_bytes,
            scanned_bytes,
        }
    }

    pub fn with_continuity(mut self, continuity: HistoryPageContinuity) -> Self {
        self.continuity = Some(continuity);
        self
    }
}

/// Incomplete saved-history projection from one pinned indexed source.
/// Branch proof and opening facts cover the full source; bodies cover only
/// `entries`. This is not a full reducer input or execution authority.
pub struct SavedHistoryWindow {
    pub entries: Vec<SessionEntry>,
    pub leaf_id: String,
    pub canonical_messages: Vec<String>,
    pub omitted_entries: usize,
    pub omitted_timeline_items: usize,
    /// Occupancy entering the window, before context tokens on its records apply.
    pub context_tokens_before: Option<u64>,
    pub first_message: Option<String>,
    /// None means no marker; Some(None) is an explicit clear.
    pub name_update: Option<Option<String>>,
    pub selection: RecordedSelection,
    pub observation: Box<RetainedObservation>,
}

/// Optional catalog port, used on worker threads, never under a service writer
/// lock. Dropping releases only read resources, not a session/runtime or custody.
///
/// `None` reads the same pinned tail, not a refreshed live tail. Repeated reads
/// with the same continuation AND limits must be stable, not consume a hidden
/// iterator. Different limits may change boundaries, not entry identity/order.
/// Successful short pages must make progress and preserve an exact continuation.
/// Never skip malformed records. Format-defined separators (e.g. blank lines)
/// do not count as entries. Record validation is local to the page; this port
/// does not certify global ID uniqueness or ancestry.
/// An adapter may retain an immutable snapshot across append, or reject mutation
/// as ResetRequired; it must never silently combine different source views.
/// Callers still fence session/branch/service/incarnation and request generation;
/// an in-process continuation grants no filesystem or execution authority.
pub trait HistoryPageSource: Send {
    /// Check whether a cached view can serve a *new* anchor query. Indexed
    /// sources must check their pinned revision without scanning the body.
    fn validate_view(&self) -> Result<(), HistoryPageError> {
        Ok(())
    }

    /// None means this source cannot supply a valid bounded opening; keep the
    /// compatibility path. Errors (including source reset) are not empty history.
    fn saved_window(
        &mut self,
        _limits: HistoryPageLimits,
    ) -> Result<Option<SavedHistoryWindow>, HistoryPageError> {
        Ok(None)
    }

    /// Materialize a complete result (or the physical suffix strictly after
    /// `since`) from this view only. Caller admission and result lifetime must
    /// account for the full body independently of any page cache and budget.
    fn read_exact_history(
        &mut self,
        _since: Option<&str>,
    ) -> Result<HistoryBatch, HistoryPageError> {
        Err(AgentCatalogError::Unsupported.into())
    }

    fn read(
        &mut self,
        before: Option<&HistoryContinuation>,
        limits: HistoryPageLimits,
    ) -> Result<HistoryPage, HistoryPageError>;

    /// Strict bookmark window. The service already proved branch membership;
    /// an indexed source may choose an earlier end to fit the required entry
    /// within the budget. The service still verifies the target in the result.
    fn read_bookmark(
        &mut self,
        _entry: &str,
        boundary: Option<&str>,
        limits: HistoryPageLimits,
    ) -> Result<HistoryPage, HistoryPageError> {
        match boundary {
            Some(anchor) => self.read_tail_before(anchor, limits),
            None => self.read(None, limits),
        }
    }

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
    ScanLimit,
    /// The next native record cannot fit in an otherwise empty page.
    OversizedEntry,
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
            Self::ScanLimit => "history source exceeds its scan budget",
            Self::OversizedEntry => "history entry exceeds its page byte budget",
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
