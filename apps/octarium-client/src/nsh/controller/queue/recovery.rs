//! Discovery never imports. Exact claim → immutable local commit → matching ACK.
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use octarium_api::{
    BackendHandle, Command, CommandResult, ErrorCode, QueueRecoveryConsumer, RequestHandle,
    RequestId, RequestPoll, ServiceId, SessionKey, WorkspaceKey,
    commands::{QueuePayload, QueueRecoveryKey, QueueRecoverySnapshot},
    snapshots::SessionSnapshot,
};

use super::control::valid_request;
use crate::nsh::controller::draft::composer::Composers;

enum Phase {
    Claim,
    Claiming(RequestHandle<CommandResult>),
    Imported {
        claim: RequestId,
        payloads: Vec<QueuePayload>,
    },
    Acking {
        claim: RequestId,
        handle: RequestHandle<CommandResult>,
    },
    Done,
    Blocked,
}
struct Transfer {
    key: QueueRecoveryKey,
    phase: Phase,
    retry: Instant,
    failures: u32,
    status: String,
    unresolved: Option<RequestHandle<CommandResult>>,
}
struct Custody {
    service: ServiceId,
    workspace: WorkspaceKey,
    consumer: Option<QueueRecoveryConsumer>,
    transfers: Vec<Transfer>,
}
#[derive(Default)]
pub(crate) struct Recoveries {
    custody: Option<Custody>,
    unavailable: Option<String>,
    retired: Vec<Custody>,
}
impl Recoveries {
    pub(crate) fn attach(&mut self, backend: &BackendHandle, workspace: &WorkspaceKey) {
        self.withdraw();
        match backend.queue_recovery_consumer(workspace) {
            Ok(consumer) => {
                self.unavailable = None;
                self.custody = Some(Custody {
                    service: backend.identity(),
                    workspace: workspace.clone(),
                    consumer: Some(consumer),
                    transfers: Vec::new(),
                });
            }
            Err(error) => {
                self.unavailable = Some(format!(
                    "Queue recovery unavailable: {error}. Select the workspace again to retry."
                ))
            }
        }
    }
    pub(crate) fn withdraw(&mut self) {
        if let Some(mut custody) = self.custody.take() {
            custody.consumer = None; // withdraw custody, not accepted observers
            self.retired.push(custody);
        }
    }
    pub(crate) fn discover(&mut self, recoveries: &[QueueRecoverySnapshot]) {
        for recovery in recoveries {
            self.discover_key(&recovery.key);
        }
    }
    pub(crate) fn discover_key(&mut self, key: &QueueRecoveryKey) {
        let Some(custody) = &mut self.custody else {
            return;
        };
        if key.lease.service != custody.service
            || key.lease.generation == 0
            || key.lease.session.workspace != custody.workspace
            || !valid_request(&key.operation, &custody.service)
            || custody
                .transfers
                .iter()
                .any(|transfer| transfer.key == *key)
        {
            return;
        }
        custody.transfers.push(Transfer {
            key: key.clone(),
            phase: Phase::Claim,
            retry: Instant::now(),
            failures: 0,
            status: "Waiting to claim returned queue work…".into(),
            unresolved: None,
        });
    }
    pub(crate) fn tick(
        &mut self,
        composers: &mut Composers,
        snapshots: &HashMap<SessionKey, Arc<SessionSnapshot>>,
        pinned: bool,
        stopping: bool,
    ) -> bool {
        let now = Instant::now();
        let mut changed = false;
        for custody in self.custody.iter_mut().chain(self.retired.iter_mut()) {
            for transfer in &mut custody.transfers {
                let (handle, expected_claim) = match &transfer.phase {
                    Phase::Claiming(handle) => (Some(handle), None),
                    Phase::Acking { handle, claim } => (Some(handle), Some(claim.clone())),
                    _ => (None, None),
                };
                if let Some(handle) = handle {
                    let result = match handle.try_poll() {
                        Ok(RequestPoll::Pending) => continue,
                        Err(error) if error.code == ErrorCode::Busy => continue,
                        Err(error) => {
                            let status = format!(
                                "Original queue recovery receipt unreadable: {error}. No replay."
                            );
                            changed |= transfer.status != status;
                            transfer.status = status;
                            continue;
                        }
                        Ok(RequestPoll::Ready(result)) => result,
                    };
                    let request = handle.id().clone();
                    let original = handle.clone();
                    changed = true;
                    match result {
                        Ok(CommandResult::QueueRecoveryClaimed {
                            request: actual,
                            key,
                            claim,
                            payloads,
                        }) if expected_claim.is_none()
                            && actual == request
                            && key == transfer.key
                            && valid_request(&request, &custody.service)
                            && valid_request(&claim, &custody.service) =>
                        {
                            transfer.phase = Phase::Imported { claim, payloads };
                            transfer.status =
                            "Returned work claimed; waiting for atomic local draft persistence…"
                                .into();
                        }
                        Ok(CommandResult::QueueRecoveryAcknowledged {
                            request: actual,
                            key,
                            claim,
                        }) if actual == request
                            && key == transfer.key
                            && expected_claim.as_ref() == Some(&claim)
                            && valid_request(&request, &custody.service) =>
                        {
                            transfer.phase = Phase::Done;
                            transfer.status =
                                "Returned queue work saved locally and acknowledged.".into();
                        }
                        Err(error)
                            if retryable(error.code)
                                && valid_request(&request, &custody.service) =>
                        {
                            transfer.phase = match expected_claim {
                                Some(claim) => Phase::Imported {
                                    claim,
                                    payloads: Vec::new(),
                                },
                                None => Phase::Claim,
                            };
                            transfer.defer(now, error.to_string());
                        }
                        _ => {
                            transfer.unresolved = Some(original);
                            transfer.phase = Phase::Blocked;
                            transfer.status =
                            "Queue recovery outcome unknown or malformed; no import/ACK replay."
                                .into();
                        }
                    }
                }
                if now < transfer.retry || custody.consumer.is_none() {
                    continue;
                }
                let command = match &transfer.phase {
                    Phase::Claim if !stopping => Some(Command::ClaimQueueRecovery {
                        key: transfer.key.clone(),
                    }),
                    Phase::Imported { claim, payloads } => {
                        let Some(snapshot) = snapshots.get(&transfer.key.lease.session) else {
                            continue;
                        };
                        if pinned {
                            continue;
                        }
                        if let Err(error) = composers.observe(&transfer.key.lease.session) {
                            transfer.status =
                                format!("Returned work retained; local draft unavailable: {error}");
                            continue;
                        }
                        if !composers.recovery_durable(&transfer.key) {
                            changed |=
                                composers.import_recovery(&transfer.key, payloads, snapshot, true);
                            continue;
                        }
                        Some(Command::AcknowledgeQueueRecovery {
                            key: transfer.key.clone(),
                            claim: claim.clone(),
                        })
                    }
                    _ => None,
                };
                let Some(command) = command else {
                    continue;
                };
                match custody
                    .consumer
                    .as_ref()
                    .expect("active custody")
                    .command(command)
                {
                    Ok(handle) if valid_request(handle.id(), &custody.service) => {
                        transfer.phase = match &transfer.phase {
                            Phase::Imported { claim, .. } => Phase::Acking {
                                claim: claim.clone(),
                                handle,
                            },
                            _ => Phase::Claiming(handle),
                        };
                        changed = true;
                    }
                    Ok(handle) => {
                        transfer.unresolved = Some(handle);
                        transfer.phase = Phase::Blocked;
                        transfer.status = "Invalid recovery request identity; no replay.".into();
                        changed = true;
                    }
                    Err(error) if retryable(error.code) => transfer.defer(now, error.to_string()),
                    Err(error) => {
                        transfer.phase = Phase::Blocked;
                        transfer.status = format!("Queue recovery blocked: {error}. No replay.");
                        changed = true;
                    }
                }
            }
        }
        changed
    }
    pub(crate) fn is_settled(&self) -> bool {
        self.custody
            .iter()
            .chain(self.retired.iter())
            .all(|custody| {
                custody.transfers.iter().all(|transfer| {
                    if custody.consumer.is_none() {
                        !matches!(transfer.phase, Phase::Claiming(_) | Phase::Acking { .. })
                    } else {
                        matches!(transfer.phase, Phase::Done | Phase::Blocked | Phase::Claim)
                    }
                })
            })
    }
    pub(crate) fn status(&self, key: &SessionKey) -> String {
        if let Some(error) = &self.unavailable {
            return error.clone();
        }
        self.custody
            .as_ref()
            .map(|custody| {
                custody
                    .transfers
                    .iter()
                    .filter(|transfer| &transfer.key.lease.session == key)
                    .map(|transfer| transfer.status.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    }
}
impl Transfer {
    fn defer(&mut self, now: Instant, message: String) {
        self.retry = now + Duration::from_millis(100 << self.failures.min(5));
        self.failures = self.failures.saturating_add(1);
        self.status = format!(
            "Queue recovery temporarily refused: {message}. Retaining original transfer/token."
        );
    }
}
fn retryable(code: ErrorCode) -> bool {
    matches!(code, ErrorCode::Busy | ErrorCode::NotFound)
}

#[cfg(test)]
mod tests {
    use octarium_api::{BackendId, identity::RuntimeLease, requests::RequestQueue};

    use super::*;
    fn custody() -> (
        Recoveries,
        QueueRecoveryKey,
        octarium_api::requests::RequestReceiver<Command, CommandResult>,
    ) {
        let service = ServiceId {
            backend: BackendId::parse("recovery-test").unwrap(),
            epoch: 8,
        };
        let workspace = WorkspaceKey {
            backend: service.backend.clone(),
            workspace: octarium_domain::workspace::WorkspaceId::new(),
        };
        let key = QueueRecoveryKey {
            operation: RequestId {
                service: service.clone(),
                sequence: 77,
            },
            lease: RuntimeLease {
                service: service.clone(),
                session: SessionKey {
                    workspace: workspace.clone(),
                    session: octarium_domain::SessionId::new("test"),
                },
                generation: 2,
            },
        };
        let (queue, receiver) =
            RequestQueue::bounded(service.clone(), std::num::NonZeroUsize::new(8).unwrap());
        let consumer = QueueRecoveryConsumer::new(move |command| queue.submit(command), || {});
        let recoveries = Recoveries {
            custody: Some(Custody {
                service,
                workspace,
                consumer: Some(consumer),
                transfers: Vec::new(),
            }),
            unavailable: None,
            retired: Vec::new(),
        };
        (recoveries, key, receiver)
    }
    #[test]
    fn discovery_only_claims_and_claim_payload_waits_for_local_hydration_not_ack() {
        let (mut recoveries, key, receiver) = custody();
        recoveries.discover(&[QueueRecoverySnapshot {
            key: key.clone(),
            payloads: vec![],
        }]);
        let mut composers = Composers::without_persistence();
        let snapshots = HashMap::new();
        recoveries.tick(&mut composers, &snapshots, false, false);
        let request = receiver.try_recv().unwrap();
        assert!(request.completion.begin_execution().unwrap());
        assert!(
            matches!(request.payload, Command::ClaimQueueRecovery { key: actual } if actual == key)
        );
        let claim = RequestId {
            service: key.lease.service.clone(),
            sequence: 88,
        };
        request
            .completion
            .complete(Ok(CommandResult::QueueRecoveryClaimed {
                request: request.completion.id().clone(),
                key: key.clone(),
                claim,
                payloads: vec![],
            }))
            .unwrap();
        recoveries.tick(&mut composers, &snapshots, false, false);
        assert!(receiver.try_recv().is_err());
        assert!(matches!(
            recoveries.custody.as_ref().unwrap().transfers[0].phase,
            Phase::Imported { .. }
        ));
        assert!(!composers.recovery_durable(&key));
    }
    #[test]
    fn malformed_claim_does_not_import_or_ack_and_withdraw_retains_original_observer() {
        let (mut recoveries, key, receiver) = custody();
        recoveries.discover_key(&key);
        let mut composers = Composers::without_persistence();
        let snapshots = HashMap::new();
        recoveries.tick(&mut composers, &snapshots, false, false);
        let request = receiver.try_recv().unwrap();
        assert!(request.completion.begin_execution().unwrap());
        recoveries.withdraw();
        assert!(recoveries.custody.is_none());
        assert!(!recoveries.is_settled());
        request
            .completion
            .complete(Ok(CommandResult::Applied { revision: 1 }))
            .unwrap();
        recoveries.tick(&mut composers, &snapshots, false, false);
        assert!(recoveries.is_settled());
        assert!(receiver.try_recv().is_err());
        assert!(!composers.recovery_durable(&key));
    }
    struct DraftPort {
        queue: RequestQueue<octarium_api::SessionDraft, octarium_api::SessionDraft>,
    }
    impl octarium_api::SessionDraftPersistence for DraftPort {
        fn load(
            &self,
            _: SessionKey,
        ) -> Result<RequestHandle<octarium_api::SessionDraft>, octarium_api::BackendError> {
            self.queue.submit(octarium_api::SessionDraft::default())
        }
        fn commit(
            &self,
            _: SessionKey,
            revision: u64,
            drafts: octarium_domain::ConversationDrafts,
            imported: Vec<QueueRecoveryKey>,
        ) -> Result<RequestHandle<octarium_api::SessionDraft>, octarium_api::BackendError> {
            self.queue
                .submit(octarium_api::SessionDraft::new(revision, drafts, imported))
        }
    }
    #[test]
    fn successful_claim_waits_for_durable_proof_then_retries_ack_with_same_key_and_token() {
        let (mut recoveries, key, receiver) = custody();
        let (disk, disk_requests) = RequestQueue::bounded(
            key.lease.service.clone(),
            std::num::NonZeroUsize::new(8).unwrap(),
        );
        let mut composers = Composers::without_persistence();
        composers.insert_loaded_test_draft(
            key.lease.session.clone(),
            Arc::new(DraftPort { queue: disk }),
            octarium_api::SessionDraft::default(),
        );
        let snapshot = Arc::new(crate::nsh::controller::draft::composer::test_snapshot(
            &key.lease.session,
        ));
        let snapshots = HashMap::from([(key.lease.session.clone(), snapshot.clone())]);
        recoveries.discover_key(&key);
        recoveries.tick(&mut composers, &snapshots, false, false);
        let request = receiver.try_recv().unwrap();
        assert!(request.completion.begin_execution().unwrap());
        let claim = RequestId {
            service: key.lease.service.clone(),
            sequence: 88,
        };
        let image = octarium_domain::session::PromptImage {
            mime_type: "image/png".into(),
            data: "exact".into(),
            display_name: None,
        };
        request
            .completion
            .complete(Ok(CommandResult::QueueRecoveryClaimed {
                request: request.completion.id().clone(),
                key: key.clone(),
                claim: claim.clone(),
                payloads: vec![QueuePayload {
                    mode: octarium_api::commands::PromptMode::FollowUp,
                    text: "  returned  ".into(),
                    images: vec![image.clone(), image.clone()],
                }],
            }))
            .unwrap();
        recoveries.tick(&mut composers, &snapshots, false, false);
        assert!(!composers.recovery_durable(&key));
        assert!(receiver.try_recv().is_err());
        composers.tick();
        let commit = disk_requests.try_recv().unwrap();
        assert!(commit.completion.begin_execution().unwrap());
        assert_eq!(commit.payload.drafts().prompt, "  returned  ");
        assert_eq!(
            commit.payload.drafts().prompt_images,
            vec![image.clone(), image]
        );
        assert_eq!(commit.payload.imported(), std::slice::from_ref(&key));
        recoveries.tick(&mut composers, &snapshots, false, false);
        assert!(receiver.try_recv().is_err()); // accepted disk request is not durability
        commit
            .completion
            .complete(Ok(octarium_api::SessionDraft::new(
                1,
                commit.payload.drafts().clone(),
                commit.payload.imported().to_vec(),
            )))
            .unwrap();
        composers.tick();
        assert!(composers.recovery_durable(&key));
        recoveries.tick(&mut composers, &snapshots, false, false);
        let ack = receiver.try_recv().unwrap();
        assert!(ack.completion.begin_execution().unwrap());
        assert!(
            matches!(&ack.payload, Command::AcknowledgeQueueRecovery { key: actual, claim: token } if actual == &key && token == &claim)
        );
        ack.completion
            .complete(Err(octarium_api::BackendError::new(
                ErrorCode::Busy,
                "known ACK refusal",
            )))
            .unwrap();
        recoveries.tick(&mut composers, &snapshots, false, false);
        assert!(receiver.try_recv().is_err());
        recoveries.custody.as_mut().unwrap().transfers[0].retry = Instant::now();
        recoveries.tick(&mut composers, &snapshots, false, false);
        let retry = receiver.try_recv().unwrap();
        assert!(retry.completion.begin_execution().unwrap());
        assert!(
            matches!(&retry.payload, Command::AcknowledgeQueueRecovery { key: actual, claim: token } if actual == &key && token == &claim)
        );
        retry
            .completion
            .complete(Ok(CommandResult::QueueRecoveryAcknowledged {
                request: retry.completion.id().clone(),
                key: key.clone(),
                claim,
            }))
            .unwrap();
        recoveries.tick(&mut composers, &snapshots, false, false);
        assert!(matches!(
            recoveries.custody.as_ref().unwrap().transfers[0].phase,
            Phase::Done
        ));
        assert_eq!(
            composers.view(&snapshot, Some(&key.lease.service)).text,
            "  returned  "
        );
        assert!(receiver.try_recv().is_err());
        assert!(disk_requests.try_recv().is_err()); // ACK retry never reimports
    }
}
