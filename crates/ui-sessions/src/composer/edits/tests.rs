use octarium_api::{BackendId, WorkspaceKey};
use octarium_domain::{SessionId, workspace::WorkspaceId};

use super::*;

fn key() -> SessionKey {
    SessionKey {
        workspace: WorkspaceKey {
            backend: BackendId::parse("edits-test").unwrap(),
            workspace: WorkspaceId::new(),
        },
        session: SessionId::new("session"),
    }
}

fn source(key: &SessionKey, binding: u64) -> Source {
    Source {
        key: Some(key.clone()),
        slot: DraftMode::Prompt,
        binding,
        restoration: 0,
    }
}

fn ack(key: &SessionKey, binding: u64, version: u64) -> EditAck {
    EditAck {
        key: key.clone(),
        slot: DraftMode::Prompt,
        binding,
        restoration: 0,
        version,
    }
}

#[test]
fn ordinary_edit_appearance_excludes_other_sources_and_pinned_completion() {
    let key = key();
    let owner = source(&key, 1);
    let mut edits = vec![LocalEdit::capture(owner.clone(), "a".into()).unwrap()];
    assert!(ordinary_edits_pending(&edits, &owner));
    edits[0].version = 7;
    assert!(ordinary_edits_pending(&edits, &owner));
    edits[0].pinned_completion = true;
    assert!(!ordinary_edits_pending(&edits, &owner));
    edits[0].pinned_completion = false;
    edits.push(LocalEdit::capture(source(&key, 2), "b".into()).unwrap());
    assert!(!ordinary_edits_pending(&edits, &owner));
    assert!(!ordinary_edits_pending(&[], &owner));
}

#[test]
fn unsent_edits_from_one_source_coalesce_but_sent_ones_stay_ordered() {
    let key = key();
    let mut edits = Vec::new();
    enqueue_local_edit(
        &mut edits,
        LocalEdit::capture(source(&key, 1), "a".into()).unwrap(),
    );
    enqueue_local_edit(
        &mut edits,
        LocalEdit::capture(source(&key, 1), "ab".into()).unwrap(),
    );
    assert_eq!(edits.len(), 1);
    assert_eq!(
        pending_text(&edits, &key, DraftMode::Prompt, 1).as_deref(),
        Some("ab")
    );

    let mut completion = Completion::default();
    submit_first_edit(&mut edits, &mut completion, |_, _, _, _, _| Ok(7)).unwrap();
    enqueue_local_edit(
        &mut edits,
        LocalEdit::capture(source(&key, 1), "abc".into()).unwrap(),
    );
    assert_eq!(edits.len(), 2, "an admitted edit is never overwritten");
    assert_eq!(
        pending_text(&edits, &key, DraftMode::Prompt, 1).as_deref(),
        Some("abc")
    );
}

#[test]
fn only_the_fifo_head_is_submitted_and_admission_is_not_application() {
    let key = key();
    let mut edits = vec![
        LocalEdit::capture(source(&key, 1), "first".into()).unwrap(),
        LocalEdit::capture(source(&key, 2), "second".into()).unwrap(),
    ];
    let mut completion = Completion::default();
    let mut submitted = Vec::new();
    submit_first_edit(&mut edits, &mut completion, |_, _, binding, _, text| {
        submitted.push((binding, text));
        Ok(3)
    })
    .unwrap();
    assert_eq!(submitted, vec![(1, "first".to_owned())]);
    assert_eq!(edits.len(), 2, "admission does not retire the edit");
}

#[test]
fn an_exact_ack_retires_its_edit_only_once_the_observed_row_caught_up() {
    let key = key();
    let mut edits = vec![LocalEdit::capture(source(&key, 1), "text".into()).unwrap()];
    let mut completion = Completion::default();
    submit_first_edit(&mut edits, &mut completion, |_, _, _, _, _| Ok(5)).unwrap();

    // The row still shows an older version: keep both the edit and its ACK.
    let mut acks = vec![ack(&key, 1, 5)];
    confirm_local_edits(&mut edits, &mut acks, |_| Some(4), &mut completion);
    assert_eq!((edits.len(), acks.len()), (1, 1));

    // A foreign binding's ACK grants nothing and is dropped.
    acks.push(ack(&key, 9, 5));
    confirm_local_edits(&mut edits, &mut acks, |_| Some(4), &mut completion);
    assert_eq!((edits.len(), acks.len()), (1, 1));

    // Caught up, or the session is not observed at all: the exact ACK retires it.
    confirm_local_edits(&mut edits, &mut acks, |_| Some(5), &mut completion);
    assert!(edits.is_empty() && acks.is_empty());

    let mut edits = vec![LocalEdit::capture(source(&key, 1), "text".into()).unwrap()];
    submit_first_edit(&mut edits, &mut completion, |_, _, _, _, _| Ok(6)).unwrap();
    let mut acks = vec![ack(&key, 1, 6)];
    confirm_local_edits(&mut edits, &mut acks, |_| None, &mut completion);
    assert!(edits.is_empty() && acks.is_empty());
}

#[test]
fn adopted_proofs_wait_until_every_captured_edit_reached_the_worker() {
    let key = key();
    let proof = Proposal {
        request: Default::default(),
        source: source(&key, 1),
        authority_request: 1,
        observed_context: None,
        predecessor: None,
    };
    let edits = vec![LocalEdit::capture(source(&key, 1), "pending".into()).unwrap()];
    let mut acks = vec![proof.clone()];
    let mut admitted = 0;
    admit_binding_acks(&mut acks, &edits, |_| {
        admitted += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!((admitted, acks.len()), (0, 1));
    admit_binding_acks(&mut acks, &[], |_| {
        admitted += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!((admitted, acks.len()), (1, 0));
}
