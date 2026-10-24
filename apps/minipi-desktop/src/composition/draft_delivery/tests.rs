use super::*;
fn draft() -> FileDraft {
    FileDraft {
        workspace_id: WorkspaceId::parse("work").unwrap(),
        file_id: WorkspaceFileId::new("file.txt").unwrap(),
        revision: 7,
        text: "retained".into(),
        baseline_text: None,
        baseline_fingerprint: None,
        line_ending: minipi_backend::files::LineEnding::None,
        source_state: minipi_backend::persistence::DraftSourceState::Deleted,
    }
}
#[test]
fn foreign_equal_ids_cannot_claim_or_drop_other_registry_payload() {
    let a = DraftDelivery::default();
    let b = DraftDelivery::default();
    let original = draft();
    let ta = a.queue(original.clone()).unwrap();
    let tb = b.queue(original.clone()).unwrap();
    assert_eq!(ta.delivery_id(), tb.delivery_id());
    assert!(
        b.claim(ta.as_ref(), &original.workspace_id, &original.file_id)
            .is_err()
    );
    drop(ta);
    assert!(a.payloads.lock().unwrap().is_empty());
    assert_eq!(b.payloads.lock().unwrap().len(), 1);
    assert_eq!(
        b.claim(tb.as_ref(), &original.workspace_id, &original.file_id)
            .unwrap()
            .text,
        "retained"
    );
    assert!(
        b.claim(tb.as_ref(), &original.workspace_id, &original.file_id)
            .is_err()
    );
    drop(tb);
    assert!(b.payloads.lock().unwrap().is_empty());
}
#[test]
fn cancelled_load_drops_all_original_payloads() {
    let registry = DraftDelivery::default();
    let tickets = vec![
        registry.queue(draft()).unwrap(),
        registry.queue(draft()).unwrap(),
    ];
    assert_eq!(registry.payloads.lock().unwrap().len(), 2);
    drop(tickets);
    assert!(registry.payloads.lock().unwrap().is_empty());
}
