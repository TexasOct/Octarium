//! Saved-history paging for one observed session.
//!
//! The controller owns the page cursor and the bounded saved-history prefix;
//! the message projector joins that prefix to the live snapshot, so a page
//! never becomes execution authority or an alternate transcript.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

use octarium_api::{
    BackendError, BackendHandle, ErrorCode, Query, QueryResult, RequestHandle, RequestPoll,
    ServiceId, SessionHistoryPage, SessionKey, Wake,
    snapshots::{SessionSnapshot, ViewportSource},
};
use octarium_domain::session::history::SessionEntry;
use octarium_logging::Logger;
use octarium_ui_message::{
    navigation::{Navigation, NavigationIntent, NavigationView, ViewportSample},
    rows::TranscriptRow,
    transcripts::{CapturedViewport, HistoryJoin, Transcripts},
};

mod admission;
mod logging;
use admission::{AdmissionError, MAX_WINDOW_ENTRIES, checked_entries};
#[cfg(test)]
mod tests;

/// One failed retriable attempt is retried after this delay. It is a dispatch
/// cadence, not a timer: a waiting lane is admitted by the next command pass
/// that observes the due instant.
const RETRY_DELAY: Duration = Duration::from_millis(150);
/// Wait only briefly for `read_state.latest` when restoring a bookmark, so
/// sessions without a persisted read-state cursor do not stall for 2 seconds.
const READ_STATE_GRACE: Duration = Duration::from_millis(150);
/// Bound retry admissions in one command pass so many overdue lanes cannot
/// monopolize the backend queue. Remaining due lanes wait for the next pass.
const MAX_RETRY_ADMISSIONS: usize = 4;
/// Default maximum entries per evicted newer chunk (half of the 512-entry
/// page budget so an anchored reload overlaps the retained tail).
const DEFAULT_NEWER_CHUNK_ENTRIES: usize = 256;
/// Safety cap on tracked newer-chunk anchors for one sliding lane.
const MAX_NEWER_CHUNKS: usize = 4096;

/// Direction of one saved-history page request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryRequest {
    Tail,
    Older,
    Newer,
}

/// One evicted newer slice recorded when sliding upward at the window cap.
/// `anchor` is the exclusive upper native entry ID immediately following this
/// slice (`read_tail_before(anchor)` reads strictly older than `anchor`).
#[derive(Clone, Debug, PartialEq, Eq)]
struct NewerChunk {
    anchor: Option<String>,
    expected_first: Option<String>,
    expected_last: Option<String>,
    /// Newest verified active-branch `(id, parent_id)` inside this chunk at
    /// eviction time, used to advance the projector seed when sliding back down.
    verified_leaf: Option<(String, Option<String>)>,
}

/// Local read admission for one lane. A lane owns at most one receipt or one
/// scheduled retry, so loading is derived instead of stored separately.
enum ReadState {
    Idle,
    InFlight {
        request: RequestHandle<QueryResult>,
        generation: u64,
        revision: u64,
        retry_spent: bool,
        direction: HistoryRequest,
    },
    Waiting {
        due: Instant,
        generation: u64,
        direction: HistoryRequest,
        retry_spent: bool,
    },
}

impl ReadState {
    fn loading(&self) -> bool {
        !matches!(self, Self::Idle)
    }
}

/// Monotonic time seam for retry scheduling.
struct Clock(Arc<dyn Fn() -> Instant + Send + Sync>);

impl Default for Clock {
    fn default() -> Self {
        Self(Arc::new(Instant::now))
    }
}

impl Clock {
    fn now(&self) -> Instant {
        (self.0)()
    }
}

/// Structural projection metadata used only to suppress duplicate diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ProjectionSummary {
    namespace: u64,
    pages: u64,
    entries: u64,
    rows: u64,
    join: HistoryJoin,
}

/// One saved-history lane. `next_older` is a service-issued continuation; it
/// is never interpreted locally and never survives a service/incarnation swap.
struct PagedSession {
    key: SessionKey,
    restore: BookmarkRestore,
    around: Option<Around>,
    service: ServiceId,
    incarnation: u64,
    source_file: Option<std::path::PathBuf>,
    identity: u64,
    entries: Vec<SessionEntry>,
    view: Option<String>,
    join: HistoryJoin,
    revision: u64,
    read: ReadState,
    next_older: Option<String>,
    /// Older entries were evicted from the front while sliding downward, so
    /// scrolling back up must reopen anchored at the second retained entry.
    older_evicted: bool,
    /// Stack of evicted newer slices (top = immediately newer than `entries.last()`).
    newer_anchors: Vec<NewerChunk>,
    /// Largest page entry count observed from this adapter; sizes newer chunks
    /// so reloads overlap the retained tail.
    observed_page_entries: usize,
    /// Verified leaf checkpoint restored by a newer-page install, applied to
    /// `Transcripts` on the next projection.
    pending_newer_leaf: Option<(String, Option<String>)>,
    tail_available: bool,
    tail_anchor: Option<String>,
    stale: bool,
    error: Option<BackendError>,
    pages: u64,
    rows: Arc<Vec<TranscriptRow>>,
    /// Published reading namespace. Kept separately from `rows` so Follow
    /// remains valid across a JumpLatest splice before reprojection finishes.
    namespace: u64,
    navigation: NavigationView,
    viewport: Option<ViewportSample>,
    excerpt: Option<CapturedViewport>,
    excerpt_source: Option<ViewportSource>,
    viewport_ready: bool,
    /// A fresh detail baseline does not revalidate an older paged prefix.
    excerpt_requires_fresh_pages: bool,
    /// An explicit action fences older samples. A measurement cannot advance
    /// the command watermark, even when it arrives ahead of the next command.
    navigation_sequence: u64,
    viewport_sequence: u64,
    /// Sequence watermarks captured at `park()`, so returning to a parked
    /// session still permits bookmark restore until new interaction occurs.
    parked_navigation_sequence: u64,
    parked_viewport_sequence: u64,
    /// A JumpLatest cleared the prefix but the projector has not republished
    /// the replacement namespace yet. Viewport intents in this window carry
    /// row ids from the discarded source and must not pin the new tail.
    jump_pending: bool,
    summary: Option<ProjectionSummary>,
}

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum RestoreEnd {
    #[default]
    Open,
    Done,
    Invalid,
    TimedOut,
}

#[derive(Default)]
struct BookmarkRestore {
    end: RestoreEnd,
    started: Option<Instant>,
    deadline: Option<Instant>,
    retry_at: Option<Instant>,
    delay: Option<Duration>,
}
impl BookmarkRestore {
    fn backoff(&mut self, now: Instant) {
        let delay = self
            .delay
            .map_or(RETRY_DELAY, |d| (d * 2).min(Duration::from_millis(600)));
        self.retry_at = Some(now + delay);
        self.delay = Some(delay);
    }
}

struct Around {
    request: RequestHandle<QueryResult>,
    backend: BackendHandle,
    capture: Arc<CapturedViewport>,
}

impl Drop for Around {
    fn drop(&mut self) {
        // Cancellation is best effort. The original backend retains custody of an
        // already-executing read; no returned page can reach a replacement view.
        if matches!(self.request.try_poll(), Ok(RequestPoll::Pending)) {
            let _ = self.backend.cancel(self.request.id());
        }
    }
}

impl PagedSession {
    fn new(key: SessionKey, service: ServiceId, incarnation: u64, identity: u64) -> Self {
        Self {
            key,
            service,
            incarnation,
            source_file: None,
            identity,
            entries: Vec::new(),
            view: None,
            join: HistoryJoin::NoBoundary,
            revision: 0,
            read: ReadState::Idle,
            next_older: None,
            older_evicted: false,
            newer_anchors: Vec::new(),
            observed_page_entries: 0,
            pending_newer_leaf: None,
            tail_available: false,
            tail_anchor: None,
            stale: false,
            error: None,
            pages: 0,
            restore: BookmarkRestore::default(),
            around: None,
            rows: Arc::default(),
            namespace: 0,
            navigation: NavigationView::default(),
            viewport: None,
            excerpt: None,
            excerpt_source: None,
            viewport_ready: false,
            excerpt_requires_fresh_pages: false,
            navigation_sequence: 0,
            viewport_sequence: 0,
            parked_navigation_sequence: 0,
            parked_viewport_sequence: 0,
            jump_pending: false,
            summary: None,
        }
    }

    fn has_older(&self) -> bool {
        if self.pages == 0 {
            self.tail_available
        } else {
            self.next_older.is_some() || self.older_evicted || (self.stale && self.tail_available)
        }
    }

    fn has_newer(&self) -> bool {
        self.pages > 0 && !self.newer_anchors.is_empty()
    }

    fn newer_chunk_limit(&self) -> usize {
        if self.observed_page_entries > 0 {
            (self.observed_page_entries / 2).clamp(1, DEFAULT_NEWER_CHUNK_ENTRIES)
        } else {
            DEFAULT_NEWER_CHUNK_ENTRIES
        }
    }

    fn update_tail(&mut self, snapshot: &SessionSnapshot) {
        self.tail_available = tail_available(snapshot);
        self.tail_anchor = self
            .tail_available
            .then(|| oldest_native_boundary(snapshot))
            .flatten()
            .filter(|meta| meta.parent_id.is_some())
            .and_then(|meta| meta.id.clone());
        if self.pages == 0 && !self.tail_available {
            self.read = ReadState::Idle;
            self.error = None;
            self.stale = false;
        }
    }

    fn install_page(&mut self, page: SessionHistoryPage, tail: bool) -> Result<(), BackendError> {
        self.install_older_page(page, tail, &[], |_| None)
    }

    fn install_older_page(
        &mut self,
        page: SessionHistoryPage,
        tail: bool,
        protected: &[String],
        verified_leaf: impl Fn(&[SessionEntry]) -> Option<(String, Option<String>)>,
    ) -> Result<(), BackendError> {
        if page.session != self.key
            || page.service != self.service
            || page.incarnation != self.incarnation
        {
            return Err(BackendError::new(
                ErrorCode::ReadFailed,
                "history page belongs to another session, service or incarnation",
            ));
        }
        let anchored_reopen = tail || (self.older_evicted && self.next_older.is_none());
        if !anchored_reopen && self.view.as_ref().is_some_and(|view| *view != page.view) {
            return Err(reset_required());
        }

        let incoming = checked_entries(page.entries.iter()).map_err(admission_error)?;
        let recovering = anchored_reopen && !self.entries.is_empty();
        // A fresh view may reuse native IDs after a rewrite. Proof requires
        // an identical retained record, not merely an incoming parent ID.
        let old_ids: HashSet<_> = self
            .entries
            .iter()
            .filter_map(|entry| entry.meta.id.as_deref())
            .collect();
        let overlap = incoming.iter().position(|entry| {
            entry
                .meta
                .id
                .as_deref()
                .is_some_and(|id| old_ids.contains(id))
        });
        if recovering
            && !overlap.is_some_and(|index| self.entries.first() == Some(&incoming[index]))
        {
            return Err(reset_required());
        }
        let prepend = overlap.unwrap_or(incoming.len());
        let shared_suffix = &incoming[prepend..];
        if !self.entries.starts_with(shared_suffix) {
            return Err(if recovering {
                reset_required()
            } else {
                admission_error(AdmissionError::Disconnected)
            });
        }
        if !anchored_reopen
            && page.next_older.is_some()
            && (prepend == 0 || page.next_older == self.next_older)
        {
            return Err(admission_error(AdmissionError::Disconnected));
        }
        // Sliding window: when prepending older entries exceeds the window
        // ceiling, evict the excess from the newer end and record exclusive
        // anchors so downward scrolling can slide back through those entries.
        let prepend_slice = &incoming[..prepend];
        let total = prepend_slice.len().saturating_add(self.entries.len());
        let evict_newer = total.saturating_sub(MAX_WINDOW_ENTRIES);
        let keep_old = self.entries.len().saturating_sub(evict_newer);
        let next_entries = checked_entries(prepend_slice.iter().chain(&self.entries[..keep_old]))
            .map_err(admission_error)?;
        protect_anchor(&self.entries, &next_entries, protected)?;
        if !incoming.is_empty() {
            self.observed_page_entries = self.observed_page_entries.max(incoming.len());
        }
        if evict_newer > 0 {
            let evicted = &self.entries[keep_old..];
            let chunk_limit = self.newer_chunk_limit();
            let mut upper_anchor = self
                .newer_anchors
                .last()
                .and_then(|top| top.expected_first.clone())
                .or_else(|| self.tail_anchor.clone());
            let mut end = evicted.len();
            while end > 0 {
                let start = end.saturating_sub(chunk_limit);
                let chunk = &evicted[start..end];
                let expected_first = chunk.first().and_then(|entry| entry.meta.id.clone());
                let expected_last = chunk.last().and_then(|entry| entry.meta.id.clone());
                if self.newer_anchors.len() < MAX_NEWER_CHUNKS {
                    self.newer_anchors.push(NewerChunk {
                        anchor: upper_anchor,
                        expected_first: expected_first.clone(),
                        expected_last,
                        verified_leaf: verified_leaf(chunk),
                    });
                }
                upper_anchor = expected_first;
                end = start;
            }
        }
        self.entries = next_entries;
        self.view = Some(page.view);
        self.pages = self.pages.saturating_add(1);
        self.revision = self.revision.saturating_add(1);
        self.invalidate_viewport();
        if tail {
            self.excerpt_requires_fresh_pages = false;
        }
        self.next_older = page.next_older;
        self.older_evicted = false;
        self.stale = false;
        Ok(())
    }

    fn install_newer_page(
        &mut self,
        page: SessionHistoryPage,
        protected: &[String],
    ) -> Result<bool, BackendError> {
        if page.session != self.key
            || page.service != self.service
            || page.incarnation != self.incarnation
        {
            return Err(BackendError::new(
                ErrorCode::ReadFailed,
                "history page belongs to another session, service or incarnation",
            ));
        }
        let Some(step) = self.newer_anchors.last().cloned() else {
            return Ok(false);
        };
        let incoming = checked_entries(page.entries.iter()).map_err(admission_error)?;
        if incoming.is_empty() {
            return Err(reset_required());
        }
        let old_ids: HashSet<_> = self
            .entries
            .iter()
            .filter_map(|entry| entry.meta.id.as_deref())
            .collect();
        let last_overlap = incoming.iter().rposition(|entry| {
            entry
                .meta
                .id
                .as_deref()
                .is_some_and(|id| old_ids.contains(id))
        });
        let Some(last_overlap) = last_overlap else {
            // If an adapter returned a short strict suffix of this chunk without
            // reaching our retained tail, narrow the top anchor and retry once.
            let split_id = incoming.first().and_then(|entry| entry.meta.id.clone());
            let matches_end = step.expected_last.is_none()
                || incoming.last().and_then(|entry| entry.meta.id.as_deref())
                    == step.expected_last.as_deref();
            if matches_end
                && let Some(split) = split_id
                && step.expected_first.as_deref() != Some(split.as_str())
                && step.anchor.as_deref() != Some(split.as_str())
                && self.newer_anchors.len() < MAX_NEWER_CHUNKS
            {
                if let Some(top) = self.newer_anchors.last_mut() {
                    top.expected_first = Some(split.clone());
                }
                self.newer_anchors.push(NewerChunk {
                    anchor: Some(split),
                    expected_first: step.expected_first,
                    expected_last: None,
                    verified_leaf: None,
                });
                self.observed_page_entries = incoming.len();
                return Ok(true);
            }
            return Err(reset_required());
        };
        let shared_prefix = &incoming[..=last_overlap];
        let matched = if shared_prefix.len() > self.entries.len() {
            shared_prefix.ends_with(&self.entries)
        } else {
            self.entries.ends_with(shared_prefix)
        };
        if !matched {
            return Err(reset_required());
        }
        let append_slice = &incoming[last_overlap + 1..];
        if append_slice.is_empty() {
            // A newer reply that only repeats our boundary cannot advance it.
            return Err(reset_required());
        }
        let total = self.entries.len().saturating_add(append_slice.len());
        let evict_older = total.saturating_sub(MAX_WINDOW_ENTRIES);
        let next_entries = checked_entries(self.entries[evict_older..].iter().chain(append_slice))
            .map_err(admission_error)?;
        protect_anchor(&self.entries, &next_entries, protected)?;
        let restored_leaf = step.verified_leaf.filter(|(leaf_id, leaf_parent)| {
            next_entries.iter().any(|entry| {
                entry.meta.id.as_deref() == Some(leaf_id.as_str())
                    && entry.meta.parent_id == *leaf_parent
            })
        });
        self.entries = next_entries;
        self.newer_anchors.pop();
        if self.newer_anchors.is_empty()
            && let Some(live_anchor) = self.tail_anchor.as_deref()
            && step.anchor.as_deref() != Some(live_anchor)
            && !self
                .entries
                .iter()
                .any(|entry| entry.meta.id.as_deref() == Some(live_anchor))
        {
            self.newer_anchors.push(NewerChunk {
                anchor: Some(live_anchor.to_owned()),
                expected_first: None,
                expected_last: None,
                verified_leaf: None,
            });
        }
        if evict_older > 0 {
            self.older_evicted = true;
            self.next_older = None;
            self.view = None;
        }
        if restored_leaf.is_some() {
            self.pending_newer_leaf = restored_leaf;
        }
        self.pages = self.pages.saturating_add(1);
        self.revision = self.revision.saturating_add(1);
        self.invalidate_viewport();
        self.stale = false;
        Ok(false)
    }

    fn clear_measurement(&mut self) {
        self.viewport = None;
        self.excerpt = None;
        self.excerpt_source = None;
    }

    fn invalidate_viewport(&mut self) {
        self.clear_measurement();
        self.viewport_ready = false;
    }

    #[cfg(test)]
    fn apply_page(&mut self, page: SessionHistoryPage) -> Result<(), BackendError> {
        self.install_page(page, self.pages == 0)
    }
}

/// Publication of one lane's paging state to the row owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PagingView {
    pub pages: usize,
    pub has_older: bool,
    pub has_newer: bool,
    pub loading: bool,
    pub loading_tail: bool,
    pub loading_newer: bool,
    pub stale: bool,
    pub error: Option<ErrorCode>,
    /// Content revision; changes on every installed page and JumpLatest.
    pub revision: u64,
}

/// Controller-owned paging state, one lane per observed session.
pub(super) struct HistoryPager {
    sessions: HashMap<SessionKey, PagedSession>,
    transcripts: Transcripts,
    next_identity: u64,
    logger: Option<Logger>,
    wake: Option<Wake>,
    clock: Clock,
}

impl Default for HistoryPager {
    fn default() -> Self {
        Self {
            sessions: HashMap::new(),
            transcripts: Transcripts::with_viewport_capture(),
            next_identity: 0,
            logger: None,
            wake: None,
            clock: Clock::default(),
        }
    }
}

impl HistoryPager {
    pub(super) fn with_logger(mut self, logger: Option<Logger>) -> Self {
        self.logger = logger;
        self
    }

    pub(super) fn with_wake(mut self, wake: Option<Wake>) -> Self {
        self.wake = wake;
        self
    }

    /// Replace the retry clock in tests. Production uses `Instant::now`.
    #[cfg(test)]
    pub(super) fn set_clock(&mut self, now: impl Fn() -> Instant + Send + Sync + 'static) {
        self.clock = Clock(Arc::new(now));
    }

    /// Admit one older-page request for `key`. The first call opens the frozen
    /// tail; later calls continue from the service-issued cursor. A repeated
    /// call while an attempt or scheduled retry is live is a no-op, not a
    /// second episode. `generation` is the dispatching connection fence; a
    /// scheduled retry is only admitted while that fence is still current.
    #[cfg(test)]
    pub(super) fn request(
        &mut self,
        backend: &BackendHandle,
        service: &ServiceId,
        snapshot: &SessionSnapshot,
        generation: u64,
        reload_tail: bool,
    ) -> Result<(), BackendError> {
        self.request_direction(
            backend,
            service,
            snapshot,
            generation,
            if reload_tail {
                HistoryRequest::Tail
            } else {
                HistoryRequest::Older
            },
        )
    }

    pub(super) fn request_direction(
        &mut self,
        backend: &BackendHandle,
        service: &ServiceId,
        snapshot: &SessionSnapshot,
        generation: u64,
        requested: HistoryRequest,
    ) -> Result<(), BackendError> {
        let key = &snapshot.key;
        let incarnation = opening_incarnation(snapshot);
        if let Some(previous) = self.sessions.get(key)
            && (previous.service != *service || previous.incarnation != incarnation)
        {
            let reason = if previous.service != *service {
                "service"
            } else {
                "incarnation"
            };
            logging::lane_replaced(
                self.logger.as_ref(),
                &previous.service,
                key,
                reason,
                previous.incarnation,
                previous.identity,
            );
            self.transcripts.remove(key);
            self.sessions.remove(key);
        }
        if !self.sessions.contains_key(key) {
            let identity = self.next_identity;
            self.next_identity = self.next_identity.saturating_add(1);
            self.sessions.insert(
                key.clone(),
                PagedSession::new(key.clone(), service.clone(), incarnation, identity),
            );
            logging::lane_opened(self.logger.as_ref(), service, key, incarnation, identity);
        }
        let session = self
            .sessions
            .get_mut(key)
            .expect("paging lane inserted above");
        session.update_tail(snapshot);
        let direction = match requested {
            HistoryRequest::Newer => HistoryRequest::Newer,
            HistoryRequest::Tail => HistoryRequest::Tail,
            HistoryRequest::Older => {
                if session.stale || session.pages == 0 {
                    HistoryRequest::Tail
                } else {
                    HistoryRequest::Older
                }
            }
        };
        if session.read.loading() {
            return Ok(());
        }
        match direction {
            HistoryRequest::Newer if !session.has_newer() => return Ok(()),
            HistoryRequest::Older if !session.has_older() => return Ok(()),
            HistoryRequest::Tail if session.pages == 0 && !session.tail_available => return Ok(()),
            _ => {}
        }
        admit_page(
            self.logger.as_ref(),
            self.wake.as_ref(),
            backend,
            session,
            generation,
            direction,
            false,
            self.clock.now(),
        )
    }

    /// Admit due scheduled retries after the command pass has applied its
    /// navigation, so JumpLatest or a lane replacement can cancel one first.
    /// Only an unchanged generation, published model, backend identity and
    /// opening incarnation are allowed to retry. Invalid waiting states become
    /// idle without an error or a resubmission.
    pub(super) fn advance_retries(
        &mut self,
        generation: u64,
        published: u64,
        backend: Option<&BackendHandle>,
        snapshots: &HashMap<SessionKey, Arc<SessionSnapshot>>,
    ) -> Vec<SessionKey> {
        let now = self.clock.now();
        let Self {
            sessions,
            logger,
            wake,
            ..
        } = self;
        let logger = logger.as_ref();
        let wake = wake.as_ref();
        let mut affected = Vec::new();
        let mut admitted = 0;
        for (key, session) in sessions.iter_mut() {
            let ReadState::Waiting {
                due,
                generation: waiting_generation,
                direction,
                retry_spent,
            } = session.read
            else {
                continue;
            };
            let current = waiting_generation == generation
                && generation == published
                && backend.is_some_and(|backend| backend.identity() == session.service)
                && snapshots.get(key).is_some_and(|snapshot| {
                    opening_incarnation(snapshot) == session.incarnation
                        && match direction {
                            HistoryRequest::Newer => session.has_newer(),
                            HistoryRequest::Tail | HistoryRequest::Older => {
                                session.pages > 0 || tail_available(snapshot)
                            }
                        }
                });
            if !current {
                session.read = ReadState::Idle;
                affected.push(key.clone());
                continue;
            }
            if due > now || admitted >= MAX_RETRY_ADMISSIONS {
                continue;
            }
            admitted += 1;
            let backend = backend.expect("a current retry has a backend");
            session.update_tail(&snapshots[key]);
            // Admit with the waiting episode's `retry_spent` budget so
            // multi-chunk narrowing and silent re-anchoring keep their retry.
            let _ = admit_page(
                logger,
                wake,
                backend,
                session,
                generation,
                direction,
                retry_spent,
                now,
            );
            affected.push(key.clone());
        }
        affected
    }

    /// Keys with an in-flight request, so a projection pass can observe them
    /// without polling every retained session.
    pub(super) fn pending(&self) -> Vec<SessionKey> {
        self.sessions
            .iter()
            .filter(|(_, session)| matches!(session.read, ReadState::InFlight { .. }))
            .map(|(key, _)| key.clone())
            .collect()
    }

    /// Observe one lane's in-flight request. Returns true when a page was
    /// installed or a terminal error was observed, so the caller republishes.
    pub(super) fn poll_current(&mut self, key: &SessionKey, generation: u64) -> bool {
        let Some(session) = self.sessions.get_mut(key) else {
            return false;
        };
        if matches!(session.read, ReadState::InFlight {generation: dispatched, revision, ..}
            if dispatched != generation || revision != session.revision)
        {
            session.read = ReadState::Idle;
            return true;
        }
        self.poll_with(key, |request| request.try_poll())
    }

    #[cfg(test)]
    fn poll(&mut self, key: &SessionKey) -> bool {
        self.poll_with(key, |request| request.try_poll())
    }

    /// Observe the stored original with an injectable one-shot observer. The
    /// observer borrows that exact handle, so tests exercise the production
    /// transition without replacing a receipt or admitting another query.
    fn poll_with(
        &mut self,
        key: &SessionKey,
        poll: impl FnOnce(&RequestHandle<QueryResult>) -> Result<RequestPoll<QueryResult>, BackendError>,
    ) -> bool {
        let Self {
            sessions,
            transcripts,
            logger,
            clock,
            wake,
            ..
        } = self;
        let Some(session) = sessions.get_mut(key) else {
            return false;
        };
        let ReadState::InFlight {
            request,
            generation,
            retry_spent,
            direction,
            ..
        } = &session.read
        else {
            return false;
        };
        let polled = match poll(request) {
            Ok(RequestPoll::Pending) => return false,
            Ok(RequestPoll::Ready(result)) => result,
            // Observation lock contention is not this operation's outcome.
            // Keep the receipt; the 16 ms worker poll retries the same handle.
            Err(error) if error.code == ErrorCode::Busy => return false,
            Err(error) => Err(error),
        };
        let generation = *generation;
        let retry_spent = *retry_spent;
        let direction = *direction;
        session.read = ReadState::Idle;
        match polled {
            Ok(QueryResult::SessionHistoryPage(page)) => {
                let received = page.entries.len() as u64;
                let source_bytes = page.source_bytes;
                let scanned_bytes = page.scanned_bytes;
                let protected = session
                    .navigation
                    .anchor
                    .map_or_else(Vec::new, |anchor| transcripts.entry_ids(key, &[anchor.row]));
                let install = match direction {
                    HistoryRequest::Newer => {
                        session.install_newer_page((*page).clone(), &protected)
                    }
                    HistoryRequest::Tail | HistoryRequest::Older => session
                        .install_older_page(
                            (*page).clone(),
                            direction == HistoryRequest::Tail,
                            &protected,
                            |chunk| transcripts.newest_verified_in(key, chunk),
                        )
                        .map(|()| false),
                };
                match install {
                    Ok(true) => {
                        session.read = ReadState::Waiting {
                            due: clock.now(),
                            generation,
                            direction,
                            retry_spent: false,
                        };
                        session.error = None;
                        if let Some(wake) = wake.as_ref() {
                            wake();
                        }
                        true
                    }
                    Ok(false) => {
                        session.error = None;
                        logging::page_installed(
                            logger.as_ref(),
                            &session.service,
                            &session.key,
                            session.incarnation,
                            logging::PageInstall {
                                received,
                                retained: session.entries.len() as u64,
                                source_bytes,
                                scanned_bytes,
                                pages: session.pages,
                                revision: session.revision,
                                has_older: session.has_older(),
                            },
                        );
                        true
                    }
                    Err(error)
                        if direction == HistoryRequest::Older
                            && !retry_spent
                            && !session.entries.is_empty()
                            && error.code == ErrorCode::HistoryResetRequired =>
                    {
                        // Silently re-anchor against the current oldest entry
                        // instead of exposing cursor/view invalidation to the UI.
                        session.read = ReadState::Waiting {
                            due: clock.now(),
                            generation,
                            direction: HistoryRequest::Tail,
                            retry_spent: true,
                        };
                        session.error = None;
                        if let Some(wake) = wake.as_ref() {
                            wake();
                        }
                        true
                    }
                    Err(error) => {
                        logging::page_failed(
                            logger.as_ref(),
                            &session.service,
                            &session.key,
                            session.incarnation,
                            "adopt",
                            Some(error.code),
                        );
                        session.stale |= error.code == ErrorCode::HistoryResetRequired;
                        session.error = Some(error);
                        true
                    }
                }
            }
            Ok(_) => {
                let error = BackendError::new(
                    ErrorCode::ReadFailed,
                    "history query returned an unexpected result",
                );
                logging::page_failed(
                    logger.as_ref(),
                    &session.service,
                    &session.key,
                    session.incarnation,
                    "unexpected_result",
                    Some(error.code),
                );
                session.error = Some(error);
                true
            }
            Err(error)
                if direction == HistoryRequest::Older
                    && !retry_spent
                    && !session.entries.is_empty()
                    && error.code == ErrorCode::HistoryResetRequired =>
            {
                // The reader cursor expired or the source appended a new entry:
                // silently reopen anchored at the oldest retained entry while
                // keeping the lane loading with no user-visible disruption.
                session.read = ReadState::Waiting {
                    due: clock.now(),
                    generation,
                    direction: HistoryRequest::Tail,
                    retry_spent: false,
                };
                session.error = None;
                if let Some(wake) = wake.as_ref() {
                    wake();
                }
                true
            }
            Err(error)
                if !retry_spent
                    && (retryable(error.code)
                        || (error.code == ErrorCode::HistoryResetRequired
                            && matches!(
                                direction,
                                HistoryRequest::Tail | HistoryRequest::Newer
                            ))) =>
            {
                // The failed attempt is not the operation's outcome yet. Stay
                // loading and publish neither an error nor a page failure.
                session.read = ReadState::Waiting {
                    due: clock.now() + RETRY_DELAY,
                    generation,
                    direction,
                    retry_spent: true,
                };
                session.error = None;
                true
            }
            Err(error) => {
                logging::page_failed(
                    logger.as_ref(),
                    &session.service,
                    &session.key,
                    session.incarnation,
                    "poll",
                    Some(error.code),
                );
                session.stale |= error.code == ErrorCode::HistoryResetRequired;
                session.error = Some(error);
                true
            }
        }
    }

    /// Presentation locale is a rendering input, not a reader generation.
    pub(super) fn set_locale(
        &mut self,
        locale: octarium_domain::settings::locale::SupportedLocale,
    ) -> bool {
        self.transcripts.set_locale(locale)
    }

    /// Verified ancestry join for the projected prefix.
    pub fn join(&self, key: &SessionKey) -> Option<HistoryJoin> {
        self.sessions.get(key).map(|session| session.join)
    }

    /// Published navigation state for one reading.
    pub(super) fn navigation(&self, key: &SessionKey) -> Option<NavigationView> {
        self.sessions.get(key).map(|session| session.navigation)
    }

    pub(super) fn viewport(&self, key: &SessionKey) -> Option<&ViewportSample> {
        self.sessions.get(key)?.viewport.as_ref()
    }

    pub(super) fn excerpt(&self, key: &SessionKey) -> Option<&CapturedViewport> {
        let session = self.sessions.get(key)?;
        (!session.stale)
            .then_some(session.excerpt.as_ref())
            .flatten()
    }

    pub(super) fn bind_excerpt_source(
        &mut self,
        key: &SessionKey,
        detail: &SessionSnapshot,
        source: &ViewportSource,
    ) {
        if let Some(session) = self.sessions.get_mut(key)
            && session.pages > 0
            && !session.stale
            && !session.excerpt_requires_fresh_pages
            && session.service == source.service
            && detail.key == *key
            && let Some(capture) = &mut session.excerpt
            && let Some(latest) = &detail.read_state.latest
            && latest.session == *key
            && self
                .transcripts
                .proves_paged_entry(key, &capture.anchor.entry_id)
        {
            capture.bookmark = Some(octarium_api::MessageKey {
                entry_id: capture.anchor.entry_id.to_string(),
                ..latest.clone()
            });
            // No excerpt_source: page text is never a verified cold preview.
        }
        if let Some(session) = self.sessions.get_mut(key)
            && session.pages == 0
            && !session.stale
            && session.service == source.service
            && detail.key == *key
            && session
                .excerpt
                .as_ref()
                .is_some_and(|excerpt| excerpt.matches_detail(detail))
        {
            if let Some(capture) = &mut session.excerpt {
                capture.bookmark = capture.current_bookmark(detail);
            }
            session.excerpt_source = Some(source.clone());
        }
    }

    pub(super) fn resolve_viewport_anchor(
        &self,
        key: &SessionKey,
        capture: &CapturedViewport,
    ) -> Option<octarium_ui_message::navigation::ViewportAnchor> {
        let session = self.sessions.get(key)?;
        if session.pages != 0 || session.stale {
            return None;
        }
        self.transcripts.resolve_viewport_anchor(key, capture)
    }

    pub(super) fn resume_if_pristine(
        &mut self,
        key: &SessionKey,
        capture: &CapturedViewport,
        detail: &SessionSnapshot,
    ) -> bool {
        let Some(session) = self.sessions.get(key) else {
            return false;
        };
        if session.navigation_sequence != session.parked_navigation_sequence
            || session.viewport_sequence != session.parked_viewport_sequence
            || capture.following != Some(false)
            || capture.bookmark.is_none()
            || capture.bookmark != capture.current_bookmark(detail)
        {
            return false;
        }
        let Some(anchor) = self.resolve_viewport_anchor(key, capture) else {
            return false;
        };
        let nav = &mut self
            .sessions
            .get_mut(key)
            .expect("resolved same session")
            .navigation;
        nav.following = false;
        nav.anchor = Some(anchor);
        true
    }

    /// One total budget per visible restore. Poll the original receipt;
    /// never convert a cache miss into a traversal of all older pages.
    pub(super) fn resume_around(
        &mut self,
        key: &SessionKey,
        capture: &Arc<CapturedViewport>,
        detail: &SessionSnapshot,
        stamp: &ViewportSource,
        backend: &BackendHandle,
    ) -> bool {
        let Some(s) = self.sessions.get_mut(key) else {
            return false;
        };
        if s.navigation_sequence != s.parked_navigation_sequence
            || s.viewport_sequence != s.parked_viewport_sequence
            || s.service != stamp.service
            || s.incarnation != opening_incarnation(detail)
        {
            s.around = None;
            return false;
        }
        if s.restore.end != RestoreEnd::Open || capture.following != Some(false) || s.pages != 0 {
            return false;
        }
        let now = self.clock.now();
        let started = *s.restore.started.get_or_insert(now);
        let deadline = *s
            .restore
            .deadline
            .get_or_insert(now + Duration::from_secs(2));
        let Some(target) = &capture.bookmark else {
            s.restore.end = RestoreEnd::Invalid;
            return false;
        };
        if let Some(current) = &detail.read_state.latest
            && (current.session != *key
                || current.session != target.session
                || current.native_session != target.native_session
                || current.source_epoch != target.source_epoch)
        {
            s.around = None;
            s.restore.end = RestoreEnd::Invalid;
            return false;
        }
        if now >= deadline {
            s.around = None;
            s.restore.end = RestoreEnd::TimedOut;
            return false;
        }
        if detail.read_state.latest.is_none() {
            if now.duration_since(started) >= READ_STATE_GRACE {
                s.around = None;
                s.restore.end = RestoreEnd::Invalid;
                return false;
            }
            return true;
        }
        if s.restore.retry_at.is_some_and(|due| now < due) {
            return true;
        }
        if let Some(task) = s.around.take() {
            let page = match task.request.try_poll() {
                Ok(RequestPoll::Pending)
                | Err(BackendError {
                    code: ErrorCode::Busy,
                    ..
                }) => {
                    s.around = Some(task);
                    return true;
                }
                Ok(RequestPoll::Ready(Ok(QueryResult::SessionHistoryPage(page)))) => page,
                Ok(RequestPoll::Ready(Err(error))) if retryable(error.code) => {
                    s.restore.backoff(now);
                    return true;
                }
                _ => {
                    s.restore.end = RestoreEnd::Invalid;
                    return false;
                }
            };
            s.restore.end = RestoreEnd::Invalid; // Commit Done only after the target block resolves.
            let Some(meta) = page
                .entries
                .iter()
                .find(|e| e.meta.id.as_deref() == Some(task.capture.anchor.entry_id.as_ref()))
                .map(|e| e.meta.clone())
            else {
                return false;
            };
            // Validate block identity and geometry in a disposable projection
            // before committing a cursor or mutating the published reading.
            let mut candidate = Transcripts::with_viewport_capture();
            candidate.project_message_window(&s.service, detail, &[], (0, 0), s.identity);
            candidate.seed_bookmark(key, detail, &meta, s.identity.saturating_add(1));
            candidate.project_message_window(
                &s.service,
                detail,
                &page.entries,
                (s.revision.saturating_add(1), s.identity.saturating_add(1)),
                s.identity,
            );
            if candidate
                .resolve_viewport_anchor(key, &task.capture)
                .is_none()
                || s.pages != 0
                || s.install_page((*page).clone(), true).is_err()
            {
                return false;
            }
            self.transcripts
                .seed_bookmark(key, detail, &meta, s.identity.saturating_add(1));
            let service = s.service.clone();
            self.project(key, &service, detail);
            if let Some(anchor) = self.transcripts.resolve_viewport_anchor(key, &task.capture) {
                let s = self.sessions.get_mut(key).unwrap();
                s.navigation.following = false;
                s.navigation.anchor = Some(anchor);
                s.restore.end = RestoreEnd::Done;
            }
            return false;
        }
        match backend.query(Query::SessionHistoryAround {
            target: target.clone(),
        }) {
            Ok(request) => {
                if let Some(wake) = &self.wake {
                    let _ = request.notify_when_complete(wake.clone());
                }
                s.around = Some(Around {
                    request,
                    backend: backend.clone(),
                    capture: capture.clone(),
                });
                true
            }
            Err(e) if retryable(e.code) => {
                s.restore.backoff(now);
                true
            }
            Err(_) => {
                s.restore.end = RestoreEnd::Invalid;
                false
            }
        }
    }

    pub(super) fn bookmark_failed(&self, key: &SessionKey) -> bool {
        self.bookmark_failure(key).is_some()
    }

    pub(super) fn bookmark_failure(
        &self,
        key: &SessionKey,
    ) -> Option<octarium_ui_message::navigation::BookmarkFailure> {
        use octarium_ui_message::navigation::BookmarkFailure;
        match self.sessions.get(key)?.restore.end {
            RestoreEnd::Invalid => Some(BookmarkFailure::Unresolved),
            RestoreEnd::TimedOut => Some(BookmarkFailure::TimedOut),
            _ => None,
        }
    }

    pub(super) fn stamped_excerpt(
        &self,
        key: &SessionKey,
    ) -> Option<(&CapturedViewport, &ViewportSource)> {
        Some((
            self.excerpt(key)?,
            self.sessions.get(key)?.excerpt_source.as_ref()?,
        ))
    }

    /// Apply one fenced viewport/follow/jump request. Returns false for stale,
    /// foreign-namespace or unknown-row intents, which are not errors.
    pub(super) fn navigate(
        &mut self,
        key: &SessionKey,
        intent: NavigationIntent,
    ) -> Result<bool, BackendError> {
        let Some(session) = self.sessions.get_mut(key) else {
            return Ok(false);
        };
        if intent.sequence <= session.navigation_sequence {
            return Ok(false);
        }
        // Follow and JumpLatest are lane-level modes, not row references:
        // they stay valid across a JumpLatest namespace splice. Only Viewport
        // needs the published source identity and a live row set.
        if let Navigation::Viewport { projection, .. } = &intent.action
            && (intent.sequence <= session.viewport_sequence
                || !session.viewport_ready
                || session.jump_pending
                || intent.namespace != session.namespace
                || !projection.matches(&session.rows))
        {
            return Ok(false);
        }
        match intent.action {
            Navigation::JumpLatest => {
                session.around = None;
                session.restore.end = RestoreEnd::Done;
                // Far navigation discards the paged prefix; the next tail
                // request reopens the frozen window at the live boundary.
                let previous_namespace = session.namespace;
                let previous_pages = session.pages;
                let previous_entries = session.entries.len() as u64;
                session.read = ReadState::Idle;
                session.error = None;
                session.entries.clear();
                session.stale = false;
                session.view = None;
                session.pages = 0;
                session.next_older = None;
                session.older_evicted = false;
                session.newer_anchors.clear();
                session.observed_page_entries = 0;
                session.pending_newer_leaf = None;
                session.revision = session.revision.saturating_add(1);
                session.join = HistoryJoin::NoBoundary;
                session.jump_pending = true;
                session.excerpt_requires_fresh_pages = false;
                session.invalidate_viewport();
                session.navigation = NavigationView {
                    anchor: None,
                    following: true,
                    latest_revision: intent.sequence,
                };
                self.transcripts.release_history(key);
                logging::jump_latest(
                    self.logger.as_ref(),
                    &session.service,
                    &session.key,
                    session.incarnation,
                    intent.sequence,
                    previous_namespace,
                    previous_pages,
                    previous_entries,
                );
            }
            Navigation::Follow(following) => {
                session.around = None;
                session.restore.end = RestoreEnd::Done;
                let changed = session.navigation.following != following;
                session.navigation.following = following;
                if following {
                    session.navigation.anchor = None;
                }
                if changed {
                    session.clear_measurement();
                    logging::follow_changed(
                        self.logger.as_ref(),
                        &session.service,
                        &session.key,
                        session.incarnation,
                        following,
                        intent.sequence,
                    );
                }
            }
            Navigation::Viewport {
                sample, projection, ..
            } => {
                if sample.following != session.navigation.following
                    || !self.transcripts.accepts_viewport(key, &projection, &sample)
                {
                    return Ok(false);
                }
                // A retained page can still be shown after the page authority
                // is lost. It cannot contribute text to a new capture.
                session.excerpt_source = None;
                session.excerpt = (!session.stale && !session.excerpt_requires_fresh_pages)
                    .then(|| self.transcripts.capture_viewport(key, &projection, &sample))
                    .flatten();
                if !sample.following {
                    session.navigation.anchor = Some(sample.anchor);
                }
                session.viewport = Some(sample);
                session.viewport_sequence = intent.sequence;
                return Ok(true);
            }
        }
        session.navigation_sequence = intent.sequence;
        Ok(true)
    }

    /// Paging status for the row owner; `None` means this lane has not projected yet.
    pub(super) fn view(&self, key: &SessionKey) -> Option<PagingView> {
        let session = self.sessions.get(key)?;
        Some(PagingView {
            pages: session.pages as usize,
            has_older: session.has_older() || session.stale,
            has_newer: session.has_newer(),
            loading: session.read.loading(),
            loading_tail: matches!(
                session.read,
                ReadState::InFlight {
                    direction: HistoryRequest::Tail,
                    ..
                } | ReadState::Waiting {
                    direction: HistoryRequest::Tail,
                    ..
                }
            ),
            loading_newer: matches!(
                session.read,
                ReadState::InFlight {
                    direction: HistoryRequest::Newer,
                    ..
                } | ReadState::Waiting {
                    direction: HistoryRequest::Newer,
                    ..
                }
            ),
            stale: session.stale,
            error: session.error.as_ref().map(|error| error.code),
            revision: session.revision,
        })
    }

    /// Drop lanes and projected rows for sessions the caller no longer keeps.
    pub(super) fn retain(&mut self, live: &HashSet<SessionKey>) {
        let removed = self
            .sessions
            .keys()
            .filter(|key| !live.contains(*key))
            .cloned()
            .collect::<Vec<_>>();
        for key in removed {
            self.sessions.remove(&key);
            self.transcripts.remove(&key);
        }
    }

    pub(super) fn invalidate_viewport(&mut self, key: &SessionKey) {
        if let Some(session) = self.sessions.get_mut(key) {
            session.invalidate_viewport();
        }
    }

    pub(super) fn refresh_detail_source(&mut self, key: &SessionKey) {
        if let Some(session) = self.sessions.get_mut(key) {
            session.invalidate_viewport();
            // Keep ordinary paging and the parked display unchanged. An
            // excerpt must wait for a proven tail reopen or release of the prefix.
            session.excerpt_requires_fresh_pages = session.pages > 0;
        }
        self.transcripts.refresh_detail_source(key);
    }

    pub(super) fn park(&mut self, key: &SessionKey) {
        self.invalidate_viewport(key);
        if let Some(session) = self.sessions.get_mut(key) {
            session.read = ReadState::Idle;
            session.around = None;
            session.restore = BookmarkRestore::default();
            session.parked_navigation_sequence = session.navigation_sequence;
            session.parked_viewport_sequence = session.viewport_sequence;
        }
    }

    pub(super) fn forget(&mut self, key: &SessionKey) {
        self.sessions.remove(key);
        self.transcripts.remove(key);
    }

    pub(super) fn parked(
        &self,
        key: &SessionKey,
        service: &ServiceId,
    ) -> Option<(Arc<Vec<TranscriptRow>>, u64)> {
        let session = self.sessions.get(key)?;
        (session.service == *service && session.namespace != 0)
            .then(|| (session.rows.clone(), session.namespace))
    }

    /// A first file announcement is not proof of source replacement.
    pub(super) fn fence_source(&mut self, snapshot: &SessionSnapshot) {
        let previous = self
            .sessions
            .get(&snapshot.key)
            .and_then(|session| session.source_file.as_ref());
        if previous
            .zip(snapshot.summary.session_file.as_ref())
            .is_some_and(|(old, new)| old != new)
        {
            self.forget(&snapshot.key);
        }
    }

    /// An opening epoch fences I/O even when it is still the same reading.
    pub(super) fn fence_read(&mut self, snapshot: &SessionSnapshot) {
        let Some(session) = self.sessions.get_mut(&snapshot.key) else {
            return;
        };
        let incarnation = opening_incarnation(snapshot);
        if session.incarnation != incarnation {
            session.incarnation = incarnation;
            session.invalidate_viewport();
            session.read = ReadState::Idle;
            session.view = None;
            session.next_older = None;
            session.stale = session.pages > 0;
        }
    }

    /// Project the bounded saved-history prefix with the current live snapshot.
    pub(super) fn project(
        &mut self,
        key: &SessionKey,
        service: &ServiceId,
        snapshot: &SessionSnapshot,
    ) -> Option<(Arc<Vec<TranscriptRow>>, u64)> {
        let created = !self.sessions.contains_key(key);
        let incarnation = opening_incarnation(snapshot);
        if created {
            let identity = self.next_identity;
            self.next_identity = self.next_identity.checked_add(1)?;
            self.sessions.insert(
                key.clone(),
                PagedSession::new(key.clone(), service.clone(), incarnation, identity),
            );
            logging::lane_opened(self.logger.as_ref(), service, key, incarnation, identity);
        }
        let session = self.sessions.get_mut(key)?;
        if session.service != *service {
            return None;
        }
        if let Some(file) = &snapshot.summary.session_file {
            session.source_file = Some(file.clone());
        }
        session.update_tail(snapshot);
        let previous_summary = session.summary;
        let previous_join = session.join;
        let reader = if session.pages == 0 {
            0
        } else {
            session.identity.saturating_add(1)
        };
        if let Some(leaf) = session.pending_newer_leaf.take() {
            self.transcripts.advance_verified_leaf(key, leaf, reader);
        }
        let (rows, join) = self.transcripts.project_message_window(
            service,
            snapshot,
            &session.entries,
            // Exact overlap keeps this trail continuous across page installs.
            (session.revision, reader),
            session.identity,
        );
        session.join = join;
        if !session.stale && session.pages > 0 && matches!(join, HistoryJoin::Joined { .. }) {
            session.excerpt_requires_fresh_pages = false;
        }
        if session.pages > 0
            && join.is_detached()
            && session.newer_anchors.is_empty()
            && let Some(live_anchor) = session.tail_anchor.as_deref()
            && !session
                .entries
                .iter()
                .any(|entry| entry.meta.id.as_deref() == Some(live_anchor))
        {
            session.newer_anchors.push(NewerChunk {
                anchor: Some(live_anchor.to_owned()),
                expected_first: None,
                expected_last: None,
                verified_leaf: None,
            });
        }
        if !Arc::ptr_eq(&session.rows, &rows) {
            session.clear_measurement();
            if session
                .navigation
                .anchor
                .is_some_and(|anchor| !rows.iter().any(|row| row.id == anchor.row))
            {
                session.navigation.anchor = None;
            }
        }
        session.rows = rows.clone();
        let namespace = self
            .transcripts
            .reading_namespace(service, snapshot, session.identity);
        if session.namespace != 0 && session.namespace != namespace {
            // A replacement reading source invalidates row-indexed anchors.
            // Preserve the requested follow mode across the splice.
            session.navigation.anchor = None;
            session.clear_measurement();
        }
        session.namespace = namespace;
        session.jump_pending = false;
        session.viewport_ready = true;
        let summary = ProjectionSummary {
            namespace,
            pages: session.pages,
            entries: session.entries.len() as u64,
            rows: rows.len() as u64,
            join,
        };
        if join != previous_join && logging::join_is_degraded(join) {
            logging::join_degraded(
                self.logger.as_ref(),
                &session.service,
                &session.key,
                session.incarnation,
                join,
            );
        }
        if previous_summary != Some(summary) {
            logging::projected(
                self.logger.as_ref(),
                &session.service,
                &session.key,
                session.incarnation,
                summary,
                snapshot.transcript.sources,
                snapshot.transcript.stream,
            );
        }
        session.summary = Some(summary);
        Some((rows, namespace))
    }
}

fn tail_available(snapshot: &SessionSnapshot) -> bool {
    snapshot.reading_window.is_some_and(|window| {
        if window.timeline_start == 0 {
            if let Some(boundary) = oldest_native_boundary(snapshot) {
                if reaches_root_in_snapshot(snapshot, boundary) {
                    return false;
                }
            } else if !snapshot.conversation.timeline.iter().any(|item| {
                matches!(
                    item,
                    octarium_domain::TimelineItem::HistoryMessage(_)
                        | octarium_domain::TimelineItem::Compaction(_)
                )
            }) {
                // A brand-new live session (or empty timeline) with no clipped
                // items has no saved history before the visible window.
                return false;
            }
        }
        // The timeline can be clipped even without native metadata (e.g. an
        // unsupported adapter); that is not proof that it is complete.
        window.timeline_start > 0 || window.omitted_entries > 0
    })
}

fn reaches_root_in_snapshot(
    snapshot: &SessionSnapshot,
    boundary: &octarium_domain::session::history::EntryMeta,
) -> bool {
    let mut visited = HashSet::new();
    let mut current = Some(boundary);
    while let Some(meta) = current {
        let Some(parent) = meta.parent_id.as_deref() else {
            return true;
        };
        if let Some(id) = meta.id.as_deref()
            && !visited.insert(id)
        {
            return false;
        }
        current = snapshot
            .conversation
            .history_entries
            .iter()
            .find(|entry| entry.id.as_deref() == Some(parent));
    }
    false
}

fn oldest_native_boundary(
    snapshot: &SessionSnapshot,
) -> Option<&octarium_domain::session::history::EntryMeta> {
    use octarium_domain::TimelineItem;
    let id = snapshot
        .conversation
        .timeline
        .iter()
        .find_map(|item| match item {
            TimelineItem::Message(message) | TimelineItem::HistoryMessage(message) => {
                message.source_entry_id.as_deref()
            }
            TimelineItem::Compaction(compaction) => compaction.producer_id(),
            _ => None,
        })?;
    snapshot
        .conversation
        .history_entries
        .iter()
        .find(|meta| meta.id.as_deref() == Some(id))
}

#[cfg(test)]
pub(super) fn paging_snapshot(key: &SessionKey) -> SessionSnapshot {
    let mut snapshot = crate::controller::drafts::composer::test_snapshot(key);
    snapshot.reading_window = Some(octarium_api::snapshots::ReadingWindow {
        timeline_start: 5,
        omitted_entries: 5,
    });
    snapshot
}

fn opening_incarnation(snapshot: &SessionSnapshot) -> u64 {
    snapshot
        .opening
        .as_ref()
        .map(|opening| opening.incarnation)
        .unwrap_or_default()
}

fn retryable(code: ErrorCode) -> bool {
    matches!(code, ErrorCode::Busy | ErrorCode::QueueFull)
}

/// Admit one history page query for a lane. Initial and retried admissions
/// share this path so both use the same cursor, anchor and logging fields.
fn admit_page(
    logger: Option<&Logger>,
    wake: Option<&Wake>,
    backend: &BackendHandle,
    session: &mut PagedSession,
    generation: u64,
    direction: HistoryRequest,
    retry: bool,
    now: Instant,
) -> Result<(), BackendError> {
    let (before, anchor, direction_label) = match direction {
        HistoryRequest::Tail => (
            None,
            match session.entries.as_slice() {
                [] => session.tail_anchor.clone(),
                // Anchors are exclusive. Request before the first identified
                // record after `entries[0]` so the reopened page can prove the
                // first record is unchanged.
                [_, rest @ ..] => rest
                    .iter()
                    .find_map(|entry| entry.meta.id.clone())
                    .or_else(|| session.tail_anchor.clone()),
            },
            "tail",
        ),
        HistoryRequest::Older => {
            if let Some(cursor) = session.next_older.clone() {
                (Some(cursor), None, "older")
            } else if session.older_evicted {
                (
                    None,
                    session
                        .entries
                        .iter()
                        .skip(1)
                        .find_map(|entry| entry.meta.id.clone()),
                    "older",
                )
            } else {
                (None, None, "older")
            }
        }
        HistoryRequest::Newer => (
            None,
            session
                .newer_anchors
                .last()
                .and_then(|step| step.anchor.clone()),
            "newer",
        ),
    };
    let pages = session.pages;
    let entries = session.entries.len() as u64;
    let revision = session.revision;
    let strict_anchor =
        before.is_none() && anchor.is_some() && backend.supports_strict_history_anchor();
    match backend.query(Query::SessionHistoryPage {
        session: session.key.clone(),
        anchor,
        before,
        strict_anchor,
    }) {
        Ok(request) => {
            if let Some(wake) = wake {
                let _ = request.notify_when_complete(wake.clone());
            }
            session.read = ReadState::InFlight {
                request,
                generation,
                revision,
                retry_spent: retry,
                direction,
            };
            session.error = None;
            logging::page_requested(
                logger,
                &session.service,
                &session.key,
                session.incarnation,
                direction_label,
                pages,
                entries,
                revision,
                retry,
            );
            Ok(())
        }
        Err(error)
            if !retry
                && direction == HistoryRequest::Older
                && !session.entries.is_empty()
                && error.code == ErrorCode::HistoryResetRequired =>
        {
            session.read = ReadState::Waiting {
                due: now,
                generation,
                direction: HistoryRequest::Tail,
                retry_spent: false,
            };
            session.error = None;
            if let Some(wake) = wake {
                wake();
            }
            Ok(())
        }
        Err(error)
            if !retry
                && (retryable(error.code)
                    || (error.code == ErrorCode::HistoryResetRequired
                        && matches!(direction, HistoryRequest::Tail | HistoryRequest::Newer))) =>
        {
            session.read = ReadState::Waiting {
                due: now + RETRY_DELAY,
                generation,
                direction,
                retry_spent: true,
            };
            session.error = None;
            Ok(())
        }
        Err(error) => {
            session.read = ReadState::Idle;
            session.stale |= error.code == ErrorCode::HistoryResetRequired;
            session.error = Some(error.clone());
            logging::page_failed(
                logger,
                &session.service,
                &session.key,
                session.incarnation,
                "request",
                Some(error.code),
            );
            Err(error)
        }
    }
}

fn reset_required() -> BackendError {
    BackendError::new(
        ErrorCode::HistoryResetRequired,
        "history cannot be joined to the retained window; reload the tail or jump to latest",
    )
}

/// Never advance the cursor past the current committed viewport anchor.
fn protect_anchor(
    current: &[SessionEntry],
    next: &[SessionEntry],
    protected: &[String],
) -> Result<(), BackendError> {
    if protected.iter().any(|id| {
        current
            .iter()
            .any(|entry| entry.meta.id.as_ref() == Some(id))
            && !next.iter().any(|entry| entry.meta.id.as_ref() == Some(id))
    }) {
        return Err(BackendError::new(
            ErrorCode::Backpressure,
            "history slide would evict the reading anchor",
        ));
    }
    Ok(())
}

fn admission_error(error: AdmissionError) -> BackendError {
    BackendError::new(
        match error {
            AdmissionError::Backpressure => ErrorCode::Backpressure,
            AdmissionError::Invalid | AdmissionError::Disconnected => ErrorCode::ReadFailed,
        },
        match error {
            AdmissionError::Backpressure => "history page exceeds the retained window allowance",
            AdmissionError::Invalid => "history page is not a valid saved-history prefix",
            AdmissionError::Disconnected => {
                "history page does not connect to the retained viewport"
            }
        },
    )
}
