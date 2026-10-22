//! Service-lifetime storage reserved before a destructive queue send.
//!
//! This ledger never owns a transport ID or extends an observer deadline. Host
//! correlation and physical process evidence remain RuntimeService's job.
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::time::Instant;

use minipi_api::commands::QueuePayload;
use minipi_api::identity::{QueueItemId, RequestId, RuntimeLease};
use minipi_api::{BackendError, ErrorCode};

/// Match the existing retained queue observer count, with a separate budget.
const MAX_RESERVATIONS: usize = super::OUTCOME_CAPACITY;
/// The existing image-capable RPC record ceiling is 384 MiB. Reserve both the
/// original sources, late/hub copies and bounded typed physical proof storage.
/// This is an independent aggregate ledger ceiling, not permission to evict.
// Withhold 256 MiB for bounded acknowledged keys, native generation pins and
// deferred custody-release metadata outside individual active reservations.
const MAX_RESERVED_BYTES: usize = 2 * 1024 * 1024 * 1024 - 256 * 1024 * 1024;
/// One canonical typed proof, including foreign caption occurrences, is rooted
/// by its actual transport frame (384 MiB after image delivery enables it).
/// Reserve before effects; no response is dropped for exceeding a later quota.
pub(super) const PHYSICAL_PROOF_RESERVATION_BYTES: usize = 2 * 384 * 1024 * 1024 + 1024 * 1024;
const MAX_OWNER_BYTES: usize = 64 * 1024;
const MAX_ACKNOWLEDGED: usize = super::OUTCOME_CAPACITY;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct RecoveryOwner {
    pub operation: RequestId,
    pub lease: RuntimeLease,
}

impl Hash for RecoveryOwner {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.operation.hash(state);
        self.lease.service.hash(state);
        self.lease.session.hash(state);
        self.lease.generation.hash(state);
    }
}

pub(super) struct SourceOccurrence {
    pub id: QueueItemId,
    pub payload: QueuePayload,
}

#[derive(Clone)]
pub(super) enum PhysicalPhase {
    Clear,
    Flight(QueueItemId),
    Abort,
}

struct Reservation {
    bytes: usize,
    /// Original logical operation deadline; never renewed by this ledger.
    deadline: Instant,
    sources: Vec<SourceOccurrence>,
    /// Exact logical sources queued at the currently issued clear phase.
    clear_sources: Vec<QueueItemId>,
    returned: Vec<QueueItemId>,
    /// None is unresolved; Some(empty) is conclusive proof of no new payload.
    /// Once Some, this batch cannot be extended or replaced.
    late: Option<Vec<QueuePayload>>,
    physical: Option<PhysicalPhase>,
}

#[derive(Default)]
pub(super) struct ReconciliationLedger {
    entries: HashMap<RecoveryOwner, Reservation>,
    bytes: usize,
    acknowledged: VecDeque<RecoveryOwner>,
}

impl ReconciliationLedger {
    pub fn reserve(
        &mut self,
        owner: RecoveryOwner,
        sources: Vec<SourceOccurrence>,
        deadline: Instant,
    ) -> Result<(), BackendError> {
        owner.lease.service.validate_request(&owner.operation)?;
        owner
            .lease
            .service
            .validate_workspace(&owner.lease.session.workspace)?;
        if self.entries.contains_key(&owner) || self.acknowledged.contains(&owner) {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "queue recovery identity reused",
            ));
        }
        let mut ids = Vec::new();
        let owner_bytes = format!("{owner:?}").len();
        if owner_bytes > MAX_OWNER_BYTES {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "queue owner storage limit reached before effect",
            ));
        }
        // Fixed proof capacity plus bookkeeping/key clones. Payload copies in
        // originals, immutable late record and the hub are charged separately.
        let mut bytes = PHYSICAL_PROOF_RESERVATION_BYTES + 16 * owner_bytes + 64 * 1024;
        for source in &sources {
            if source.id.lease() != &owner.lease || ids.contains(&source.id) {
                return Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "incoherent queue source identity",
                ));
            }
            ids.push(source.id.clone());
            let base = source
                .payload
                .text
                .len()
                .checked_add(std::mem::size_of::<SourceOccurrence>() + 8 * owner_bytes)
                .ok_or_else(|| {
                    BackendError::new(ErrorCode::Busy, "queue recovery byte budget exceeded")
                })?;
            let size = source.payload.images.iter().try_fold(base, |sum, image| {
                sum.checked_add(std::mem::size_of_val(image))?
                    .checked_add(image.data.len())?
                    .checked_add(image.mime_type.len())?
                    .checked_add(image.display_name.as_ref().map_or(0, String::len))
            });
            bytes = size
                .and_then(|n| n.checked_mul(4))
                .and_then(|n| bytes.checked_add(n))
                .ok_or_else(|| {
                    BackendError::new(ErrorCode::Busy, "queue recovery byte budget exceeded")
                })?;
        }
        let total = self
            .bytes
            .checked_add(bytes)
            .filter(|n| *n <= MAX_RESERVED_BYTES);
        if self.entries.len() >= MAX_RESERVATIONS || total.is_none() {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "queue recovery capacity reached",
            ));
        }
        self.bytes = total.expect("validated budget");
        self.entries.insert(
            owner,
            Reservation {
                bytes,
                deadline,
                sources,
                clear_sources: ids,
                returned: Vec::new(),
                late: None,
                physical: None,
            },
        );
        Ok(())
    }

    /// Only admission refusal before a physical send, or conclusive normal
    /// completion with no late effect, may use this cleanup path.
    pub fn release_without_late_effect(&mut self, owner: &RecoveryOwner) {
        if let Some(entry) = self.entries.get(owner) {
            assert!(
                entry.physical.is_none(),
                "accepted physical effect cannot be discarded"
            );
            assert!(
                entry.late.as_ref().is_none_or(Vec::is_empty),
                "unacknowledged recovery cannot be discarded"
            );
        }
        if let Some(entry) = self.entries.remove(owner) {
            self.bytes -= entry.bytes;
        }
    }

    pub fn retain_physical(&mut self, owner: &RecoveryOwner, phase: PhysicalPhase) {
        self.entries
            .get_mut(owner)
            .expect("reserved before send")
            .physical = Some(phase);
    }

    pub fn set_clear_sources(&mut self, owner: &RecoveryOwner, ids: &[QueueItemId]) {
        let entry = self.entries.get_mut(owner).expect("reserved clear owner");
        assert!(entry.late.is_none() && entry.physical.is_none());
        assert!(
            ids.iter()
                .all(|id| entry.sources.iter().any(|s| &s.id == id))
        );
        entry.clear_sources = ids.to_vec();
    }

    pub fn owns_session(&self, id: &crate::domain::SessionId) -> bool {
        self.entries
            .iter()
            .any(|(key, entry)| &key.lease.session.session == id && entry.physical.is_some())
    }

    pub fn physical_owner(&self, lease: &RuntimeLease) -> Option<RecoveryOwner> {
        self.entries
            .iter()
            .find(|(owner, entry)| &owner.lease == lease && entry.physical.is_some())
            .map(|(owner, _)| owner.clone())
    }

    pub fn physical_pending(&self, owner: &RecoveryOwner) -> bool {
        self.entries
            .get(owner)
            .is_some_and(|entry| entry.physical.is_some())
    }

    pub fn resolve_drained(&mut self, owner: &RecoveryOwner) {
        if let Some(entry) = self.entries.get_mut(owner) {
            // Joined readers and consumed producer batches establish no future
            // effect, never that accepted input was unsent.
            entry.physical = None;
            if entry.late.is_none() {
                entry.late = Some(Vec::new());
            }
            if entry.late.as_ref().is_some_and(Vec::is_empty) {
                self.release_without_late_effect(owner);
            }
        }
    }

    pub fn retains_session(&self, id: &crate::domain::SessionId) -> bool {
        self.entries
            .keys()
            .any(|key| &key.lease.session.session == id)
    }

    pub fn has_retained_work(&self) -> bool {
        self.entries
            .values()
            .any(|e| e.physical.is_some() || e.late.as_ref().is_some_and(|p| !p.is_empty()))
    }

    pub fn reconcile(
        &mut self,
        owner: &RecoveryOwner,
        kind: &str,
        response: &crate::pi::protocol::RpcResponse,
    ) -> Result<(), BackendError> {
        let entry = self.entries.get(owner).ok_or_else(|| {
            BackendError::new(ErrorCode::NotFound, "physical queue owner missing")
        })?;
        let Some(phase) = entry.physical.as_ref() else {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "semantic queue owner has not detached yet",
            ));
        };
        let proven = match (phase, kind, response.success) {
            (PhysicalPhase::Clear, "clear_queue", true) => {
                return self.resolve_clear(owner, response);
            }
            (PhysicalPhase::Flight(id), "prompt", false) => vec![id.clone()],
            (PhysicalPhase::Clear, "clear_queue", false)
            | (PhysicalPhase::Flight(_), "prompt", true)
            | (PhysicalPhase::Abort, "abort", _) => Vec::new(),
            _ => {
                return Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "wrong physical queue phase",
                ));
            }
        };
        self.resolve(owner, &proven)?;
        self.entries
            .get_mut(owner)
            .expect("retained owner")
            .physical = None;
        if self.pending_payloads(owner).is_some_and(|p| p.is_empty()) {
            self.release_without_late_effect(owner);
        }
        Ok(())
    }

    fn resolve_clear(
        &mut self,
        owner: &RecoveryOwner,
        response: &crate::pi::protocol::RpcResponse,
    ) -> Result<(), BackendError> {
        use minipi_api::commands::PromptMode;
        let decoded = crate::pi::protocol::decode_cleared_queue(
            response.data.clone().unwrap_or(serde_json::Value::Null),
        );
        let entry = self.entries.get_mut(owner).expect("physical clear owner");
        let mut late = Vec::new();
        for (mode, texts) in [
            (PromptMode::Steer, decoded.steering),
            (PromptMode::FollowUp, decoded.follow_up),
        ] {
            let ordered: Vec<_> = entry
                .clear_sources
                .iter()
                .filter_map(|id| entry.sources.iter().find(|s| &s.id == id))
                .filter(|s| s.payload.mode == mode)
                .collect();
            if ordered.len() == texts.len()
                && ordered
                    .iter()
                    .zip(&texts)
                    .all(|(s, text)| s.payload.text.trim() == text)
            {
                late.extend(
                    ordered
                        .into_iter()
                        .filter(|s| !entry.returned.contains(&s.id))
                        .map(|s| s.payload.clone()),
                );
                continue;
            }
            let mut credits = HashMap::new();
            for text in texts {
                if let Some(credit) = credits.get_mut(&text) {
                    if *credit > 0 {
                        *credit -= 1;
                        continue;
                    }
                } else {
                    let possible: Vec<_> = entry
                        .sources
                        .iter()
                        .filter(|s| {
                            entry.clear_sources.contains(&s.id)
                                && s.payload.mode == mode
                                && s.payload.text.trim() == text
                        })
                        .collect();
                    if !possible.is_empty() {
                        credits.insert(text, possible.len() - 1);
                        // Ambiguous duplicate captions conservatively return
                        // all possible originals once, never invent images.
                        late.extend(
                            possible
                                .into_iter()
                                .filter(|s| !entry.returned.contains(&s.id))
                                .map(|s| s.payload.clone()),
                        );
                        continue;
                    }
                    credits.insert(text.clone(), 0);
                }
                // Every unmatched occurrence remains independently owned text.
                late.push(QueuePayload {
                    text,
                    images: Vec::new(),
                    mode,
                });
            }
        }
        entry.late = Some(late);
        entry.physical = None;
        if entry.late.as_ref().is_some_and(Vec::is_empty) {
            self.release_without_late_effect(owner);
        }
        Ok(())
    }

    pub fn flight_projection(
        &self,
        lease: &RuntimeLease,
    ) -> Vec<minipi_api::snapshots::QueueItemSnapshot> {
        self.entries
            .iter()
            .filter(|(owner, _)| &owner.lease == lease)
            .filter_map(|(_, entry)| {
                let PhysicalPhase::Flight(id) = entry.physical.as_ref()? else {
                    return None;
                };
                let source = entry.sources.iter().find(|s| &s.id == id)?;
                Some(minipi_api::snapshots::QueueItemSnapshot {
                    item: id.clone(),
                    text: source.payload.text.clone(),
                    mode: source.payload.mode,
                    image_count: source.payload.images.len(),
                    mutable: false,
                })
            })
            .collect()
    }

    /// Record exact already-returned source identities before publishing a
    /// semantic terminal outcome. Caption/image equality is never dedup proof.
    pub fn mark_returned(
        &mut self,
        owner: &RecoveryOwner,
        ids: &[QueueItemId],
    ) -> Result<(), BackendError> {
        let entry = self.entries.get_mut(owner).ok_or_else(|| {
            BackendError::new(ErrorCode::NotFound, "queue recovery owner missing")
        })?;
        if entry.late.is_some()
            || ids
                .iter()
                .any(|id| !entry.sources.iter().any(|source| source.id == *id))
        {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "invalid terminal queue source",
            ));
        }
        for id in ids {
            if !entry.returned.contains(id) {
                entry.returned.push(id.clone());
            }
        }
        Ok(())
    }

    /// Caller must supply conclusive physical proof for each exact source.
    /// Unknown/queued flight and process exit alone are not such proof.
    pub fn resolve(
        &mut self,
        owner: &RecoveryOwner,
        proven: &[QueueItemId],
    ) -> Result<(), BackendError> {
        let entry = self.entries.get_mut(owner).ok_or_else(|| {
            BackendError::new(ErrorCode::NotFound, "queue recovery owner missing")
        })?;
        if entry.late.is_some() {
            return Ok(());
        }
        let mut seen = Vec::new();
        if proven.iter().any(|id| {
            let duplicate = seen.contains(id);
            seen.push(id.clone());
            duplicate || !entry.sources.iter().any(|s| s.id == *id)
        }) {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "invalid late queue source",
            ));
        }
        entry.late = Some(
            proven
                .iter()
                .filter(|id| !entry.returned.contains(*id))
                .map(|id| {
                    entry
                        .sources
                        .iter()
                        .find(|s| s.id == *id)
                        .expect("validated source")
                        .payload
                        .clone()
                })
                .collect(),
        );
        Ok(())
    }

    pub fn pending_payloads(&self, owner: &RecoveryOwner) -> Option<&[QueuePayload]> {
        self.entries.get(owner)?.late.as_deref()
    }

    pub fn snapshots(&self) -> Vec<minipi_api::commands::QueueRecoverySnapshot> {
        let mut snapshots: Vec<_> = self
            .entries
            .iter()
            .filter_map(|(owner, entry)| {
                let payloads = entry.late.as_ref().filter(|p| !p.is_empty())?;
                Some(minipi_api::commands::QueueRecoverySnapshot {
                    key: minipi_api::commands::QueueRecoveryKey {
                        operation: owner.operation.clone(),
                        lease: owner.lease.clone(),
                    },
                    payloads: payloads.clone(),
                })
            })
            .collect();
        snapshots.sort_by_key(|s| s.key.operation.sequence);
        snapshots
    }

    pub fn original_deadline(&self, owner: &RecoveryOwner) -> Option<Instant> {
        self.entries.get(owner).map(|entry| entry.deadline)
    }

    pub fn acknowledge(&mut self, owner: &RecoveryOwner) -> Result<(), BackendError> {
        if self.acknowledged.contains(owner) {
            return Ok(());
        }
        let entry = self.entries.get(owner).ok_or_else(|| {
            BackendError::new(ErrorCode::NotFound, "queue recovery record missing")
        })?;
        if entry.physical.is_some() || entry.late.is_none() {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "queue effect remains unresolved",
            ));
        }
        let entry = self.entries.remove(owner).expect("validated record");
        self.bytes -= entry.bytes;
        self.acknowledged.push_back(owner.clone());
        if self.acknowledged.len() > MAX_ACKNOWLEDGED {
            self.acknowledged.pop_front();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{SessionId, workspace::WorkspaceId};
    use minipi_api::commands::PromptMode;
    use minipi_api::identity::{BackendId, ServiceId, SessionKey, WorkspaceKey};
    use minipi_domain::session::PromptImage;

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
}
