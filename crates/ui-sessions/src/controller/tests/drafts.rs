//! Controlled IO receipts exercise the real controller, not a persistence shim.
use std::{
    num::NonZeroUsize,
    sync::{Arc, Mutex},
    time::Duration,
};

use gpui_kit::TestAppContext;
use octarium_api::{
    BackendError, ErrorCode, RequestHandle, SessionDraft, SessionDraftPersistence, SessionKey,
    requests::{AdmittedRequest, RequestQueue, RequestReceiver},
};
use octarium_domain::{ConversationDrafts, session::DraftMode};

use super::{SessionController, SessionId, open, probe_with_backend, resource_entity};
use crate::controller::typed_client::tests::CommandBackend;

#[derive(Debug)]
enum Operation {
    Load(SessionKey),
    Commit(SessionKey, SessionDraft),
}

struct ControlledDrafts {
    queue: RequestQueue<Operation, SessionDraft>,
    receiver: Mutex<RequestReceiver<Operation, SessionDraft>>,
}

impl ControlledDrafts {
    fn new(backend: &CommandBackend) -> Arc<Self> {
        let (queue, receiver) =
            RequestQueue::bounded(backend.service.clone(), NonZeroUsize::new(16).unwrap());
        Arc::new(Self {
            queue,
            receiver: Mutex::new(receiver),
        })
    }

    fn next(&self) -> AdmittedRequest<Operation, SessionDraft> {
        let next = self
            .receiver
            .lock()
            .unwrap()
            .try_recv()
            .expect("original draft request");
        assert!(next.completion.begin_execution().unwrap());
        next
    }
}

impl SessionDraftPersistence for ControlledDrafts {
    fn load(&self, key: SessionKey) -> Result<RequestHandle<SessionDraft>, BackendError> {
        self.queue.submit(Operation::Load(key))
    }

    fn commit(
        &self,
        key: SessionKey,
        revision: u64,
        drafts: ConversationDrafts,
        imported: Vec<octarium_api::QueueRecoveryKey>,
    ) -> Result<RequestHandle<SessionDraft>, BackendError> {
        self.queue.submit(Operation::Commit(
            key,
            SessionDraft::new(revision, drafts, imported),
        ))
    }
}

#[gpui_kit::test]
fn durable_draft_commit_retries_immutable_payload_before_newer_edits(cx: &mut TestAppContext) {
    let backend = CommandBackend::new(16);
    let store = ControlledDrafts::new(&backend);
    let (probe, cx) = probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    probe.controller.borrow_mut().inner = SessionController::from_backend_with_drafts(
        backend.clone(),
        backend.workspace.clone(),
        None,
        store.clone(),
    )
    .unwrap();
    let id = SessionId::new("uncertain-draft-write");
    open(&probe, cx, &id.0);
    let loading = store.next();
    assert!(matches!(loading.payload, Operation::Load(ref key) if key.session == id));
    loading
        .completion
        .complete(Ok(SessionDraft::default()))
        .unwrap();
    probe.controller.borrow_mut().adopt(cx);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.set_draft(DraftMode::Prompt, "original".into())
    });
    probe.controller.borrow_mut().adopt(cx);
    let first = store.next();
    let Operation::Commit(key, original) = first.payload else {
        panic!("commit")
    };
    assert_eq!(key.session, id);
    assert_eq!(original.drafts().prompt, "original");
    // The write may already be on disk; the failed receipt must not authorize
    // a different replacement with the same old revision.
    resource.update(cx, |resource, _| {
        resource.set_draft(DraftMode::Prompt, "newer edit".into())
    });
    first
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::ReadFailed,
            "directory sync uncertain",
        )))
        .unwrap();
    let now = std::time::Instant::now();
    probe
        .controller
        .borrow_mut()
        .drain_with_budget(Duration::from_secs(1), || now, cx);
    probe.controller.borrow_mut().drain_with_budget(
        Duration::from_secs(1),
        || now + Duration::from_secs(4),
        cx,
    );
    let retry = store.next();
    let Operation::Commit(_, retried) = retry.payload else {
        panic!("commit retry")
    };
    assert_eq!(
        retried, original,
        "retry must retain the immutable transaction"
    );
    retry
        .completion
        .complete(Ok(SessionDraft::new(
            1,
            original.drafts().clone(),
            original.imported().to_vec(),
        )))
        .unwrap();
    probe.controller.borrow_mut().adopt(cx);
    let subsequent = store.next();
    let Operation::Commit(_, latest) = subsequent.payload else {
        panic!("next commit")
    };
    assert_eq!(latest.revision(), 1);
    assert_eq!(latest.drafts().prompt, "newer edit");
}

#[gpui_kit::test]
fn durable_draft_close_waits_before_commit_and_after_the_original_terminal_receipt(
    cx: &mut TestAppContext,
) {
    use octarium_api::{Command, CommandResult, identity::PreparationToken};

    use super::{drain_all, summary};
    let backend = CommandBackend::new(16);
    let store = ControlledDrafts::new(&backend);
    let (probe, cx) = probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    probe.controller.borrow_mut().inner = SessionController::from_backend_with_drafts(
        backend.clone(),
        backend.workspace.clone(),
        None,
        store.clone(),
    )
    .unwrap();
    let id = SessionId::new("durable-close-fence");
    open(&probe, cx, &id.0);
    store
        .next()
        .completion
        .complete(Ok(SessionDraft::default()))
        .unwrap();
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    let mut retained = summary(&id.0);
    retained.workspace_root = probe._session_root.path().to_path_buf();
    backend.publish_session(retained, true, None);
    backend.mutate_session(&id, |snapshot| {
        snapshot.runtime = crate::domain::RuntimeState::Running
    });
    drain_all(&probe, cx);
    probe
        .controller
        .borrow_mut()
        .request_close(&id, std::time::Instant::now(), cx)
        .unwrap();
    let prepare = backend.next();
    let key = probe.controller.borrow().backend_close_key(&id).unwrap();
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.set_draft(DraftMode::Prompt, "edit during preparation".into())
    });
    probe
        .controller
        .borrow_mut()
        .commit_close_intent(&key, std::time::Instant::now(), cx)
        .unwrap();
    prepare
        .completion
        .complete(Ok(CommandResult::SessionClosePrepared {
            token: PreparationToken {
                service: backend.service.clone(),
                sequence: 8,
                revision: 8,
            },
            session: backend.session(&id.0),
            lease: Some(backend.lease(&id.0, 41)),
        }))
        .unwrap();
    drain_all(&probe, cx);
    assert!(
        backend.try_next().is_none(),
        "close commit must wait for the newest draft"
    );
    let write = store.next();
    let Operation::Commit(_, document) = write.payload else {
        panic!("draft commit")
    };
    write
        .completion
        .complete(Ok(SessionDraft::new(
            1,
            document.drafts().clone(),
            Vec::new(),
        )))
        .unwrap();
    drain_all(&probe, cx);
    let commit = backend.next();
    assert!(matches!(commit.payload, Command::CommitSessionClose { .. }));
    resource.update(cx, |resource, _| {
        resource.set_draft(DraftMode::Prompt, "late correlated editor".into())
    });
    commit
        .completion
        .complete(Ok(CommandResult::Released {
            lease: backend.lease(&id.0, 41),
        }))
        .unwrap();
    drain_all(&probe, cx);
    assert!(
        probe.controller.borrow().is_open(&id),
        "terminal release is not proof that draft IO completed"
    );
    let last_write = store.next();
    let Operation::Commit(_, document) = last_write.payload else {
        panic!("final draft commit")
    };
    assert_eq!(document.drafts().prompt, "late correlated editor");
    last_write
        .completion
        .complete(Ok(SessionDraft::new(
            2,
            document.drafts().clone(),
            Vec::new(),
        )))
        .unwrap();
    drain_all(&probe, cx);
    assert!(!probe.controller.borrow().is_open(&id));
    assert!(
        backend.try_next().is_none(),
        "never replay the completed close"
    );
}

#[gpui_kit::test]
fn durable_draft_close_withdraws_unimported_and_inflight_recovery_claims(cx: &mut TestAppContext) {
    use octarium_api::{
        CommandResult, QueueRecoveryKey, commands::QueueRecoverySnapshot,
        identity::PreparationToken,
    };

    use super::{drain_all, summary};
    for claimed in [false, true] {
        let backend = CommandBackend::new(16);
        let store = ControlledDrafts::new(&backend);
        let (probe, cx) = probe_with_backend(cx, backend.clone(), backend.workspace.clone());
        probe.controller.borrow_mut().inner = SessionController::from_backend_with_drafts(
            backend.clone(),
            backend.workspace.clone(),
            None,
            store.clone(),
        )
        .unwrap();
        let id = SessionId::new(format!("closing-claim-{claimed}"));
        open(&probe, cx, &id.0);
        store
            .next()
            .completion
            .complete(Ok(SessionDraft::default()))
            .unwrap();
        let opening = backend.next();
        let recovery = QueueRecoveryKey {
            operation: opening.completion.id().clone(),
            lease: backend.lease(&id.0, 41),
        };
        opening
            .completion
            .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
            .unwrap();
        let mut retained = summary(&id.0);
        retained.workspace_root = probe._session_root.path().to_path_buf();
        backend.publish_session(retained, false, None);
        backend.mutate_session(&id, |snapshot| {
            snapshot.runtime = crate::domain::RuntimeState::Running
        });
        backend.publish_recoveries(vec![QueueRecoverySnapshot {
            key: recovery.clone(),
            payloads: Vec::new(),
        }]);
        drain_all(&probe, cx);
        let claim = backend.next();
        probe
            .controller
            .borrow_mut()
            .request_close(&id, std::time::Instant::now(), cx)
            .unwrap();
        let prepare = backend.next();
        let close = probe.controller.borrow().backend_close_key(&id).unwrap();
        probe
            .controller
            .borrow_mut()
            .commit_close_intent(&close, std::time::Instant::now(), cx)
            .unwrap();
        prepare
            .completion
            .complete(Ok(CommandResult::SessionClosePrepared {
                token: PreparationToken {
                    service: backend.service.clone(),
                    sequence: 8,
                    revision: 8,
                },
                session: backend.session(&id.0),
                lease: Some(backend.lease(&id.0, 41)),
            }))
            .unwrap();
        if claimed {
            claim
                .completion
                .complete(Ok(CommandResult::QueueRecoveryClaimed {
                    request: claim.completion.id().clone(),
                    key: recovery,
                    claim: claim.completion.id().clone(),
                    payloads: Vec::new(),
                }))
                .unwrap();
        }
        drain_all(&probe, cx);
        let commit = backend.next();
        commit
            .completion
            .complete(Ok(CommandResult::Released {
                lease: backend.lease(&id.0, 41),
            }))
            .unwrap();
        drain_all(&probe, cx);
        assert!(!probe.controller.borrow().is_open(&id));
        assert!(
            backend.recovery_owners.lock().unwrap()[0].is_revoked(),
            "closing must relinquish even an unobserved claim"
        );
        assert!(
            backend.try_next().is_none(),
            "closed sessions must not reacquire recovery custody"
        );
    }
}

#[gpui_kit::test]
fn durable_draft_close_defers_finalization_until_buffered_replacement_is_adopted(
    cx: &mut TestAppContext,
) {
    use octarium_api::{CommandResult, events::BackendEvent, identity::PreparationToken};

    use super::{drain_all, summary};
    let backend = CommandBackend::new(16);
    let (probe, cx) = probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("buffered-close-replacement");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    let mut retained = summary(&id.0);
    retained.workspace_root = probe._session_root.path().to_path_buf();
    backend.publish_session(retained, false, None);
    backend.mutate_session(&id, |snapshot| {
        snapshot.runtime = crate::domain::RuntimeState::Running
    });
    drain_all(&probe, cx);
    probe
        .controller
        .borrow_mut()
        .request_close(&id, std::time::Instant::now(), cx)
        .unwrap();
    let prepare = backend.next();
    let close = probe.controller.borrow().backend_close_key(&id).unwrap();
    probe
        .controller
        .borrow_mut()
        .commit_close_intent(&close, std::time::Instant::now(), cx)
        .unwrap();
    prepare
        .completion
        .complete(Ok(CommandResult::SessionClosePrepared {
            token: PreparationToken {
                service: backend.service.clone(),
                sequence: 8,
                revision: 8,
            },
            session: backend.session(&id.0),
            lease: Some(backend.lease(&id.0, 41)),
        }))
        .unwrap();
    drain_all(&probe, cx);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::Released {
            lease: backend.lease(&id.0, 41),
        }))
        .unwrap();
    backend.publish_event(BackendEvent::QueueRecoveriesChanged);
    // The fixture subscription holds one event. Retain this genuine event
    // before publishing another, rather than provoking a snapshot resync.
    {
        let mut controller = probe.controller.borrow_mut();
        let client = controller.inner.typed_client.as_mut().unwrap();
        let observation = client.poll_observation().unwrap();
        assert!(
            matches!(&observation, crate::controller::typed_client::ClientObservation::Event(event)
            if matches!(event.value, BackendEvent::QueueRecoveriesChanged))
        );
        client.retain_observation(observation);
    }
    backend.mutate_session(&id, |snapshot| snapshot.generation = Some(42));
    let result = probe.controller.borrow_mut().drain_with_budget(
        Duration::ZERO,
        std::time::Instant::now,
        cx,
    );
    assert_eq!(result.deferred, 1);
    assert!(
        probe.controller.borrow().is_open(&id),
        "buffered replacement must be adopted before removal"
    );
    drain_all(&probe, cx);
    assert!(
        probe.controller.borrow().is_open(&id),
        "the old release cannot close the replacement"
    );
    assert!(backend.try_next().is_none());
}

#[gpui_kit::test]
fn durable_draft_import_commits_payload_with_proof_before_ack_and_survives_controller_rebuild(
    cx: &mut TestAppContext,
) {
    use octarium_api::{
        Command, CommandResult, QueueRecoveryKey,
        commands::{PromptMode, QueuePayload, QueueRecoverySnapshot},
    };
    use octarium_domain::session::PromptImage;

    use super::{drain_all, summary};
    let backend = CommandBackend::new(16);
    let store = ControlledDrafts::new(&backend);
    let (probe, cx) = probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    probe.controller.borrow_mut().inner = SessionController::from_backend_with_drafts(
        backend.clone(),
        backend.workspace.clone(),
        None,
        store.clone(),
    )
    .unwrap();
    let id = SessionId::new("durable-import-rebuild");
    open(&probe, cx, &id.0);
    store
        .next()
        .completion
        .complete(Ok(SessionDraft::default()))
        .unwrap();
    let opening = backend.next();
    let key = QueueRecoveryKey {
        operation: opening.completion.id().clone(),
        lease: backend.lease(&id.0, 41),
    };
    opening
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    let mut retained = summary(&id.0);
    retained.workspace_root = probe._session_root.path().to_path_buf();
    backend.publish_session(retained, false, None);
    drain_all(&probe, cx);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.set_draft(DraftMode::Prompt, "existing".into())
    });
    drain_all(&probe, cx);
    let earlier = store.next();
    let Operation::Commit(_, earlier_document) = earlier.payload else {
        panic!("earlier commit")
    };
    assert!(earlier_document.imported().is_empty());
    let image = PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("duplicate.png".into()),
    };
    let payloads = vec![
        QueuePayload {
            text: " exact caption \n".into(),
            images: vec![image.clone(), image.clone()],
            mode: PromptMode::Steer,
        },
        QueuePayload {
            text: String::new(),
            images: vec![image],
            mode: PromptMode::FollowUp,
        },
    ];
    backend.publish_recoveries(vec![QueueRecoverySnapshot {
        key: key.clone(),
        payloads: payloads.clone(),
    }]);
    drain_all(&probe, cx);
    let claim_request = backend.next();
    assert!(
        matches!(&claim_request.payload, Command::ClaimQueueRecovery { key: actual } if actual == &key)
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "existing"
    );
    let claim = claim_request.completion.id().clone();
    claim_request
        .completion
        .complete(Ok(CommandResult::QueueRecoveryClaimed {
            request: claim.clone(),
            key: key.clone(),
            claim: claim.clone(),
            payloads: payloads.clone(),
        }))
        .unwrap();
    drain_all(&probe, cx);
    let imported = resource.read_with(cx, |resource, _| resource.drafts().clone());
    assert_eq!(imported.prompt, "existing\n\n exact caption \n\n\n");
    assert_eq!(
        imported.prompt_images.len(),
        3,
        "identical image occurrences must not be deduplicated"
    );
    assert!(
        backend.try_next().is_none(),
        "import is not durable while the earlier commit is pending"
    );
    resource.update(cx, |resource, _| {
        resource.set_draft(DraftMode::Prompt, "newer edit".into())
    });
    earlier
        .completion
        .complete(Ok(SessionDraft::new(
            1,
            earlier_document.drafts().clone(),
            Vec::new(),
        )))
        .unwrap();
    drain_all(&probe, cx);
    let import_write = store.next();
    let Operation::Commit(_, import_document) = import_write.payload else {
        panic!("import commit")
    };
    assert_eq!(import_document.revision(), 1);
    assert_eq!(
        import_document.drafts(),
        &imported,
        "payload and proof must use the frozen import transaction"
    );
    assert_eq!(import_document.imported(), std::slice::from_ref(&key));
    assert!(
        backend.try_next().is_none(),
        "no ACK before the import write receipt"
    );
    import_write
        .completion
        .complete(Ok(SessionDraft::new(
            2,
            imported.clone(),
            vec![key.clone()],
        )))
        .unwrap();
    drain_all(&probe, cx);
    let ack = backend.next();
    assert!(
        matches!(&ack.payload, Command::AcknowledgeQueueRecovery { key: actual, claim: actual_claim } if actual == &key && actual_claim == &claim)
    );
    let latest_write = store.next();
    let Operation::Commit(_, latest_document) = latest_write.payload else {
        panic!("newer edit commit")
    };
    assert_eq!(latest_document.drafts().prompt, "newer edit");
    assert_eq!(latest_document.drafts().prompt_images.len(), 3);
    assert_eq!(latest_document.imported(), std::slice::from_ref(&key));
    let durable = SessionDraft::new(
        3,
        latest_document.drafts().clone(),
        latest_document.imported().to_vec(),
    );
    latest_write
        .completion
        .complete(Ok(durable.clone()))
        .unwrap();
    drain_all(&probe, cx);
    // Lose the ACK and the entire presentation owner, not just its observation
    // subscription. A new resource must hydrate the persisted import proof.
    probe.controller.borrow_mut().inner = SessionController::from_backend_with_drafts(
        backend.clone(),
        backend.workspace.clone(),
        None,
        store.clone(),
    )
    .unwrap();
    assert!(backend.recovery_owners.lock().unwrap()[0].is_revoked());
    open(&probe, cx, &id.0);
    store
        .next()
        .completion
        .complete(Ok(durable.clone()))
        .unwrap();
    let reopened = backend.next();
    assert!(matches!(reopened.payload, Command::OpenSessionAt { .. }));
    reopened
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    drain_all(&probe, cx);
    let replacement = resource_entity(&probe, &id);
    assert_ne!(resource.entity_id(), replacement.entity_id());
    assert_eq!(
        replacement.read_with(cx, |resource, _| resource.drafts().clone()),
        *durable.drafts()
    );
    let fresh_claim = backend.next();
    assert!(
        matches!(&fresh_claim.payload, Command::ClaimQueueRecovery { key: actual } if actual == &key)
    );
    let fresh_token = fresh_claim.completion.id().clone();
    assert_ne!(fresh_token, claim);
    fresh_claim
        .completion
        .complete(Ok(CommandResult::QueueRecoveryClaimed {
            request: fresh_token.clone(),
            key: key.clone(),
            claim: fresh_token.clone(),
            payloads,
        }))
        .unwrap();
    drain_all(&probe, cx);
    let fresh_ack = backend.next();
    assert!(
        matches!(&fresh_ack.payload, Command::AcknowledgeQueueRecovery { key: actual, claim: actual_claim } if actual == &key && actual_claim == &fresh_token)
    );
    assert_eq!(
        replacement.read_with(cx, |resource, _| resource.drafts().clone()),
        *durable.drafts(),
        "reclaim after a lost ACK must not import twice"
    );
    fresh_ack
        .completion
        .complete(Ok(CommandResult::QueueRecoveryAcknowledged {
            request: fresh_ack.completion.id().clone(),
            key,
            claim: fresh_token,
        }))
        .unwrap();
    drain_all(&probe, cx);
    assert!(backend.try_next().is_none());
}

#[gpui_kit::test]
fn durable_draft_real_store_reopens_payload_and_proof_after_losing_ack(cx: &mut TestAppContext) {
    use octarium_api::{
        Command, CommandResult, QueueRecoveryKey,
        commands::{PromptMode, QueuePayload, QueueRecoverySnapshot},
    };
    use octarium_domain::session::PromptImage;
    use octarium_store::persistence::{DraftScope, SessionDraftStore};

    use super::{drain_all, summary};
    let backend = CommandBackend::new(16);
    let directory = tempfile::tempdir().unwrap();
    let disk = SessionDraftStore::new(
        directory.path(),
        DraftScope::new(
            backend.workspace.backend.clone(),
            backend.workspace.workspace.clone(),
        ),
    );
    let (probe, cx) = probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    probe.controller.borrow_mut().inner = SessionController::from_backend_with_drafts(
        backend.clone(),
        backend.workspace.clone(),
        None,
        disk.clone().start().unwrap(),
    )
    .unwrap();
    // Only the test driver waits. Production admission and polling never wait
    // for disk IO; this also exercises the worker after its observer disappears.
    macro_rules! next_command {
        () => {{
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                drain_all(&probe, cx);
                if let Some(command) = backend.try_next() {
                    break command;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "disk/controller command did not converge"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
        }};
    }
    let id = SessionId::new("real-store-lost-ack");
    open(&probe, cx, &id.0);
    let opening = next_command!();
    let key = QueueRecoveryKey {
        operation: opening.completion.id().clone(),
        lease: backend.lease(&id.0, 41),
    };
    opening
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    let mut opened = summary(&id.0);
    opened.workspace_root = probe._session_root.path().to_path_buf();
    backend.publish_session(opened, false, None);
    drain_all(&probe, cx);
    let image = PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("same.png".into()),
    };
    let payloads = vec![
        QueuePayload {
            text: " exact disk caption \n".into(),
            images: vec![image.clone(), image.clone()],
            mode: PromptMode::Steer,
        },
        QueuePayload {
            text: String::new(),
            images: vec![image],
            mode: PromptMode::FollowUp,
        },
    ];
    backend.publish_recoveries(vec![QueueRecoverySnapshot {
        key: key.clone(),
        payloads: payloads.clone(),
    }]);
    let claim = next_command!();
    assert!(
        matches!(&claim.payload, Command::ClaimQueueRecovery { key: actual } if actual == &key)
    );
    let token = claim.completion.id().clone();
    claim
        .completion
        .complete(Ok(CommandResult::QueueRecoveryClaimed {
            request: token.clone(),
            key: key.clone(),
            claim: token,
            payloads: payloads.clone(),
        }))
        .unwrap();
    let lost_ack = next_command!();
    assert!(
        matches!(&lost_ack.payload, Command::AcknowledgeQueueRecovery { key: actual, .. } if actual == &key)
    );
    let committed = disk.load(&key.lease.session).unwrap();
    assert_eq!(
        committed.imported(),
        std::slice::from_ref(&key),
        "ACK requires a real durable proof"
    );
    assert_eq!(committed.drafts().prompt, " exact disk caption \n\n\n");
    assert_eq!(committed.drafts().prompt_images.len(), 3);
    let old_resource = resource_entity(&probe, &id);
    probe.controller.borrow_mut().inner = SessionController::from_backend_with_drafts(
        backend.clone(),
        backend.workspace.clone(),
        None,
        disk.clone().start().unwrap(),
    )
    .unwrap();
    drop(lost_ack);
    assert!(backend.recovery_owners.lock().unwrap()[0].is_revoked());
    open(&probe, cx, &id.0);
    let reopened = next_command!();
    assert!(matches!(&reopened.payload, Command::OpenSessionAt { .. }));
    reopened
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    let fresh_claim = next_command!();
    assert!(
        matches!(&fresh_claim.payload, Command::ClaimQueueRecovery { key: actual } if actual == &key)
    );
    let fresh_token = fresh_claim.completion.id().clone();
    fresh_claim
        .completion
        .complete(Ok(CommandResult::QueueRecoveryClaimed {
            request: fresh_token.clone(),
            key: key.clone(),
            claim: fresh_token.clone(),
            payloads,
        }))
        .unwrap();
    let ack = next_command!();
    assert!(
        matches!(&ack.payload, Command::AcknowledgeQueueRecovery { key: actual, claim } if actual == &key && claim == &fresh_token)
    );
    let replacement = resource_entity(&probe, &id);
    assert_ne!(old_resource.entity_id(), replacement.entity_id());
    assert_eq!(
        replacement.read_with(cx, |resource, _| resource.drafts().clone()),
        *committed.drafts()
    );
    assert_eq!(
        disk.load(&key.lease.session).unwrap(),
        committed,
        "reclaim must not duplicate payload or rewrite the document"
    );
    ack.completion
        .complete(Ok(CommandResult::QueueRecoveryAcknowledged {
            request: ack.completion.id().clone(),
            key,
            claim: fresh_token,
        }))
        .unwrap();
    drain_all(&probe, cx);
    assert!(backend.try_next().is_none());
}

#[gpui_kit::test]
fn durable_draft_commit_reconciles_retained_receipts_without_rewriting_or_blocking_close(
    cx: &mut TestAppContext,
) {
    use octarium_api::{CommandResult, QueueRecoveryKey};

    use super::{drain_all, summary};
    let backend = CommandBackend::new(16);
    let store = ControlledDrafts::new(&backend);
    let (probe, cx) = probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    probe.controller.borrow_mut().inner = SessionController::from_backend_with_drafts(
        backend.clone(),
        backend.workspace.clone(),
        None,
        store.clone(),
    )
    .unwrap();
    let id = SessionId::new("retained-import-proof");
    open(&probe, cx, &id.0);
    store
        .next()
        .completion
        .complete(Ok(SessionDraft::default()))
        .unwrap();
    let opening = backend.next();
    let retained = QueueRecoveryKey {
        operation: opening.completion.id().clone(),
        lease: backend.lease(&id.0, 41),
    };
    let mut local = retained.clone();
    local.operation.sequence += 1;
    opening
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    let mut opened = summary(&id.0);
    opened.workspace_root = probe._session_root.path().to_path_buf();
    backend.publish_session(opened, false, None);
    drain_all(&probe, cx);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.set_draft(DraftMode::Prompt, "retained payload".into());
        resource.record_adopted_queue_recovery(local.clone());
    });
    drain_all(&probe, cx);
    let write = store.next();
    let Operation::Commit(_, document) = write.payload else {
        panic!("draft commit")
    };
    assert_eq!(document.imported(), std::slice::from_ref(&local));
    let receipts = vec![retained, local];
    write
        .completion
        .complete(Ok(SessionDraft::new(
            2,
            document.drafts().clone(),
            receipts.clone(),
        )))
        .unwrap();
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.draft_imports().to_vec()),
        receipts
    );
    assert!(
        store.receiver.lock().unwrap().try_recv().is_err(),
        "retained proofs must converge without an unchanged write loop"
    );
    assert!(
        probe.controller.borrow().inner.drafts_settled(&id, cx),
        "receipt reconciliation must not block close"
    );
    assert!(
        probe
            .controller
            .borrow_mut()
            .request_close(&id, std::time::Instant::now(), cx)
            .is_some()
    );
}

#[gpui_kit::test]
fn durable_draft_pending_io_has_a_completion_wake_and_retry_deadline(cx: &mut TestAppContext) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let backend = CommandBackend::new(16);
    let store = ControlledDrafts::new(&backend);
    let calls = Arc::new(AtomicUsize::new(0));
    let wake_calls = calls.clone();
    let wake: octarium_api::Wake = Arc::new(move || {
        wake_calls.fetch_add(1, Ordering::SeqCst);
    });
    let (probe, cx) = probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    probe.controller.borrow_mut().inner = SessionController::from_backend_with_drafts(
        backend.clone(),
        backend.workspace.clone(),
        Some(wake),
        store.clone(),
    )
    .unwrap();
    open(&probe, cx, "pending-draft-io");
    let pending = store.next();
    let result = probe.controller.borrow_mut().adopt(cx);
    assert!(
        result.next_retry.is_some(),
        "pending disk IO must not disappear from scheduling"
    );
    let before = calls.load(Ordering::SeqCst);
    pending
        .completion
        .complete(Ok(SessionDraft::default()))
        .unwrap();
    assert!(
        calls.load(Ordering::SeqCst) > before,
        "the original receipt must wake the host"
    );
}
