use super::*;

mod geometry;

fn operation(owner: u64, request: u64, state: SyntaxOperationState) -> SyntaxOperation {
    SyntaxOperation {
        owner: SyntaxOwner(owner),
        request: SyntaxRequest(request),
        kind: SyntaxOperationKind::Reload,
        state,
    }
}
fn completed(owner: u64, request: u64) -> SyntaxOperation {
    operation(
        owner,
        request,
        SyntaxOperationState::Completed {
            diagnostics: vec![],
        },
    )
}

#[test]
fn newer_local_admission_prunes_older_external_and_late_external_cannot_reappear() {
    let mut state = SyntaxResourceState::default();
    state.attached(SyntaxOwner(1));
    state.published(operation(1, 1, SyntaxOperationState::Pending));
    assert!(state.external.is_some());
    state.admitted(SyntaxOperationKind::Reload, Ok(SyntaxRequest(2)));
    assert!(state.external.is_none());
    state.published(completed(1, 1));
    assert!(state.external.is_none());
    state.published(completed(1, 2));
    assert!(matches!(
        state.local,
        LocalOperation::Completed {
            request: SyntaxRequest(2),
            ..
        }
    ));
    state.published(operation(1, 2, SyntaxOperationState::Pending));
    assert!(matches!(state.local, LocalOperation::Completed { .. }));
    assert!(state.external.is_none());
}

#[test]
fn newer_external_survives_older_local_terminal_and_terminal_before_return_is_claimed() {
    let mut state = SyntaxResourceState::default();
    state.attached(SyntaxOwner(1));
    state.admitted(SyntaxOperationKind::Reload, Ok(SyntaxRequest(1)));
    state.published(operation(1, 2, SyntaxOperationState::Pending));
    state.published(completed(1, 1));
    assert_eq!(state.external.as_ref().unwrap().request, SyntaxRequest(2));
    state.published(completed(1, 2));
    state.admitted(SyntaxOperationKind::Reload, Ok(SyntaxRequest(2)));
    assert!(matches!(
        state.local,
        LocalOperation::Completed {
            request: SyntaxRequest(2),
            ..
        }
    ));
    assert!(state.external.is_none());
}

#[test]
fn replaced_owner_reusing_value_id_cannot_complete_old_operation() {
    let mut state = SyntaxResourceState::default();
    state.attached(SyntaxOwner(1));
    state.admitted(SyntaxOperationKind::Reload, Ok(SyntaxRequest(1)));
    state.attached(SyntaxOwner(2));
    assert!(matches!(state.local, LocalOperation::Unavailable { .. }));
    state.published(completed(1, 1));
    assert!(state.external.is_none());
    state.admitted(SyntaxOperationKind::Reload, Ok(SyntaxRequest(1)));
    state.published(completed(1, 1));
    assert!(matches!(
        state.local,
        LocalOperation::Admitted {
            owner: SyntaxOwner(2),
            ..
        }
    ));
    state.published(completed(2, 1));
    assert!(matches!(
        state.local,
        LocalOperation::Completed {
            owner: SyntaxOwner(2),
            ..
        }
    ));
}

#[test]
fn unknown_receipt_is_terminal_unconfirmed_and_cannot_be_rewound() {
    let mut state = SyntaxResourceState::default();
    state.attached(SyntaxOwner(1));
    state.admitted(SyntaxOperationKind::Reload, Ok(SyntaxRequest(3)));
    state.published(operation(1, 3, SyntaxOperationState::Unconfirmed));
    assert!(matches!(
        state.local,
        LocalOperation::Unconfirmed {
            request: SyntaxRequest(3),
            ..
        }
    ));
    assert!(!state.is_busy());
    state.published(operation(1, 3, SyntaxOperationState::Pending));
    state.published(completed(1, 3));
    assert!(matches!(state.local, LocalOperation::Unconfirmed { .. }));
    assert!(state.external.is_none());
}
