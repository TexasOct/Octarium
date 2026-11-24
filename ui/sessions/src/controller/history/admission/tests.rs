use octarium_domain::session::{
    history::{EntryMeta, SessionEntry, SessionEntryKind},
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

fn anonymous() -> SessionEntry {
    let message = NormalizedMessage::new(
        MessageRole::User,
        vec![ContentBlock::Text("live".into())],
        json!({"live": true}),
    );
    SessionEntry {
        meta: EntryMeta::new(None, None, None, json!({"live": true})),
        kind: SessionEntryKind::Message(message),
    }
}

#[test]
fn candidate_payload_is_copied_only_after_it_passes() {
    let entries = vec![entry("one"), entry("two")];
    let admitted = checked_entries(entries.iter()).unwrap();
    assert_eq!(admitted, entries);
}

#[test]
fn repeated_native_identity_is_invalid() {
    let entries = vec![entry("one"), entry("one")];
    assert_eq!(
        checked_entries(entries.iter()),
        Err(AdmissionError::Invalid)
    );
}

#[test]
fn live_records_without_native_identity_do_not_repeat() {
    let entries = vec![anonymous(), anonymous()];
    assert_eq!(checked_entries(entries.iter()).unwrap().len(), 2);
}

#[test]
fn entry_bound_is_checked_before_the_payload_is_copied() {
    let entries: Vec<_> = (0..MAX_WINDOW_ENTRIES)
        .map(|index| entry(&index.to_string()))
        .chain(std::iter::once(entry("overflow")))
        .collect();
    assert_eq!(
        checked_entries(entries.iter()),
        Err(AdmissionError::Backpressure)
    );
    assert_eq!(
        checked_entries(entries[..MAX_WINDOW_ENTRIES].iter())
            .unwrap()
            .len(),
        MAX_WINDOW_ENTRIES
    );
}
