//! The client-owned message list for one reading.
//!
//! An IM message list, not a join of two moving sources: the client keeps one
//! ordered, id-keyed list that only grows at the front (older pages on demand)
//! and at the back (published entries). Nothing proves adjacency per frame, and
//! the budget trims the front only, so the tail a reader follows is never lost.

use octarium_domain::session::history::SessionEntry;

/// Merge one publication into the retained committed list. Entries before the
/// retained tail are already owned; only the part after the overlapping tail is
/// appended. A publication that no longer names the retained tail proves no
/// continuity and is ignored here rather than spliced.
pub fn absorb(entries: &mut Vec<SessionEntry>, published: Vec<SessionEntry>, budget: usize) {
    let Some(last) = entries.last().and_then(|entry| entry.meta.id.as_deref()) else {
        // Nothing retained (fresh lane, JumpLatest, released window): the
        // published window is the authoritative tail, so seed from it.
        entries.extend(published);
        let excess = entries.len().saturating_sub(budget.max(1));
        entries.drain(..excess);
        return;
    };
    let Some(position) = published
        .iter()
        .position(|entry| entry.meta.id.as_deref() == Some(last))
    else {
        return;
    };
    entries.extend(published.into_iter().skip(position + 1));
    let excess = entries.len().saturating_sub(budget.max(1));
    entries.drain(..excess);
}

/// Prepend one older page: duplicates are dropped, order is preserved, and the
/// budget still trims the front only.
pub fn prepend(entries: &mut Vec<SessionEntry>, older: Vec<SessionEntry>, budget: usize) {
    let known: std::collections::HashSet<String> = entries
        .iter()
        .filter_map(|entry| entry.meta.id.clone())
        .collect();
    let fresh: Vec<SessionEntry> = older
        .into_iter()
        .filter(|entry| {
            entry
                .meta
                .id
                .as_ref()
                .is_none_or(|id| !known.contains(id))
        })
        .collect();
    if fresh.is_empty() {
        return;
    }
    let mut merged = fresh;
    merged.extend(entries.drain(..));
    let excess = merged.len().saturating_sub(budget.max(1));
    merged.drain(..excess);
    *entries = merged;
}

#[cfg(test)]
mod tests {
    use octarium_domain::session::{
        history::{EntryMeta, SessionEntryKind},
        message::{ContentBlock, MessageRole, NormalizedMessage},
    };
    use serde_json::json;

    use super::*;

    fn entry(id: &str) -> SessionEntry {
        let mut message = NormalizedMessage::new(
            MessageRole::User,
            vec![ContentBlock::Text(id.into())],
            json!({"id": id}),
        );
        message.source_entry_id = Some(id.into());
        SessionEntry {
            meta: EntryMeta::new(Some(id.into()), None, None, json!({"id": id})),
            kind: SessionEntryKind::Message(message),
        }
    }

    fn ids(entries: &[SessionEntry]) -> Vec<String> {
        entries
            .iter()
            .map(|entry| entry.meta.id.clone().unwrap())
            .collect()
    }

    #[test]
    fn a_publication_appends_only_past_the_retained_tail() {
        let mut entries = vec![entry("a"), entry("b")];
        absorb(&mut entries, vec![entry("b"), entry("c"), entry("d")], 16);
        assert_eq!(ids(&entries), ["a", "b", "c", "d"]);
    }

    #[test]
    fn an_empty_list_is_seeded_from_the_publication() {
        let mut entries = Vec::new();
        absorb(&mut entries, vec![entry("a"), entry("b")], 16);
        assert_eq!(ids(&entries), ["a", "b"]);
    }

    #[test]
    fn a_publication_without_the_retained_tail_is_ignored() {
        let mut entries = vec![entry("a"), entry("b")];
        absorb(&mut entries, vec![entry("x")], 16);
        assert_eq!(entries.len(), 2, "no adjacency, no splice");
    }

    #[test]
    fn absorbed_entries_evict_from_the_front_only() {
        let mut entries = vec![entry("a"), entry("b")];
        absorb(&mut entries, vec![entry("b"), entry("c"), entry("d")], 3);
        assert_eq!(ids(&entries), ["b", "c", "d"]);
    }

    #[test]
    fn an_older_page_prepends_without_duplicates() {
        let mut entries = vec![entry("c"), entry("d")];
        prepend(&mut entries, vec![entry("a"), entry("b"), entry("c")], 16);
        assert_eq!(ids(&entries), ["a", "b", "c", "d"]);
        assert_eq!(entries.last().unwrap().meta.id.as_deref(), Some("d"));
    }
}
