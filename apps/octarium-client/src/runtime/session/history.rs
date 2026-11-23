//! Publication of the client's saved-history paging and navigation views.
//!
//! Page ownership lives in `octarium_ui_sessions::controller::history`; this
//! module only translates that state into the worker publication.
use octarium_sync::PoisonExt;
use octarium_ui_message::{navigation::NavigationView, transcripts::HistoryJoin};

use crate::runtime::*;

#[derive(Clone, PartialEq)]
pub(crate) struct HistoryView {
    pub(crate) status: crate::HistoryStatus,
    pub(crate) join: HistoryJoin,
    pub(crate) has_earlier: bool,
    pub(crate) restore_failure: Option<octarium_ui_message::navigation::BookmarkFailure>,
    pub(crate) navigation: NavigationView,
}

impl Worker {
    pub(in crate::runtime) fn project_history(&mut self) -> bool {
        let Some(observation) = &self.observation else {
            return false;
        };
        // An observer that has not supplied its bootstrap is not an empty
        // authoritative membership list. Keep parked readings during acquisition.
        if observation.snapshot().is_none() {
            return false;
        }
        // Cold restore uses only current rows, never bytes from an unverifiable preview.
        // Commit before publishing the first live frame; don't override a moved
        // preview, an Inspector-only demand, or navigation on an existing reader.
        let visible = self
            .reading_demand
            .lock_or_recover()
            .as_ref()
            .map(|demand| demand.visible_keys(self.model.request, Some(&observation.service)))
            .unwrap_or_default();
        let mut locating = HashSet::new();
        for key in visible {
            let handoff_mounted = self
                .viewport_handoffs
                .get(&key)
                .is_some_and(|preview| preview.mounted.load(Ordering::Acquire));
            if !self.model.history.contains_key(&key)
                && !handoff_mounted
                && self.snapshots.contains_key(&key)
                && self.inbox.reading_available(&key)
                && let Some(entry) = self
                    .bookmarks
                    .get(&key)
                    .or_else(|| self.viewport_cache.get(&key))
            {
                if !self.inbox.resume_current_bookmark(&key, &entry.capture) {
                    if self
                        .inbox
                        .resume_around(&key, &entry.capture, &observation.backend)
                    {
                        self.viewport_handoffs.remove(&key);
                        locating.insert(key);
                    } else if let Some((rows, namespace)) =
                        self.inbox.current_reading(&key, &observation.service)
                        && let Some(row) = self.model.sessions.iter_mut().find(|row| row.key == key)
                        && (row.reading_namespace != namespace
                            || !Arc::ptr_eq(&row.transcript, &rows))
                    {
                        row.transcript = rows;
                        row.reading_namespace = namespace;
                    }
                }
            }
        }
        let available = |key: &SessionKey| {
            self.snapshots.contains_key(key) && self.inbox.reading_available(key)
        };
        let previous = self.model.history.len();
        let removed: Vec<_> = self
            .model
            .history
            .keys()
            .filter(|key| !available(key))
            .cloned()
            .collect();
        self.model.history.retain(|key, _| available(key));
        let mut changed = previous != self.model.history.len();
        let dirtied = removed;
        for row in &mut self.model.sessions {
            if !available(&row.key) || locating.contains(&row.key) {
                continue;
            }
            if let Some((rows, namespace)) =
                self.inbox.current_reading(&row.key, &observation.service)
                && (row.reading_namespace != namespace || !Arc::ptr_eq(&row.transcript, &rows))
            {
                row.transcript = rows;
                row.reading_namespace = namespace;
                changed = true;
            }
            let paging = self.inbox.history_paging(&row.key);
            let view = HistoryView {
                status: history_status(paging, row.incarnation.unwrap_or_default()),
                join: self
                    .inbox
                    .history_join(&row.key)
                    .unwrap_or(HistoryJoin::NoBoundary),
                has_earlier: paging.is_some_and(|paging| paging.has_older),
                restore_failure: self.inbox.bookmark_failure(&row.key),
                navigation: self.inbox.history_navigation(&row.key).unwrap_or_default(),
            };
            changed |= self.model.history.get(&row.key) != Some(&view);
            self.model.history.insert(row.key.clone(), view);
        }
        for (key, preview) in self.viewport_handoffs.drain() {
            // A follow-tail capture is a preview, not a request to pause
            // at its first visible row. A legacy capture carries no intent.
            if preview.entry.capture.following == Some(false)
                && available(&key)
                && let Some(anchor) = self.inbox.resolve_viewport_anchor(
                    &key,
                    &preview.entry.capture,
                    &preview.entry.source,
                )
            {
                self.model.viewport_handoffs.insert(
                    key,
                    viewport_cache::Handoff {
                        since: preview.since,
                        anchor,
                    },
                );
                changed = true;
            }
        }
        self.model.sessions_dirty.extend(dirtied);
        changed
    }
}

fn history_status(
    paging: Option<octarium_ui_sessions::controller::mailbox::PagingView>,
    reader_revision: u64,
) -> crate::HistoryStatus {
    let (load, pages, has_older, cache_revision, stale) = match paging {
        None => (crate::HistoryLoad::NotLoaded, 0, false, 0, false),
        Some(paging) => {
            let load = match (
                paging.error,
                paging.loading,
                paging.loading_tail,
                paging.pages,
            ) {
                (Some(code), _, _, _) => crate::HistoryLoad::Failed(code),
                (None, true, true, _) => crate::HistoryLoad::LoadingTail,
                (None, true, false, _) => crate::HistoryLoad::LoadingOlder,
                (None, false, _, 0) => crate::HistoryLoad::NotLoaded,
                (None, false, _, _) => crate::HistoryLoad::Ready,
            };
            (
                load,
                paging.pages,
                paging.has_older,
                paging.revision,
                paging.stale,
            )
        }
    };
    crate::HistoryStatus {
        load,
        stale,
        pages,
        has_older,
        cached_bytes: 0,
        cache_revision,
        reader_revision,
    }
}
