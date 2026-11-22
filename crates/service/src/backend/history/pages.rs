//! Worker-only bounded reader registry. No history payloads are cached here.
//! Reader IO happens outside the registry lock, never on the service worker.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use octarium_agent_protocol::{
    AgentCatalogError, HistoryContinuation, HistoryOpenLimits, HistoryPageError, HistoryPageLimits,
    HistoryPageSource, NativeSessionIdentity,
};
use octarium_api::{
    BackendError, ErrorCode, SessionHistoryPage,
    identity::{ServiceId, SessionKey},
};

// Shared observation policy; cursor and payload limits stay service-local
// because they measure reader handles, not encoded client pages.
const VIEWS: usize = octarium_api::HISTORY_RETENTION.sessions;
const CURSORS: usize = 64;
const JOBS: usize = octarium_api::HISTORY_RETENTION.concurrent_reads;
const TTL: Duration = octarium_api::HISTORY_RETENTION.ttl;

#[derive(Clone)]
pub(in crate::backend) struct Fence {
    pub key: SessionKey,
    pub bookmark: Option<octarium_api::MessageKey>,
    pub incarnation: u64,
    pub native: NativeSessionIdentity,
    pub authority: Option<Arc<dyn octarium_agent_protocol::AgentCatalog>>,
}
impl PartialEq for Fence {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
            && self.incarnation == other.incarnation
            && self.native == other.native
    }
}
impl Fence {
    pub fn validate(&self) -> Result<(), BackendError> {
        if let Some(catalog) = &self.authority {
            catalog
                .validate_history_identity(&self.native)
                .map_err(history_authority_error)?;
        }
        Ok(())
    }
}
struct View {
    fence: Fence,
    source: Box<dyn HistoryPageSource>,
    cursors: HashMap<u64, HistoryContinuation>,
    next_cursor: u64,
}
struct Slot {
    touched: Instant,
    reader: Arc<Mutex<View>>,
}
#[derive(Default)]
struct State {
    next: u64,
    active: usize,
    cleanup: bool,
    views: HashMap<u64, Slot>,
}
#[derive(Clone, Default)]
pub(in crate::backend) struct PageReaders(Arc<Mutex<State>>);

#[derive(Debug)]
pub(in crate::backend) struct AdmissionError {
    pub cause: &'static str,
    pub error: BackendError,
}
impl AdmissionError {
    fn new(cause: &'static str, error: BackendError) -> Self {
        Self { cause, error }
    }
}

/// Admission reserves a job before spawning, so a blocked adapter cannot cause
/// unbounded queued jobs. Drop returns the reservation even during unwinding.
pub(in crate::backend) struct ReadJob {
    owner: PageReaders,
    fence: Fence,
    before: Option<(u64, u64)>,
    /// Tail-only hint: native id of the oldest entry the caller already holds.
    anchor: Option<String>,
    pub(in crate::backend) required_entry: Option<String>,
    service: ServiceId,
}
/// Longest anchor accepted; longer hints are ignored and the tail starts at EOF.
const ANCHOR_LIMIT: usize = 128;
fn refusal(code: ErrorCode, message: &'static str) -> BackendError {
    BackendError::new(code, message)
}
fn reset() -> BackendError {
    refusal(
        ErrorCode::HistoryResetRequired,
        "history view expired or changed; load a fresh tail",
    )
}
pub(in crate::backend) fn history_authority_error(error: AgentCatalogError) -> BackendError {
    match error {
        AgentCatalogError::RegistryBusy => {
            refusal(ErrorCode::Busy, "history ownership registry is busy")
        }
        AgentCatalogError::Io { .. } => refusal(
            ErrorCode::WorkerFailed,
            "history ownership registry is unavailable",
        ),
        AgentCatalogError::Unsupported => {
            refusal(ErrorCode::Unsupported, "history catalog is unavailable")
        }
        _ => reset(),
    }
}

pub(in crate::backend) fn history_authority_cause(error: &BackendError) -> &'static str {
    match error.code {
        ErrorCode::Busy => "registry_busy",
        ErrorCode::WorkerFailed => "worker",
        ErrorCode::Unsupported => "unsupported",
        _ => "scope_changed",
    }
}

fn map_error(error: HistoryPageError) -> BackendError {
    let code = match error {
        HistoryPageError::Catalog(AgentCatalogError::RegistryBusy) => {
            return history_authority_error(AgentCatalogError::RegistryBusy);
        }
        HistoryPageError::Catalog(AgentCatalogError::Unsupported) => ErrorCode::Unsupported,
        HistoryPageError::ResetRequired
        | HistoryPageError::Catalog(AgentCatalogError::Conflict { .. }) => {
            ErrorCode::HistoryResetRequired
        }
        HistoryPageError::InvalidLimits
        | HistoryPageError::InvalidContinuation
        | HistoryPageError::ForeignContinuation => ErrorCode::InvalidInput,
        _ => ErrorCode::ReadFailed,
    };
    BackendError::new(code, error.to_string())
}
impl PageReaders {
    /// Retirement must observe an empty registry, not merely no outstanding
    /// producers: a contended cleanup admission may not have spawned one yet.
    pub fn retirement_ready(&self) -> Result<bool, BackendError> {
        let state = self
            .0
            .try_lock()
            .map_err(|_| refusal(ErrorCode::Busy, "history reader registry is busy"))?;
        Ok(state.views.is_empty() && state.active == 0 && !state.cleanup)
    }
    pub fn needs_cleanup(&self, now: Instant, all: bool) -> bool {
        self.0.try_lock().is_ok_and(|state| {
            !state.cleanup
                && state.views.values().any(|slot| {
                    Arc::strong_count(&slot.reader) == 1
                        && (all || now.saturating_duration_since(slot.touched) >= TTL)
                })
        })
    }
    pub fn take_cleanup(&self, now: Instant, all: bool) -> Option<CleanupJob> {
        let mut state = self.0.try_lock().ok()?;
        if state.cleanup {
            return None;
        }
        let ids: Vec<_> = state
            .views
            .iter()
            .filter(|(_, slot)| {
                Arc::strong_count(&slot.reader) == 1
                    && (all || now.saturating_duration_since(slot.touched) >= TTL)
            })
            .map(|(id, _)| *id)
            .collect();
        if ids.is_empty() {
            return None;
        }
        let slots = ids
            .into_iter()
            .filter_map(|id| state.views.remove(&id))
            .collect();
        state.cleanup = true;
        Some(CleanupJob {
            owner: self.clone(),
            slots,
        })
    }
    pub fn admit(
        &self,
        service: ServiceId,
        mut fence: Fence,
        before: Option<&str>,
        anchor: Option<&str>,
        now: Instant,
    ) -> Result<ReadJob, AdmissionError> {
        let invalid_cursor = || AdmissionError::new("invalid_cursor", reset());
        service
            .validate_workspace(&fence.key.workspace)
            .map_err(|error| AdmissionError::new("scope_changed", error))?;
        let before = before
            .map(|token| {
                if token.len() > 128 {
                    return Err(invalid_cursor());
                }
                let prefix = format!("hp-{:x}-", service.epoch);
                let rest = token.strip_prefix(&prefix).ok_or_else(invalid_cursor)?;
                let (view, cursor) = rest.split_once('-').ok_or_else(invalid_cursor)?;
                Ok((
                    view.parse::<u64>().map_err(|_| invalid_cursor())?,
                    cursor.parse::<u64>().map_err(|_| invalid_cursor())?,
                ))
            })
            .transpose()?;
        let mut state = self.0.try_lock().map_err(|_| {
            AdmissionError::new(
                "busy",
                refusal(ErrorCode::Busy, "history reader registry is busy"),
            )
        })?;
        if state.active >= JOBS {
            return Err(AdmissionError::new(
                "backpressure",
                refusal(ErrorCode::QueueFull, "history read capacity exhausted"),
            ));
        }
        if let Some((view, _)) = before {
            let slot = state
                .views
                .get(&view)
                .ok_or_else(|| AdmissionError::new("view_missing", reset()))?;
            if now.saturating_duration_since(slot.touched) >= TTL {
                return Err(AdmissionError::new("view_expired", reset()));
            }
            let reader = slot.reader.try_lock().map_err(|_| {
                AdmissionError::new(
                    "busy",
                    refusal(ErrorCode::Busy, "history view has a read in progress"),
                )
            })?;
            if reader.fence != fence {
                return Err(AdmissionError::new("view_changed", reset()));
            }
            // Keep the authority captured when this view was opened, including
            // for completion adoption after an older-page read has finished.
            fence.authority = reader.fence.authority.clone();
        }
        // An anchor only shapes a tail; an older page is positioned by its cursor.
        let anchor = anchor
            .filter(|anchor| before.is_none() && !anchor.is_empty() && anchor.len() <= ANCHOR_LIMIT)
            .map(str::to_owned);
        state.active += 1;
        Ok(ReadJob {
            owner: self.clone(),
            service,
            fence,
            before,
            anchor,
            required_entry: None,
        })
    }
}
pub(in crate::backend) struct CleanupJob {
    owner: PageReaders,
    slots: Vec<Slot>,
}
impl Drop for CleanupJob {
    fn drop(&mut self) {
        // Invoked only by the accounted opening worker, outside the registry lock.
        self.slots.clear();
        if let Ok(mut state) = self.owner.0.lock() {
            state.cleanup = false;
        }
    }
}
impl Drop for ReadJob {
    fn drop(&mut self) {
        // Only worker jobs use this short lock; no IO or adapter call holds it.
        if let Ok(mut state) = self.owner.0.lock() {
            state.active = state.active.saturating_sub(1);
        }
    }
}
impl ReadJob {
    pub fn fence(&self) -> Fence {
        self.fence.clone()
    }
    #[cfg(test)]
    pub fn read(
        self,
        open: impl FnOnce(HistoryOpenLimits) -> Result<Box<dyn HistoryPageSource>, HistoryPageError>,
    ) -> Result<SessionHistoryPage, BackendError> {
        self.read_logged(open, None, 0)
    }

    pub fn read_logged(
        self,
        open: impl FnOnce(HistoryOpenLimits) -> Result<Box<dyn HistoryPageSource>, HistoryPageError>,
        logger: Option<&octarium_logging::Logger>,
        sequence: u64,
    ) -> Result<SessionHistoryPage, BackendError> {
        let older = self.before.is_some();
        let anchored = self.anchor.is_some();
        let log = |stage, cause, stats: Option<(&octarium_agent_protocol::HistoryPage, bool)>| {
            if let Some(logger) = logger {
                logger.emit(
                    &octarium_telemetry::HISTORY_PAGE_READ,
                    &octarium_logging::LogContext::new(),
                    |fields| {
                        fields
                            .label("stage", stage)
                            .label("cause", cause)
                            .unsigned("backend_sequence", sequence)
                            .boolean("older", older)
                            .boolean("anchored", anchored);
                        if let Some((page, has_older)) = stats {
                            fields
                                .unsigned("entries", page.entries.len() as u64)
                                .unsigned("source_bytes", page.source_bytes as u64)
                                .unsigned("scanned_bytes", page.scanned_bytes as u64)
                                .boolean("has_older", has_older);
                        }
                    },
                );
            }
        };
        let read_error = |cause, error| {
            log("read", cause, None);
            error
        };
        self.fence
            .validate()
            .map_err(|error| read_error(history_authority_cause(&error), error))?;
        let native_cause = |error: &HistoryPageError| match error {
            HistoryPageError::ResetRequired => "source_changed",
            HistoryPageError::ScanLimit => "scan_limit",
            HistoryPageError::Catalog(AgentCatalogError::Unsupported) => "unsupported",
            HistoryPageError::Catalog(AgentCatalogError::RegistryBusy) => "registry_busy",
            HistoryPageError::Catalog(AgentCatalogError::Conflict { .. }) => "scope_changed",
            HistoryPageError::AnchorNotFound => "anchor_not_found",
            HistoryPageError::Catalog(_) => "catalog",
            _ => "invalid",
        };
        let native_error = |stage, error| {
            log(stage, native_cause(&error), None);
            map_error(error)
        };
        let now = Instant::now();
        let (id, cursor, reader) = if let Some((id, cursor)) = self.before {
            let mut state = self
                .owner
                .0
                .lock()
                .map_err(|_| read_error("view_changed", reset()))?;
            let slot = state
                .views
                .get_mut(&id)
                .ok_or_else(|| read_error("view_missing", reset()))?;
            if now.saturating_duration_since(slot.touched) >= TTL {
                return Err(read_error("view_expired", reset()));
            }
            slot.touched = now;
            (id, Some(cursor), slot.reader.clone())
        } else {
            // Bounded catalog opening is intentionally off the service thread.
            let source =
                open(HistoryOpenLimits::default()).map_err(|error| native_error("open", error))?;
            let mut state = self
                .owner
                .0
                .lock()
                .map_err(|_| read_error("view_changed", reset()))?;
            let removed = if state.views.len() >= VIEWS {
                let oldest = state
                    .views
                    .iter()
                    .filter(|(_, slot)| Arc::strong_count(&slot.reader) == 1)
                    .min_by_key(|(_, slot)| slot.touched)
                    .map(|(id, _)| *id);
                Some(
                    state
                        .views
                        .remove(&oldest.ok_or_else(|| {
                            read_error(
                                "busy",
                                refusal(ErrorCode::Busy, "history readers are in use"),
                            )
                        })?)
                        .expect("selected reader"),
                )
            } else {
                None
            };
            state.next = state
                .next
                .checked_add(1)
                .ok_or_else(|| read_error("view_changed", reset()))?;
            let id = state.next;
            let reader = Arc::new(Mutex::new(View {
                fence: self.fence.clone(),
                source,
                cursors: HashMap::new(),
                next_cursor: 0,
            }));
            state.views.insert(
                id,
                Slot {
                    touched: Instant::now(),
                    reader: reader.clone(),
                },
            );
            drop(state);
            drop(removed); // Adapter destruction stays on this IO worker.
            (id, None, reader)
        };
        let mut view = reader.try_lock().map_err(|_| {
            read_error(
                "busy",
                refusal(ErrorCode::Busy, "history view has a read in progress"),
            )
        })?;
        if view.fence != self.fence {
            return Err(read_error("view_changed", reset()));
        }
        view.fence
            .validate()
            .map_err(|error| read_error(history_authority_cause(&error), error))?;
        let before = cursor
            .map(|cursor| {
                view.cursors
                    .get(&cursor)
                    .cloned()
                    .ok_or_else(|| read_error("cursor_missing", reset()))
            })
            .transpose()?;
        let page = match (before.as_ref(), self.anchor.as_deref()) {
            (None, Some(anchor)) => {
                match view
                    .source
                    .read_tail_before(anchor, HistoryPageLimits::default())
                {
                    // An anchor is a hint: when the source cannot place it, the tail
                    // degrades to the unanchored EOF read instead of failing the open.
                    Err(
                        error @ (HistoryPageError::AnchorNotFound
                        | HistoryPageError::Catalog(AgentCatalogError::Unsupported)),
                    ) if self.required_entry.is_none() => {
                        log("anchor_fallback", native_cause(&error), None);
                        view.source.read(None, HistoryPageLimits::default())
                    }
                    other => other,
                }
            }
            _ => view
                .source
                .read(before.as_ref(), HistoryPageLimits::default()),
        }
        .map_err(|error| native_error("read", error))?;
        if let Some(id) = &self.required_entry
            && page
                .entries
                .iter()
                .filter(|entry| entry.meta.id.as_ref() == Some(id))
                .count()
                != 1
        {
            return Err(read_error(
                "anchor_not_found",
                refusal(
                    ErrorCode::NotFound,
                    "history bookmark is not in the bounded native window",
                ),
            ));
        }
        // Validate the adapter's entry count, not its byte counters.
        if page.entries.len() > HistoryPageLimits::default().max_entries() {
            return Err(read_error(
                "oversized",
                refusal(
                    ErrorCode::Oversized,
                    "history adapter exceeded its page budget",
                ),
            ));
        }
        view.fence
            .validate()
            .map_err(|error| read_error(history_authority_cause(&error), error))?;
        let mut page = page;
        let next = page.next_older.take();
        let next_older = if let Some(next) = next {
            view.next_cursor = view
                .next_cursor
                .checked_add(1)
                .ok_or_else(|| read_error("cursor_missing", reset()))?;
            let token = view.next_cursor;
            if view.cursors.len() >= CURSORS
                && let Some(oldest) = view.cursors.keys().copied().min()
            {
                view.cursors.remove(&oldest);
            }
            view.cursors.insert(token, next);
            Some(format!("hp-{:x}-{id}-{token}", self.service.epoch))
        } else {
            None
        };
        drop(view);
        // In-use readers cannot be pruned/evicted. Start idle TTL after IO.
        if let Some(slot) = self
            .owner
            .0
            .lock()
            .map_err(|_| read_error("view_changed", reset()))?
            .views
            .get_mut(&id)
        {
            slot.touched = Instant::now();
        }
        log("complete", "none", Some((&page, next_older.is_some())));
        Ok(SessionHistoryPage {
            session: self.fence.key.clone(),
            service: self.service.clone(),
            incarnation: self.fence.incarnation,
            view: format!("hp-{:x}-{id}", self.service.epoch),
            entries: page.entries,
            next_older,
            source_bytes: page.source_bytes as u64,
            scanned_bytes: page.scanned_bytes as u64,
        })
    }
}

#[cfg(test)]
mod tests;
