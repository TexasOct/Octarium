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
                .map_err(|_| reset())?;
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

/// Admission reserves a job before spawning, so a blocked adapter cannot cause
/// unbounded queued jobs. Drop returns the reservation even during unwinding.
pub(in crate::backend) struct ReadJob {
    owner: PageReaders,
    fence: Fence,
    before: Option<(u64, u64)>,
    /// Tail-only hint: native id of the oldest entry the caller already holds.
    anchor: Option<String>,
    service: ServiceId,
}
/// Longest anchor accepted; longer hints are ignored and the tail starts at EOF.
const ANCHOR_LIMIT: usize = 128;
fn refusal(code: ErrorCode, message: &'static str) -> BackendError {
    BackendError::new(code, message)
}
fn reset() -> BackendError {
    refusal(
        ErrorCode::ReadFailed,
        "history view expired or changed; load a fresh tail",
    )
}
fn map_error(error: HistoryPageError) -> BackendError {
    let code = match error {
        HistoryPageError::Catalog(octarium_agent_protocol::AgentCatalogError::Unsupported) => {
            ErrorCode::Unsupported
        }
        HistoryPageError::OversizedEntry => ErrorCode::Oversized,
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
    ) -> Result<ReadJob, BackendError> {
        service.validate_workspace(&fence.key.workspace)?;
        let before = before
            .map(|token| {
                if token.len() > 128 {
                    return Err(reset());
                }
                let prefix = format!("hp-{:x}-", service.epoch);
                let rest = token.strip_prefix(&prefix).ok_or_else(reset)?;
                let (view, cursor) = rest.split_once('-').ok_or_else(reset)?;
                Ok((
                    view.parse::<u64>().map_err(|_| reset())?,
                    cursor.parse::<u64>().map_err(|_| reset())?,
                ))
            })
            .transpose()?;
        let mut state = self
            .0
            .try_lock()
            .map_err(|_| refusal(ErrorCode::Busy, "history reader registry is busy"))?;
        if state.active >= JOBS {
            return Err(refusal(
                ErrorCode::QueueFull,
                "history read capacity exhausted",
            ));
        }
        if let Some((view, _)) = before {
            let slot = state.views.get(&view).ok_or_else(reset)?;
            if now.saturating_duration_since(slot.touched) >= TTL {
                return Err(reset());
            }
            let reader = slot
                .reader
                .try_lock()
                .map_err(|_| refusal(ErrorCode::Busy, "history view has a read in progress"))?;
            if reader.fence != fence {
                return Err(reset());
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
        self.read_logged(open, None)
    }

    pub fn read_logged(
        self,
        open: impl FnOnce(HistoryOpenLimits) -> Result<Box<dyn HistoryPageSource>, HistoryPageError>,
        logger: Option<&octarium_logging::Logger>,
    ) -> Result<SessionHistoryPage, BackendError> {
        self.fence.validate()?;
        let older = self.before.is_some();
        let native_error = |stage, error: HistoryPageError| {
            let cause = match &error {
                HistoryPageError::ResetRequired => "source_changed",
                HistoryPageError::ScanLimit => "scan_limit",
                HistoryPageError::OversizedEntry => "oversized",
                HistoryPageError::Catalog(
                    octarium_agent_protocol::AgentCatalogError::Unsupported,
                ) => "unsupported",
                HistoryPageError::Catalog(_) => "catalog",
                _ => "invalid",
            };
            if let Some(logger) = logger {
                logger.emit(
                    &octarium_telemetry::HISTORY_PAGE_READ,
                    &octarium_logging::LogContext::new(),
                    |fields| {
                        fields
                            .label("stage", stage)
                            .label("cause", cause)
                            .boolean("older", older);
                    },
                );
            }
            map_error(error)
        };
        let now = Instant::now();
        let (id, cursor, reader) = if let Some((id, cursor)) = self.before {
            let mut state = self.owner.0.lock().map_err(|_| reset())?;
            let slot = state.views.get_mut(&id).ok_or_else(reset)?;
            if now.saturating_duration_since(slot.touched) >= TTL {
                return Err(reset());
            }
            slot.touched = now;
            (id, Some(cursor), slot.reader.clone())
        } else {
            // Bounded catalog opening is intentionally off the service thread.
            let source =
                open(HistoryOpenLimits::default()).map_err(|error| native_error("open", error))?;
            let mut state = self.owner.0.lock().map_err(|_| reset())?;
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
                            refusal(ErrorCode::Busy, "history readers are in use")
                        })?)
                        .expect("selected reader"),
                )
            } else {
                None
            };
            state.next = state.next.checked_add(1).ok_or_else(reset)?;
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
        let mut view = reader
            .try_lock()
            .map_err(|_| refusal(ErrorCode::Busy, "history view has a read in progress"))?;
        if view.fence != self.fence {
            return Err(reset());
        }
        view.fence.validate()?;
        let before = cursor
            .map(|cursor| view.cursors.get(&cursor).cloned().ok_or_else(reset))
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
                        HistoryPageError::AnchorNotFound
                        | HistoryPageError::ScanLimit
                        | HistoryPageError::Catalog(AgentCatalogError::Unsupported),
                    ) => view.source.read(None, HistoryPageLimits::default()),
                    other => other,
                }
            }
            _ => view
                .source
                .read(before.as_ref(), HistoryPageLimits::default()),
        }
        .map_err(|error| native_error("read", error))?;
        // Defense against a buggy adapter: never publish a page beyond the port
        // limits. This checks the result; native adapters must bound work BEFORE allocation.
        let limits = HistoryPageLimits::default();
        if page.entries.len() > limits.max_entries()
            || page.source_bytes > limits.max_bytes()
            || page.scanned_bytes > limits.max_scan_bytes()
        {
            return Err(refusal(
                ErrorCode::Oversized,
                "history adapter exceeded its page budget",
            ));
        }
        view.fence.validate()?;
        let next_older = if let Some(next) = page.next_older {
            view.next_cursor = view.next_cursor.checked_add(1).ok_or_else(reset)?;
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
        if let Some(slot) = self.owner.0.lock().map_err(|_| reset())?.views.get_mut(&id) {
            slot.touched = Instant::now();
        }
        if let Some(logger) = logger {
            logger.emit(
                &octarium_telemetry::HISTORY_PAGE_READ,
                &octarium_logging::LogContext::new(),
                |fields| {
                    fields
                        .label("stage", "complete")
                        .label("cause", "none")
                        .boolean("older", older)
                        .unsigned("entries", page.entries.len() as u64)
                        .unsigned("source_bytes", page.source_bytes as u64)
                        .unsigned("scanned_bytes", page.scanned_bytes as u64);
                },
            );
        }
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
