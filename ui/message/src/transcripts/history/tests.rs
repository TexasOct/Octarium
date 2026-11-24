use octarium_api::snapshots::ReadingWindow;
use octarium_domain::session::{
    history::{EntryMeta, SessionEntryKind},
    message::{ContentBlock, MessageRole, NormalizedMessage},
};
use serde_json::json;

use super::*;
use crate::transcripts::{Transcripts, tests::fixture};

fn entry(id: &str, parent: Option<&str>, text: &str) -> SessionEntry {
    let mut message = NormalizedMessage::new(
        MessageRole::User,
        vec![ContentBlock::Text(text.into())],
        json!({}),
    );
    message.source_entry_id = Some(id.into());
    SessionEntry {
        meta: EntryMeta::new(Some(id.into()), parent.map(str::to_owned), None, json!({})),
        kind: SessionEntryKind::Message(message),
    }
}

fn window() -> (octarium_api::ServiceId, SessionSnapshot) {
    let (service, mut snapshot) = fixture(2);
    snapshot.reading_window = Some(ReadingWindow {
        timeline_start: 10,
        omitted_entries: 10,
    });
    snapshot.conversation.history_entries.push(EntryMeta::new(
        Some("entry-0".into()),
        Some("older-2".into()),
        None,
        json!({}),
    ));
    (service, snapshot)
}

#[test]
fn pages_join_exact_ancestors_not_append_order_or_other_branches() {
    let (_, snapshot) = window();
    let entries = vec![
        entry("older-1", None, "one"),
        entry("sibling", Some("older-1"), "wrong branch"),
        entry("older-2", Some("older-1"), "two"),
    ];
    let (prefix, join) = prefix(&snapshot, &entries);
    assert_eq!(join, HistoryJoin::Joined { missing: false });
    assert_eq!(
        prefix
            .history_entries
            .iter()
            .map(|e| e.id.as_deref().unwrap())
            .collect::<Vec<_>>(),
        ["older-1", "older-2"]
    );
    assert_eq!(
        snapshot.conversation.timeline.len(),
        2,
        "display cannot mutate authority"
    );
}

#[test]
fn missing_boundary_duplicates_and_cycles_never_infer_another_branch() {
    let (_, mut snapshot) = window();
    let cycle = vec![
        entry("older-2", Some("older-1"), "two"),
        entry("older-1", Some("older-2"), "one"),
    ];
    assert_eq!(prefix(&snapshot, &cycle).1, HistoryJoin::Invalid);
    assert_eq!(
        prefix(
            &snapshot,
            &[
                entry("older-2", None, "one"),
                entry("older-2", None, "duplicate")
            ]
        )
        .1,
        HistoryJoin::Invalid
    );
    let (partial, join) = prefix(&snapshot, &[entry("older-2", Some("missing"), "two")]);
    assert_eq!(partial.timeline.len(), 1);
    assert_eq!(join, HistoryJoin::Joined { missing: true });
    snapshot.conversation.history_entries.clear();
    let (partial, join) = prefix(&snapshot, &[entry("older-2", None, "two")]);
    assert!(partial.timeline.is_empty());
    assert_eq!(join, HistoryJoin::NoBoundary);
}

#[test]
fn excerpt_resolves_page_rows_and_the_recent_suffix_against_the_joined_timeline() {
    use octarium_domain::session::history::CanonicalEntryKind;

    use crate::navigation::{ViewportAnchor, ViewportSample};

    let (service, mut snapshot) = window();
    snapshot.conversation.history_entries[0].canonical_kind = CanonicalEntryKind::Message;
    let entries = vec![
        entry("older-1", None, "one"),
        entry("older-2", Some("older-1"), "two"),
    ];
    let mut owner = Transcripts::with_viewport_capture();
    let (rows, join) = owner.project_paged(&service, &snapshot, &entries, 1);
    assert_eq!(join, HistoryJoin::Joined { missing: false });
    let viewport = ViewportSample {
        anchor: ViewportAnchor {
            row: rows[1].id,
            intra: 4.0,
        },
        visible: vec![rows[1].id, rows[2].id],
        following: false,
    };
    let capture = owner
        .capture_viewport(
            &snapshot.key,
            &crate::navigation::PublishedProjection::new(&rows),
            &viewport,
        )
        .unwrap();
    assert_eq!(capture.anchor.entry_id.as_ref(), "older-2");
    let prose = capture
        .rows
        .iter()
        .map(|row| row.blocks[0].text.as_ref())
        .collect::<Vec<_>>();
    assert_eq!(prose, ["one", "two", "unchanged message 0"]);
}

#[test]
fn a_retained_prefix_drops_only_the_metadata_for_rows_replaced_by_the_suffix() {
    use octarium_domain::session::history::CanonicalEntryKind;

    use crate::navigation::{ViewportAnchor, ViewportSample};

    let (service, mut snapshot) = window();
    let entries = vec![
        entry("older-1", None, "verified older text"),
        entry("older-2", Some("older-1"), "previous text"),
    ];
    let mut owner = Transcripts::with_viewport_capture();
    owner.project_paged_window(&service, &snapshot, &entries, 1, 7);

    // The new suffix overlaps the retained prefix, but there is no metadata
    // for its first row, so the paging reader cannot prove a new ancestry join.
    snapshot.transcript.sources += 1;
    snapshot.conversation.history_entries.clear();
    let TimelineItem::HistoryMessage(first) = &mut snapshot.conversation.timeline[0] else {
        unreachable!()
    };
    first.source_entry_id = Some("unproven-boundary".into());
    let replacement = entry("older-2", Some("older-1"), "current text");
    let SessionEntryKind::Message(message) = replacement.kind else {
        unreachable!()
    };
    snapshot.conversation.timeline[1] = TimelineItem::HistoryMessage(message);
    let mut meta = replacement.meta;
    meta.canonical_kind = CanonicalEntryKind::Message;
    snapshot.conversation.history_entries.push(meta.clone());
    let (rows, join) = owner.project_paged_window(&service, &snapshot, &entries, 1, 7);
    assert_eq!(join, HistoryJoin::Retained);
    let last = rows.last().unwrap().id;
    let sample = ViewportSample {
        anchor: ViewportAnchor {
            row: last,
            intra: 5.0,
        },
        visible: vec![last],
        following: true,
    };
    let captured = owner
        .capture_viewport(
            &snapshot.key,
            &crate::navigation::PublishedProjection::new(&rows),
            &sample,
        )
        .unwrap();
    assert_eq!(captured.anchor.entry_id.as_ref(), "older-2");
    assert_eq!(
        captured.rows[0].blocks[0].text.as_ref(),
        "verified older text"
    );
    assert_eq!(captured.rows[1].blocks[0].text.as_ref(), "current text");

    // Actual duplicates in the live suffix remain ambiguous after the splice.
    snapshot.transcript.sources += 1;
    snapshot.conversation.history_entries.push(meta);
    let (rows, _) = owner.project_paged_window(&service, &snapshot, &entries, 1, 7);
    assert_eq!(rows.last().unwrap().id, last);
    assert!(
        owner
            .capture_viewport(
                &snapshot.key,
                &crate::navigation::PublishedProjection::new(&rows),
                &sample
            )
            .is_none()
    );
}

#[test]
fn prepending_pages_keeps_canonical_ids_and_unchanged_projection_is_shared() {
    let (service, snapshot) = window();
    let mut owner = Transcripts::default();
    let recent = owner.project(&service, &snapshot);
    let entries = vec![entry("older-2", Some("older-1"), "two")];
    let (first, join) = owner.project_paged(&service, &snapshot, &entries, 1);
    assert_eq!(join, HistoryJoin::Joined { missing: true });
    assert!(first.len() > recent.len());
    for old in recent.iter() {
        assert!(
            first.iter().any(|row| row.id == old.id),
            "prepending cannot re-key the recent suffix"
        );
    }
    let mut entries = entries;
    entries.insert(0, entry("older-1", None, "one"));
    let (second, join) = owner.project_paged(&service, &snapshot, &entries, 2);
    assert_eq!(join, HistoryJoin::Joined { missing: false });
    for old in first.iter() {
        assert!(second.iter().any(|row| row.id == old.id));
    }
    let (same, _) = owner.project_paged(&service, &snapshot, &entries, 2);
    assert!(std::sync::Arc::ptr_eq(&second, &same));
}

#[test]
fn sending_and_sliding_recent_boundary_keeps_verified_older_messages() {
    let (service, mut snapshot) = window();
    let entries = vec![
        entry("older-1", None, "one"),
        entry("older-2", Some("older-1"), "two"),
    ];
    let mut owner = Transcripts::default();
    let (before, _) = owner.project_paged_window(&service, &snapshot, &entries, 1, 7);
    let older_ids = before.iter().take(2).map(|row| row.id).collect::<Vec<_>>();
    // The recent suffix advances after SEND. entry-0 is no longer in that
    // suffix or in this fixed native page, but its exact parent was observed.
    snapshot.revision += 1;
    snapshot.transcript.sources += 1;
    snapshot.conversation.timeline.remove(0);
    snapshot.conversation.timeline_sequences.remove(0);
    snapshot.conversation.history_entries = vec![EntryMeta::new(
        Some("entry-1".into()),
        Some("entry-0".into()),
        None,
        json!({}),
    )];
    let (after, _) = owner.project_paged_window(&service, &snapshot, &entries, 1, 7);
    assert!(
        older_ids
            .iter()
            .all(|id| after.iter().any(|row| row.id == *id)),
        "loaded ancestors vanished on a new message"
    );
}

#[test]
fn missing_reconnect_boundary_keeps_the_last_verified_message_window() {
    let (service, mut snapshot) = window();
    let entries = vec![
        entry("older-1", None, "one"),
        entry("older-2", Some("older-1"), "two"),
    ];
    let mut owner = Transcripts::default();
    let (before, _) = owner.project_message_window(&service, &snapshot, &entries, (1, 7), 42);
    assert!(!before.is_empty());
    // The new observation has no usable boundary proof. That is not a command
    // to remove the previously verified history, even after the page cache expires.
    snapshot.revision += 1;
    snapshot.transcript.sources += 1;
    snapshot.conversation.timeline.clear();
    snapshot.conversation.timeline_sequences.clear();
    snapshot.conversation.history_entries.clear();
    snapshot.conversation.leaf_id = None;
    let (after, _) = owner.project_message_window(&service, &snapshot, &entries, (1, 7), 42);
    let older = before.iter().take(2).map(|row| row.id).collect::<Vec<_>>();
    assert!(
        older.iter().all(|id| after.iter().any(|row| row.id == *id)),
        "an unproven observation erased verified older messages"
    );
    snapshot.conversation.phase = octarium_domain::ConversationPhase::Streaming;
    snapshot.conversation.streaming =
        Some(octarium_domain::session::projection::StreamingMessage {
            blocks: std::collections::BTreeMap::from([(0, ContentBlock::Text("token-1".into()))])
                .into(),
            ..Default::default()
        });
    snapshot.transcript.active = Some(octarium_domain::session::provenance::StreamEpoch {
        epoch: 1,
        generation: Some(1),
        producer_message_id: Some("live-1".into()),
        role: MessageRole::Assistant,
        tool_call_id: None,
        tool_name: None,
        is_error: false,
    });
    snapshot.transcript.stream += 1;
    let (live, _) = owner.project_message_window(&service, &snapshot, &entries, (1, 7), 42);
    assert!(
        live.iter().any(|row| row
            .sections
            .iter()
            .any(|section| section.text.as_ref() == "token-1")),
        "retaining history froze the live stream"
    );
    let live_id = live
        .iter()
        .find(|row| {
            row.sections
                .iter()
                .any(|section| section.text.as_ref() == "token-1")
        })
        .unwrap()
        .id;
    snapshot
        .conversation
        .streaming
        .as_mut()
        .unwrap()
        .blocks
        .insert(0, ContentBlock::Text("token-12".into()));
    snapshot.transcript.stream += 1;
    let (updated, _) = owner.project_message_window(&service, &snapshot, &entries, (1, 7), 42);
    assert!(updated.iter().any(|row| {
        row.id == live_id
            && row
                .sections
                .iter()
                .any(|section| section.text.as_ref() == "token-12")
    }));
    assert!(
        older
            .iter()
            .all(|id| updated.iter().any(|row| row.id == *id))
    );
    // Restoring the same boundary resumes projection without changing row IDs.
    let (_, restored) = window();
    let (resumed, _) = owner.project_message_window(&service, &restored, &entries, (1, 7), 42);
    assert!(
        older
            .iter()
            .all(|id| resumed.iter().any(|next| next.id == *id))
    );
}

#[test]
fn empty_oversized_window_uses_explicit_native_leaf_not_newest_page_entry() {
    let (_, mut snapshot) = window();
    snapshot.conversation.timeline.clear();
    snapshot.conversation.timeline_sequences.clear();
    snapshot.conversation.leaf_id = Some("older-2".into());
    let (prefix, join) = prefix(
        &snapshot,
        &[
            entry("older-1", None, "one"),
            entry("older-2", Some("older-1"), "two"),
            entry("sibling", None, "not the observed leaf"),
        ],
    );
    assert_eq!(prefix.timeline.len(), 2);
    assert_eq!(join, HistoryJoin::Joined { missing: false });
}

#[test]
fn exact_fetched_producer_can_supply_missing_boundary_metadata() {
    let (_, mut snapshot) = window();
    snapshot.conversation.history_entries.clear();
    snapshot.conversation.timeline = vec![TimelineItem::Compaction(
        octarium_domain::session::conversation::CompactionItem::new(
            99,
            Some("entry-0".into()),
            octarium_domain::ActivityState::Succeeded,
            None,
            None,
            octarium_domain::TimelineSource::History,
        ),
    )];
    let (older, join) = prefix(
        &snapshot,
        &[
            entry("older-2", None, "ancestor"),
            entry("entry-0", Some("older-2"), "observed boundary"),
            entry("sibling", None, "unrelated"),
        ],
    );
    assert_eq!(join, HistoryJoin::Joined { missing: false });
    assert_eq!(older.history_entries.len(), 1);
    assert_eq!(older.history_entries[0].id.as_deref(), Some("older-2"));
}

#[test]
fn cache_rollover_keeps_only_verified_window_and_cannot_cross_readers() {
    let (_, snapshot) = window();
    let mut trail = Trail::default();
    let (_, joined, gap) = prefix_window(
        &snapshot,
        &[entry("older-2", Some("older-1"), "two")],
        7,
        &mut trail,
    );
    assert_eq!(joined, HistoryJoin::Joined { missing: true });
    assert!(!gap);
    // The old connecting payload is gone. Only its verified parent is legal.
    let entries = [
        entry("older-1", Some("older-0"), "one"),
        entry("sibling", None, "wrong"),
    ];
    let (older, joined, gap) = prefix_window(&snapshot, &entries, 7, &mut trail);
    assert_eq!(joined, HistoryJoin::Windowed { missing: true });
    assert!(gap);
    assert_eq!(older.history_entries.len(), 1);
    assert_eq!(older.history_entries[0].id.as_deref(), Some("older-1"));
    assert_eq!(
        trail.links.len(),
        1,
        "proof cannot retain evicted payloads or every old ID"
    );
    let (same, joined, gap) = prefix_window(&snapshot, &entries, 7, &mut trail);
    assert_eq!(same.history_entries.len(), 1);
    assert_eq!(joined, HistoryJoin::Windowed { missing: true });
    assert!(gap);
    let (foreign, _, gap) = prefix_window(&snapshot, &entries, 8, &mut trail);
    assert!(
        foreign.timeline.is_empty(),
        "a new reader must prove canonical connectivity again"
    );
    assert!(!gap);
}

#[test]
fn rolling_projection_inserts_an_explicit_gap_before_the_canonical_suffix() {
    let (service, snapshot) = window();
    let mut owner = Transcripts::default();
    owner.project_paged_window(
        &service,
        &snapshot,
        &[entry("older-2", Some("older-1"), "two")],
        1,
        9,
    );
    let (rows, join) =
        owner.project_paged_window(&service, &snapshot, &[entry("older-1", None, "one")], 2, 9);
    assert_eq!(join, HistoryJoin::Windowed { missing: false });
    assert!(!rows.is_empty());
    let projector = owner.projectors.get(&snapshot.key).unwrap();
    assert_eq!(projector.trail.links.len(), 1);
    // Gap is a real non-authoritative presentation boundary, not a false adjacency.
    let (same, _) =
        owner.project_paged_window(&service, &snapshot, &[entry("older-1", None, "one")], 2, 9);
    assert!(std::sync::Arc::ptr_eq(&rows, &same));
}

#[test]
fn sliding_downward_advances_verified_leaf_and_clears_gap_at_boundary() {
    let (service, snapshot) = window();
    let mut owner = Transcripts::default();
    let e0 = entry("older-0", None, "zero");
    let e1 = entry("older-1", Some("older-0"), "one");
    let e2 = entry("older-2", Some("older-1"), "two");

    // Full initial window joined to live boundary (parent = older-2).
    let (_, join) =
        owner.project_paged_window(&service, &snapshot, &[e1.clone(), e2.clone()], 1, 9);
    assert_eq!(join, HistoryJoin::Joined { missing: true });
    assert!(owner.gap_row(&snapshot.key).is_none());

    // Record the verified checkpoint in the newer chunk before evicting e2.
    let checkpoint = owner
        .newest_verified_in(&snapshot.key, std::slice::from_ref(&e2))
        .expect("e2 was verified before eviction");
    assert_eq!(checkpoint, ("older-2".into(), Some("older-1".into())));

    // Slide upward: prepend e0, evict e2 -> Windowed with an explicit gap row.
    let (_, join) =
        owner.project_paged_window(&service, &snapshot, &[e0.clone(), e1.clone()], 2, 9);
    assert_eq!(join, HistoryJoin::Windowed { missing: false });
    assert!(owner.gap_row(&snapshot.key).is_some());

    // Slide downward: reload e2, evict e0, advance verified leaf -> Joined, gap gone.
    owner.advance_verified_leaf(&snapshot.key, checkpoint, 9);
    let (_, join) =
        owner.project_paged_window(&service, &snapshot, &[e1.clone(), e2.clone()], 3, 9);
    assert_eq!(join, HistoryJoin::Joined { missing: true });
    assert!(owner.gap_row(&snapshot.key).is_none());
}

#[test]
fn retained_window_continues_walking_older_ancestors_after_live_suffix_advances() {
    let (service, mut snapshot) = window();
    let mut owner = Transcripts::default();
    let e0 = entry("older-0", None, "zero");
    let e1 = entry("older-1", Some("older-0"), "one");
    let e2 = entry("older-2", Some("older-1"), "two");

    let (_, join) =
        owner.project_paged_window(&service, &snapshot, &[e1.clone(), e2.clone()], 1, 9);
    assert_eq!(join, HistoryJoin::Joined { missing: true });

    // Live suffix jumps far ahead beyond the recent metadata bridge while the
    // user is sliding further into older history (e2 evicted, e0 prepended).
    snapshot.revision += 1;
    snapshot.transcript.sources += 1;
    snapshot.conversation.history_entries.clear();
    let TimelineItem::HistoryMessage(first) = &mut snapshot.conversation.timeline[0] else {
        unreachable!()
    };
    first.source_entry_id = Some("far-live-entry".into());
    snapshot.conversation.history_entries.push(EntryMeta::new(
        Some("far-live-entry".into()),
        Some("unloaded-parent".into()),
        None,
        json!({}),
    ));

    let (rows, join) =
        owner.project_paged_window(&service, &snapshot, &[e0.clone(), e1.clone()], 2, 9);
    assert_eq!(join, HistoryJoin::Retained);
    assert!(owner.gap_row(&snapshot.key).is_some());
    assert!(
        owner.proves_paged_entry(&snapshot.key, "older-0"),
        "newly prepended strict ancestor must be projected even in Retained mode"
    );
    assert!(
        rows.len() >= 4,
        "expected older-0, older-1, gap, and live rows; got {}",
        rows.len()
    );
}
