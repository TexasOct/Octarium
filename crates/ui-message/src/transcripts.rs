//! Retained per-session transcript projection for parent sessions.
//!
//! One projector per observed session keeps the presentation and grouping
//! owners across snapshots; a changed service or opening incarnation gets a
//! fresh namespace, so its rows never inherit the old source's disclosures.
mod history;
use std::{collections::HashMap, sync::Arc};

pub use history::HistoryJoin;
use octarium_api::{ServiceId, SessionKey, WorkspaceKey, snapshots::SessionSnapshot};

use crate::{
    domain::settings::locale::SupportedLocale,
    groups::ActivityGroups,
    input::{TranscriptRead, TranscriptRevision},
    locale::SessionLocale,
    presentation::Presentation,
    rows::{self, TranscriptRow},
};

struct Projector {
    scope: (ServiceId, Option<u64>),
    namespace: u64,
    presentation: Presentation,
    groups: ActivityGroups,
    locale: SessionLocale,
    rows: Arc<Vec<TranscriptRow>>,
    /// The retained rows were projected in a locale that has since changed.
    dirty: bool,
    trail: history::Trail,
    entry_ids: HashMap<rows::RowId, Vec<String>>,
}

impl Projector {
    fn new(scope: (ServiceId, Option<u64>), locale: &SessionLocale) -> Self {
        Self {
            scope,
            namespace: rows::next_namespace(),
            presentation: Presentation::default(),
            groups: ActivityGroups::default(),
            locale: locale.clone(),
            rows: Arc::new(Vec::new()),
            dirty: false,
            trail: history::Trail::default(),
            entry_ids: HashMap::new(),
        }
    }
}

pub struct Transcripts {
    projectors: HashMap<SessionKey, Projector>,
    locale: SessionLocale,
}

impl Default for Transcripts {
    fn default() -> Self {
        Self {
            projectors: HashMap::new(),
            locale: SessionLocale::new(SupportedLocale::default()),
        }
    }
}

impl Transcripts {
    pub fn clear(&mut self) {
        self.projectors.clear();
    }

    pub fn remove(&mut self, key: &SessionKey) {
        self.projectors.remove(key);
    }

    /// Retained rows are projected strings, so a locale switch reprojects every
    /// reading instead of waiting for the next observation to rebuild it.
    pub fn set_locale(&mut self, locale: SupportedLocale) -> bool {
        if self.locale.locale() == locale {
            return false;
        }
        self.locale.set_locale(locale);
        for projector in self.projectors.values_mut() {
            projector.dirty = true;
        }
        true
    }

    /// An observation only proves absence inside its own workspace. Keep
    /// inactive workspaces' reading identities across ordinary navigation.
    pub fn retain_workspace(
        &mut self,
        workspace: &WorkspaceKey,
        snapshots: &HashMap<SessionKey, Arc<SessionSnapshot>>,
    ) {
        self.projectors
            .retain(|key, _| &key.workspace != workspace || snapshots.contains_key(key));
    }

    pub fn project(
        &mut self,
        service: &ServiceId,
        snapshot: &SessionSnapshot,
    ) -> Arc<Vec<TranscriptRow>> {
        let identity = snapshot.opening.as_ref().map(|opening| opening.incarnation);
        let projector = self.projector(service, snapshot, identity);
        projector.trail = history::Trail::default();
        self.project_read(
            service,
            snapshot,
            TranscriptRead::from_snapshot(snapshot),
            identity,
        )
    }

    /// Extend the main reading only with verified ancestors. Page order, branch
    /// siblings and settings never become canonical session state.
    pub fn project_paged(
        &mut self,
        service: &ServiceId,
        snapshot: &SessionSnapshot,
        entries: &[octarium_domain::session::history::SessionEntry],
        pages: u64,
    ) -> (Arc<Vec<TranscriptRow>>, HistoryJoin) {
        self.project_paged_window(service, snapshot, entries, pages, 0)
    }

    /// `reader` is a process-local fixed-view identity, not a service revision.
    /// It permits bounded rolling windows to retain ancestry proof after eviction.
    pub fn project_paged_window(
        &mut self,
        service: &ServiceId,
        snapshot: &SessionSnapshot,
        entries: &[octarium_domain::session::history::SessionEntry],
        pages: u64,
        reader: u64,
    ) -> (Arc<Vec<TranscriptRow>>, HistoryJoin) {
        self.project_window(
            service,
            snapshot,
            entries,
            (pages, reader),
            snapshot.opening.as_ref().map(|opening| opening.incarnation),
        )
    }

    /// Display namespace of the message window's reading. It is allocated with
    /// the projector, so an empty transcript already has the identity its first
    /// projected row carries. Repeated calls with the same identity do not
    /// allocate; only explicit release or a new identity starts another one.
    pub fn reading_namespace(
        &mut self,
        service: &ServiceId,
        snapshot: &SessionSnapshot,
        identity: u64,
    ) -> u64 {
        self.projector(service, snapshot, Some(identity)).namespace
    }

    /// Display-only identity supplied by the session's message-window owner.
    /// Runtime/opening authority remains on the original snapshot; SEND does
    /// not replace the reading's namespace or verified ancestry.
    pub fn project_message_window(
        &mut self,
        service: &ServiceId,
        snapshot: &SessionSnapshot,
        entries: &[octarium_domain::session::history::SessionEntry],
        revisions: (u64, u64),
        identity: u64,
    ) -> (Arc<Vec<TranscriptRow>>, HistoryJoin) {
        self.project_window(service, snapshot, entries, revisions, Some(identity))
    }

    fn project_window(
        &mut self,
        service: &ServiceId,
        snapshot: &SessionSnapshot,
        entries: &[octarium_domain::session::history::SessionEntry],
        (pages, reader): (u64, u64),
        identity: Option<u64>,
    ) -> (Arc<Vec<TranscriptRow>>, HistoryJoin) {
        let projector = self.projector(service, snapshot, identity);
        let previous = projector.trail.clone();
        let (mut prefix, mut joined, mut gap) =
            history::prefix_window(snapshot, entries, reader, &mut projector.trail);
        // Keep verified historical custody independent of the live suffix.
        // A missing proof is displayed as a gap, never as invented ancestry;
        // it must not suppress tokens, permissions or producer handoffs.
        let unproven = matches!(joined, HistoryJoin::NoBoundary | HistoryJoin::Invalid)
            || (prefix.timeline.is_empty()
                && matches!(joined, HistoryJoin::Joined { missing: true })
                && previous.has_verified());
        if unproven && previous.has_verified() {
            prefix = previous.retained_prefix(entries);
            projector.trail = previous;
            // The recent suffix may now contain records that were historical.
            // Remove only exact producer identities, never equal text.
            let recent_ids = snapshot
                .conversation
                .timeline
                .iter()
                .filter_map(|item| match item {
                    octarium_domain::TimelineItem::Message(message)
                    | octarium_domain::TimelineItem::HistoryMessage(message) => {
                        message.source_entry_id.as_deref()
                    }
                    _ => None,
                })
                .collect::<std::collections::HashSet<_>>();
            prefix.timeline.retain(|item| match item {
                octarium_domain::TimelineItem::Message(message)
                | octarium_domain::TimelineItem::HistoryMessage(message) => message
                    .source_entry_id
                    .as_deref()
                    .is_none_or(|id| !recent_ids.contains(id)),
                _ => true,
            });
            joined = HistoryJoin::Retained;
            gap = true;
        }
        if gap {
            prefix
                .timeline
                .push(octarium_domain::TimelineItem::Diagnostic {
                    message: self
                        .locale
                        .text(crate::i18n::message::MessageId::SessionHistoryGap),
                    origin: octarium_domain::session::conversation::DiagnosticOrigin::Unspecified,
                });
        }
        let count = prefix.timeline.len();
        prefix
            .timeline
            .extend(snapshot.conversation.timeline.iter().cloned());
        prefix
            .history_entries
            .extend(snapshot.conversation.history_entries.iter().cloned());
        prefix.activities.extend(
            snapshot
                .conversation
                .activities
                .iter()
                .map(|(key, item)| (key.clone(), item.clone())),
        );
        let mut sequences = vec![None; count];
        sequences.extend_from_slice(&snapshot.conversation.timeline_sequences);
        let completed = snapshot
            .transcript
            .completed
            .iter()
            .cloned()
            .map(|mut handoff| {
                handoff.timeline_index += count;
                handoff
            })
            .collect::<Vec<_>>();
        let mut read = TranscriptRead::from_snapshot(snapshot);
        read.timeline = &prefix.timeline;
        read.history_entries = &prefix.history_entries;
        read.timeline_sequences = &sequences;
        read.activities = &prefix.activities;
        read.completed = &completed;
        read.sources = TranscriptRevision::Paged {
            revision: snapshot.transcript.sources,
            start: snapshot
                .reading_window
                .map_or(0, |window| window.timeline_start),
            pages,
        };
        (self.project_read(service, snapshot, read, identity), joined)
    }

    /// Remember exact observed producer ancestry before a bounded recent suffix
    /// slides. Payload custody remains exclusively with the message manager.
    pub fn retain_observed(
        &mut self,
        key: &SessionKey,
        snapshot: &SessionSnapshot,
        retained: &[String],
        reader: u64,
    ) {
        if let Some(projector) = self.projectors.get_mut(key) {
            projector.trail.retain_observed(snapshot, retained, reader);
        }
    }

    /// Explicit navigation/eviction permission: release historical proof and
    /// derived payloads. Reproject the currently observed stream in a fresh
    /// display namespace so stale viewport/action keys cannot alias new rows.
    pub fn release_history(&mut self, key: &SessionKey) {
        if let Some(projector) = self.projectors.get_mut(key) {
            projector.trail = history::Trail::default();
            // Rebuilding atoms after a far jump can reuse local numeric IDs.
            // A fresh display namespace prevents old viewport/action keys from
            // referring to unrelated messages in the replacement window.
            projector.namespace = rows::next_namespace();
            projector.presentation = Presentation::default();
            projector.groups = ActivityGroups::default();
            projector.rows = Arc::default();
            projector.entry_ids.clear();
            projector.dirty = true;
        }
    }

    /// Exact native records contributing to rendered rows (including collapsed
    /// groups). Live/source-less rows deliberately contribute no saved entry ID.
    pub fn entry_ids(&self, key: &SessionKey, visible: &[rows::RowId]) -> Vec<String> {
        let Some(projector) = self.projectors.get(key) else {
            return Vec::new();
        };
        let mut seen = std::collections::HashSet::new();
        visible
            .iter()
            .filter_map(|id| projector.entry_ids.get(id))
            .flatten()
            .filter(|id| seen.insert(id.as_str()))
            .cloned()
            .collect()
    }

    fn projector(
        &mut self,
        service: &ServiceId,
        snapshot: &SessionSnapshot,
        identity: Option<u64>,
    ) -> &mut Projector {
        let scope = (service.clone(), identity);
        let locale = self.locale.clone();
        let projector = self
            .projectors
            .entry(snapshot.key.clone())
            .or_insert_with(|| Projector::new(scope.clone(), &locale));
        if projector.scope != scope {
            *projector = Projector::new(scope, &locale);
        }
        projector
    }

    fn project_read(
        &mut self,
        service: &ServiceId,
        snapshot: &SessionSnapshot,
        read: TranscriptRead<'_>,
        identity: Option<u64>,
    ) -> Arc<Vec<TranscriptRow>> {
        let projector = self.projector(service, snapshot, identity);
        let observed = projector.presentation.update_read(read, |_, _| true);
        if observed || projector.dirty {
            // Use the original action-chain owner, not native-side adjacency
            // heuristics. The UI alone owns open state and measured geometry.
            projector.dirty = false;
            projector
                .groups
                .rebuild(&projector.presentation.rows, |_| false);
            let mut by_source = HashMap::new();
            for row in &projector.groups.rows {
                for source in &row.sources {
                    let id = source
                        .timeline_index
                        .and_then(|index| read.timeline.get(index))
                        .and_then(|item| match item {
                            octarium_domain::TimelineItem::Message(message)
                            | octarium_domain::TimelineItem::HistoryMessage(message) => {
                                message.source_entry_id.as_deref()
                            }
                            octarium_domain::TimelineItem::Compaction(item) => item.producer_id(),
                            _ => None,
                        });
                    if let Some(id) = id {
                        by_source.insert((projector.namespace, source.key.0), id.to_owned());
                    }
                }
            }
            projector.rows = Arc::new(rows::project_reusing(
                projector.namespace,
                &projector.groups,
                &projector.locale,
                snapshot.conversation.work_started_at,
                &projector.rows,
            ));
            fn collect(
                rows: &[TranscriptRow],
                sources: &HashMap<(u64, u64), String>,
                output: &mut HashMap<rows::RowId, Vec<String>>,
            ) {
                for row in rows {
                    let mut ids = row
                        .sources
                        .iter()
                        .filter_map(|source| sources.get(source).cloned())
                        .collect::<Vec<_>>();
                    ids.sort();
                    ids.dedup();
                    output.insert(row.id, ids);
                    collect(&row.children, sources, output);
                }
            }
            projector.entry_ids.clear();
            collect(&projector.rows, &by_source, &mut projector.entry_ids);
        }
        projector.rows.clone()
    }
}

#[cfg(test)]
mod tests;
