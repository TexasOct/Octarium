//! Workspace resource ownership, independent of product routes and worker I/O.
//!
//! The daemon admission owner serializes hub access with grant checks, runtime
//! admission and registry publication. The hub returns identities/actions, not
//! callbacks or payloads. Never wait on a connection or worker under that fence.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use octarium_api::{BackendId, ServiceId, SessionKey, WorkspaceKey, git::GitRepository};

pub(crate) mod archive;
use archive::Archive;

#[cfg(test)]
mod tests;

/// Canonical path plus filesystem object evidence, captured by the resource
/// owner after validation. A path from a request is not evidence.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct VerifiedDirectory {
    canonical: PathBuf,
    device: u64,
    inode: u64,
}

impl VerifiedDirectory {
    pub(crate) fn from_verified(canonical: PathBuf, device: u64, inode: u64) -> Self {
        Self {
            canonical,
            device,
            inode,
        }
    }
}

/// Daemon resources only. Client-local views and preview caches never create
/// a hub hold, so dropping them has no corresponding release action.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) enum SourceKey {
    Session(SessionKey),
    Pty {
        workspace: WorkspaceKey,
        terminal: u64,
    },
    Files {
        backend: BackendId,
        root: VerifiedDirectory,
    },
    Git {
        backend: BackendId,
        common: VerifiedDirectory,
        git_dir: VerifiedDirectory,
        worktree: VerifiedDirectory,
    },
}

impl SourceKey {
    /// Use the validated repository binding, not the workspace's access root.
    pub(crate) fn git(
        backend: BackendId,
        repository: &GitRepository,
        common: (u64, u64),
        git_dir: (u64, u64),
        worktree: (u64, u64),
    ) -> Self {
        Self::Git {
            backend,
            common: VerifiedDirectory::from_verified(
                repository.common_directory.clone(),
                common.0,
                common.1,
            ),
            git_dir: VerifiedDirectory::from_verified(
                repository.git_directory.clone(),
                git_dir.0,
                git_dir.1,
            ),
            worktree: VerifiedDirectory::from_verified(
                repository.worktree_root.clone(),
                worktree.0,
                worktree.1,
            ),
        }
    }

    fn admits(&self, workspace: &WorkspaceKey) -> bool {
        match self {
            Self::Session(session) => &session.workspace == workspace,
            Self::Pty {
                workspace: owner, ..
            } => owner == workspace,
            Self::Files { backend, .. } | Self::Git { backend, .. } => {
                backend == &workspace.backend
            }
        }
    }

    fn shared(&self) -> bool {
        matches!(self, Self::Files { .. } | Self::Git { .. })
    }
}

/// Internal authorization handoff. Construct only after checking the exact
/// live connection, workspace grant, resource binding and requested scope.
/// Keep that validation serialized with attach. A shared source never carries
/// a subscriber's grant, filtering rules or cursor.
pub(crate) struct AuthorizedInterest {
    pub(crate) service: ServiceId,
    pub(crate) origin: u64,
    pub(crate) subscription: u64,
    /// Admission-owner generation of the exact workspace grant. Origins and
    /// grant generations must not be reassigned within the service epoch.
    pub(crate) grant: u64,
    pub(crate) workspace: WorkspaceKey,
    pub(crate) source: SourceKey,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct HoldId {
    service: ServiceId,
    origin: u64,
    subscription: u64,
    generation: u64,
}

impl HoldId {
    pub(crate) fn destination(&self) -> (u64, u64) {
        (self.origin, self.subscription)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ProducerId {
    service: ServiceId,
    key: SourceKey,
    generation: u64,
}

impl ProducerId {
    pub(crate) fn key(&self) -> &SourceKey {
        &self.key
    }
}

pub(crate) struct Attached {
    pub(crate) hold: HoldId,
    pub(crate) producer: ProducerId,
    /// The adapter starts a shared producer once, on the first hold. It must
    /// serialize startup/teardown per producer ID, including when its last
    /// hold disappears before startup completes. Owned Session/PTY interests
    /// never start or stop their runtime.
    pub(crate) start_shared: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Delivery {
    pub(crate) hold: HoldId,
    pub(crate) producer: ProducerId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Revoked(pub(crate) HoldId);

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct StopShared {
    pub(crate) producer: ProducerId,
    pub(crate) releasing_workspace: WorkspaceKey,
    pub(crate) failure: Option<CleanupFailure>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CleanupFailure {
    Failed,
    TimedOut,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AdmissionError {
    WrongIdentity,
    ArchiveFenced,
    JournalUncertain,
    DuplicateSubscription,
    Busy,
    GenerationExhausted,
}

struct Hold {
    id: HoldId,
    grant: u64,
    workspace: WorkspaceKey,
    source: SourceKey,
}

struct Source {
    id: ProducerId,
    holds: HashSet<HoldId>,
    stop: Option<StopShared>,
}

pub(crate) struct ResourceHub {
    service: ServiceId,
    capacity: usize,
    next: u64,
    holds: HashMap<(u64, u64), Hold>,
    sources: HashMap<SourceKey, Source>,
    archives: HashMap<WorkspaceKey, Archive>,
    journal_uncertain: bool,
}

impl ResourceHub {
    /// Workspace membership and command/attach authorization remain with the
    /// registry/admission owner. Call this under its fence for every admission.
    pub(crate) fn check_admission(&self, workspace: &WorkspaceKey) -> Result<(), AdmissionError> {
        if workspace.backend != self.service.backend {
            return Err(AdmissionError::WrongIdentity);
        }
        if self.journal_uncertain {
            return Err(AdmissionError::JournalUncertain);
        }
        if self.archives.contains_key(workspace) {
            return Err(AdmissionError::ArchiveFenced);
        }
        Ok(())
    }

    pub(crate) fn attach(
        &mut self,
        interest: AuthorizedInterest,
    ) -> Result<Attached, AdmissionError> {
        self.check_admission(&interest.workspace)?;
        if interest.service != self.service || !interest.source.admits(&interest.workspace) {
            return Err(AdmissionError::WrongIdentity);
        }
        let destination = (interest.origin, interest.subscription);
        if self.holds.contains_key(&destination) {
            return Err(AdmissionError::DuplicateSubscription);
        }
        let existing = self.sources.get(&interest.source);
        if self.holds.len() >= self.capacity
            || existing.is_some_and(|entry| entry.stop.is_some())
            || (existing.is_none() && self.sources.len() >= self.capacity)
        {
            return Err(AdmissionError::Busy);
        }
        let generation = self
            .next
            .checked_add(1)
            .ok_or(AdmissionError::GenerationExhausted)?;
        self.next = generation;
        let hold = HoldId {
            service: self.service.clone(),
            origin: interest.origin,
            subscription: interest.subscription,
            generation,
        };
        let start_shared = existing.is_none() && interest.source.shared();
        let entry = self
            .sources
            .entry(interest.source.clone())
            .or_insert_with(|| Source {
                id: ProducerId {
                    service: self.service.clone(),
                    key: interest.source.clone(),
                    generation,
                },
                holds: HashSet::new(),
                stop: None,
            });
        entry.holds.insert(hold.clone());
        self.holds.insert(
            destination,
            Hold {
                id: hold.clone(),
                grant: interest.grant,
                workspace: interest.workspace,
                source: interest.source,
            },
        );
        Ok(Attached {
            hold,
            producer: entry.id.clone(),
            start_shared,
        })
    }

    /// Enumerate bounded, payload-free routing actions at the publication
    /// boundary. Only shared observation sources use this fanout; PTY data and
    /// Session details stay with their own transports and flow control.
    pub(crate) fn deliveries(&self, producer: &ProducerId) -> Vec<Delivery> {
        if !producer.key.shared() || self.journal_uncertain {
            return Vec::new();
        }
        self.sources
            .get(&producer.key)
            .filter(|source| source.id == *producer)
            .into_iter()
            .flat_map(|source| &source.holds)
            .map(|hold| Delivery {
                hold: hold.clone(),
                producer: producer.clone(),
            })
            .collect()
    }

    /// Recheck before enqueuing/publishing a delayed action. Adapters serialize
    /// queue admission with this check, apply subscriber-local filtering, and
    /// invalidate/drain their generation-scoped queues on Revoked.
    pub(crate) fn is_live(&self, hold: &HoldId) -> bool {
        self.holds.get(&hold.destination()).is_some_and(|entry| {
            entry.id == *hold && self.check_admission(&entry.workspace).is_ok()
        })
    }

    /// Only consuming the exact live record may decrement a producer ref.
    pub(crate) fn release(&mut self, hold: &HoldId) -> Option<Revoked> {
        let destination = hold.destination();
        if &self.holds.get(&destination)?.id != hold {
            return None;
        }
        let Hold {
            workspace, source, ..
        } = self.holds.remove(&destination).unwrap();
        let entry = self
            .sources
            .get_mut(&source)
            .expect("live hold has a source");
        entry.holds.remove(hold);
        if entry.holds.is_empty() {
            if source.shared() {
                entry.stop = Some(StopShared {
                    producer: entry.id.clone(),
                    releasing_workspace: workspace,
                    failure: None,
                });
            } else {
                // Drop routing state, not the process/runtime owned elsewhere.
                self.sources.remove(&source);
            }
        }
        Some(Revoked(hold.clone()))
    }

    pub(crate) fn release_connection(&mut self, service: &ServiceId, origin: u64) -> Vec<Revoked> {
        if service != &self.service {
            return Vec::new();
        }
        self.release_where(|hold| hold.id.origin == origin)
    }

    pub(crate) fn release_grant(
        &mut self,
        service: &ServiceId,
        origin: u64,
        workspace: &WorkspaceKey,
        grant: u64,
    ) -> Vec<Revoked> {
        if service != &self.service {
            return Vec::new();
        }
        self.release_where(|hold| {
            hold.id.origin == origin && &hold.workspace == workspace && hold.grant == grant
        })
    }

    fn release_where(&mut self, matches: impl Fn(&Hold) -> bool) -> Vec<Revoked> {
        let ids: Vec<_> = self
            .holds
            .values()
            .filter(|hold| matches(hold))
            .map(|hold| hold.id.clone())
            .collect();
        ids.iter().filter_map(|id| self.release(id)).collect()
    }

    /// Level-triggered actions. Adapters deduplicate stop by producer identity;
    /// a zero-ref source is not reusable until its old instance is reclaimed.
    pub(crate) fn shared_stops(&self) -> impl Iterator<Item = &StopShared> {
        self.sources
            .values()
            .filter_map(|source| source.stop.as_ref())
    }

    /// Only confirm after the exact producer and handles are reclaimed. A
    /// stale completion cannot remove a replacement or another source.
    pub(crate) fn settle_shared(
        &mut self,
        id: &ProducerId,
        result: Result<(), CleanupFailure>,
    ) -> bool {
        let Some(stop) = self
            .sources
            .get_mut(&id.key)
            .and_then(|source| source.stop.as_mut())
        else {
            return false;
        };
        if &stop.producer != id {
            return false;
        }
        match result {
            Ok(()) => {
                self.sources.remove(&id.key);
            }
            Err(failure) => stop.failure = Some(failure),
        }
        true
    }
}
