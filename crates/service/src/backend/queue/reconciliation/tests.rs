use octarium_api::{
    commands::PromptMode,
    identity::{BackendId, ServiceId, SessionKey, WorkspaceKey},
};
use octarium_domain::session::PromptImage;

use super::*;
use crate::domain::{SessionId, workspace::WorkspaceId};

fn owner(sequence: u64) -> RecoveryOwner {
    let service = ServiceId {
        backend: BackendId::parse("reconciliation-ledger").unwrap(),
        epoch: 1,
    };
    let lease = RuntimeLease {
        service: service.clone(),
        generation: 7,
        session: SessionKey {
            workspace: WorkspaceKey {
                backend: service.backend.clone(),
                workspace: WorkspaceId::parse("workspace").unwrap(),
            },
            session: SessionId::new("session"),
        },
    };
    RecoveryOwner {
        operation: RequestId { service, sequence },
        lease,
    }
}

fn source(owner: &RecoveryOwner, sequence: u64) -> SourceOccurrence {
    SourceOccurrence {
        id: QueueItemId::new(
            owner.lease.clone(),
            std::num::NonZeroU64::new(sequence).unwrap(),
        ),
        payload: QueuePayload {
            text: " exact \n".into(),
            mode: PromptMode::FollowUp,
            images: vec![PromptImage {
                mime_type: "image/png".into(),
                data: "YWJj".into(),
                display_name: Some("same.png".into()),
            }],
        },
    }
}

#[test]
fn source_occurrences_not_payload_equality_determine_one_immutable_late_batch() {
    let owner = owner(1);
    let consumer = octarium_api::QueueRecoveryOwner::default();
    let token = owner.operation.clone();
    let tail = source(&owner, 1);
    let flight = source(&owner, 2);
    let tail_id = tail.id.clone();
    let flight_id = flight.id.clone();
    let expected = flight.payload.clone();
    let mut ledger = ReconciliationLedger::default();
    let deadline = Instant::now();
    ledger
        .reserve(owner.clone(), vec![tail, flight], deadline)
        .unwrap();
    ledger
        .mark_returned(&owner, std::slice::from_ref(&tail_id))
        .unwrap();
    assert!(ledger.pending_payloads(&owner).is_none());
    assert_eq!(
        ledger
            .acknowledge(&owner, &consumer, &token)
            .unwrap_err()
            .code,
        ErrorCode::Busy
    );
    ledger
        .resolve(&owner, &[tail_id.clone(), flight_id])
        .unwrap();
    assert_eq!(
        ledger.pending_payloads(&owner).unwrap(),
        std::slice::from_ref(&expected)
    );
    ledger.resolve(&owner, &[]).unwrap();
    assert_eq!(ledger.original_deadline(&owner), Some(deadline));
    assert_eq!(ledger.pending_payloads(&owner).unwrap(), &[expected]);
    let mut wrong = owner.clone();
    wrong.lease.generation += 1;
    assert_eq!(
        ledger
            .acknowledge(&wrong, &consumer, &token)
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    assert!(ledger.pending_payloads(&owner).is_some());
    assert_eq!(ledger.claim(&owner, &consumer, &token).unwrap(), token);
    ledger.acknowledge(&owner, &consumer, &token).unwrap();
    ledger.acknowledge(&owner, &consumer, &token).unwrap();
    assert!(ledger.pending_payloads(&owner).is_none());
    assert_eq!(ledger.bytes, 0);
}

#[test]
fn exclusive_claims_keep_stable_tokens_and_reclaim_only_withdrawn_consumers() {
    use octarium_api::QueueRecoveryOwner;
    let transfer = owner(1);
    let first = QueueRecoveryOwner::default();
    let second = QueueRecoveryOwner::default();
    let mut ledger = ReconciliationLedger::default();
    let payload = source(&transfer, 1);
    let expected = payload.payload.clone();
    let source_id = payload.id.clone();
    ledger
        .reserve(transfer.clone(), vec![payload], Instant::now())
        .unwrap();
    ledger.resolve(&transfer, &[source_id]).unwrap();
    let token_a = owner(20).operation;
    let token_b = owner(22).operation;
    assert_eq!(ledger.claim(&transfer, &first, &token_a).unwrap(), token_a);
    assert_eq!(
        ledger
            .claim(&transfer, &first, &owner(21).operation)
            .unwrap(),
        token_a
    );
    assert_eq!(
        ledger.claim(&transfer, &second, &token_b).unwrap_err().code,
        ErrorCode::Busy
    );
    assert_eq!(
        ledger
            .acknowledge(&transfer, &second, &token_a)
            .unwrap_err()
            .code,
        ErrorCode::Denied
    );
    assert!(
        !ledger.reclaim_withdrawn(),
        "live custody cannot be reclaimed"
    );
    first.revoke();
    assert!(ledger.reclaim_withdrawn());
    assert_eq!(ledger.claim(&transfer, &second, &token_b).unwrap(), token_b);
    assert_eq!(ledger.pending_payloads(&transfer).unwrap(), &[expected]);
    assert_eq!(
        ledger
            .acknowledge(&transfer, &first, &token_a)
            .unwrap_err()
            .code,
        ErrorCode::Denied
    );
    assert_eq!(
        ledger
            .acknowledge(&transfer, &second, &token_a)
            .unwrap_err()
            .code,
        ErrorCode::Denied
    );
    assert_eq!(ledger.entries.len(), 1, "wrong ACKs never consume payload");
    ledger.acknowledge(&transfer, &second, &token_b).unwrap();
    ledger.acknowledge(&transfer, &second, &token_b).unwrap();
    assert_eq!(
        ledger
            .acknowledge(&transfer, &first, &token_a)
            .unwrap_err()
            .code,
        ErrorCode::Denied
    );
    assert!(ledger.snapshots().is_empty());
    assert_eq!(ledger.bytes, 0);
}

#[test]
fn capacity_refuses_without_eviction_and_ack_tombstones_are_separately_bounded() {
    let consumer = octarium_api::QueueRecoveryOwner::default();
    let mut ledger = ReconciliationLedger::default();
    let mut admitted = 0;
    for sequence in 1..=MAX_RESERVATIONS as u64 {
        match ledger.reserve(owner(sequence), vec![], Instant::now()) {
            Ok(()) => admitted = sequence,
            Err(error) => {
                assert_eq!(error.code, ErrorCode::Busy);
                break;
            }
        }
    }
    assert_eq!(
        ledger
            .reserve(owner(2000), vec![], Instant::now())
            .unwrap_err()
            .code,
        ErrorCode::Busy
    );
    assert!(admitted > 0 && admitted < MAX_RESERVATIONS as u64);
    assert_eq!(ledger.entries.len(), admitted as usize);
    for sequence in 1..=admitted {
        let owner = owner(sequence);
        ledger.resolve(&owner, &[]).unwrap();
        let token = ledger.claim(&owner, &consumer, &owner.operation).unwrap();
        ledger.acknowledge(&owner, &consumer, &token).unwrap();
    }
    for sequence in 2000..=2000 + MAX_ACKNOWLEDGED as u64 {
        ledger
            .reserve(owner(sequence), vec![], Instant::now())
            .unwrap();
        let owner = owner(sequence);
        ledger.resolve(&owner, &[]).unwrap();
        let token = ledger.claim(&owner, &consumer, &owner.operation).unwrap();
        ledger.acknowledge(&owner, &consumer, &token).unwrap();
    }
    assert_eq!(ledger.acknowledged.len(), MAX_ACKNOWLEDGED);
    assert_eq!(
        ledger
            .acknowledge(&owner(1), &consumer, &owner(1).operation)
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    assert!(ledger.entries.is_empty());
}
