//! Predicate tests ported from `editor/original_resource.rs::status_tests`.
//!
//! The `FileResourceState -> FileEditorStatus` derivation itself now belongs to
//! the policy adapter, so these tests assert the predicates on the live
//! `EditorStatus` the adapter returns.
use crate::client::EditorStatus;

#[test]
fn write_failures_keep_the_dirty_marker() {
    let status = EditorStatus::Failed {
        detail: "disk full".into(),
        dirty: true,
    };
    assert!(matches!(status, EditorStatus::Failed { dirty: true, .. }));
    assert!(status.is_dirty());
    assert!(status.is_editable());
    assert!(!status.needs_decision());
}

#[test]
fn conflict_and_deletion_require_a_decision() {
    let conflict = EditorStatus::Conflict;
    assert!(conflict.needs_decision());
    let deleted = EditorStatus::Deleted { dirty: true };
    assert!(deleted.needs_decision());
    assert!(deleted.is_dirty());
}
