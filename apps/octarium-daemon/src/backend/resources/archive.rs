//! Archive publication is a durable transition, not an observer release.
use std::{
    collections::{HashMap, HashSet},
    num::NonZeroU64,
};

use octarium_api::{BackendId, ServiceId, WorkspaceKey, snapshots::RegistryVersion};
use serde::{Deserialize, Serialize};

use super::{AdmissionError, CleanupFailure, ResourceHub, Revoked};

/// Backend-scoped original identity from the durable operation owner, never a
/// socket request ID. The owner must not reassign it, including across epochs.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Deserialize, Serialize)]
#[serde(transparent)]
pub(crate) struct ArchiveId(pub(crate) NonZeroU64);

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct ArchiveIntent {
    pub(crate) id: ArchiveId,
    pub(crate) workspace: WorkspaceKey,
    pub(crate) registry_generation: String,
    pub(crate) registry_revision: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) enum ArchivePhase {
    Archiving,
    Archived,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct ArchiveRecord {
    pub(crate) original: ArchiveIntent,
    pub(crate) phase: ArchivePhase,
}

/// The registry/storage owner provides the atomic durable transaction. The
/// checked registry version and original uniqueness must be validated on first
/// insert; completion compares the exact Archiving record, not a global
/// revision that unrelated workspace changes can invalidate. Archive phase is
/// registry authority: do not independently publish it through another writer.
/// A write error can mean a committed but unacknowledged transaction; reload
/// authoritative state before proceeding. History must retain original IDs.
pub(crate) trait ArchiveJournal {
    type Error;

    fn load(&self, backend: &BackendId) -> Result<Vec<ArchiveRecord>, Self::Error>;
    fn commit(
        &mut self,
        expected: Option<&ArchiveRecord>,
        next: &ArchiveRecord,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ArchiveError<E> {
    WrongIdentity,
    Conflict,
    StaleRegistry,
    InvalidHistory,
    JournalUncertain,
    Journal(E),
}

/// Trusted owner evidence, not client ACKs. These requirements apply even
/// when no client observes an owned process or a submitted write.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Cleanup {
    SessionsStoppedAndReclaimed,
    PtyChildrenReapedAndHandlesClosed,
    WorkspaceHandlesDrained,
    WritesSettledOrDurablyTransferred,
    PreviousSharedProducersReconciled,
}

const CLEANUP: [Cleanup; 4] = [
    Cleanup::SessionsStoppedAndReclaimed,
    Cleanup::PtyChildrenReapedAndHandlesClosed,
    Cleanup::WorkspaceHandlesDrained,
    Cleanup::WritesSettledOrDurablyTransferred,
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CleanupTicket {
    pub(crate) service: ServiceId,
    pub(crate) workspace: WorkspaceKey,
    pub(crate) archive: ArchiveId,
    pub(crate) step: Cleanup,
    /// On reload, verify/reconcile the original effect through its owner. Do
    /// not replay accepted writes or infer a process's death from its PID.
    pub(crate) reconcile: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PendingCleanup {
    pub(crate) ticket: CleanupTicket,
    pub(crate) failure: Option<CleanupFailure>,
}

pub(crate) struct ArchiveUpdate {
    pub(crate) phase: ArchivePhase,
    pub(crate) revoked: Vec<Revoked>,
}

pub(super) struct Archive {
    record: ArchiveRecord,
    reconcile: bool,
    // Present only until confirmed. A failure remains pending and can be retried.
    pending: HashMap<Cleanup, Option<CleanupFailure>>,
}

impl Archive {
    fn new(record: ArchiveRecord, reconcile: bool) -> Self {
        let mut pending = HashMap::new();
        if record.phase == ArchivePhase::Archiving {
            pending.extend(CLEANUP.into_iter().map(|step| (step, None)));
            if reconcile {
                pending.insert(Cleanup::PreviousSharedProducersReconciled, None);
            }
        }
        Self {
            record,
            reconcile,
            pending,
        }
    }
}

impl ResourceHub {
    /// Start before any connection, command or worker admissions. For reload,
    /// quiesce the old hub and use a new service epoch. Old worker tickets are
    /// not evidence for the new hub; reconcile outstanding effects in their owners.
    pub(crate) fn load<J: ArchiveJournal>(
        service: ServiceId,
        capacity: usize,
        journal: &J,
    ) -> Result<Self, ArchiveError<J::Error>> {
        let records = journal
            .load(&service.backend)
            .map_err(ArchiveError::Journal)?;
        let mut archives = HashMap::new();
        let mut originals = HashSet::new();
        for record in records {
            let workspace = record.original.workspace.clone();
            if workspace.backend != service.backend
                || !originals.insert(record.original.id)
                || archives
                    .insert(workspace, Archive::new(record, true))
                    .is_some()
            {
                return Err(ArchiveError::InvalidHistory);
            }
        }
        Ok(Self {
            service,
            capacity,
            next: 0,
            holds: HashMap::new(),
            sources: HashMap::new(),
            archives,
            journal_uncertain: false,
        })
    }

    /// The caller checks membership, permission and service identity under the
    /// same admission fence used for acquire/commands, then passes the live
    /// registry version. An exact duplicate needs no new transition or release.
    pub(crate) fn begin_archive<J: ArchiveJournal>(
        &mut self,
        service: &ServiceId,
        original: ArchiveIntent,
        current: &RegistryVersion,
        journal: &mut J,
    ) -> Result<ArchiveUpdate, ArchiveError<J::Error>> {
        if service != &self.service || original.workspace.backend != self.service.backend {
            return Err(ArchiveError::WrongIdentity);
        }
        if self.journal_uncertain {
            return Err(ArchiveError::JournalUncertain);
        }
        if let Some(existing) = self.archives.get(&original.workspace) {
            if existing.record.original != original {
                return Err(ArchiveError::Conflict);
            }
            return Ok(ArchiveUpdate {
                phase: existing.record.phase,
                revoked: Vec::new(),
            });
        }
        if self
            .archives
            .values()
            .any(|archive| archive.record.original.id == original.id)
        {
            return Err(ArchiveError::Conflict);
        }
        if original.registry_generation != current.generation
            || original.registry_revision != current.revision
        {
            return Err(ArchiveError::StaleRegistry);
        }
        let workspace = original.workspace.clone();
        let phase = ArchivePhase::Archiving;
        let record = ArchiveRecord { original, phase };
        self.commit(journal, None, &record)?;
        self.archives
            .insert(workspace.clone(), Archive::new(record, false));
        let revoked = self.release_where(|hold| hold.workspace == workspace);
        Ok(ArchiveUpdate { phase, revoked })
    }

    /// Absent means Active for a workspace known to the registry, not proof
    /// that a workspace is registered. On journal uncertainty do not publish.
    pub(crate) fn archive_phase(
        &self,
        workspace: &WorkspaceKey,
    ) -> Result<Option<ArchivePhase>, AdmissionError> {
        if self.journal_uncertain {
            return Err(AdmissionError::JournalUncertain);
        }
        Ok(self
            .archives
            .get(workspace)
            .map(|archive| archive.record.phase))
    }

    /// Enumerate the durable originals to resume, including workspaces with
    /// no live connections. During uncertainty the owner must reload instead.
    pub(crate) fn pending_archives(
        &self,
    ) -> Result<impl Iterator<Item = &ArchiveIntent>, AdmissionError> {
        if self.journal_uncertain {
            return Err(AdmissionError::JournalUncertain);
        }
        Ok(self.archives.values().filter_map(|archive| {
            (archive.record.phase == ArchivePhase::Archiving).then_some(&archive.record.original)
        }))
    }

    pub(crate) fn cleanup(
        &self,
        workspace: &WorkspaceKey,
    ) -> impl Iterator<Item = PendingCleanup> + '_ {
        self.archives
            .get(workspace)
            .filter(|_| !self.journal_uncertain)
            .into_iter()
            .flat_map(|archive| {
                archive
                    .pending
                    .iter()
                    .map(|(&step, &failure)| PendingCleanup {
                        ticket: CleanupTicket {
                            service: self.service.clone(),
                            workspace: archive.record.original.workspace.clone(),
                            archive: archive.record.original.id,
                            step,
                            reconcile: archive.reconcile,
                        },
                        failure,
                    })
            })
    }

    /// Detach, credit withdrawal, client EOF and queue cancellation cannot
    /// attest process reclamation or the custody of accepted mutations.
    pub(crate) fn settle_cleanup(
        &mut self,
        ticket: &CleanupTicket,
        result: Result<(), CleanupFailure>,
    ) -> bool {
        if ticket.service != self.service || self.journal_uncertain {
            return false;
        }
        let Some(archive) = self.archives.get_mut(&ticket.workspace) else {
            return false;
        };
        if archive.record.original.id != ticket.archive || archive.reconcile != ticket.reconcile {
            return false;
        }
        let Some(failure) = archive.pending.get_mut(&ticket.step) else {
            return false;
        };
        match result {
            Ok(()) => {
                archive.pending.remove(&ticket.step);
            }
            Err(error) => *failure = Some(error),
        }
        true
    }

    /// No client acknowledgement participates in this proof. All live holds,
    /// owner cleanup steps and any shared stop attributable to this workspace
    /// must settle. Unrelated remaining refs are neither dropped nor waited on.
    pub(crate) fn try_finish_archive<J: ArchiveJournal>(
        &mut self,
        workspace: &WorkspaceKey,
        id: ArchiveId,
        journal: &mut J,
    ) -> Result<ArchivePhase, ArchiveError<J::Error>> {
        if self.journal_uncertain {
            return Err(ArchiveError::JournalUncertain);
        }
        let archive = self.archives.get(workspace).ok_or(ArchiveError::Conflict)?;
        if archive.record.original.id != id {
            return Err(ArchiveError::Conflict);
        }
        if archive.record.phase == ArchivePhase::Archived {
            return Ok(ArchivePhase::Archived);
        }
        if !archive.pending.is_empty()
            || self.holds.values().any(|hold| &hold.workspace == workspace)
            || self
                .shared_stops()
                .any(|stop| &stop.releasing_workspace == workspace)
        {
            return Ok(ArchivePhase::Archiving);
        }
        let previous = archive.record.clone();
        let completed = ArchiveRecord {
            phase: ArchivePhase::Archived,
            ..previous.clone()
        };
        self.commit(journal, Some(&previous), &completed)?;
        self.archives.get_mut(workspace).unwrap().record = completed;
        Ok(ArchivePhase::Archived)
    }

    fn commit<J: ArchiveJournal>(
        &mut self,
        journal: &mut J,
        expected: Option<&ArchiveRecord>,
        next: &ArchiveRecord,
    ) -> Result<(), ArchiveError<J::Error>> {
        journal.commit(expected, next).map_err(|error| {
            self.journal_uncertain = true;
            ArchiveError::Journal(error)
        })
    }
}
