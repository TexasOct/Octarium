//! Transient observations cannot erase or retarget the original receipt.
use octarium_api::{
    BackendId,
    files::operations::{
        FileCreateKind, FileObjectIdentity, FileOperationAuthority, FileOperationId,
        FileOperationKey,
    },
};
use octarium_domain::workspace::WorkspaceId;

use super::*;

fn execution() -> (Progress, Box<FileOperationRecord>) {
    let identity = FileObjectIdentity::Unix {
        device: 1,
        inode: 2,
    };
    let intent = FileOperationIntent {
        key: FileOperationKey {
            backend: BackendId::parse("receipt-test").unwrap(),
            workspace: WorkspaceId::parse("captured").unwrap(),
            operation: FileOperationId::parse("a".repeat(48)).unwrap(),
        },
        authority: FileOperationAuthority {
            service_epoch: 7,
            root: identity,
            parent: identity,
            parent_relative: String::new(),
        },
        kind: FileCreateKind::File,
        name: "original.txt".into(),
    };
    let record = Box::new(FileOperationRecord {
        intent: intent.clone(),
        revision: 3,
        status: FileOperationStatus::Completed {
            entry: FileObjectIdentity::Unix {
                device: 1,
                inode: 4,
            },
        },
    });
    let progress = Progress {
        finished: true,
        original: Some(intent),
        observation: Some(FileCreateObservation::Record {
            record: record.clone(),
        }),
        error: None,
    };
    (progress, record)
}

#[test]
fn busy_missing_and_unknown_do_not_erase_a_completed_receipt() {
    let (mut progress, receipt) = execution();
    let mut receipts = Receipts::default();
    receipts.adopt(&progress).unwrap();
    for observation in [
        FileCreateObservation::Busy {
            detail: "busy".into(),
        },
        FileCreateObservation::Missing,
        FileCreateObservation::Unknown {
            detail: "offline".into(),
        },
    ] {
        progress.observation = Some(observation.clone());
        receipts.adopt(&progress).unwrap();
        assert_eq!(receipts.receipt.as_ref(), Some(&receipt));
        assert_eq!(receipts.observation.as_ref(), Some(&observation));
    }
}

#[test]
fn foreign_or_contradictory_receipts_cannot_replace_completed_evidence() {
    let (mut progress, receipt) = execution();
    let mut receipts = Receipts::default();
    receipts.adopt(&progress).unwrap();
    let mut foreign = receipt.clone();
    foreign.intent.name = "different.txt".into();
    let mut contradictory = receipt.clone();
    contradictory.status = FileOperationStatus::Completed {
        entry: FileObjectIdentity::Unix {
            device: 1,
            inode: 5,
        },
    };
    for record in [foreign, contradictory] {
        progress.observation = Some(FileCreateObservation::Record { record });
        assert_eq!(
            receipts.adopt(&progress).unwrap_err().code,
            ErrorCode::Conflict
        );
        assert_eq!(receipts.receipt.as_ref(), Some(&receipt));
    }
}
