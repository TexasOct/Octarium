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
        ledger.acknowledge(&owner).unwrap_err().code,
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
        ledger.acknowledge(&wrong).unwrap_err().code,
        ErrorCode::NotFound
    );
    assert!(ledger.pending_payloads(&owner).is_some());
    ledger.acknowledge(&owner).unwrap();
    ledger.acknowledge(&owner).unwrap();
    assert!(ledger.pending_payloads(&owner).is_none());
    assert_eq!(ledger.bytes, 0);
}

#[test]
fn capacity_refuses_without_eviction_and_ack_tombstones_are_separately_bounded() {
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
        ledger.resolve(&owner(sequence), &[]).unwrap();
        ledger.acknowledge(&owner(sequence)).unwrap();
    }
    for sequence in 2000..=2000 + MAX_ACKNOWLEDGED as u64 {
        ledger
            .reserve(owner(sequence), vec![], Instant::now())
            .unwrap();
        ledger.resolve(&owner(sequence), &[]).unwrap();
        ledger.acknowledge(&owner(sequence)).unwrap();
    }
    assert_eq!(ledger.acknowledged.len(), MAX_ACKNOWLEDGED);
    assert_eq!(
        ledger.acknowledge(&owner(1)).unwrap_err().code,
        ErrorCode::NotFound
    );
    assert!(ledger.entries.is_empty());
}
