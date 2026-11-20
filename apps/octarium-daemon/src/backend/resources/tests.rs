use std::num::NonZeroU64;

use octarium_api::snapshots::RegistryVersion;
use octarium_domain::{SessionId, workspace::WorkspaceId};

use super::{archive::*, *};

#[derive(Default)]
struct Journal {
    records: Vec<ArchiveRecord>,
    commits: usize,
    lose_ack: bool,
}

impl ArchiveJournal for Journal {
    type Error = &'static str;

    fn load(&self, _backend: &BackendId) -> Result<Vec<ArchiveRecord>, Self::Error> {
        // Exercise the persisted shape across the restart boundary.
        Ok(serde_json::from_slice(&serde_json::to_vec(&self.records).unwrap()).unwrap())
    }

    fn commit(
        &mut self,
        expected: Option<&ArchiveRecord>,
        next: &ArchiveRecord,
    ) -> Result<(), Self::Error> {
        match expected {
            None => {
                assert!(
                    self.records
                        .iter()
                        .all(|old| old.original.id != next.original.id
                            && old.original.workspace != next.original.workspace)
                );
                assert_eq!(next.phase, ArchivePhase::Archiving);
                self.records.push(next.clone());
            }
            Some(old) => {
                assert_eq!(old.original, next.original);
                assert_eq!(old.phase, ArchivePhase::Archiving);
                assert_eq!(next.phase, ArchivePhase::Archived);
                *self.records.iter_mut().find(|value| *value == old).unwrap() = next.clone();
            }
        }
        self.commits += 1;
        if self.lose_ack {
            Err("lost journal ACK")
        } else {
            Ok(())
        }
    }
}

fn setup(capacity: usize) -> (ResourceHub, Journal, WorkspaceKey, WorkspaceKey) {
    let backend = BackendId::parse("backend").unwrap();
    let workspace = |id| WorkspaceKey {
        backend: backend.clone(),
        workspace: WorkspaceId::parse(id).unwrap(),
    };
    let journal = Journal::default();
    let hub = ResourceHub::load(
        ServiceId {
            backend: backend.clone(),
            epoch: 1,
        },
        capacity,
        &journal,
    )
    .unwrap();
    (hub, journal, workspace("a"), workspace("b"))
}

fn interest(
    hub: &ResourceHub,
    workspace: &WorkspaceKey,
    origin: u64,
    subscription: u64,
    source: &SourceKey,
) -> AuthorizedInterest {
    AuthorizedInterest {
        service: hub.service.clone(),
        origin,
        subscription,
        grant: 1,
        workspace: workspace.clone(),
        source: source.clone(),
    }
}

fn attach(
    hub: &mut ResourceHub,
    workspace: &WorkspaceKey,
    origin: u64,
    subscription: u64,
    source: &SourceKey,
) -> Attached {
    hub.attach(interest(hub, workspace, origin, subscription, source))
        .unwrap()
}

fn files(workspace: &WorkspaceKey, inode: u64) -> SourceKey {
    SourceKey::Files {
        backend: workspace.backend.clone(),
        root: VerifiedDirectory::from_verified("/root".into(), 1, inode),
    }
}

fn version() -> RegistryVersion {
    RegistryVersion {
        generation: "registry".into(),
        revision: 4,
    }
}

fn intent(id: u64, workspace: &WorkspaceKey) -> ArchiveIntent {
    ArchiveIntent {
        id: ArchiveId(NonZeroU64::new(id).unwrap()),
        workspace: workspace.clone(),
        registry_generation: version().generation,
        registry_revision: version().revision,
    }
}

fn begin(hub: &mut ResourceHub, original: ArchiveIntent, journal: &mut Journal) -> ArchiveUpdate {
    hub.begin_archive(&hub.service.clone(), original, &version(), journal)
        .unwrap()
}

fn tickets(hub: &ResourceHub, workspace: &WorkspaceKey) -> Vec<CleanupTicket> {
    hub.cleanup(workspace).map(|work| work.ticket).collect()
}

#[test]
fn archiving_releases_two_clients_and_preserves_another_workspaces_shared_root() {
    let (mut hub, mut journal, a, b) = setup(8);
    let root = files(&a, 2);
    let own = SourceKey::Pty {
        workspace: a.clone(),
        terminal: 1,
    };
    let session = SourceKey::Session(SessionKey {
        workspace: a.clone(),
        session: SessionId::new("session"),
    });
    let first = attach(&mut hub, &a, 1, 1, &root);
    let second = attach(&mut hub, &a, 2, 1, &root);
    let retained = attach(&mut hub, &b, 2, 2, &root);
    assert!(first.start_shared);
    assert!(!second.start_shared && !retained.start_shared);
    assert_eq!(first.producer, retained.producer);
    let pty = attach(&mut hub, &a, 1, 3, &own);
    assert!(!pty.start_shared);
    let detail = attach(&mut hub, &a, 2, 3, &session);
    // Ordinary release is observation only; no producer stop is emitted.
    assert!(hub.release(&detail.hold).is_some());
    assert_eq!(hub.shared_stops().count(), 0);

    let before = hub.deliveries(&first.producer);
    assert_eq!(before.len(), 3);
    assert!(before.iter().all(|action| action.hold.destination().0 != 3));
    let original = intent(1, &a);
    let update = begin(&mut hub, original.clone(), &mut journal);
    assert_eq!(update.phase, ArchivePhase::Archiving);
    assert_eq!(update.revoked.len(), 3);
    assert!(update.revoked.contains(&Revoked(pty.hold.clone())));
    assert_eq!(hub.check_admission(&a), Err(AdmissionError::ArchiveFenced));
    assert!(matches!(
        hub.attach(interest(&hub, &a, 3, 1, &root)),
        Err(AdmissionError::ArchiveFenced)
    ));
    assert!(hub.release(&first.hold).is_none());
    assert!(hub.release_connection(&hub.service.clone(), 1).is_empty());
    assert!(
        begin(&mut hub, original.clone(), &mut journal)
            .revoked
            .is_empty()
    );
    assert_eq!(journal.commits, 1);
    assert_eq!(hub.shared_stops().count(), 0);
    assert_eq!(
        hub.deliveries(&first.producer),
        vec![Delivery {
            hold: retained.hold.clone(),
            producer: retained.producer.clone()
        }]
    );
    assert_eq!(
        before
            .iter()
            .filter(|action| hub.is_live(&action.hold))
            .count(),
        1
    );

    let pty_step = Cleanup::PtyChildrenReapedAndHandlesClosed;
    let session_step = Cleanup::SessionsStoppedAndReclaimed;
    let work = tickets(&hub, &a);
    for ticket in work
        .iter()
        .filter(|ticket| ticket.step != pty_step && ticket.step != session_step)
    {
        assert!(hub.settle_cleanup(ticket, Ok(())));
    }
    assert_eq!(
        hub.try_finish_archive(&a, original.id, &mut journal),
        Ok(ArchivePhase::Archiving)
    );
    // Detach and loss of the client are not proofs that the child was reaped
    // or that the unobserved session runtime stopped.
    for ticket in work
        .iter()
        .filter(|ticket| ticket.step == pty_step || ticket.step == session_step)
    {
        assert!(hub.settle_cleanup(ticket, Ok(())));
    }
    assert_eq!(
        hub.try_finish_archive(&a, original.id, &mut journal),
        Ok(ArchivePhase::Archived)
    );

    let other = intent(2, &b);
    assert_eq!(
        begin(&mut hub, other.clone(), &mut journal).revoked,
        vec![Revoked(retained.hold.clone())]
    );
    assert!(hub.release(&retained.hold).is_none());
    let stop = hub.shared_stops().next().unwrap().clone();
    assert_eq!(stop.releasing_workspace, b);
    assert!(hub.deliveries(&stop.producer).is_empty());
    for ticket in tickets(&hub, &b) {
        assert!(hub.settle_cleanup(&ticket, Ok(())));
    }
    assert_eq!(
        hub.try_finish_archive(&b, other.id, &mut journal),
        Ok(ArchivePhase::Archiving)
    );
    assert!(hub.settle_shared(&stop.producer, Err(CleanupFailure::TimedOut)));
    assert_eq!(
        hub.shared_stops().next().unwrap().failure,
        Some(CleanupFailure::TimedOut)
    );
    assert_eq!(
        hub.try_finish_archive(&b, other.id, &mut journal),
        Ok(ArchivePhase::Archiving)
    );
    assert!(hub.settle_shared(&stop.producer, Ok(())));
    assert!(!hub.settle_shared(&stop.producer, Ok(())));
    assert_eq!(
        hub.try_finish_archive(&b, other.id, &mut journal),
        Ok(ArchivePhase::Archived)
    );
    assert_eq!(journal.commits, 4);
}

#[test]
fn old_grant_hold_and_producer_events_cannot_touch_replacement() {
    let (mut hub, _, a, b) = setup(2);
    let root = files(&a, 2);
    let old = attach(&mut hub, &a, 1, 1, &root);
    let old_event = hub.deliveries(&old.producer).pop().unwrap();
    let service = hub.service.clone();
    assert_eq!(
        hub.release_grant(&service, 1, &a, 1),
        vec![Revoked(old.hold.clone())]
    );
    assert!(!hub.is_live(&old_event.hold));
    assert!(matches!(
        hub.attach(interest(&hub, &b, 2, 1, &root)),
        Err(AdmissionError::Busy)
    ));
    assert!(hub.settle_shared(&old.producer, Ok(())));
    let mut next = interest(&hub, &a, 1, 1, &root);
    next.grant = 2;
    let fresh = hub.attach(next).unwrap();
    assert!(fresh.start_shared);
    assert!(hub.release_grant(&service, 1, &a, 1).is_empty());
    assert!(hub.release(&old.hold).is_none());
    assert!(!hub.settle_shared(&old.producer, Ok(())));
    assert!(hub.deliveries(&old.producer).is_empty());
    assert!(hub.is_live(&fresh.hold));
    assert_eq!(hub.deliveries(&fresh.producer).len(), 1);
    assert_eq!(
        hub.release_connection(&service, 1),
        vec![Revoked(fresh.hold)]
    );
    assert!(hub.release_connection(&service, 1).is_empty());
}

#[test]
fn source_binding_is_separate_from_subscriber_identity_and_capacity() {
    let (mut hub, _, a, b) = setup(3);
    let root = files(&a, 2);
    let pty = SourceKey::Pty {
        workspace: a.clone(),
        terminal: 1,
    };
    assert!(matches!(
        hub.attach(interest(&hub, &b, 2, 1, &pty)),
        Err(AdmissionError::WrongIdentity)
    ));
    let mut stale = interest(&hub, &a, 1, 1, &root);
    stale.service.epoch += 1;
    assert!(matches!(
        hub.attach(stale),
        Err(AdmissionError::WrongIdentity)
    ));
    let a_root = attach(&mut hub, &a, 1, 1, &root);
    let a_replaced_root = attach(&mut hub, &a, 1, 2, &files(&a, 3));
    assert_ne!(a_root.producer, a_replaced_root.producer);
    assert!(matches!(
        hub.attach(interest(&hub, &a, 1, 1, &root)),
        Err(AdmissionError::DuplicateSubscription)
    ));

    let git = |tree: &str| {
        SourceKey::git(
            a.backend.clone(),
            &GitRepository {
                common_directory: "/common".into(),
                git_directory: format!("/common/worktrees/{tree}").into(),
                worktree_root: format!("/tree-{tree}").into(),
                workspace_root: "/app".into(),
            },
            (1, 5),
            (1, 6),
            (1, 7),
        )
    };
    let a_git = attach(&mut hub, &a, 1, 3, &git("a"));
    assert!(matches!(
        hub.attach(interest(&hub, &b, 2, 1, &git("b"))),
        Err(AdmissionError::Busy)
    ));
    assert!(hub.release(&a_replaced_root.hold).is_some());
    assert!(hub.settle_shared(&a_replaced_root.producer, Ok(())));
    let b_git = attach(&mut hub, &b, 2, 1, &git("b"));
    assert_ne!(a_git.producer, b_git.producer);
    assert_eq!(hub.deliveries(&a_git.producer).len(), 1);
}

#[test]
fn durable_original_reconciles_after_lost_ack_and_rejects_old_cleanup() {
    let (mut hub, mut journal, a, b) = setup(4);
    let service = hub.service.clone();
    let original = intent(1, &a);
    let mut invalid = original.clone();
    invalid.registry_revision -= 1;
    assert!(matches!(
        hub.begin_archive(&service, invalid, &version(), &mut journal),
        Err(ArchiveError::StaleRegistry)
    ));
    let a_root = attach(&mut hub, &a, 1, 1, &files(&a, 2));
    journal.lose_ack = true;
    assert!(matches!(
        hub.begin_archive(&service, original.clone(), &version(), &mut journal),
        Err(ArchiveError::Journal("lost journal ACK"))
    ));
    assert_eq!(
        hub.check_admission(&a),
        Err(AdmissionError::JournalUncertain)
    );
    assert_eq!(hub.archive_phase(&a), Err(AdmissionError::JournalUncertain));
    assert!(!hub.is_live(&a_root.hold));
    assert!(hub.deliveries(&a_root.producer).is_empty());

    journal.lose_ack = false;
    let new_service = |epoch| ServiceId {
        epoch,
        ..service.clone()
    };
    let mut second = ResourceHub::load(new_service(2), 4, &journal).unwrap();
    assert_eq!(
        second.pending_archives().unwrap().collect::<Vec<_>>(),
        vec![&original]
    );
    assert_eq!(
        second.check_admission(&a),
        Err(AdmissionError::ArchiveFenced)
    );
    assert_eq!(second.check_admission(&b), Ok(()));
    assert!(second.release(&a_root.hold).is_none());
    assert!(matches!(
        second.begin_archive(&service, original.clone(), &version(), &mut journal),
        Err(ArchiveError::WrongIdentity)
    ));
    assert!(matches!(
        second.begin_archive(&new_service(2), intent(1, &b), &version(), &mut journal),
        Err(ArchiveError::Conflict)
    ));
    let changed_version = RegistryVersion {
        revision: 6,
        ..version()
    };
    let duplicate = second
        .begin_archive(
            &new_service(2),
            original.clone(),
            &changed_version,
            &mut journal,
        )
        .unwrap();
    assert!(duplicate.revoked.is_empty());
    assert_eq!(duplicate.phase, ArchivePhase::Archiving);
    assert_eq!(journal.commits, 1);
    let old_tickets = tickets(&second, &a);
    assert!(old_tickets.iter().all(|ticket| ticket.reconcile));
    for ticket in &old_tickets {
        assert!(second.settle_cleanup(ticket, Ok(())));
    }
    let mut third = ResourceHub::load(new_service(3), 4, &journal).unwrap();
    let mut saw_shared = false;
    for work in third.cleanup(&a).collect::<Vec<_>>() {
        let ticket = work.ticket;
        saw_shared |= ticket.step == Cleanup::PreviousSharedProducersReconciled;
        if ticket.step == Cleanup::WritesSettledOrDurablyTransferred {
            assert!(third.settle_cleanup(&ticket, Err(CleanupFailure::Failed)));
        } else {
            assert!(third.settle_cleanup(&ticket, Ok(())));
        }
    }
    assert!(saw_shared);
    for stale in old_tickets {
        assert!(!third.settle_cleanup(&stale, Ok(())));
    }
    assert_eq!(
        third.try_finish_archive(&a, original.id, &mut journal),
        Ok(ArchivePhase::Archiving)
    );
    let pending = third.cleanup(&a).next().unwrap();
    assert_eq!(pending.failure, Some(CleanupFailure::Failed));
    assert!(third.settle_cleanup(&pending.ticket, Ok(())));
    assert!(!third.settle_cleanup(&pending.ticket, Err(CleanupFailure::Failed)));
    journal.lose_ack = true;
    assert!(matches!(
        third.try_finish_archive(&a, original.id, &mut journal),
        Err(ArchiveError::Journal("lost journal ACK"))
    ));
    assert_eq!(
        third.archive_phase(&a),
        Err(AdmissionError::JournalUncertain)
    );
    let mut fourth = ResourceHub::load(new_service(4), 4, &journal).unwrap();
    assert_eq!(fourth.pending_archives().unwrap().count(), 0);
    assert_eq!(fourth.archive_phase(&a), Ok(Some(ArchivePhase::Archived)));
    assert_eq!(fourth.cleanup(&a).count(), 0);
    assert_eq!(
        fourth.try_finish_archive(&a, original.id, &mut journal),
        Ok(ArchivePhase::Archived)
    );
    assert_eq!(journal.commits, 2);
}
