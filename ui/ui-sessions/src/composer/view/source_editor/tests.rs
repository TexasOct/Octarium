//! The shared host preserves source custody; these are not AppKit/IME tests.
use super::*;
use crate::composer::{
    binding::{
        Binding,
        tests::{event, proposal},
    },
    protocol::{EditorSnapshot, EventKind, Selection},
};

#[test]
fn a_keyless_source_still_requires_exact_correlated_native_adoption() {
    let mut binding = Binding::new();
    let mut original = proposal("pre-workspace 🧑‍💻 draft");
    original.source.key = None;
    original.observed_context = None;
    binding.propose(original, false).unwrap();
    let original = binding.proposal().unwrap();
    assert!(!binding.ready(&original.source));
    let adopted = event(&original);
    let Some(SourceEditorEvent::Editor(adopted)) =
        decode_event("editor", &serde_json::to_value(adopted).unwrap())
    else {
        panic!("native event lost the keyless source")
    };
    assert_eq!(adopted.source.as_ref().unwrap().key, None);
    assert_eq!(binding.receive(&adopted).adopted, Some(original.clone()));
    assert!(binding.ready(&original.source));

    let mut next = original.clone();
    next.source.restoration += 1;
    binding.propose(next, false).unwrap();
    let next = binding.proposal().unwrap();
    assert!(binding.receive(&adopted).adopted.is_none());
    assert!(!binding.ready(&next.source));
    assert_eq!(binding.receive(&event(&next)).adopted, Some(next.clone()));
    assert!(binding.ready(&next.source));
}

#[test]
fn typed_native_observations_keep_marked_text_utf16_and_attachment_occurrences() {
    let mut original = proposal("中😀");
    original.source.key = None;
    let current = EditorSnapshot {
        text: "中😀".into(),
        selection: Selection { anchor: 1, head: 3 },
        editable: true,
    };
    let input = EditorEvent {
        kind: EventKind::Changed,
        request_id: Some(19),
        current: current.clone(),
        source: Some(original.source.clone()),
        authority_request: Some(31),
        marked: true,
    };
    let Some(SourceEditorEvent::Editor(observed)) =
        decode_event("editor", &serde_json::to_value(&input).unwrap())
    else {
        panic!("expected editor observation")
    };
    assert!(observed.marked);
    assert_eq!(observed.current, current);
    assert_eq!(observed.source, input.source);
    assert_eq!(observed.authority_request, Some(31));
    let paste = AttachmentPaste {
        proposal: original.clone(),
        snapshot: current,
        files: vec!["/same.txt".into(), "/same.txt".into()],
        image: Some("data:image/png;base64,unchanged".into()),
        failure: None,
    };
    let Some(SourceEditorEvent::AttachmentPaste(observed)) =
        decode_event("attachmentPaste", &serde_json::to_value(&paste).unwrap())
    else {
        panic!("expected attachment observation")
    };
    assert_eq!(observed.proposal, original);
    assert_eq!(observed.files, paste.files);
    assert_eq!(observed.image, paste.image);
}

#[test]
fn malformed_or_unrelated_native_messages_do_not_synthesize_editor_authority() {
    for name in [
        "editor",
        "measure",
        "attachmentPaste",
        "completion",
        "unknown",
        "focused",
    ] {
        assert!(decode_event(name, &serde_json::Value::Null).is_none());
    }
    assert!(decode_event("editor", &serde_json::json!({"text": "not an adoption"})).is_none());
}
