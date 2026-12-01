//! The client-owned message list for one reading.
//!
//! An IM message list, not a join of two moving sources: the client keeps one
//! ordered, id-keyed list that only grows at the front (older pages on demand)
//! and at the back (published entries with a verified overlap). The budget
//! trims the front only.

use octarium_domain::session::history::SessionEntry;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Absorption {
    Joined,
    NoEvidence,
    Detached,
}

/// Merge one publication into the retained committed list. Only the part after
/// the overlapping tail is appended. A publication that does not identify the
/// same retained tail is reported without changing the retained history.
pub fn absorb(
    entries: &mut Vec<SessionEntry>,
    published: Vec<SessionEntry>,
    budget: usize,
) -> Absorption {
    if published.is_empty() {
        return Absorption::NoEvidence;
    }
    let skip = if let Some(tail) = entries.last() {
        let Some(position) = published.iter().position(|entry| {
            tail.meta.id.is_some()
                && entry.meta.id == tail.meta.id
                && entry.meta.parent_id == tail.meta.parent_id
        }) else {
            return Absorption::Detached;
        };
        position + 1
    } else {
        0 // A fresh reading can seed an independent tail.
    };
    if skip == published.len() {
        return Absorption::Joined;
    }
    let mut known: std::collections::HashSet<_> = entries
        .iter()
        .filter_map(|entry| entry.meta.id.as_deref())
        .collect();
    if published[skip..]
        .iter()
        .any(|entry| entry.meta.id.as_deref().is_none_or(|id| !known.insert(id)))
    {
        // Reusing a retained ID after the boundary does not prove forward
        // progress. Reject the entire publication rather than dropping a row.
        return Absorption::Detached;
    }
    entries.extend(published.into_iter().skip(skip));
    let excess = entries.len().saturating_sub(budget.max(1));
    entries.drain(..excess);
    Absorption::Joined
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
        .filter(|entry| entry.meta.id.as_ref().is_none_or(|id| !known.contains(id)))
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
    fn a_publication_without_the_retained_tail_reports_detachment() {
        let mut entries = vec![entry("a"), entry("b")];
        assert_eq!(
            absorb(&mut entries, vec![entry("x")], 16),
            Absorption::Detached
        );
        assert_eq!(ids(&entries), ["a", "b"]);
    }

    #[test]
    fn a_reused_tail_id_with_a_different_predecessor_is_not_overlap() {
        let mut entries = vec![entry("a"), entry("b")];
        let mut reused = entry("b");
        reused.meta = EntryMeta::new(Some("b".into()), Some("other".into()), None, json!({}));
        assert_eq!(
            absorb(&mut entries, vec![reused, entry("c")], 16),
            Absorption::Detached
        );
        assert_eq!(ids(&entries), ["a", "b"]);
    }

    #[test]
    fn a_repeated_older_id_after_overlap_does_not_advance_the_boundary() {
        // Projected histories need not provide a provider-native parent chain.
        let mut entries = vec![entry("a"), entry("b")];
        assert_eq!(
            absorb(&mut entries, vec![entry("b"), entry("c"), entry("a")], 16),
            Absorption::Detached
        );
        assert_eq!(ids(&entries), ["a", "b"]);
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
