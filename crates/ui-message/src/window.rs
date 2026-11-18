//! One retained message-window state machine for saved-history admission.
//!
//! Transport pages are disposable input. This module owns the window's entries,
//! custody, observed proofs, reader continuity and viewport selection; it never
//! performs I/O and never logs. The worker keeps leases, request scheduling and
//! logging around these operations.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
};

use octarium_api::snapshots::SessionSnapshot;
use octarium_domain::{
    TimelineItem,
    session::history::{SessionEntry, SessionEntryKind},
};
use octarium_wire::conversation::WireSessionEntry;

/// Display retention is count-only. Payload size must not silently remove
/// messages; encoded sizes are telemetry, not admission limits.
pub const MAX_WINDOW_ENTRIES: usize = 4096;
pub const VIEWPORT_ENTRIES: usize = 1024;

/// Admission failure for one window operation. The caller maps this to a
/// product error code and never changes displayed payloads on failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdmissionError {
    Backpressure,
    Invalid,
    Disconnected,
}

/// What an older-page merge did with the candidate payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OlderRefill {
    Installed,
    Buffered,
    Remote,
}

/// The transport facts a window needs from its page owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowStatus {
    pub reader_revision: u64,
    pub has_pages: bool,
}

/// Retained window state for one published reading.
pub struct MessageWindow {
    identity: u64,
    content_revision: u64,
    reader_revision: u64,
    proof_reader: u64,
    /// A refreshed reader has not yet taken over the complete displayed range.
    bridging: bool,
    admission_error: Option<AdmissionError>,
    entries: Arc<Vec<SessionEntry>>,
    encoded_bytes: usize,
    pinned_entries: Vec<String>,
    buffered_older: bool,
    observed_entries: HashSet<String>,
    /// Last projected history-derived timeline. Entries that fall out of the
    /// daemon's bounded recent suffix are moved into `custody` before the next
    /// projection, so a snapshot replacement cannot erase displayed history.
    last_snapshot_entries: Vec<SessionEntry>,
    custody: Vec<SessionEntry>,
    custody_ids: HashSet<String>,
    /// Combined `entries + custody` projection cache. Rebuilt only when one of
    /// those owners changes, not on every streaming token.
    display_entries: Option<Arc<Vec<SessionEntry>>>,
    captured: Option<(u64, u64, Option<octarium_api::snapshots::ReadingWindow>)>,
}

impl MessageWindow {
    pub fn new(identity: u64) -> Self {
        Self {
            identity,
            content_revision: 0,
            reader_revision: 0,
            proof_reader: 0,
            bridging: false,
            admission_error: None,
            entries: Arc::default(),
            encoded_bytes: 0,
            pinned_entries: Vec::new(),
            buffered_older: false,
            observed_entries: HashSet::new(),
            last_snapshot_entries: Vec::new(),
            custody: Vec::new(),
            custody_ids: HashSet::new(),
            display_entries: None,
            captured: None,
        }
    }

    /// Display-only identity supplied to the transcript projector.
    pub fn identity(&self) -> u64 {
        self.identity
    }

    /// Bumps whenever the displayed payload or its custody changes.
    pub fn content_revision(&self) -> u64 {
        self.content_revision
    }

    pub fn reader_revision(&self) -> u64 {
        self.reader_revision
    }

    pub fn proof_reader(&self) -> u64 {
        self.proof_reader
    }

    pub fn bridging(&self) -> bool {
        self.bridging
    }

    pub fn encoded_bytes(&self) -> usize {
        self.encoded_bytes
    }

    pub fn entries(&self) -> &Arc<Vec<SessionEntry>> {
        &self.entries
    }

    pub fn has_payload(&self) -> bool {
        !self.entries.is_empty() || !self.custody.is_empty()
    }

    pub fn buffered_older(&self) -> bool {
        self.buffered_older
    }

    pub fn has_pins(&self) -> bool {
        !self.pinned_entries.is_empty()
    }

    pub fn admission_error(&self) -> Option<AdmissionError> {
        self.admission_error
    }

    pub fn set_admission_error(&mut self, error: AdmissionError) {
        self.admission_error = Some(error);
    }

    pub fn take_admission_error(&mut self) -> Option<AdmissionError> {
        self.admission_error.take()
    }

    /// Keep payloads that were displayed but have left the daemon's bounded
    /// recent suffix. This is custody, not a new canonical reading: the next
    /// projection uses it only as ancestry, and current snapshot entries remain
    /// authoritative for the live suffix.
    pub fn capture_snapshot(&mut self, snapshot: &SessionSnapshot) {
        let key = (
            snapshot.revision,
            snapshot.transcript.sources,
            snapshot.reading_window,
        );
        if self.captured == Some(key) {
            return;
        }
        self.captured = Some(key);
        let current = snapshot_entries(snapshot);
        let current_ids = current
            .iter()
            .filter_map(|entry| entry.meta.id.clone())
            .collect::<HashSet<_>>();
        let before = self.custody.len();
        self.custody.retain(|entry| {
            entry
                .meta
                .id
                .as_deref()
                .is_none_or(|id| !current_ids.contains(id))
        });
        let mut changed = self.custody.len() != before;
        for entry in &self.last_snapshot_entries {
            let Some(id) = entry.meta.id.as_deref() else {
                continue;
            };
            if current_ids.contains(id) || self.custody_ids.contains(id) {
                continue;
            }
            self.custody.push(entry.clone());
            self.custody_ids.insert(id.to_owned());
            changed = true;
        }
        self.last_snapshot_entries = current;
        if changed {
            self.custody_ids = self
                .custody
                .iter()
                .filter_map(|entry| entry.meta.id.clone())
                .collect();
            self.display_entries = None;
        }
    }

    /// `entries` and custody share one per-window count allowance. Oldest
    /// custody is dropped first; displayed protocol entries are never evicted
    /// here, and payload size does not affect retention.
    fn trim_custody(&mut self, count_limit: usize) {
        let excess = self.custody.len().saturating_sub(count_limit);
        self.custody.drain(..excess);
        self.custody_ids = self
            .custody
            .iter()
            .filter_map(|entry| entry.meta.id.clone())
            .collect();
    }

    pub fn display_entries(&mut self) -> Arc<Vec<SessionEntry>> {
        if let Some(entries) = &self.display_entries {
            return entries.clone();
        }
        let count_limit = MAX_WINDOW_ENTRIES.saturating_sub(self.entries.len());
        self.trim_custody(count_limit);
        let mut entries = Vec::with_capacity(self.entries.len() + self.custody.len());
        let mut seen = HashSet::new();
        for entry in self.entries.iter().chain(self.custody.iter()) {
            if let Some(id) = entry.meta.id.as_deref()
                && !seen.insert(id)
            {
                continue;
            }
            entries.push(entry.clone());
        }
        let entries = Arc::new(entries);
        self.display_entries = Some(entries.clone());
        entries
    }

    /// Far navigation is a window replacement, not a scroll over every old row.
    /// The transport fences its original receipts; current live tokens continue
    /// to arrive from the independently observed canonical tail on the next
    /// project.
    pub fn jump_latest(&mut self) {
        self.entries = Arc::default();
        self.encoded_bytes = 0;
        self.display_entries = None;
        self.last_snapshot_entries.clear();
        self.custody.clear();
        self.custody_ids.clear();
        self.captured = None;
        self.pinned_entries.clear();
        self.buffered_older = false;
        self.observed_entries.clear();
        self.reader_revision = 0;
        self.proof_reader = 0;
        self.bridging = false;
        self.admission_error = None;
        self.content_revision += 1;
    }

    pub fn retain_observed(
        &mut self,
        snapshot: &SessionSnapshot,
        pins: &[String],
        capacity: usize,
    ) -> Result<(), AdmissionError> {
        if pins.is_empty() {
            // Active token-only rows have no saved producer yet. Their bounded
            // live payload remains owned by the current observation.
            self.pinned_entries.clear();
            return Ok(());
        }
        let mut incoming = self.display_entries().as_ref().clone();
        let mut observed = self.observed_entries.clone();
        for item in &snapshot.conversation.timeline {
            let (id, kind) = match item {
                TimelineItem::Message(message) | TimelineItem::HistoryMessage(message) => {
                    let Some(id) = message.source_entry_id.as_deref() else {
                        continue;
                    };
                    (id, SessionEntryKind::Message(message.clone()))
                }
                TimelineItem::Compaction(item) => {
                    let Some(id) = item.producer_id() else {
                        continue;
                    };
                    let kind = item
                        .summary
                        .as_ref()
                        .map_or(SessionEntryKind::CompactionMarker, |message| {
                            SessionEntryKind::Compaction(message.clone())
                        });
                    (id, kind)
                }
                _ => continue,
            };
            if incoming
                .iter()
                .any(|entry| entry.meta.id.as_deref() == Some(id))
            {
                continue;
            }
            let Some(meta) = snapshot
                .conversation
                .history_entries
                .iter()
                .find(|meta| meta.id.as_deref() == Some(id))
            else {
                continue;
            };
            incoming.push(SessionEntry {
                meta: meta.clone(),
                kind,
            });
            observed.insert(id.to_owned());
        }
        let (entries, bytes) = viewport_entries(&incoming, pins, capacity)?;
        let retained = entries
            .iter()
            .filter_map(|entry| entry.meta.id.as_ref())
            .collect::<HashSet<_>>();
        observed.retain(|id| retained.contains(id));
        self.buffered_older |= older_depth(&incoming, pins) > older_depth(&entries, pins);
        if self.entries.as_ref() != &entries {
            self.entries = Arc::new(entries);
            self.encoded_bytes = bytes;
            self.display_entries = None;
            self.content_revision += 1;
        }
        self.pinned_entries = pins.to_vec();
        self.observed_entries = observed;
        // Nonzero display proof identity, never a native page cursor.
        if self.proof_reader == 0 {
            self.proof_reader = self.identity;
        }
        Ok(())
    }

    fn page_base(&self, incoming: &[SessionEntry]) -> Result<Vec<SessionEntry>, AdmissionError> {
        // A bounded observation copy lacks native raw/hidden fields. Only for
        // records actually captured from this source may a page enrich the same
        // exact ID+parent; it never changes canonical/live authority.
        for entry in incoming {
            if let Some(id) = entry.meta.id.as_deref()
                && self.observed_entries.contains(id)
                && let Some(old) = self
                    .entries
                    .iter()
                    .find(|old| old.meta.id.as_deref() == Some(id))
                && old.meta.parent_id != entry.meta.parent_id
            {
                return Err(AdmissionError::Invalid);
            }
        }
        Ok(self
            .entries
            .iter()
            .filter(|old| {
                !old.meta.id.as_deref().is_some_and(|id| {
                    self.observed_entries.contains(id)
                        && incoming
                            .iter()
                            .any(|entry| entry.meta.id.as_deref() == Some(id))
                })
            })
            .cloned()
            .collect())
    }

    pub fn refill_older(
        &mut self,
        cached: &[SessionEntry],
        status: WindowStatus,
        has_older: bool,
        capacity: usize,
    ) -> Result<OlderRefill, AdmissionError> {
        if !status.has_pages {
            return Ok(OlderRefill::Remote);
        }
        let base = self.page_base(cached)?;
        // Exact snapshot IDs supply overlap even when the raw record is enriched.
        let enriched_overlap = self.entries.iter().any(|old| {
            cached.iter().any(|entry| {
                entry.meta.id == old.meta.id && entry.meta.parent_id == old.meta.parent_id
            })
        });
        let combined = match merge_viewport(
            &base,
            cached,
            (self.reader_revision != status.reader_revision || self.bridging) && !enriched_overlap,
        ) {
            Err(AdmissionError::Disconnected) if has_older => {
                // A new tail can be far away from a parked viewport. Search its
                // older pages for an exact overlap without replacing that viewport.
                self.bridging = true;
                self.reader_revision = status.reader_revision;
                self.buffered_older = false;
                return Ok(OlderRefill::Remote);
            }
            result => result?,
        };
        let current_depth = older_depth(&self.entries, &self.pinned_entries);
        let available_depth = older_depth(&combined, &self.pinned_entries);
        if available_depth <= current_depth {
            self.buffered_older = false;
            return Ok(OlderRefill::Remote);
        }
        let (candidate, bytes) = older_viewport_entries(&combined, &self.pinned_entries, capacity)?;
        self.buffered_older = true;
        if older_depth(&candidate, &self.pinned_entries) <= current_depth {
            // All room is occupied by this viewport. The user must move its
            // anchor before more parents fit; do not consume another remote page.
            return Ok(OlderRefill::Buffered);
        }
        self.entries = Arc::new(candidate);
        self.encoded_bytes = bytes;
        self.display_entries = None;
        self.observed_entries.retain(|id| {
            self.entries
                .iter()
                .any(|entry| entry.meta.id.as_deref() == Some(id))
                && !cached
                    .iter()
                    .any(|entry| entry.meta.id.as_deref() == Some(id))
        });
        self.buffered_older = available_depth > older_depth(&self.entries, &self.pinned_entries);
        self.content_revision += 1;
        Ok(OlderRefill::Installed)
    }

    pub fn adopt(
        &mut self,
        incoming: &[SessionEntry],
        status: WindowStatus,
        capacity: usize,
    ) -> Result<(), AdmissionError> {
        if !status.has_pages {
            return Ok(());
        }
        let new_reader = self.reader_revision != status.reader_revision;
        let replacing = self.entries.is_empty() || (!new_reader && !self.bridging);
        let candidate = if !self.pinned_entries.is_empty() {
            (|| {
                let base = self.page_base(incoming)?;
                let enriched_overlap = self.entries.iter().any(|old| {
                    incoming.iter().any(|entry| {
                        entry.meta.id == old.meta.id && entry.meta.parent_id == old.meta.parent_id
                    })
                });
                let combined = merge_viewport(
                    &base,
                    incoming,
                    (new_reader || self.bridging) && !enriched_overlap,
                )?;
                let candidate = older_viewport_entries(&combined, &self.pinned_entries, capacity)?;
                self.buffered_older = older_depth(&combined, &self.pinned_entries)
                    > older_depth(&candidate.0, &self.pinned_entries);
                Ok(candidate)
            })()
        } else if replacing {
            checked_entries(incoming.iter())
        } else {
            merge_refresh(&self.entries, incoming)
        };
        let (entries, bytes) = match candidate {
            Err(AdmissionError::Disconnected) => {
                self.bridging |= new_reader && !self.entries.is_empty();
                self.reader_revision = status.reader_revision;
                return Err(AdmissionError::Disconnected);
            }
            result => result?,
        };
        if entries.len() > capacity {
            return Err(AdmissionError::Backpressure);
        }
        {
            if self.entries.as_ref() != &entries {
                self.entries = Arc::new(entries);
                self.encoded_bytes = bytes;
                self.display_entries = None;
                self.content_revision = self
                    .content_revision
                    .checked_add(1)
                    .expect("message payload revision exhausted");
            }
            if self.proof_reader == 0 {
                self.proof_reader = status.reader_revision;
            }
        }
        // Keep reconciling every page of this replacement reader, not just its
        // initial tail. A disconnected tail must not erase history one page later.
        self.bridging |= new_reader && !self.entries.is_empty() && self.reader_revision != 0;
        if self.bridging
            && self
                .entries
                .iter()
                .all(|old| incoming.iter().any(|entry| entry == old))
        {
            // The replacement reader now owns the whole displayed range. Normal
            // bounded older-window rolling may resume without detached custody.
            self.bridging = false;
        }
        self.observed_entries.retain(|id| {
            self.entries
                .iter()
                .any(|entry| entry.meta.id.as_deref() == Some(id))
                && !incoming
                    .iter()
                    .any(|entry| entry.meta.id.as_deref() == Some(id))
        });
        self.reader_revision = status.reader_revision;
        Ok(())
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn custody_len(&self) -> usize {
        self.custody.len()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn custody_ids(&self) -> &HashSet<String> {
        &self.custody_ids
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_entries(&mut self, entries: Vec<SessionEntry>) {
        self.entries = Arc::new(entries);
        self.display_entries = None;
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn seed_custody(&mut self, entries: Vec<SessionEntry>) {
        self.custody_ids = entries
            .iter()
            .filter_map(|entry| entry.meta.id.clone())
            .collect();
        self.custody = entries;
        self.display_entries = None;
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_pinned_entries(&mut self, pins: Vec<String>) {
        self.pinned_entries = pins;
    }
}

fn snapshot_entries(snapshot: &SessionSnapshot) -> Vec<SessionEntry> {
    let mut entries = Vec::new();
    for item in &snapshot.conversation.timeline {
        let (id, kind) = match item {
            TimelineItem::Message(message) | TimelineItem::HistoryMessage(message) => {
                let Some(id) = message.source_entry_id.as_deref() else {
                    continue;
                };
                (id, SessionEntryKind::Message(message.clone()))
            }
            TimelineItem::Compaction(item) => {
                let Some(id) = item.producer_id() else {
                    continue;
                };
                let kind = item
                    .summary
                    .as_ref()
                    .map_or(SessionEntryKind::CompactionMarker, |message| {
                        SessionEntryKind::Compaction(message.clone())
                    });
                (id, kind)
            }
            _ => continue,
        };
        let Some(meta) = snapshot
            .conversation
            .history_entries
            .iter()
            .find(|meta| meta.id.as_deref() == Some(id))
        else {
            continue;
        };
        entries.push(SessionEntry {
            meta: meta.clone(),
            kind,
        });
    }
    entries
}

/// Select exact visible records first, then bounded neighbours through native
/// parent links. Message count is not a row count: a collapsed group may own
/// many entries. If its visible payload itself cannot fit, retain the old
/// reading and report backpressure instead of silently evicting that group.
pub fn viewport_entries(
    entries: &[SessionEntry],
    pins: &[String],
    limit: usize,
) -> Result<(Vec<SessionEntry>, usize), AdmissionError> {
    select_viewport_entries(entries, pins, limit, false)
}

pub fn older_viewport_entries(
    entries: &[SessionEntry],
    pins: &[String],
    limit: usize,
) -> Result<(Vec<SessionEntry>, usize), AdmissionError> {
    select_viewport_entries(entries, pins, limit, true)
}

fn select_viewport_entries(
    entries: &[SessionEntry],
    pins: &[String],
    limit: usize,
    older: bool,
) -> Result<(Vec<SessionEntry>, usize), AdmissionError> {
    let by_id = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| entry.meta.id.as_deref().map(|id| (id, index)))
        .collect::<HashMap<_, _>>();
    let mut selected = HashSet::new();
    let mut queue = VecDeque::new();
    for pin in pins {
        if let Some(&index) = by_id.get(pin.as_str())
            && selected.insert(index)
        {
            queue.push_back(index);
        }
    }
    // Live rows legitimately have no saved entry IDs. Every supplied native
    // ID, however, must be present; silently skipping a missing pin loses the
    // very viewport whose payload this selection is meant to retain.
    if pins.iter().any(|pin| !by_id.contains_key(pin.as_str())) || selected.is_empty() {
        return Err(AdmissionError::Disconnected);
    }
    let mut links: HashMap<usize, Vec<usize>> = HashMap::new();
    for (index, entry) in entries.iter().enumerate() {
        if let Some(parent) = entry.meta.parent_id.as_deref().and_then(|id| by_id.get(id)) {
            links.entry(index).or_default().push(*parent);
            if !older {
                links.entry(*parent).or_default().push(index);
            }
        }
    }
    let limit = limit.min(MAX_WINDOW_ENTRIES);
    if selected.len() > limit {
        return Err(AdmissionError::Backpressure);
    }
    let target = VIEWPORT_ENTRIES.max(selected.len()).min(limit);
    while let Some(index) = queue.pop_front() {
        for &next in links.get(&index).into_iter().flatten() {
            if selected.len() < target && selected.insert(next) {
                queue.push_back(next);
            }
        }
    }
    let candidate = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| selected.contains(&index).then_some(entry))
        .collect::<Vec<_>>();
    let bytes = encoded_entry_bytes(&candidate)?;
    Ok((candidate.into_iter().cloned().collect(), bytes))
}

pub fn older_depth(entries: &[SessionEntry], pins: &[String]) -> usize {
    let by_id = entries
        .iter()
        .filter_map(|entry| {
            entry
                .meta
                .id
                .as_deref()
                .map(|id| (id, entry.meta.parent_id.as_deref()))
        })
        .collect::<HashMap<_, _>>();
    pins.iter()
        .map(|pin| {
            let mut cursor = Some(pin.as_str());
            let mut seen = HashSet::new();
            while let Some(id) = cursor {
                let Some(parent) = by_id.get(id) else { break };
                if !seen.insert(id) {
                    break;
                }
                cursor = *parent;
            }
            seen.len()
        })
        .max()
        .unwrap_or(0)
}

pub fn merge_viewport(
    old: &[SessionEntry],
    incoming: &[SessionEntry],
    require_overlap: bool,
) -> Result<Vec<SessionEntry>, AdmissionError> {
    let previous = old
        .iter()
        .filter_map(|entry| entry.meta.id.as_deref().map(|id| (id, entry)))
        .collect::<HashMap<_, _>>();
    let mut overlap = old.is_empty();
    for entry in incoming {
        if let Some(other) = entry.meta.id.as_deref().and_then(|id| previous.get(id)) {
            if *other != entry {
                return Err(AdmissionError::Invalid);
            }
            overlap = true;
        }
    }
    if require_overlap && !overlap {
        return Err(AdmissionError::Disconnected);
    }
    // At most the bounded retained viewport plus the bounded transport pages.
    // Payload clones share normalized messages; final admission is byte checked.
    Ok(old
        .iter()
        .chain(incoming.iter().filter(|entry| {
            entry
                .meta
                .id
                .as_deref()
                .is_none_or(|id| !previous.contains_key(id))
        }))
        .cloned()
        .collect())
}

/// Refresh may extend an already displayed window only through exact identity
/// and identical native records. Conflicts or a disconnected branch are not a
/// destructive replacement. Check budgets before cloning the candidate payload.
pub fn merge_refresh(
    old: &[SessionEntry],
    incoming: &[SessionEntry],
) -> Result<(Vec<SessionEntry>, usize), AdmissionError> {
    let old_by_id: HashMap<_, _> = old
        .iter()
        .filter_map(|entry| entry.meta.id.as_deref().map(|id| (id, entry)))
        .collect();
    let mut overlap = false;
    for entry in incoming {
        if let Some(previous) = entry.meta.id.as_deref().and_then(|id| old_by_id.get(id)) {
            if *previous != entry {
                return Err(AdmissionError::Invalid);
            }
            overlap = true;
        }
    }
    if !overlap {
        return Err(AdmissionError::Disconnected);
    }
    checked_entries(old.iter().chain(incoming.iter().filter(|entry| {
        entry
            .meta
            .id
            .as_deref()
            .is_none_or(|id| !old_by_id.contains_key(id))
    })))
}

pub fn checked_entries<'a>(
    entries: impl Iterator<Item = &'a SessionEntry>,
) -> Result<(Vec<SessionEntry>, usize), AdmissionError> {
    let mut references = Vec::new();
    let mut ids = HashSet::new();
    for entry in entries {
        if references.len() >= MAX_WINDOW_ENTRIES {
            return Err(AdmissionError::Backpressure);
        }
        if let Some(id) = entry.meta.id.as_deref()
            && !ids.insert(id)
        {
            return Err(AdmissionError::Invalid);
        }
        references.push(entry);
    }
    let bytes = encoded_entry_bytes(&references)?;
    Ok((references.into_iter().cloned().collect(), bytes))
}

fn encoded_entry_bytes(entries: &[&SessionEntry]) -> Result<usize, AdmissionError> {
    let mut total: usize = 2; // "[" + "]"
    for (index, entry) in entries.iter().enumerate() {
        let encoded = serde_json::to_vec(&WireSessionEntry::from(*entry))
            .map_err(|_| AdmissionError::Invalid)?;
        total = total.saturating_add(encoded.len() + usize::from(index > 0));
    }
    Ok(total)
}

#[cfg(test)]
mod tests;
