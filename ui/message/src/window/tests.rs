use octarium_domain::session::{
    history::{EntryMeta, SessionEntry, SessionEntryKind},
    message::{ContentBlock, MessageRole, NormalizedMessage},
};
use serde_json::json;

use super::*;

fn entry(id: &str, parent: Option<&str>) -> SessionEntry {
    let mut message = NormalizedMessage::new(
        MessageRole::User,
        vec![ContentBlock::Text(id.into())],
        json!({"id": id}),
    );
    message.source_entry_id = Some(id.into());
    SessionEntry {
        meta: EntryMeta::new(
            Some(id.into()),
            parent.map(str::to_owned),
            None,
            json!({"id": id}),
        ),
        kind: SessionEntryKind::Message(message),
    }
}

fn large_entry(id: &str, parent: Option<&str>, bytes: usize) -> SessionEntry {
    let mut entry = entry(id, parent);
    entry.meta.raw = json!({"payload": "x".repeat(bytes)}).into();
    entry
}

fn status(reader: u64, pages: bool) -> WindowStatus {
    WindowStatus {
        reader_revision: reader,
        has_pages: pages,
    }
}

fn ids(window: &MessageWindow) -> Vec<&str> {
    window
        .entries()
        .iter()
        .map(|entry| entry.meta.id.as_deref().unwrap())
        .collect()
}

#[test]
fn replacement_reader_cannot_erase_prefix_on_its_second_page() {
    let mut window = MessageWindow::new(1);
    let one = entry("one", None);
    let two = entry("two", Some("one"));
    window
        .adopt(
            &[one.clone(), two.clone()],
            status(7, true),
            MAX_WINDOW_ENTRIES,
        )
        .unwrap();
    assert_eq!(
        window.adopt(
            &[entry("new-tail", Some("new-middle"))],
            status(8, true),
            MAX_WINDOW_ENTRIES
        ),
        Err(AdmissionError::Disconnected)
    );
    assert_eq!(ids(&window), ["one", "two"]);
    assert!(window.bridging());
    assert_eq!(
        window.adopt(
            &[
                entry("new-middle", Some("two")),
                entry("new-tail", Some("new-middle"))
            ],
            status(8, true),
            MAX_WINDOW_ENTRIES
        ),
        Err(AdmissionError::Disconnected)
    );
    assert_eq!(ids(&window), ["one", "two"]);
    window
        .adopt(
            &[
                two,
                entry("new-middle", Some("two")),
                entry("new-tail", Some("new-middle")),
            ],
            status(8, true),
            MAX_WINDOW_ENTRIES,
        )
        .unwrap();
    assert_eq!(ids(&window), ["one", "two", "new-middle", "new-tail"]);
}

#[test]
fn pinned_replacement_keeps_the_viewport_until_exact_overlap_arrives() {
    let mut window = MessageWindow::new(1);
    let one = entry("one", None);
    let two = entry("two", Some("one"));
    window
        .adopt(&[one, two.clone()], status(7, true), MAX_WINDOW_ENTRIES)
        .unwrap();
    window.set_pinned_entries(vec!["one".into()]);
    let before = window.entries().clone();
    let new_tail = entry("new-tail", Some("two"));
    assert_eq!(
        window.adopt(
            std::slice::from_ref(&new_tail),
            status(8, true),
            MAX_WINDOW_ENTRIES
        ),
        Err(AdmissionError::Disconnected)
    );
    assert!(Arc::ptr_eq(&before, window.entries()));
    assert_eq!(window.reader_revision(), 8);
    assert!(window.bridging());
    window
        .adopt(&[two, new_tail], status(8, true), MAX_WINDOW_ENTRIES)
        .unwrap();
    assert_eq!(ids(&window), ["one"]);
}

#[test]
fn failed_pages_never_replace_the_displayed_window() {
    let mut window = MessageWindow::new(1);
    window
        .adopt(&[entry("older", None)], status(7, true), MAX_WINDOW_ENTRIES)
        .unwrap();
    let before = window.entries().clone();
    window
        .adopt(&[], status(0, false), MAX_WINDOW_ENTRIES)
        .unwrap();
    assert!(Arc::ptr_eq(&before, window.entries()));
}

#[test]
fn conflicting_overlap_and_over_budget_candidates_are_non_destructive() {
    let old = vec![entry("one", None), entry("two", Some("one"))];
    let mut conflict = old[1].clone();
    conflict.meta.parent_id = Some("another-branch".into());
    assert_eq!(
        merge_refresh(&old, &[conflict]),
        Err(AdmissionError::Invalid)
    );
    let too_many: Vec<_> = (0..=MAX_WINDOW_ENTRIES)
        .map(|i| entry(&format!("id-{i}"), None))
        .collect();
    assert_eq!(
        checked_entries(too_many.iter()),
        Err(AdmissionError::Backpressure)
    );
    assert_eq!(
        checked_entries([&old[0], &old[0]].into_iter()),
        Err(AdmissionError::Invalid)
    );
}

#[test]
fn viewport_keeps_large_pins_and_neighbours() {
    let entries = vec![
        entry("one", None),
        large_entry("large", Some("one"), 17 * 1024 * 1024),
        entry("three", Some("large")),
    ];
    let kept = viewport_entries(&entries, &["one".into()], MAX_WINDOW_ENTRIES).unwrap();
    assert_eq!(
        kept.iter()
            .map(|entry| entry.meta.id.as_deref())
            .collect::<Vec<_>>(),
        [Some("one"), Some("large"), Some("three")],
        "payload size clipped the viewport neighbourhood"
    );
    let kept = older_viewport_entries(&entries, &["large".into()], MAX_WINDOW_ENTRIES).unwrap();
    assert_eq!(
        kept.iter()
            .map(|entry| entry.meta.id.as_deref())
            .collect::<Vec<_>>(),
        [Some("one"), Some("large")],
        "a large visible pin must remain admissible"
    );
}

#[test]
fn missing_pins_are_disconnected_instead_of_silently_dropped() {
    assert_eq!(
        viewport_entries(
            &[entry("one", None)],
            &["missing".into()],
            MAX_WINDOW_ENTRIES
        ),
        Err(AdmissionError::Disconnected)
    );
}

#[test]
fn custody_shares_the_count_allowance_with_protocol_entries() {
    let mut window = MessageWindow::new(1);
    window.set_entries(vec![entry("protocol", None)]);
    window.seed_custody(
        (0..MAX_WINDOW_ENTRIES)
            .map(|i| entry(&format!("id-{i}"), None))
            .collect(),
    );
    let display = window.display_entries();
    assert_eq!(display.len(), MAX_WINDOW_ENTRIES);
    assert_eq!(display[0].meta.id.as_deref(), Some("protocol"));
    assert_eq!(display[1].meta.id.as_deref(), Some("id-1"));
    assert!(!window.custody_ids().contains("id-0"));
}

#[test]
fn jump_latest_drops_payload_and_viewport_state() {
    let mut window = MessageWindow::new(1);
    window
        .adopt(&[entry("one", None)], status(7, true), MAX_WINDOW_ENTRIES)
        .unwrap();
    window.set_pinned_entries(vec!["one".into()]);
    window.jump_latest();
    assert!(window.entries().is_empty());
    assert!(!window.has_payload());
    assert!(!window.has_pins());
    assert_eq!(window.reader_revision(), 0);
    assert!(matches!(
        window.refill_older(&[], status(0, false), false, MAX_WINDOW_ENTRIES),
        Ok(OlderRefill::Remote)
    ));
}
