//! Current binding equivalents of the retained native-editor regressions.
//! These are protocol tests, not claims about AppKit setters or IME delivery.
use octarium_api::{BackendId, WorkspaceKey};
use octarium_domain::{SessionId, workspace::WorkspaceId};

use super::*;
use crate::composer::protocol::Selection;

pub(crate) fn proposal(text: &str) -> Proposal {
    Proposal {
        request: EditorRequest {
            text: text.into(),
            editable: true,
            ..Default::default()
        },
        source: Source {
            key: Some(SessionKey {
                workspace: WorkspaceKey {
                    backend: BackendId::parse("native-regression").unwrap(),
                    workspace: WorkspaceId::new(),
                },
                session: SessionId::new("source"),
            }),
            slot: DraftMode::Prompt,
            binding: 3,
            restoration: 4,
        },
        authority_request: 5,
        observed_context: Some((Some(6), Some(7))),
        predecessor: None,
    }
}

pub(crate) fn event(proposal: &Proposal) -> EditorEvent {
    EditorEvent {
        kind: EventKind::Adopted,
        request_id: Some(proposal.request.request_id),
        source: Some(proposal.source.clone()),
        authority_request: Some(proposal.authority_request),
        current: EditorSnapshot {
            text: proposal.request.text.clone(),
            selection: proposal.request.selection.unwrap_or_else(|| {
                let end = proposal.request.text.encode_utf16().count();
                Selection {
                    anchor: end,
                    head: end,
                }
            }),
            editable: proposal.request.editable,
        },
        marked: false,
    }
}

pub(crate) fn adopted(text: &str) -> (Binding, Proposal, EditorSnapshot) {
    let mut binding = Binding::new();
    binding.propose(proposal(text), false).unwrap();
    let proposal = binding.proposal().unwrap();
    let native = event(&proposal);
    assert_eq!(binding.receive(&native).adopted, Some(proposal.clone()));
    (binding, proposal, native.current)
}

#[test]
fn equal_text_needs_exact_native_adoption_after_each_source_or_authority_change() {
    for changed in 0..5 {
        let (mut binding, old, _) = adopted("equal text");
        let mut next = old.clone();
        match changed {
            0 => next.source.key.as_mut().unwrap().session = SessionId::new("replacement"),
            1 => next.source.binding += 1,
            2 => next.source.restoration += 1,
            3 => next.authority_request += 1,
            _ => next.observed_context = Some((Some(6), Some(8))),
        }
        binding.propose(next, false).unwrap();
        let next = binding.proposal().unwrap();
        assert_ne!(next.request.request_id, old.request.request_id);
        assert!(!binding.ready(&next.source));
        assert!(binding.receive(&event(&old)).adopted.is_none());
        assert!(!binding.ready(&next.source));
        assert_eq!(binding.receive(&event(&next)).adopted, Some(next.clone()));
        assert!(binding.ready(&next.source));
        assert!(
            binding.receive(&event(&next)).adopted.is_none(),
            "no duplicate Bound proof"
        );
    }
}

#[test]
fn external_rollback_to_original_bytes_still_requires_native_adoption() {
    let (mut binding, original, _) = adopted("draft");
    let mut changed = event(&original);
    changed.kind = EventKind::Changed;
    changed.current.text = "draftx".into();
    assert!(binding.receive(&changed).edit.is_some());
    let mut settled = original.clone();
    settled.request.text = "draftx".into();
    binding.propose(settled, false).unwrap();
    assert_eq!(binding.proposal(), Some(original.clone()));

    // Equality with immutable original proposal bytes is not proof of the
    // native editor's latest text. A remote rollback must actually apply.
    binding.propose(original.clone(), false).unwrap();
    let rollback = binding.proposal().unwrap();
    assert_ne!(rollback.request.request_id, original.request.request_id);
    assert_eq!(rollback.request.text, "draft");
    assert!(!binding.ready(&rollback.source));
    assert_eq!(
        binding.receive(&event(&rollback)).adopted,
        Some(rollback.clone())
    );
    let request = binding.output.request_id;
    binding.propose(rollback, false).unwrap();
    assert_eq!(
        binding.output.request_id, request,
        "unchanged adopted text remains quiescent"
    );
}

#[test]
fn acknowledged_native_typing_does_not_require_reapplying_the_same_text() {
    let (mut binding, original, _) = adopted("draft");
    for text in ["draftx", "draft", "draft中", "draft"] {
        let mut changed = event(&original);
        changed.kind = EventKind::Changed;
        changed.current.text = text.into();
        let end = text.encode_utf16().count();
        changed.current.selection = Selection {
            anchor: end,
            head: end,
        };
        assert!(binding.receive(&changed).edit.is_some());
        let mut next = original.clone();
        next.request.text = text.into();
        binding.propose(next, false).unwrap();
        assert_eq!(
            binding.proposal(),
            Some(original.clone()),
            "the editor already witnessed this same-owner text"
        );
        assert!(binding.ready(&original.source));
    }
    let mut replacement = original.clone();
    replacement.request.text = "remote replacement".into();
    binding.propose(replacement, false).unwrap();
    assert_ne!(
        binding.proposal().unwrap().request.request_id,
        original.request.request_id
    );
    assert!(!binding.ready(&original.source));
}

#[test]
fn uncorrelated_or_inexact_readback_cannot_acknowledge_a_proposal() {
    for mismatch in 0..8 {
        let mut binding = Binding::new();
        let mut request = proposal("A😀中"); // four UTF-16 code units, not three bytes/scalars.
        request.request.selection = Some(Selection { anchor: 1, head: 3 });
        binding.propose(request, false).unwrap();
        let pending = binding.proposal().unwrap();
        let mut wrong = event(&pending);
        match mismatch {
            0 => wrong.request_id = Some(pending.request.request_id + 1),
            1 => wrong.source.as_mut().unwrap().restoration += 1,
            2 => wrong.authority_request = Some(pending.authority_request + 1),
            3 => wrong.current.text.push('x'),
            4 => wrong.current.editable = false,
            5 => wrong.current.selection = Selection { anchor: 1, head: 5 },
            6 => wrong.current.selection = Selection { anchor: 0, head: 0 },
            _ => wrong.marked = true,
        }
        assert!(binding.receive(&wrong).adopted.is_none());
        assert!(!binding.ready(&pending.source));
        assert_eq!(
            binding.receive(&event(&pending)).adopted,
            Some(pending.clone())
        );
        assert!(binding.ready(&pending.source));
    }
}

#[test]
fn ime_commit_keeps_original_source_until_both_composition_and_worker_custody_settle() {
    let (mut binding, original, _) = adopted("before");
    let mut changed = event(&original);
    changed.kind = EventKind::Changed;
    changed.marked = true;
    changed.current.text = "中".into();
    let effects = binding.receive(&changed);
    assert!(effects.edit.is_none());
    assert_eq!(
        effects.composition,
        Some((original.source.clone(), "中".into(), true))
    );
    let mut replacement = original.clone();
    replacement.source.binding += 1;
    replacement.request.text = "other draft".into();
    binding.propose(replacement.clone(), false).unwrap();
    assert_eq!(binding.proposal(), Some(original.clone()));

    changed.marked = false;
    changed.current.text = "中文😀".into();
    changed.current.selection = Selection { anchor: 4, head: 4 };
    let committed = binding.receive(&changed);
    assert_eq!(
        committed.edit,
        Some((original.source.clone(), "中文😀".into()))
    );
    assert_eq!(
        committed.composition,
        Some((original.source.clone(), "中文😀".into(), false))
    );
    assert!(binding.receive(&changed).edit.is_none());
    binding.propose(replacement.clone(), true).unwrap();
    assert_eq!(
        binding.proposal(),
        Some(original.clone()),
        "pending worker edit retains its owner"
    );
    binding.propose(replacement, false).unwrap();
    let replacement = binding.proposal().unwrap();
    assert_eq!(
        replacement.predecessor,
        Some((original.request.request_id, changed.current.clone()))
    );
    changed.current.text.push('!');
    let late = binding.receive(&changed);
    assert_eq!(late.edit, Some((original.source, "中文😀!".into())));
    assert!(!binding.ready(&replacement.source));
}

#[test]
fn rejected_candidate_keeps_confirmed_custody_and_readback_quarantine_is_terminal() {
    let (mut binding, original, snapshot) = adopted("confirmed");
    let mut next = original.clone();
    next.source.binding += 1;
    next.request.text = "candidate must not become the predecessor".into();
    binding.propose(next.clone(), false).unwrap();
    let candidate = binding.proposal().unwrap();
    let mut rejected = event(&candidate);
    rejected.kind = EventKind::Rejected;
    assert!(binding.receive(&rejected).error.is_some());
    assert_eq!(binding.revocation().unwrap().source, original.source);
    binding.propose(next, false).unwrap();
    let candidate = binding.proposal().unwrap();
    assert_eq!(
        candidate.predecessor,
        Some((original.request.request_id, snapshot.clone()))
    );
    let mut failed = event(&candidate);
    failed.kind = EventKind::Quarantined;
    failed.current.text = "unverified readback".into();
    assert!(binding.receive(&failed).error.is_some());
    assert!(binding.failure().is_some());
    assert!(binding.proposal().is_none());
    assert!(binding.revocation().is_none());
    assert!(!binding.ready(&original.source));
    assert_eq!(
        binding.latest_adopted_snapshot(),
        Some((original.source, snapshot, false))
    );
    binding.propose(proposal("retry"), false).unwrap();
    assert!(
        binding.proposal().is_none(),
        "quarantine must not silently retry this mount"
    );
    assert!(binding.receive(&event(&candidate)).adopted.is_none());
}

#[test]
fn only_witnessed_same_owner_ordinary_races_are_non_user_facing() {
    for mismatch in 0..17 {
        let (mut binding, old, _) = adopted("confirmed input");
        let mut next = old.clone();
        next.request.status = "Saved".into();
        match mismatch {
            1 => next.source.key.as_mut().unwrap().session = SessionId::new("foreign"),
            2 => next.authority_request += 1,
            3 => next.observed_context = Some((Some(6), Some(8))),
            4 => next.source.binding += 1,
            5 => next.source.restoration += 1,
            6 => next.request.selection = Some(Selection { anchor: 0, head: 0 }),
            7 => next.request.completion_precondition = Some(Default::default()),
            16 => next.request.text = "independent meaningful update".into(),
            _ => {}
        }
        binding.propose(next, false).unwrap();
        let candidate = binding.proposal().unwrap();
        let mut changed = event(&old);
        changed.kind = EventKind::Changed;
        changed.current.selection = Selection { anchor: 2, head: 2 };
        if mismatch == 8 {
            changed.current.editable = false;
        }
        if mismatch == 9 {
            changed.marked = true;
        }
        if mismatch == 13 {
            changed.current.selection.head = 100;
        }
        if mismatch != 10 {
            assert!(binding.receive(&changed).error.is_none());
        }
        if mismatch == 11 {
            binding
                .proposal
                .as_mut()
                .unwrap()
                .predecessor
                .as_mut()
                .unwrap()
                .0 += 1;
        }
        if mismatch == 12 {
            binding.proposal.as_mut().unwrap().predecessor = None;
        }
        let mut rejected = event(&candidate);
        rejected.kind = EventKind::Rejected;
        rejected.current = changed.current.clone();
        if mismatch == 14 {
            rejected.current.text.push_str("unobserved");
        }
        if mismatch == 15 {
            rejected.marked = true;
        }
        let effects = binding.receive(&rejected);
        assert_eq!(effects.error.is_none(), mismatch == 0, "case {mismatch}");
        assert!(effects.adopted.is_none() && effects.edit.is_none());
        assert!(binding.proposal().is_none());
        assert!(
            !binding.ready(&old.source),
            "even safe deferral grants no Bound"
        );
        assert_eq!(binding.latest_adopted_snapshot().unwrap().0, old.source);
    }
}

#[test]
fn uncorrelated_rejection_cannot_retire_or_acknowledge_a_current_candidate() {
    for mismatch in 0..3 {
        let (mut binding, old, _) = adopted("confirmed input");
        let mut next = old.clone();
        next.request.status = "Saved".into();
        binding.propose(next, false).unwrap();
        let candidate = binding.proposal().unwrap();
        let mut rejected = event(&candidate);
        rejected.kind = EventKind::Rejected;
        match mismatch {
            0 => rejected.request_id = Some(old.request.request_id),
            1 => rejected.authority_request = Some(candidate.authority_request + 1),
            _ => {
                rejected
                    .source
                    .as_mut()
                    .unwrap()
                    .key
                    .as_mut()
                    .unwrap()
                    .session = SessionId::new("foreign")
            }
        }
        let effects = binding.receive(&rejected);
        assert!(effects.error.is_none() && effects.adopted.is_none());
        assert_eq!(binding.proposal(), Some(candidate));
        assert!(!binding.ready(&old.source));
    }
}
