//! Read-only ancestry joining. Pages are append order, not branch authority.
use std::collections::{HashMap, HashSet};

use octarium_api::snapshots::SessionSnapshot;
use octarium_domain::{
    ConversationState, TimelineItem,
    session::{
        conversation::HistoryApplyMode,
        history::{HistoryBatch, SessionEntry},
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryJoin {
    NoBoundary,
    Joined {
        missing: bool,
    },
    /// A verified older window remains, but intervening cached pages were evicted.
    Windowed {
        missing: bool,
    },
    Invalid,
    /// The historical prefix is retained with an explicit gap. Latest tokens
    /// still update; retained history does not become new branch authority.
    Retained,
}

/// Proof metadata only for the currently rendered bounded window, never payloads
/// from evicted pages. Reader and canonical boundary changes invalidate the proof.
#[derive(Clone, Default)]
pub(super) struct Trail {
    reader: u64,
    boundary: Option<(String, Option<String>)>,
    links: Vec<(String, Option<String>)>,
    /// Only the last bounded recent suffix: exact bridges as its edge moves.
    recent: Vec<(String, Option<String>)>,
}

impl Trail {
    pub(super) fn retain_observed(
        &mut self,
        snapshot: &SessionSnapshot,
        retained: &[String],
        reader: u64,
    ) {
        if reader == 0 {
            return;
        }
        self.reader = reader;
        for meta in &snapshot.conversation.history_entries {
            if let Some(id) = &meta.id
                && retained.contains(id)
                && !self.links.iter().any(|(known, _)| known == id)
            {
                self.links.push((id.clone(), meta.parent_id.clone()));
            }
        }
        self.links.retain(|(id, _)| retained.contains(id));
        self.recent = snapshot
            .conversation
            .history_entries
            .iter()
            .filter_map(|meta| meta.id.clone().map(|id| (id, meta.parent_id.clone())))
            .take(64)
            .collect();
        self.boundary = snapshot
            .conversation
            .timeline
            .iter()
            .find_map(|item| match item {
                TimelineItem::Message(message) | TimelineItem::HistoryMessage(message) => {
                    message.source_entry_id.as_ref()
                }
                TimelineItem::Compaction(item) => item.producer_id().and_then(|id| {
                    snapshot
                        .conversation
                        .history_entries
                        .iter()
                        .find_map(|meta| {
                            (meta.id.as_deref() == Some(id))
                                .then_some(meta.id.as_ref())
                                .flatten()
                        })
                }),
                _ => None,
            })
            .and_then(|id| {
                snapshot
                    .conversation
                    .history_entries
                    .iter()
                    .find(|meta| meta.id.as_ref() == Some(id))
                    .map(|meta| (id.clone(), meta.parent_id.clone()))
            });
    }

    pub(super) fn retain_bookmark(
        &mut self,
        snapshot: &SessionSnapshot,
        meta: &octarium_domain::session::history::EntryMeta,
        reader: u64,
    ) {
        self.retain_observed(snapshot, &[], reader);
        if let Some(id) = &meta.id {
            self.links.push((id.clone(), meta.parent_id.clone()));
        }
    }

    pub(super) fn proves_entry(&self, id: &str) -> bool {
        self.links.iter().any(|(key, _)| key == id)
    }

    pub(super) fn has_verified(&self) -> bool {
        !self.links.is_empty()
    }

    /// Find the newest previously verified `(id, parent_id)` inside `entries`
    /// so a sliding window can record a single verified checkpoint when evicting
    /// newer entries without keeping evicted payloads or unbounded ID trails.
    pub(super) fn newest_verified_in(
        &self,
        entries: &[SessionEntry],
    ) -> Option<(String, Option<String>)> {
        let mut by_id = HashMap::new();
        for entry in entries {
            if let Some(id) = entry.meta.id.as_deref() {
                by_id
                    .entry(id)
                    .and_modify(|slot| *slot = None)
                    .or_insert(Some(entry));
            }
        }
        self.links.iter().rev().find_map(|(id, parent)| {
            by_id
                .get(id.as_str())
                .copied()
                .flatten()
                .filter(|entry| entry.meta.parent_id == *parent)
                .map(|_| (id.clone(), parent.clone()))
        })
    }

    /// Restore one previously verified descendant checkpoint under the same
    /// reader so a downward window slide can extend its projected ancestry
    /// toward the live boundary.
    pub(super) fn advance_verified_leaf(&mut self, leaf: (String, Option<String>), reader: u64) {
        if reader != 0
            && self.reader == reader
            && !self
                .links
                .iter()
                .any(|(id, parent)| id == &leaf.0 && parent == &leaf.1)
        {
            self.links.push(leaf);
        }
    }

    /// Reconstruct previously proven records still owned by the bounded reading
    /// window, and when `walk_ancestors` is set, continue walking strict native
    /// `parent_id` links backward from the newest surviving proven record so
    /// sliding older still reveals newly prepended ancestors even after the
    /// live suffix moves beyond the recent metadata bridge.
    pub(super) fn retained_prefix(
        &mut self,
        entries: &[SessionEntry],
        walk_ancestors: bool,
    ) -> ConversationState {
        let mut by_id = HashMap::new();
        for entry in entries {
            if let Some(id) = entry.meta.id.as_deref() {
                by_id
                    .entry(id)
                    .and_modify(|slot| *slot = None)
                    .or_insert(Some(entry));
            }
        }
        let retained = if walk_ancestors {
            let seed = self.links.iter().rev().find_map(|(id, parent)| {
                if by_id
                    .get(id.as_str())
                    .copied()
                    .flatten()
                    .is_some_and(|entry| entry.meta.parent_id == *parent)
                {
                    Some(id.as_str())
                } else {
                    parent
                        .as_deref()
                        .filter(|p| by_id.get(p).copied().flatten().is_some())
                }
            });
            let mut walked = Vec::new();
            let mut visited = HashSet::new();
            let mut current = seed;
            let mut cyclic = false;
            while let Some(id) = current {
                if !visited.insert(id) {
                    cyclic = true;
                    break;
                }
                let Some(entry) = by_id.get(id).copied().flatten() else {
                    break;
                };
                walked.push(entry.clone());
                current = entry.meta.parent_id.as_deref();
            }
            if !cyclic && !walked.is_empty() {
                walked.reverse();
                self.links = walked
                    .iter()
                    .filter_map(|entry| {
                        entry
                            .meta
                            .id
                            .clone()
                            .map(|id| (id, entry.meta.parent_id.clone()))
                    })
                    .collect();
                walked
            } else {
                self.links
                    .iter()
                    .filter_map(|(id, parent)| {
                        by_id
                            .get(id.as_str())
                            .copied()
                            .flatten()
                            .filter(|entry| entry.meta.parent_id == *parent)
                            .cloned()
                    })
                    .collect()
            }
        } else {
            self.links
                .iter()
                .filter_map(|(id, parent)| {
                    by_id
                        .get(id.as_str())
                        .copied()
                        .flatten()
                        .filter(|entry| entry.meta.parent_id == *parent)
                        .cloned()
                })
                .collect()
        };
        let leaf_id = retained.last().and_then(|entry| entry.meta.id.clone());
        let mut conversation = ConversationState::default();
        let _ = conversation.apply_history_batch(
            HistoryBatch {
                entries: retained,
                leaf_id,
                usage: None,
                hooks: Vec::new(),
                hook_retention: None,
            },
            HistoryApplyMode::Full,
        );
        conversation
    }
}

#[cfg(test)]
fn prefix(
    snapshot: &SessionSnapshot,
    entries: &[SessionEntry],
) -> (ConversationState, HistoryJoin) {
    let (state, join, _) = prefix_window(snapshot, entries, 0, &mut Trail::default());
    (state, join)
}

pub(super) fn prefix_window(
    snapshot: &SessionSnapshot,
    entries: &[SessionEntry],
    reader: u64,
    trail: &mut Trail,
) -> (ConversationState, HistoryJoin, bool) {
    let empty = |join| (ConversationState::default(), join, false);
    let mut by_id = HashMap::new();
    for entry in entries {
        let Some(id) = entry.meta.id.as_deref().filter(|id| !id.is_empty()) else {
            continue;
        };
        if by_id.insert(id, entry).is_some() {
            return empty(HistoryJoin::Invalid);
        }
    }
    let boundary_id = snapshot
        .conversation
        .timeline
        .iter()
        .find_map(|item| match item {
            TimelineItem::Message(message) | TimelineItem::HistoryMessage(message) => {
                message.source_entry_id.as_deref()
            }
            TimelineItem::Compaction(item) => item.producer_id(),
            _ => None,
        });
    let (boundary, first) = if let Some(id) = boundary_id {
        // Compaction producers may not occur in the recent metadata window.
        // Only the exact fetched producer can supply its parent, never adjacency.
        let meta = snapshot
            .conversation
            .history_entries
            .iter()
            .find(|entry| entry.id.as_deref() == Some(id))
            .or_else(|| by_id.get(id).map(|entry| &entry.meta));
        let parent = if let Some(meta) = meta {
            &meta.parent_id
        } else if reader != 0
            && trail.reader == reader
            && let Some((known, parent)) = &trail.boundary
            && known == id
        {
            // The exact producer was verified in this fixed view before its
            // payload left the rolling cache; keep only its boundary metadata.
            parent
        } else {
            return empty(HistoryJoin::NoBoundary);
        };
        let parent = parent.clone();
        // Keep the seed owned locally: the trail will be replaced below.
        ((id.to_owned(), parent.clone()), parent)
    } else if snapshot.reading_window.is_some() {
        let Some(leaf) = snapshot.conversation.leaf_id.as_deref() else {
            return empty(HistoryJoin::NoBoundary);
        };
        (
            (leaf.to_owned(), Some(leaf.to_owned())),
            Some(leaf.to_owned()),
        )
    } else {
        return empty(HistoryJoin::NoBoundary);
    };
    let connected = reader != 0
        && trail.reader == reader
        && trail.boundary.as_ref().is_some_and(|old| {
            if old == &boundary {
                return true;
            }
            // Reaching the previous observed boundary through exact recent metadata
            // proves that SEND advanced this suffix; it did not replace its branch.
            let mut current = Some(boundary.0.as_str());
            let mut visited = HashSet::new();
            while let Some(id) = current {
                if !visited.insert(id) {
                    return false;
                }
                if id == old.0 {
                    return true;
                }
                let parent = snapshot
                    .conversation
                    .history_entries
                    .iter()
                    .find(|meta| meta.id.as_deref() == Some(id))
                    .map(|meta| &meta.parent_id)
                    .or_else(|| {
                        trail
                            .recent
                            .iter()
                            .find(|(known, _)| known == id)
                            .map(|(_, parent)| parent)
                    });
                current = parent.and_then(|parent| parent.as_deref());
            }
            false
        });
    if !connected {
        trail.links.clear();
    }
    trail.reader = reader;
    trail.boundary = Some(boundary);
    trail.recent = snapshot
        .conversation
        .history_entries
        .iter()
        .filter_map(|meta| meta.id.clone().map(|id| (id, meta.parent_id.clone())))
        .take(64)
        .collect();
    let first = first.as_deref();
    let mut gap = false;
    let mut seed = first;
    if first.is_some_and(|id| !by_id.contains_key(id)) && reader != 0 {
        // Prefer the newest still-retained, previously verified ancestor. If it
        // was evicted, its exact parent is the only legal next older seed.
        seed = trail
            .links
            .iter()
            .rev()
            .find_map(|(id, parent)| {
                if by_id
                    .get(id.as_str())
                    .is_some_and(|entry| entry.meta.parent_id == *parent)
                {
                    Some(id.as_str())
                } else {
                    parent.as_deref().filter(|id| by_id.contains_key(id))
                }
            })
            .or(first);
        gap = seed != first;
    }
    let mut current = seed;
    let mut visited = HashSet::new();
    let mut selected = Vec::new();
    while let Some(id) = current {
        if !visited.insert(id) {
            return empty(HistoryJoin::Invalid);
        }
        let Some(entry) = by_id.get(id) else { break };
        selected.push((*entry).clone());
        current = entry.meta.parent_id.as_deref();
    }
    let missing = current.is_some();
    let leaf = seed.map(str::to_owned);
    selected.reverse();
    if !selected.is_empty() {
        trail.links = selected
            .iter()
            .filter_map(|entry| {
                entry
                    .meta
                    .id
                    .clone()
                    .map(|id| (id, entry.meta.parent_id.clone()))
            })
            .collect();
    }
    let mut conversation = ConversationState::default();
    // Detached display projection: discard effects; never adopt its authority.
    let _ = conversation.apply_history_batch(
        HistoryBatch {
            entries: selected,
            leaf_id: leaf,
            usage: None,
            hooks: Vec::new(),
            hook_retention: None,
        },
        HistoryApplyMode::Full,
    );
    (
        conversation,
        if gap {
            HistoryJoin::Windowed { missing }
        } else {
            HistoryJoin::Joined { missing }
        },
        gap,
    )
}

#[cfg(test)]
mod tests;
