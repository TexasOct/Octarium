use std::{
    num::NonZeroUsize,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
};

use octarium_api::{
    Backend, BackendError, BackendHandle, BackendId, BackendSnapshot, Cancellation, Capabilities,
    Command, CommandResult, ErrorCode, LocalLifetimePolicy, Query, QueryResult, RequestHandle,
    RequestId, ServiceId, SessionKey, SnapshotSubscription, Wake, WorkspaceKey,
    events::{BackendEvent, Event, EventHub},
    identity::{EventCursor, ResourceKey},
    requests::{AdmittedRequest, RequestQueue, RequestReceiver},
    snapshots::{RegistrySnapshot, SessionRecord},
};

use super::{
    super::typed_client::{ClientObservation, TypedSessionClient},
    Duration, EVENT_QUOTA, Instant, SessionId, TestAppContext, diagnostic_event, drain_all, open,
    pi_event, push_event, resource_entity, run_jobs, summary,
};
use crate::domain::workspace::{ProjectId, WorkspaceDefinition, WorkspaceId};

#[gpui_kit::test]
fn backend_snapshot_preceding_tab_creation_is_available_before_open_completes(
    cx: &mut TestAppContext,
) {
    use super::super::typed_client::tests::CommandBackend;
    let backend = CommandBackend::new(16);
    let id = SessionId::new("snapshot-before-tab");
    let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let mut retained_summary = summary(&id.0);
    retained_summary.workspace_root = probe._session_root.path().to_path_buf();
    backend.publish_session(retained_summary, false, None);
    backend.mutate_session(&id, |snapshot| {
        snapshot.settings.agent = Some("opaque-agent".into());
        snapshot.settings.agents = vec![octarium_api::snapshots::AgentOption::new(
            "opaque-agent",
            "Backend agent",
            true,
            None,
        )];
    });
    probe.controller.borrow_mut().adopt(cx);
    open(&probe, cx, &id.0);
    let resource = resource_entity(&probe, &id);
    resource.read_with(cx, |resource, _| {
        let settings = resource
            .settings()
            .expect("bootstrap settings survive tab creation");
        assert_eq!(settings.agent.as_deref(), Some("opaque-agent"));
        assert_eq!(settings.agents[0].name, "Backend agent");
    });
    assert!(matches!(
        backend.next().payload,
        Command::OpenSessionAt { .. }
    ));
}

#[gpui_kit::test]
fn released_or_closed_bootstrap_is_not_replayed_into_a_later_tab(cx: &mut TestAppContext) {
    use super::super::typed_client::tests::CommandBackend;
    for closed in [false, true] {
        let backend = CommandBackend::new(16);
        let id = SessionId::new("retired-bootstrap");
        let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
        let mut retained_summary = summary(&id.0);
        retained_summary.workspace_root = probe._session_root.path().to_path_buf();
        backend.publish_session(retained_summary, false, None);
        probe.controller.borrow_mut().adopt(cx);
        if closed {
            backend.close_observations();
        } else {
            backend.publish_event(BackendEvent::SessionReleased(backend.lease(&id.0, 41)));
        }
        probe.controller.borrow_mut().adopt(cx);
        open(&probe, cx, &id.0);
        let resource = resource_entity(&probe, &id);
        resource.read_with(cx, |resource, _| {
            assert!(
                resource.settings().is_none(),
                "retired bootstrap must not be replayed (closed={closed})"
            )
        });
    }
}

#[gpui_kit::test]
fn d_late_recovery_survives_ack_retry_and_resnapshot_without_duplicate_payloads(
    cx: &mut TestAppContext,
) {
    late_recovery_ack_retry(cx, false, 2, RecoveryRebind::None);
}

#[gpui_kit::test]
fn d_late_empty_caption_occurrences_survive_ack_retry_and_resnapshot(cx: &mut TestAppContext) {
    for count in [1, 2] {
        late_recovery_ack_retry(cx, true, count, RecoveryRebind::None);
    }
}

#[gpui_kit::test]
fn d_late_recovery_receipt_survives_controller_rebuild_with_the_same_draft_resource(
    cx: &mut TestAppContext,
) {
    late_recovery_ack_retry(cx, false, 2, RecoveryRebind::Controller);
}

#[gpui_kit::test]
fn d_late_recovery_withdraws_on_workspace_release_and_reclaims_without_duplicate_import(
    cx: &mut TestAppContext,
) {
    late_recovery_ack_retry(cx, false, 2, RecoveryRebind::WorkspaceRelease);
}

#[gpui_kit::test]
fn d_late_recovery_withdraws_on_observation_close_without_reacquiring(cx: &mut TestAppContext) {
    late_recovery_ack_retry(cx, false, 2, RecoveryRebind::Closed);
}

#[derive(Clone, Copy)]
enum RecoveryRebind {
    None,
    Controller,
    WorkspaceRelease,
    Closed,
}

fn late_recovery_ack_retry(
    cx: &mut TestAppContext,
    empty: bool,
    count: usize,
    rebind: RecoveryRebind,
) {
    use octarium_api::commands::{
        PromptMode, QueuePayload, QueueRecoveryKey, QueueRecoverySnapshot,
    };

    use super::super::typed_client::tests::CommandBackend;
    use crate::domain::session::{DraftMode, PromptImage};
    for running in [false, true] {
        let backend = CommandBackend::new(16);
        let (p, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
        let id = SessionId::new("late-recovery");
        open(&p, cx, &id.0);
        backend
            .next()
            .completion
            .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
            .unwrap();
        backend.publish_session(opened_summary(&p, &id, cx), false, None);
        let lease = backend.lease(&id.0, 41);
        let original = backend
            .command(Command::ClearQueue {
                lease: lease.clone(),
            })
            .unwrap();
        backend
            .next()
            .completion
            .complete(Err(BackendError::new(
                ErrorCode::DeadlineExceeded,
                "original clear deadline",
            )))
            .unwrap();
        let key = QueueRecoveryKey {
            operation: original.id().clone(),
            lease,
        };
        let image = PromptImage {
            mime_type: "image/png".into(),
            data: "YWJj".into(),
            display_name: None,
        };
        let payload = QueuePayload {
            text: if empty { "" } else { " exact \n" }.into(),
            images: vec![image.clone()],
            mode: PromptMode::Steer,
        };
        let payloads: Vec<_> = (0..count)
            .map(|index| {
                let mut payload = payload.clone();
                payload.images[0].data = if index == 0 { "ZGVm" } else { "Z2hp" }.into();
                payload
            })
            .collect();
        let mut expected_images = vec![image.clone()];
        expected_images.extend(payloads.iter().flat_map(|payload| payload.images.clone()));
        let slot = if running {
            DraftMode::Steer
        } else {
            DraftMode::Prompt
        };
        backend.mutate_session(&id, |s| {
            if running {
                s.runtime = crate::domain::RuntimeState::Running;
            }
        });
        drain_all(&p, cx);
        let resource = resource_entity(&p, &id);
        resource.update(cx, |r, _| {
            r.set_draft(slot, "existing".into());
            r.set_draft_images(slot, vec![image.clone()]);
        });
        backend.publish_recoveries(vec![QueueRecoverySnapshot {
            key: key.clone(),
            payloads: payloads.clone(),
        }]);
        drain_all(&p, cx);
        let claim_request = backend.next();
        assert!(
            matches!(&claim_request.payload, Command::ClaimQueueRecovery { key: actual } if actual == &key)
        );
        resource.read_with(cx, |r, _| {
            assert_eq!(
                r.drafts().draft(slot),
                "existing",
                "snapshot is discovery, not payload authority"
            );
            assert_eq!(r.drafts().draft_images(slot), std::slice::from_ref(&image));
        });
        let claim = claim_request.completion.id().clone();
        claim_request
            .completion
            .complete(Ok(CommandResult::QueueRecoveryClaimed {
                request: claim_request.completion.id().clone(),
                key: key.clone(),
                claim: claim.clone(),
                payloads: payloads.clone(),
            }))
            .unwrap();
        drain_all(&p, cx);
        let first_ack = backend.next();
        assert!(
            matches!(&first_ack.payload, Command::AcknowledgeQueueRecovery { key: actual, claim: actual_claim } if actual == &key && actual_claim == &claim)
        );
        let expected = match (empty, count) {
            (true, 1) => "existing\n\n",
            (true, 2) => "existing\n\n\n\n",
            (false, 2) => "existing\n\n exact \n\n\n exact \n",
            _ => panic!("unconfigured recovery scenario"),
        };
        resource.read_with(cx, |r, _| {
            assert_eq!(r.drafts().draft(slot), expected);
            assert_eq!(r.drafts().draft_images(slot), expected_images.as_slice());
        });
        first_ack
            .completion
            .complete(Err(BackendError::new(
                ErrorCode::Busy,
                "physical custody held",
            )))
            .unwrap();
        drain_all(&p, cx);
        let retry = backend.next();
        assert!(
            matches!(&retry.payload, Command::AcknowledgeQueueRecovery { key: actual, claim: actual_claim } if actual == &key && actual_claim == &claim)
        );
        let (retry, claim) = if !matches!(rebind, RecoveryRebind::None) {
            if matches!(rebind, RecoveryRebind::Controller) {
                let mut replacement = super::SessionController::from_backend(
                    backend.clone(),
                    backend.workspace.clone(),
                    None,
                )
                .unwrap();
                let mut controller = p.controller.borrow_mut();
                replacement.sessions = std::mem::take(&mut controller.inner.sessions);
                replacement.focused = controller.inner.focused.take();
                controller.inner = replacement;
            } else {
                if matches!(rebind, RecoveryRebind::Closed) {
                    backend.close_observations();
                } else {
                    backend
                        .publish_event(BackendEvent::WorkspaceReleased(backend.workspace.clone()));
                }
                drain_all(&p, cx);
                assert!(
                    backend.try_next().is_none(),
                    "withdrawn observation cannot reacquire custody"
                );
                let idle = p.controller.borrow_mut().adopt(cx);
                assert!(!idle.needs_frame);
                assert!(idle.next_retry.is_none());
                if matches!(rebind, RecoveryRebind::Closed) {
                    resource.read_with(cx, |r, _| {
                        assert_eq!(r.drafts().draft(slot), expected);
                        assert_eq!(r.drafts().draft_images(slot), expected_images.as_slice());
                    });
                    continue;
                }
                p.controller
                    .borrow_mut()
                    .typed_client
                    .as_mut()
                    .unwrap()
                    .refresh_observations();
            }
            drain_all(&p, cx);
            let reclaimed = backend.next();
            assert!(
                matches!(&reclaimed.payload, Command::ClaimQueueRecovery { key: actual } if actual == &key)
            );
            let fresh = reclaimed.completion.id().clone();
            assert_ne!(fresh, claim);
            // A late reply to the retired controller cannot acknowledge B's token.
            retry
                .completion
                .complete(Ok(CommandResult::QueueRecoveryAcknowledged {
                    request: retry.completion.id().clone(),
                    key: key.clone(),
                    claim,
                }))
                .unwrap();
            reclaimed
                .completion
                .complete(Ok(CommandResult::QueueRecoveryClaimed {
                    request: reclaimed.completion.id().clone(),
                    key: key.clone(),
                    claim: fresh.clone(),
                    payloads: payloads.clone(),
                }))
                .unwrap();
            drain_all(&p, cx);
            let ack = backend.next();
            assert!(
                matches!(&ack.payload, Command::AcknowledgeQueueRecovery { key: actual, claim } if actual == &key && claim == &fresh)
            );
            (ack, fresh)
        } else {
            (retry, claim)
        };
        // Lost publication is repaired from the same retained snapshot.
        p.controller
            .borrow_mut()
            .typed_client
            .as_mut()
            .unwrap()
            .refresh_observations();
        drain_all(&p, cx);
        assert!(backend.try_next().is_none(), "one ack in flight per owner");
        resource.read_with(cx, |r, _| {
            assert_eq!(r.drafts().draft(slot), expected);
            assert_eq!(r.drafts().draft_images(slot), expected_images.as_slice());
        });
        retry
            .completion
            .complete(Ok(CommandResult::QueueRecoveryAcknowledged {
                request: retry.completion.id().clone(),
                key: key.clone(),
                claim: claim.clone(),
            }))
            .unwrap();
        backend.publish_recoveries(vec![]);
        drain_all(&p, cx);
        drain_all(&p, cx);
        assert!(backend.try_next().is_none());
        resource.read_with(cx, |r, _| {
            assert_eq!(r.drafts().draft(slot), expected);
            assert_eq!(r.drafts().draft_images(slot), expected_images.as_slice());
        });
    }
}

#[gpui_kit::test]
fn d_late_recovery_retries_are_deadline_gated_and_keep_the_original_claim_token(
    cx: &mut TestAppContext,
) {
    use octarium_api::commands::{
        PromptMode, QueuePayload, QueueRecoveryKey, QueueRecoverySnapshot,
    };

    use super::super::typed_client::tests::CommandBackend;
    let backend = CommandBackend::new(16);
    let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("late-recovery-retry");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(opened_summary(&probe, &id, cx), false, None);
    drain_all(&probe, cx);
    let lease = backend.lease(&id.0, 41);
    let key = QueueRecoveryKey {
        operation: RequestId {
            service: lease.service.clone(),
            sequence: u64::MAX,
        },
        lease,
    };
    let payload = QueuePayload {
        text: "exact recovery".into(),
        images: Vec::new(),
        mode: PromptMode::Prompt,
    };
    backend.publish_recoveries(vec![QueueRecoverySnapshot {
        key: key.clone(),
        payloads: vec![payload.clone()],
    }]);
    let mut now = Instant::now();
    let drain = |now, cx: &mut gpui_kit::VisualTestContext| {
        probe
            .controller
            .borrow_mut()
            .inner
            .drain_with_budget(Duration::from_secs(10), || now, cx)
    };
    drain(now, cx);
    let mut attempt = backend.next();
    let stable_claim = attempt.completion.id().clone();
    for index in 0..8 {
        let code = if index % 2 == 0 {
            ErrorCode::Busy
        } else {
            ErrorCode::UnknownOutcome
        };
        attempt
            .completion
            .complete(Err(BackendError::new(
                code,
                "claim contention or lost response",
            )))
            .unwrap();
        let result = drain(now, cx);
        let due = result
            .next_retry
            .expect("claim retries do not depend on a new publication");
        assert_eq!(
            due.duration_since(now),
            Duration::from_millis(100_u64 << index.min(5))
        );
        assert!(backend.try_next().is_none());
        let waiting = drain(due - Duration::from_millis(1), cx);
        assert!(!waiting.needs_frame);
        assert_eq!(waiting.next_retry, Some(due));
        assert!(backend.try_next().is_none());
        now = due;
        drain(now, cx);
        attempt = backend.next();
        assert!(
            matches!(&attempt.payload, Command::ClaimQueueRecovery { key: actual } if actual == &key)
        );
        assert!(
            drain(now, cx).next_retry.is_none(),
            "pending handle owns the retry"
        );
        assert!(
            backend.try_next().is_none(),
            "one claim in flight per transfer"
        );
    }
    attempt
        .completion
        .complete(Ok(CommandResult::QueueRecoveryClaimed {
            request: attempt.completion.id().clone(),
            key: key.clone(),
            claim: stable_claim.clone(),
            payloads: vec![payload],
        }))
        .unwrap();
    drain(now, cx);
    let mut ack = backend.next();
    for index in 0..8 {
        assert!(
            matches!(&ack.payload, Command::AcknowledgeQueueRecovery { key: actual, claim } if actual == &key && claim == &stable_claim)
        );
        ack.completion
            .complete(Err(BackendError::new(
                ErrorCode::Busy,
                "ACK response unavailable",
            )))
            .unwrap();
        let result = drain(now, cx);
        if index > 0 {
            let due = result
                .next_retry
                .expect("ACK retries have a deadline after the first failure");
            assert_eq!(
                due.duration_since(now),
                Duration::from_millis(100_u64 << index.min(5))
            );
            assert!(!drain(due - Duration::from_millis(1), cx).needs_frame);
            assert!(backend.try_next().is_none());
            now = due;
            drain(now, cx);
        }
        ack = backend.next();
        assert!(backend.try_next().is_none());
    }
    ack.completion
        .complete(Ok(CommandResult::QueueRecoveryAcknowledged {
            request: ack.completion.id().clone(),
            key,
            claim: stable_claim,
        }))
        .unwrap();
    backend.publish_recoveries(Vec::new());
    drain(now, cx);
    assert!(drain(now, cx).next_retry.is_none());
    assert!(backend.try_next().is_none());
}

fn opened_summary(
    probe: &super::Probe,
    id: &SessionId,
    cx: &gpui_kit::VisualTestContext,
) -> crate::domain::SessionSummary {
    resource_entity(probe, id).read_with(cx, |resource, _| resource.summary().clone())
}

/// Controlled typed consumer evidence; authoritative refusal preconditions are
/// exercised by Backend owner tests, rather than invented in this service.
#[gpui_kit::test]
fn prompt_terminal_receipts_restore_exact_payloads_without_losing_later_edits(
    cx: &mut TestAppContext,
) {
    use super::super::{CommandFeedback, typed_client::tests::CommandBackend};
    use crate::domain::session::DraftMode;
    for code in [
        ErrorCode::SynchronizationFailed,
        ErrorCode::UnknownOutcome,
        ErrorCode::Rejected,
        ErrorCode::StaleGeneration,
        ErrorCode::DeadlineExceeded,
        ErrorCode::Stopping,
        ErrorCode::NotOpen,
    ] {
        let backend = CommandBackend::new(16);
        let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
        let id = SessionId::new("terminal-prompt-consumer");
        open(&probe, cx, &id.0);
        backend
            .next()
            .completion
            .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
            .unwrap();
        backend.publish_session(opened_summary(&probe, &id, cx), false, None);
        drain_all(&probe, cx);
        let resource = resource_entity(&probe, &id);
        let image = crate::domain::session::PromptImage {
            mime_type: "image/png".into(),
            data: "YWJj".into(),
            display_name: Some("photo.png".into()),
        };
        assert_eq!(
            probe.controller.borrow_mut().submit_prompt_with_images(
                &id,
                "exact draft\n",
                vec![image.clone()],
                cx
            ),
            Err(CommandFeedback::Deferred)
        );
        let original = backend.next();
        let observer = probe
            .controller
            .borrow()
            .typed_client
            .as_ref()
            .unwrap()
            .original_prompt_handle(&id);
        resource.update(cx, |r, _| {
            r.set_draft(DraftMode::Prompt, "later edit".into());
            r.set_draft_images(DraftMode::Prompt, Vec::new());
            r.set_draft(DraftMode::FollowUp, "other slot".into());
        });
        let error = BackendError::new(code, "owned prompt refused");
        original.completion.complete(Err(error.clone())).unwrap();
        drain_all(&probe, cx);
        assert!(
            matches!(observer.try_poll().unwrap(), octarium_api::RequestPoll::Ready(Err(actual)) if actual.code == error.code && actual.detail == error.detail)
        );
        resource.read_with(cx, |r, _| {
            assert_eq!(r.drafts().prompt, "later edit\n\nexact draft\n");
            assert_eq!(
                r.draft_images(DraftMode::Prompt),
                std::slice::from_ref(&image)
            );
            assert_eq!(r.drafts().follow_up, "other slot");
        });
        assert!(probe.controller.borrow().feedback(&id).is_some());
        let panel = probe.controller.borrow().panel(&id).unwrap().clone();
        assert!(panel.read_with(cx, |panel, _| {
            panel.command_notice_text().is_some_and(|text| {
                text.contains("owned prompt refused")
                    || text.contains("NotOpen")
                    || text.contains("Stopping")
            })
        }));
    }
}

#[gpui_kit::test]
fn replacement_queue_full_keeps_original_observer_and_later_draft(cx: &mut TestAppContext) {
    use super::super::{CommandFeedback, typed_client::tests::CommandBackend};
    use crate::domain::session::DraftMode;
    let backend = CommandBackend::new(1);
    let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("replacement-queue-full");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(opened_summary(&probe, &id, cx), false, None);
    drain_all(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "original", cx),
        Err(CommandFeedback::Deferred)
    );
    let observer = probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(&id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |r, _| {
        r.set_draft(DraftMode::Prompt, "later replacement".into())
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "later replacement", cx),
        Err(CommandFeedback::Backpressure)
    );
    assert_eq!(
        probe
            .controller
            .borrow()
            .typed_client
            .as_ref()
            .unwrap()
            .original_prompt_handle(&id)
            .id(),
        observer.id()
    );
    let original = backend.next();
    original
        .completion
        .complete(Ok(CommandResult::Delivered(
            octarium_api::commands::DeliveryReceipt {
                lease: backend.lease(&id.0, 41),
                request: original.completion.id().clone(),
                prompt_version: Some(1),
            },
        )))
        .unwrap();
    drain_all(&probe, cx);
    assert!(matches!(
        observer.try_poll().unwrap(),
        octarium_api::RequestPoll::Ready(Ok(CommandResult::Delivered(_)))
    ));
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "later replacement"
    );
}

#[gpui_kit::test]
fn replacement_closed_keeps_original_receipt_and_later_image_draft(cx: &mut TestAppContext) {
    use super::super::{CommandFeedback, typed_client::tests::CommandBackend};
    use crate::domain::session::{DraftMode, PromptImage};
    let backend = CommandBackend::new(4);
    let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("replacement-closed");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(opened_summary(&probe, &id, cx), false, None);
    drain_all(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "original", cx),
        Err(CommandFeedback::Deferred)
    );
    let observer = probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(&id);
    let original = backend.next();
    backend.close_command_admission();
    let image = PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("later.png".into()),
    };
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |r, _| {
        r.set_draft(DraftMode::Prompt, "later replacement".into());
        r.set_draft_images(DraftMode::Prompt, vec![image.clone()]);
    });
    assert_eq!(
        probe.controller.borrow_mut().submit_prompt_with_images(
            &id,
            "later replacement",
            vec![image.clone()],
            cx
        ),
        Err(CommandFeedback::Disconnected)
    );
    assert_eq!(
        probe
            .controller
            .borrow()
            .typed_client
            .as_ref()
            .unwrap()
            .original_prompt_handle(&id)
            .id(),
        observer.id()
    );
    original
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::SynchronizationFailed,
            "original retained refusal",
        )))
        .unwrap();
    drain_all(&probe, cx);
    assert!(
        matches!(observer.try_poll().unwrap(), octarium_api::RequestPoll::Ready(Err(error)) if error.code == ErrorCode::SynchronizationFailed)
    );
    resource.read_with(cx, |r, _| {
        assert_eq!(r.drafts().prompt, "later replacement\n\noriginal");
        assert_eq!(
            r.draft_images(DraftMode::Prompt),
            std::slice::from_ref(&image)
        );
    });
    let panel = probe.controller.borrow().panel(&id).unwrap().clone();
    assert!(panel.read_with(cx, |panel, _| {
        panel
            .command_notice_text()
            .is_some_and(|text| text.contains("original retained refusal"))
    }));
}

#[gpui_kit::test]
fn mixed_slot_overlap_permutations_keep_the_original_slot_until_actual_adoption(
    cx: &mut TestAppContext,
) {
    use super::{
        super::{CommandFeedback, typed_client::tests::CommandBackend},
        ComposerMode, ConversationPhase, RuntimeState,
    };
    use crate::domain::session::{DraftMode, PromptImage};
    for original_slot in 0..3 {
        for completion_first in [false, true] {
            let backend = CommandBackend::new(4);
            let (probe, cx) =
                super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
            let id = SessionId::new("mixed-permutation");
            open(&probe, cx, &id.0);
            backend
                .next()
                .completion
                .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
                .unwrap();
            backend.publish_session_generation(
                opened_summary(&probe, &id, cx),
                false,
                None,
                Some(7),
            );
            if original_slot != 0 {
                backend.mutate_session(&id, |s| {
                    s.runtime = RuntimeState::Running;
                    s.generation = Some(7);
                    s.conversation.phase = ConversationPhase::Streaming;
                });
            }
            drain_all(&probe, cx);
            let resource = resource_entity(&probe, &id);
            assert_eq!(
                resource.read_with(cx, |r, _| r.runtime_state().clone()),
                if original_slot == 0 {
                    RuntimeState::Idle
                } else {
                    RuntimeState::Running
                }
            );
            assert_eq!(
                resource.read_with(cx, |r, _| r
                    .typed_observation()
                    .unwrap()
                    .lease
                    .as_ref()
                    .unwrap()
                    .generation),
                7
            );
            let original_image = PromptImage {
                mime_type: "image/png".into(),
                data: "YWJj".into(),
                display_name: Some("original.png".into()),
            };
            resource.update(cx, |r, _| {
                r.set_composer_mode(if original_slot == 2 {
                    ComposerMode::Steer
                } else {
                    ComposerMode::FollowUp
                })
            });
            assert_eq!(
                probe.controller.borrow_mut().submit_prompt_with_images(
                    &id,
                    "original",
                    vec![original_image.clone()],
                    cx
                ),
                Err(CommandFeedback::Deferred)
            );
            let observer = probe
                .controller
                .borrow()
                .typed_client
                .as_ref()
                .unwrap()
                .original_prompt_handle(&id);
            let original = backend.next();
            assert_eq!(original.completion.id(), observer.id());
            assert!(matches!(
                observer.try_poll().unwrap(),
                octarium_api::RequestPoll::Pending
            ));
            assert!(
                matches!(&original.payload, Command::PromptWithImages { mode, text, images, .. }
                    if *mode == [octarium_api::commands::PromptMode::Prompt, octarium_api::commands::PromptMode::FollowUp, octarium_api::commands::PromptMode::Steer][original_slot]
                        && text == "original" && images.as_slice() == std::slice::from_ref(&original_image))
            );
            probe
                .controller
                .borrow_mut()
                .typed_client
                .as_mut()
                .unwrap()
                .hold_request_poll(observer.id().clone(), true);
            backend.mutate_session(&id, |s| {
                s.generation = Some(7);
                s.runtime = if original_slot == 0 {
                    RuntimeState::Running
                } else {
                    RuntimeState::Idle
                };
                s.conversation.phase = if original_slot == 0 {
                    ConversationPhase::Streaming
                } else {
                    ConversationPhase::Settled
                };
            });
            drain_all(&probe, cx);
            assert_eq!(
                resource.read_with(cx, |r, _| r.runtime_state().clone()),
                if original_slot == 0 {
                    RuntimeState::Running
                } else {
                    RuntimeState::Idle
                }
            );
            let mut later_image = original_image.clone();
            later_image.data = "ZGVm".into();
            resource.update(cx, |r, _| {
                r.set_composer_mode(ComposerMode::FollowUp);
                for slot in [DraftMode::Prompt, DraftMode::FollowUp, DraftMode::Steer] {
                    r.set_draft(slot, "dirty".into());
                    r.set_draft_images(slot, vec![later_image.clone()]);
                }
            });
            let refusal =
                BackendError::new(ErrorCode::SynchronizationFailed, "permutation original");
            if completion_first {
                original.completion.complete(Err(refusal.clone())).unwrap();
                assert!(
                    matches!(observer.try_poll().unwrap(), octarium_api::RequestPoll::Ready(Err(error)) if error.code == ErrorCode::SynchronizationFailed)
                );
                // Exercise normal adoption while this exact ready receipt is
                // held, so the overlap still sees its original UI owner.
                probe.controller.borrow_mut().adopt(cx);
            } else {
                assert!(matches!(
                    observer.try_poll().unwrap(),
                    octarium_api::RequestPoll::Pending
                ));
            }
            resource.read_with(cx, |r, _| {
                assert_eq!(
                    [
                        r.drafts().prompt.as_str(),
                        r.drafts().follow_up.as_str(),
                        r.drafts().steer.as_str()
                    ],
                    ["dirty"; 3]
                );
                for slot in [DraftMode::Prompt, DraftMode::FollowUp, DraftMode::Steer] {
                    assert_eq!(r.draft_images(slot), std::slice::from_ref(&later_image));
                }
            });
            assert_eq!(
                probe.controller.borrow_mut().submit_prompt_with_images(
                    &id,
                    "overlap",
                    vec![later_image.clone()],
                    cx
                ),
                Err(CommandFeedback::Busy)
            );
            assert!(
                backend.try_next().is_none(),
                "different slot was never admitted"
            );
            assert_eq!(
                probe
                    .controller
                    .borrow()
                    .typed_client
                    .as_ref()
                    .unwrap()
                    .original_prompt_handle(&id)
                    .id(),
                observer.id()
            );
            if !completion_first {
                original.completion.complete(Err(refusal)).unwrap();
            }
            probe
                .controller
                .borrow_mut()
                .typed_client
                .as_mut()
                .unwrap()
                .hold_request_poll(observer.id().clone(), false);
            for _ in 0..2 {
                drain_all(&probe, cx);
                resource.read_with(cx, |r, _| {
                    let texts = [&r.drafts().prompt, &r.drafts().follow_up, &r.drafts().steer];
                    for (index, slot) in [DraftMode::Prompt, DraftMode::FollowUp, DraftMode::Steer]
                        .into_iter()
                        .enumerate()
                    {
                        assert_eq!(
                            texts[index],
                            if index == original_slot {
                                "dirty\n\noriginal"
                            } else {
                                "dirty"
                            }
                        );
                        let expected = if index == original_slot {
                            vec![later_image.clone(), original_image.clone()]
                        } else {
                            vec![later_image.clone()]
                        };
                        assert_eq!(r.draft_images(slot), expected.as_slice());
                    }
                });
            }
            assert!(
                matches!(observer.try_poll().unwrap(), octarium_api::RequestPoll::Ready(Err(error)) if error.code == ErrorCode::SynchronizationFailed)
            );
            assert_eq!(
                resource.read_with(cx, |r, _| [
                    r.drafts().prompt.clone(),
                    r.drafts().follow_up.clone(),
                    r.drafts().steer.clone()
                ]
                .iter()
                .filter(|text| text.contains("original"))
                .count()),
                1
            );
        }
    }
}

#[gpui_kit::test]
fn identical_prompt_observer_tail_cannot_clear_later_same_caption_image_edit(
    cx: &mut TestAppContext,
) {
    use super::super::{CommandFeedback, typed_client::tests::CommandBackend};
    use crate::domain::session::{DraftMode, PromptImage};
    let backend = CommandBackend::new(4);
    let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("duplicate-presentation-tail");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(opened_summary(&probe, &id, cx), false, None);
    drain_all(&probe, cx);
    let image = PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("original.png".into()),
    };
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |r, _| {
        r.set_draft(DraftMode::Prompt, "same caption".into());
        r.set_draft_images(DraftMode::Prompt, vec![image.clone()]);
    });
    for _ in 0..2 {
        assert_eq!(
            probe.controller.borrow_mut().submit_prompt_with_images(
                &id,
                "same caption",
                vec![image.clone()],
                cx,
            ),
            Err(CommandFeedback::Deferred)
        );
    }
    let old = backend.next();
    let latest = backend.next();
    assert_ne!(old.completion.id(), latest.completion.id());
    let receipt = |request| {
        Ok(CommandResult::Delivered(
            octarium_api::commands::DeliveryReceipt {
                lease: backend.lease(&id.0, 41),
                request,
                prompt_version: Some(7),
            },
        ))
    };
    latest
        .completion
        .complete(receipt(latest.completion.id().clone()))
        .unwrap();
    drain_all(&probe, cx);
    assert_eq!(resource.read_with(cx, |r, _| r.drafts().prompt.clone()), "");
    let mut edit = image;
    edit.data = "ZGVm".into();
    resource.update(cx, |r, _| {
        r.set_draft(DraftMode::Prompt, "same caption".into());
        r.set_draft_images(DraftMode::Prompt, vec![edit.clone()]);
    });
    old.completion
        .complete(receipt(old.completion.id().clone()))
        .unwrap();
    drain_all(&probe, cx);
    resource.read_with(cx, |r, _| {
        assert_eq!(r.drafts().prompt, "same caption");
        assert_eq!(
            r.draft_images(DraftMode::Prompt),
            std::slice::from_ref(&edit)
        );
    });
}

#[gpui_kit::test]
fn pending_prompt_cannot_supersede_a_different_delivery_slot(cx: &mut TestAppContext) {
    use super::super::{CommandFeedback, typed_client::tests::CommandBackend};
    use crate::domain::session::DraftMode;
    let backend = CommandBackend::new(4);
    let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("mixed-prompt-slots");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(opened_summary(&probe, &id, cx), false, None);
    drain_all(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "original slot", cx),
        Err(CommandFeedback::Deferred)
    );
    let observer = probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(&id);
    let original = backend.next();
    backend.mutate_session(&id, |snapshot| {
        snapshot.runtime = super::RuntimeState::Running
    });
    drain_all(&probe, cx);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |r, _| {
        r.set_composer_mode(super::ComposerMode::FollowUp);
        r.set_draft(DraftMode::Prompt, String::new());
        r.set_draft(DraftMode::FollowUp, "other slot edit".into());
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "other slot edit", cx),
        Err(CommandFeedback::Busy)
    );
    // A projection-only exit is not an original command receipt. The real
    // authority's retained request remains pending until its own completion.
    backend.mutate_session(&id, |snapshot| snapshot.generation = None);
    drain_all(&probe, cx);
    assert!(matches!(
        observer.try_poll().unwrap(),
        octarium_api::RequestPoll::Pending
    ));
    assert_eq!(
        probe
            .controller
            .borrow()
            .typed_client
            .as_ref()
            .unwrap()
            .original_prompt_handle(&id)
            .id(),
        observer.id()
    );
    original
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::Busy,
            "Refresh or retry settings before submitting",
        )))
        .unwrap();
    drain_all(&probe, cx);
    assert!(
        matches!(observer.try_poll().unwrap(), octarium_api::RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
    );
    resource.read_with(cx, |r, _| {
        assert_eq!(r.drafts().prompt, "original slot");
        assert_eq!(r.drafts().follow_up, "other slot edit");
    });
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "original slot",
        "a subsequent frame cannot restore the same receipt twice"
    );
}

#[gpui_kit::test]
fn pending_follow_up_after_settlement_refuses_prompt_overlap_and_recovers_original_slot(
    cx: &mut TestAppContext,
) {
    use super::super::{CommandFeedback, typed_client::tests::CommandBackend};
    use crate::domain::session::{DraftMode, PromptImage};
    let backend = CommandBackend::new(4);
    let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("reverse-mixed-prompt-slots");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(opened_summary(&probe, &id, cx), false, None);
    backend.mutate_session(&id, |snapshot| {
        snapshot.runtime = super::RuntimeState::Running
    });
    drain_all(&probe, cx);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |r, _| {
        r.set_composer_mode(super::ComposerMode::FollowUp)
    });
    let image = PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("original.png".into()),
    };
    assert_eq!(
        probe.controller.borrow_mut().submit_prompt_with_images(
            &id,
            "original queued",
            vec![image.clone()],
            cx
        ),
        Err(CommandFeedback::Deferred)
    );
    let original = backend.next();
    let observer = probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(&id);
    resource.update(cx, |r, _| {
        r.set_draft(DraftMode::FollowUp, "later queued edit".into());
        r.set_draft_images(DraftMode::FollowUp, Vec::new());
        r.set_draft(DraftMode::Prompt, "new prompt edit".into());
    });
    backend.mutate_session(&id, |snapshot| snapshot.runtime = super::RuntimeState::Idle);
    drain_all(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "new prompt edit", cx),
        Err(CommandFeedback::Busy)
    );
    assert!(matches!(
        observer.try_poll().unwrap(),
        octarium_api::RequestPoll::Pending
    ));
    original
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::SynchronizationFailed,
            "owned follow-up refusal",
        )))
        .unwrap();
    drain_all(&probe, cx);
    resource.read_with(cx, |r, _| {
        assert_eq!(r.drafts().prompt, "new prompt edit");
        assert_eq!(r.drafts().follow_up, "later queued edit\n\noriginal queued");
        assert_eq!(
            r.draft_images(DraftMode::FollowUp),
            std::slice::from_ref(&image)
        );
    });
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
        "later queued edit\n\noriginal queued"
    );
}

#[gpui_kit::test]
fn d_fresh_stop_reports_retained_reconciliation_and_abort_errors_without_new_clear(
    cx: &mut TestAppContext,
) {
    use octarium_api::commands::QueueRecoveryKey;

    use super::super::typed_client::tests::CommandBackend;
    for failure in [0, 1, 2] {
        let backend = CommandBackend::new(16);
        let (p, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
        let id = SessionId::new("fresh-stop");
        open(&p, cx, &id.0);
        backend
            .next()
            .completion
            .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
            .unwrap();
        backend.publish_session(opened_summary(&p, &id, cx), false, None);
        drain_all(&p, cx);
        let lease = backend.lease(&id.0, 41);
        let original = backend
            .command(Command::ClearQueue {
                lease: lease.clone(),
            })
            .unwrap();
        backend
            .next()
            .completion
            .complete(Err(BackendError::new(
                ErrorCode::DeadlineExceeded,
                "clear unresolved",
            )))
            .unwrap();
        p.controller.borrow_mut().stop_queue_work(&id, cx).unwrap();
        let stop = backend.next();
        assert!(matches!(&stop.payload, Command::StopWork { lease: actual } if actual == &lease));
        stop.completion
            .complete(Ok(CommandResult::StopAfterQueueReconciliation {
                request: stop.completion.id().clone(),
                operation: stop.completion.id().clone(),
                lease: lease.clone(),
                observed: QueueRecoveryKey {
                    operation: original.id().clone(),
                    lease,
                },
                abort: if failure == 1 {
                    Some(Err(BackendError::new(
                        ErrorCode::Rejected,
                        "abort rejected",
                    )))
                } else {
                    None
                },
                error: (failure == 2)
                    .then(|| BackendError::new(ErrorCode::DeadlineExceeded, "fresh Stop deadline")),
            }))
            .unwrap();
        drain_all(&p, cx);
        assert_eq!(
            p.controller.borrow().sessions[&id].feedback.is_some(),
            failure != 0
        );
        drain_all(&p, cx);
        assert!(
            backend.try_next().is_none(),
            "no repeated Stop or clear from an outcome"
        );
    }
}

/// Controlled typed completion; expiry itself is exercised by the Backend
/// owner control, not simulated by this UI consumer test.
#[gpui_kit::test]
fn d_unknown_tail_recovery_is_adopted_once_without_replaying_accepted_prefix(
    cx: &mut TestAppContext,
) {
    use octarium_api::{
        commands::{
            PromptMode, QueueItemAction, QueueItemDisposition, QueueItemReceipt, QueuePayload,
        },
        identity::QueueItemId,
    };

    use super::super::{QueueAction, QueueTarget, typed_client::tests::CommandBackend};
    use crate::domain::session::{DraftMode, PromptImage};
    let backend = CommandBackend::new(16);
    let (p, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("d-unknown-tail");
    open(&p, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(opened_summary(&p, &id, cx), false, None);
    let lease = backend.lease(&id.0, 41);
    let item = QueueItemId::new(lease.clone(), std::num::NonZeroU64::new(1).unwrap());
    let flight = QueueItemId::new(lease.clone(), std::num::NonZeroU64::new(2).unwrap());
    let oracle: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../test-support/src/fixtures/d-unknown-replay-recovery.json"
    )))
    .unwrap();
    backend.mutate_session(&id, |s| {
        s.runtime = crate::domain::RuntimeState::Running;
        s.queue = vec![octarium_api::snapshots::QueueItemSnapshot {
            item: item.clone(),
            mode: PromptMode::Steer,
            text: "delete".into(),
            image_count: 0,
            mutable: true,
        }];
    });
    drain_all(&p, cx);
    p.controller
        .borrow_mut()
        .queue_action(
            &id,
            QueueTarget {
                item: Some(item.clone()),
                generation: 41,
                request: "typed-1".into(),
            },
            QueueAction::Delete,
            cx,
        )
        .unwrap();
    let original = backend.next();
    assert!(
        matches!(&original.payload, Command::ChangeQueueItem { item: actual, lease: actual_lease, action: QueueItemAction::Delete } if actual == &item && actual_lease == &lease)
    );
    backend.mutate_session(&id, |s| {
        s.queue = vec![octarium_api::snapshots::QueueItemSnapshot {
            item: flight.clone(),
            mode: PromptMode::FollowUp,
            text: oracle["flight"]["text"].as_str().unwrap().into(),
            image_count: oracle["flight"]["image_count"].as_u64().unwrap() as usize,
            mutable: oracle["flight"]["mutable"].as_bool().unwrap(),
        }]
    });
    drain_all(&p, cx);
    let entity = resource_entity(&p, &id);
    let sibling_image = PromptImage {
        mime_type: "image/png".into(),
        data: "c2libGluZw==".into(),
        display_name: Some("sibling.png".into()),
    };
    entity.update(cx, |r, _| {
        r.set_draft(DraftMode::Steer, "sibling steer".into());
        r.set_draft(DraftMode::Prompt, "unsent prompt".into());
        r.set_draft_images(DraftMode::Steer, vec![sibling_image.clone()]);
        r.set_draft_images(DraftMode::Prompt, vec![sibling_image.clone()]);
        r.set_draft(DraftMode::FollowUp, "dirty before completion".into());
    });
    let image = PromptImage {
        mime_type: "image/png".into(),
        data: "ZGVm".into(),
        display_name: Some("test.png".into()),
    };
    let operation = original.completion.id().clone();
    let terminal = QueueItemReceipt {
        request: operation.clone(),
        operation: operation.clone(),
        lease: lease.clone(),
        item: item.clone(),
        action: QueueItemAction::Delete,
        disposition: QueueItemDisposition::Recovered,
        recovery: vec![QueuePayload {
            text: " unsent tail \n".into(),
            images: vec![image.clone()],
            mode: PromptMode::FollowUp,
        }],
        error: Some(BackendError {
            resource: Some(Box::new(ResourceKey::Session(backend.session(&id.0)))),
            ..BackendError::new(
                ErrorCode::DeadlineExceeded,
                "queue operation deadline exceeded",
            )
        }),
    };
    let error = terminal.error.as_ref().unwrap();
    assert_eq!(terminal.request, operation);
    assert_eq!(terminal.operation, operation);
    assert_eq!(terminal.lease, lease);
    assert_eq!(terminal.item, item);
    assert_eq!(
        error.resource.as_deref(),
        Some(&ResourceKey::Session(backend.session(&id.0)))
    );
    let images = |images: &[PromptImage]| {
        images.iter().map(|i| serde_json::json!({"mime_type":i.mime_type,"data":&*i.data,"display_name":i.display_name})).collect::<Vec<_>>()
    };
    let flight_image = PromptImage {
        data: "YWJj".into(),
        ..image.clone()
    };
    let observed = entity.read_with(cx, |r, _| r.snapshot().unwrap().queue.clone());
    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].item, flight);
    assert_eq!(observed[0].item.lease(), &lease);
    let actual = serde_json::json!({"action":format!("{:?}",terminal.action),"disposition":format!("{:?}",terminal.disposition),"error":{"code":format!("{:?}",error.code),"detail":error.detail,"conflict":error.conflict,"limit":error.limit},"recovery":terminal.recovery.iter().map(|p| serde_json::json!({"text":p.text,"mode":format!("{:?}",p.mode),"images":images(&p.images)})).collect::<Vec<_>>(),"flight":{"text":observed[0].text,"mode":format!("{:?}",observed[0].mode),"image_count":observed[0].image_count,"mutable":observed[0].mutable,"images":images(&[flight_image])}});
    assert_eq!(actual, oracle);
    assert!(
        original
            .completion
            .complete(Ok(CommandResult::QueueItemChanged(terminal.clone())))
            .unwrap()
    );
    drain_all(&p, cx);
    let entity = resource_entity(&p, &id);
    entity.read_with(cx, |r, _| {
        assert_eq!(
            r.drafts().follow_up,
            "dirty before completion\n\n unsent tail \n"
        );
        assert_eq!(r.drafts().follow_up_images, vec![image.clone()]);
        assert_eq!(r.drafts().steer, "sibling steer");
        assert_eq!(r.drafts().prompt, "unsent prompt");
        assert_eq!(r.drafts().steer_images, vec![sibling_image.clone()]);
        assert_eq!(r.drafts().prompt_images, vec![sibling_image.clone()]);
    });
    entity.update(cx, |r, _| {
        r.set_draft(DraftMode::FollowUp, "edited after recovery".into())
    });
    assert!(
        !original
            .completion
            .complete(Ok(CommandResult::QueueItemChanged(terminal.clone())))
            .unwrap()
    );
    backend.mutate_session(&id, |_| {}); // repeated producer observation, not a second recovery owner
    drain_all(&p, cx);
    entity.read_with(cx, |r, _| {
        assert_eq!(r.drafts().follow_up, "edited after recovery");
        assert_eq!(r.drafts().follow_up_images, vec![image.clone()]);
        assert_eq!(r.drafts().steer, "sibling steer");
        assert_eq!(r.drafts().prompt, "unsent prompt");
        assert_eq!(r.drafts().steer_images, vec![sibling_image.clone()]);
        assert_eq!(r.drafts().prompt_images, vec![sibling_image.clone()]);
        assert_eq!(r.snapshot().unwrap().queue[0].item, flight);
    });
    assert!(backend.try_next().is_none());
    // An old item's receipt cannot settle another operation's recovery owner.
    backend.mutate_session(&id, |s| s.queue[0].mutable = true);
    drain_all(&p, cx);
    p.controller
        .borrow_mut()
        .queue_action(
            &id,
            QueueTarget {
                item: Some(flight),
                generation: 41,
                request: "typed-new".into(),
            },
            QueueAction::Delete,
            cx,
        )
        .unwrap();
    let replacement = backend.next();
    assert_ne!(replacement.completion.id(), &operation);
    replacement
        .completion
        .complete(Ok(CommandResult::QueueItemChanged(terminal)))
        .unwrap();
    drain_all(&p, cx);
    entity.read_with(cx, |r, _| {
        assert_eq!(r.drafts().follow_up, "edited after recovery");
        assert_eq!(r.drafts().follow_up_images, vec![image]);
        assert_eq!(r.drafts().steer, "sibling steer");
        assert_eq!(r.drafts().prompt, "unsent prompt");
        assert_eq!(r.drafts().steer_images, vec![sibling_image.clone()]);
        assert_eq!(r.drafts().prompt_images, vec![sibling_image]);
    });
    assert!(backend.try_next().is_none());
}

#[gpui_kit::test]
fn typed_queue_canonical_recovery_survives_both_stop_receipt_orders(cx: &mut TestAppContext) {
    use octarium_api::{
        commands::{
            PromptMode, QueueControlKind, QueueControlReceipt, QueueItemAction,
            QueueItemDisposition, QueueItemReceipt, QueuePayload,
        },
        identity::QueueItemId,
    };

    use super::super::{QueueAction, QueueTarget, typed_client::tests::CommandBackend};
    use crate::domain::session::{DraftMode, PromptImage};
    for stop_first in [true, false] {
        for unknown in [true, false] {
            for settled in [true, false] {
                let slot = if settled {
                    DraftMode::Prompt
                } else {
                    DraftMode::FollowUp
                };
                let backend = CommandBackend::new(16);
                let (probe, visual) =
                    super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
                let id = SessionId::new("canonical-item");
                open(&probe, visual, &id.0);
                backend
                    .next()
                    .completion
                    .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
                    .unwrap();
                backend.publish_session(opened_summary(&probe, &id, visual), false, None);
                let lease = backend.lease(&id.0, 41);
                let item = QueueItemId::new(lease.clone(), std::num::NonZeroU64::new(1).unwrap());
                backend.mutate_session(&id, |snapshot| {
                    snapshot.runtime = if settled {
                        crate::domain::RuntimeState::Idle
                    } else {
                        crate::domain::RuntimeState::Running
                    };
                    snapshot.queue = vec![octarium_api::snapshots::QueueItemSnapshot {
                        item: item.clone(),
                        mode: PromptMode::FollowUp,
                        text: " \nsame\n\t".into(),
                        image_count: 1,
                        mutable: true,
                    }];
                });
                drain_all(&probe, visual);
                let image = PromptImage {
                    mime_type: "image/png".into(),
                    data: "YWJj".into(),
                    display_name: None,
                };
                let entity = resource_entity(&probe, &id);
                entity.update(visual, |r, _| {
                    r.set_draft(slot, "newer".into());
                    r.set_draft_images(slot, vec![image.clone()]);
                });
                probe
                    .controller
                    .borrow_mut()
                    .queue_action(
                        &id,
                        QueueTarget {
                            item: Some(item.clone()),
                            generation: 41,
                            request: "typed-1".into(),
                        },
                        QueueAction::Edit,
                        visual,
                    )
                    .unwrap();
                let original = backend.next();
                assert!(
                    matches!(&original.payload, Command::ChangeQueueItem { item: actual, action: QueueItemAction::Edit, .. } if actual == &item)
                );
                probe
                    .controller
                    .borrow_mut()
                    .stop_queue_work(&id, visual)
                    .unwrap();
                let stop = backend.next();
                let operation = original.completion.id().clone();
                let error = BackendError::new(
                    if unknown {
                        ErrorCode::DeadlineExceeded
                    } else {
                        ErrorCode::Rejected
                    },
                    "retained failure",
                );
                let canonical = CommandResult::QueueItemChanged(QueueItemReceipt {
                    request: operation.clone(),
                    operation: operation.clone(),
                    lease: lease.clone(),
                    item,
                    action: QueueItemAction::Edit,
                    disposition: QueueItemDisposition::Stopped,
                    recovery: (0..2)
                        .map(|_| QueuePayload {
                            text: " \nsame\n\t".into(),
                            images: vec![image.clone()],
                            mode: PromptMode::FollowUp,
                        })
                        .collect(),
                    error: Some(error.clone()),
                });
                let stopped = CommandResult::QueueControlled(QueueControlReceipt {
                    request: stop.completion.id().clone(),
                    operation,
                    lease,
                    kind: QueueControlKind::StopWork,
                    recovery: octarium_api::QueueControlRecovery::QueueItem,
                    clear: if unknown {
                        Err(error)
                    } else {
                        Ok(octarium_api::QueuedText {
                            follow_up: vec![" \nsame\n\t".into(), " \nsame\n\t".into()],
                            follow_up_images: vec![image.clone(), image.clone()],
                            ..Default::default()
                        })
                    },
                    abort: None,
                });
                if stop_first {
                    stop.completion.complete(Ok(stopped)).unwrap();
                    drain_all(&probe, visual);
                    assert_eq!(
                        entity.read_with(visual, |r, _| r.drafts().draft(slot).to_owned()),
                        "newer"
                    );
                    original.completion.complete(Ok(canonical)).unwrap();
                } else {
                    original.completion.complete(Ok(canonical)).unwrap();
                    drain_all(&probe, visual);
                    stop.completion.complete(Ok(stopped)).unwrap();
                }
                for _ in 0..3 {
                    drain_all(&probe, visual);
                }
                entity.read_with(visual, |r, _| {
                    assert_eq!(
                        r.drafts().draft(slot),
                        "newer\n\n \nsame\n\t\n\n \nsame\n\t"
                    );
                    assert_eq!(
                        r.draft_images(slot),
                        &[image.clone(), image.clone(), image.clone()]
                    );
                });
                assert!(
                    backend.try_next().is_none(),
                    "terminal recovery never replays a command"
                );
            }
        }
    }
}

#[gpui_kit::test]
fn typed_queue_rejects_another_sessions_target_before_admission(cx: &mut TestAppContext) {
    use super::super::{
        CommandFeedback, QueueAction, QueueTarget, typed_client::tests::CommandBackend,
    };
    let backend = CommandBackend::new(16);
    let (probe, visual) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("queue-target-owner");
    open(&probe, visual, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(summary(&id.0), false, None);
    drain_all(&probe, visual);
    let foreign_lease = backend.lease("another-session", 41);
    let target = QueueTarget {
        item: Some(octarium_api::identity::QueueItemId::new(
            foreign_lease,
            std::num::NonZeroU64::new(1).unwrap(),
        )),
        generation: 41,
        request: String::new(),
    };
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .queue_action(&id, target, QueueAction::Edit, visual),
        Err(CommandFeedback::InvalidCommand),
        "a foreign item's Backend command cannot be paired with this session's recovery owner"
    );
    assert!(
        backend.try_next().is_none(),
        "refusal precedes command admission"
    );
}

struct CatalogBackend {
    service: ServiceId,
    hub: EventHub<BackendSnapshot, BackendEvent>,
    queue: RequestQueue<Query, QueryResult>,
    receiver: Mutex<RequestReceiver<Query, QueryResult>>,
    capacity: NonZeroUsize,
    snapshots: AtomicUsize,
    queries: AtomicUsize,
    saved_wake: Mutex<Option<Wake>>,
    busy_bootstrap: std::sync::atomic::AtomicBool,
}

impl CatalogBackend {
    fn new(capacity: usize) -> (Arc<Self>, WorkspaceKey) {
        let backend = BackendId::parse("typed-component").unwrap();
        let service = ServiceId {
            backend: backend.clone(),
            epoch: 19,
        };
        let workspace = WorkspaceKey {
            backend,
            workspace: WorkspaceId::parse("typed-workspace").unwrap(),
        };
        let capacity = NonZeroUsize::new(capacity).unwrap();
        let snapshot = BackendSnapshot {
            terminal_agents: Vec::new(),
            queue_recoveries: Vec::new(),
            cursor: EventCursor {
                service: service.clone(),
                revision: 0,
            },
            registry: RegistrySnapshot {
                projects: Vec::new(),
                workspaces: vec![WorkspaceDefinition {
                    id: workspace.workspace.clone(),
                    project_id: ProjectId::from_persisted_path(Path::new("/typed-project"))
                        .unwrap(),
                    name: "Typed project".into(),
                    session_ids: Vec::new(),
                }],
            },
            sessions: Vec::new(),
        };
        let hub = EventHub::new(service.clone(), snapshot);
        let (queue, receiver) = RequestQueue::bounded(service.clone(), capacity);
        (
            Arc::new(Self {
                service,
                hub,
                queue,
                receiver: Mutex::new(receiver),
                capacity,
                snapshots: AtomicUsize::new(0),
                queries: AtomicUsize::new(0),
                saved_wake: Mutex::new(None),
                busy_bootstrap: std::sync::atomic::AtomicBool::new(false),
            }),
            workspace,
        )
    }
    fn handle(self: &Arc<Self>) -> BackendHandle {
        self.clone()
    }
    fn publish(&self, workspace: &WorkspaceKey) -> EventCursor {
        self.hub
            .publish(|_| BackendEvent::Diagnostic {
                resource: ResourceKey::Workspace(workspace.clone()),
                error: BackendError::new(ErrorCode::ReadFailed, "observer diagnostic"),
            })
            .unwrap()
    }
    fn admitted(&self) -> AdmittedRequest<Query, QueryResult> {
        let admitted = self.receiver.lock().unwrap().try_recv().unwrap();
        assert!(admitted.completion.begin_execution().unwrap());
        admitted
    }
}
impl Backend for CatalogBackend {
    fn identity(&self) -> ServiceId {
        self.service.clone()
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            sessions: true,
            settings: false,
            extensions: false,
            files: false,
            file_save: false,
            workspace_registry: true,
            request_capacity: self.capacity,
            subscription_capacity: self.capacity,
            lifetime: LocalLifetimePolicy::desktop(),
        }
    }
    fn command(&self, _: Command) -> Result<RequestHandle<CommandResult>, BackendError> {
        Err(BackendError::new(
            ErrorCode::Unsupported,
            "observer has no commands",
        ))
    }
    fn query(&self, query: Query) -> Result<RequestHandle<QueryResult>, BackendError> {
        let handle = self.queue.submit(query)?;
        self.queries.fetch_add(1, Ordering::SeqCst);
        Ok(handle)
    }
    fn snapshot_subscribe(
        &self,
        resources: Vec<ResourceKey>,
        wake: Option<Wake>,
    ) -> Result<SnapshotSubscription, BackendError> {
        assert_eq!(resources.len(), 1);
        assert!(matches!(resources[0], ResourceKey::Workspace(_)));
        self.snapshots.fetch_add(1, Ordering::SeqCst);
        *self.saved_wake.lock().unwrap() = wake.clone();
        let bootstrap = if self.busy_bootstrap.load(Ordering::SeqCst) {
            let mut result = None;
            self.hub.publish(|_| {
                // Refuse replacement using the actual atomic hub lock.
                result = Some(self.hub.snapshot_subscribe(self.capacity, wake));
                BackendEvent::RegistryChanged(RegistrySnapshot::default())
            })?;
            result.expect("bootstrap attempted under actual lock")?
        } else {
            self.hub.snapshot_subscribe(self.capacity, wake)?
        };
        let mut snapshot = bootstrap.snapshot;
        snapshot.cursor = bootstrap.cursor;
        Ok(SnapshotSubscription {
            snapshot,
            subscription: bootstrap.subscription,
        })
    }
    fn cancel(&self, _: &RequestId) -> Result<Cancellation, BackendError> {
        panic!("observer must not cancel Backend work")
    }
}
fn record(workspace: &WorkspaceKey, id: &str) -> SessionRecord {
    SessionRecord {
        key: SessionKey {
            workspace: workspace.clone(),
            session: SessionId::new(id),
        },
        summary: summary(id),
    }
}
fn code<T>(result: Result<T, BackendError>) -> ErrorCode {
    result.err().expect("expected refusal").code
}

#[test]
fn catalog_completion_wakes_initial_restore_without_events_and_keeps_original_request() {
    let (backend, workspace) = CatalogBackend::new(4);
    let wakes = Arc::new(AtomicUsize::new(0));
    let signal = wakes.clone();
    let mut client = TypedSessionClient::new(
        backend.handle(),
        workspace.clone(),
        Some(Arc::new(move || {
            signal.fetch_add(1, Ordering::SeqCst);
        })),
    )
    .unwrap();
    client.bootstrap().unwrap();
    client.start_catalog(73).unwrap();
    let original = backend.admitted();
    let request = original.completion.id().clone();
    assert!(!client.poll_catalog_completion());
    assert_eq!(wakes.load(Ordering::SeqCst), 0);
    original
        .completion
        .complete(Ok(QueryResult::Sessions(vec![record(
            &workspace, "restored",
        )])))
        .unwrap();
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    assert!(client.poll_catalog_completion());
    let outcome = client.take_catalog().unwrap();
    assert_eq!(outcome.request, request);
    assert_eq!(outcome.generation, 73);
    assert_eq!(
        outcome.result.unwrap()[0].key.session,
        SessionId::new("restored")
    );
    assert!(!client.poll_catalog_completion());
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Empty
    ));
    assert_eq!(backend.queries.load(Ordering::SeqCst), 1);
}

#[test]
fn construction_and_atomic_bootstrap_preserve_exact_identity_and_before_after_events() {
    let (backend, workspace) = CatalogBackend::new(4);
    let before = backend.publish(&workspace);
    let mut client = TypedSessionClient::new(backend.handle(), workspace.clone(), None).unwrap();
    assert_eq!(backend.snapshots.load(Ordering::SeqCst), 0);
    assert_eq!(backend.queries.load(Ordering::SeqCst), 0);
    assert_eq!(client.service(), &backend.service);
    assert_eq!(client.workspace(), &workspace);
    assert_eq!(client.bootstrap().unwrap().cursor, before);
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Empty
    ));
    let after = backend.publish(&workspace);
    let ClientObservation::Event(event) = client.poll_observation().unwrap() else {
        panic!("matching event");
    };
    assert_eq!(event.cursor, after);
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Empty
    ));
    let mut foreign = workspace.clone();
    foreign.backend = BackendId::parse("foreign").unwrap();
    assert_eq!(
        code(TypedSessionClient::new(backend.handle(), foreign, None)),
        ErrorCode::WrongBackend
    );
    let mut absent = workspace;
    absent.workspace = WorkspaceId::parse("absent").unwrap();
    let mut absent = TypedSessionClient::new(backend.handle(), absent, None).unwrap();
    assert_eq!(code(absent.bootstrap()), ErrorCode::NotFound);
}

#[test]
fn global_cursors_filter_scope_and_refuse_foreign_duplicate_or_regressing_events() {
    let (backend, workspace) = CatalogBackend::new(8);
    let mut client = TypedSessionClient::new(backend.handle(), workspace.clone(), None).unwrap();
    client.bootstrap().unwrap();
    let mut other = workspace.clone();
    other.workspace = WorkspaceId::parse("other").unwrap();
    let ignored = backend.publish(&other);
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Ignored
    ));
    let matching = backend.publish(&workspace);
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Event(_)
    ));
    for cursor in [ignored, matching.clone()] {
        assert_eq!(
            code(client.accept_event(Event {
                cursor,
                value: BackendEvent::WorkspaceReleased(workspace.clone())
            })),
            ErrorCode::StaleRevision
        );
    }
    for service in [
        ServiceId {
            epoch: 20,
            ..backend.service.clone()
        },
        ServiceId {
            backend: BackendId::parse("foreign").unwrap(),
            epoch: 19,
        },
    ] {
        let expected = if service.backend == backend.service.backend {
            ErrorCode::StaleService
        } else {
            ErrorCode::WrongBackend
        };
        assert_eq!(
            code(client.accept_event(Event {
                cursor: EventCursor {
                    service,
                    revision: matching.revision + 1
                },
                value: BackendEvent::WorkspaceReleased(workspace.clone())
            })),
            expected
        );
    }
    let next = backend.publish(&workspace);
    let ClientObservation::Event(event) = client.poll_observation().unwrap() else {
        panic!("next event");
    };
    assert_eq!(event.cursor, next);
}

#[test]
fn original_discovery_survives_overflow_actual_busy_resync_and_one_completion() {
    let (backend, workspace) = CatalogBackend::new(1);
    let mut client = TypedSessionClient::new(backend.handle(), workspace.clone(), None).unwrap();
    client.bootstrap().unwrap();
    client.start_catalog(17).unwrap();
    let admitted = backend.admitted();
    assert!(
        matches!(&admitted.payload, Query::DiscoverSessions { workspace: query } if query == &workspace)
    );
    let original = admitted.completion.id().clone();
    assert!(!client.poll_catalog_completion());
    backend.publish(&workspace);
    backend.publish(&workspace);
    backend
        .hub
        .publish(|_| {
            assert_eq!(code(client.poll_observation()), ErrorCode::Busy);
            assert!(!client.poll_catalog_completion());
            BackendEvent::WorkspaceReleased(workspace.clone())
        })
        .unwrap();
    backend.busy_bootstrap.store(true, Ordering::SeqCst);
    assert_eq!(code(client.poll_observation()), ErrorCode::Busy);
    assert_eq!(code(client.poll_observation()), ErrorCode::Busy);
    assert!(!client.poll_catalog_completion());
    assert_eq!(backend.queries.load(Ordering::SeqCst), 1);
    backend.busy_bootstrap.store(false, Ordering::SeqCst);
    let ClientObservation::Snapshot(snapshot) = client.poll_observation().unwrap() else {
        panic!("atomic resync");
    };
    assert_eq!(snapshot.cursor.revision, 5);
    assert_eq!(code(client.start_catalog(18)), ErrorCode::Busy);
    assert_eq!(backend.queries.load(Ordering::SeqCst), 1);
    assert!(
        admitted
            .completion
            .complete(Ok(QueryResult::Sessions(vec![record(&workspace, "saved")])))
            .unwrap()
    );
    assert!(client.poll_catalog_completion());
    assert!(!client.poll_catalog_completion());
    assert_eq!(code(client.start_catalog(18)), ErrorCode::Busy);
    let outcome = client.take_catalog().unwrap();
    assert_eq!(outcome.request, original);
    assert_eq!(outcome.workspace, workspace);
    assert_eq!(outcome.service, backend.service);
    assert_eq!(outcome.generation, 17);
    assert_eq!(
        outcome.result.unwrap()[0].key.session,
        SessionId::new("saved")
    );
    assert!(client.take_catalog().is_none());
    assert!(backend.receiver.lock().unwrap().try_recv().is_err());
    client.start_catalog(18).unwrap();
    assert_ne!(backend.admitted().completion.id(), &original);
    assert_eq!(backend.queries.load(Ordering::SeqCst), 2);
}

#[test]
fn discovery_refuses_wrong_scope_summary_or_variant_and_preserves_original_errors() {
    for case in 0..5 {
        let (backend, workspace) = CatalogBackend::new(4);
        let mut client =
            TypedSessionClient::new(backend.handle(), workspace.clone(), None).unwrap();
        client.start_catalog(9).unwrap();
        let admitted = backend.admitted();
        let original = admitted.completion.id().clone();
        let mut bad = record(&workspace, "saved");
        let error = BackendError::new(ErrorCode::ReadFailed, "verbatim original failure");
        let result = match case {
            0 => {
                bad.key.workspace.workspace = WorkspaceId::parse("other").unwrap();
                Ok(QueryResult::Sessions(vec![bad]))
            }
            1 => {
                bad.key.workspace.backend = BackendId::parse("foreign").unwrap();
                Ok(QueryResult::Sessions(vec![bad]))
            }
            2 => {
                bad.summary.id = SessionId::new("different");
                Ok(QueryResult::Sessions(vec![bad]))
            }
            3 => Ok(QueryResult::Registry(RegistrySnapshot::default())),
            _ => Err(error.clone()),
        };
        admitted.completion.complete(result).unwrap();
        assert!(client.poll_catalog_completion());
        let outcome = client.take_catalog().unwrap();
        assert_eq!(outcome.request, original);
        assert_eq!(outcome.generation, 9);
        let actual = outcome.result.unwrap_err();
        assert_eq!(
            actual.code,
            match case {
                1 => ErrorCode::WrongBackend,
                4 => ErrorCode::ReadFailed,
                _ => ErrorCode::InvalidInput,
            }
        );
        if case == 4 {
            assert_eq!(actual, error);
        }
        assert_eq!(backend.queries.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn closed_and_dropped_observation_preserve_original_work_and_late_wakes_are_harmless() {
    let (backend, workspace) = CatalogBackend::new(4);
    let (tx, rx) = mpsc::sync_channel(1);
    let wake: Wake = Arc::new(move || {
        let _ = tx.try_send(());
    });
    let mut client =
        TypedSessionClient::new(backend.handle(), workspace.clone(), Some(wake)).unwrap();
    client.bootstrap().unwrap();
    let saved = backend.saved_wake.lock().unwrap().clone().unwrap();
    backend.publish(&workspace);
    backend.publish(&workspace);
    assert_eq!(rx.try_recv(), Ok(()));
    assert!(rx.try_recv().is_err());
    client.start_catalog(5).unwrap();
    let admitted = backend.admitted();
    let handle = admitted.completion.handle();
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Event(_)
    ));
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Event(_)
    ));
    backend.hub.close().unwrap();
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Closed
    ));
    assert!(matches!(
        client.poll_observation().unwrap(),
        ClientObservation::Empty
    ));
    assert!(!client.poll_catalog_completion());
    assert_eq!(rx.try_recv(), Ok(()));
    drop(client);
    saved();
    assert!(rx.try_recv().is_err());
    admitted
        .completion
        .complete(Ok(QueryResult::Sessions(Vec::new())))
        .unwrap();
    assert!(matches!(
        handle.try_poll().unwrap(),
        octarium_api::RequestPoll::Ready(Ok(_))
    ));
    assert_eq!(backend.queries.load(Ordering::SeqCst), 1);
}

#[gpui_kit::test]
fn drain_is_bounded_fair_and_keeps_resources_panels_drafts_and_focus(cx: &mut TestAppContext) {
    let (backend, workspace) = CatalogBackend::new(256);
    let (probe, cx) = super::probe_with_backend(cx, backend.handle(), workspace.clone());
    let id = SessionId::new("retained");
    open(&probe, cx, "retained");
    run_jobs(&probe);
    drain_all(&probe, cx);
    let resource = resource_entity(&probe, &id);
    let panel = probe.controller.borrow().panel(&id).unwrap().clone();
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "unsubmitted exact draft".into();
    });
    probe
        .controller
        .borrow_mut()
        .discover_typed_catalog(27)
        .unwrap();
    let admitted = backend.admitted();
    let original = admitted.completion.id().clone();
    admitted
        .completion
        .complete(Ok(QueryResult::Sessions(vec![record(
            &workspace,
            "catalog-only",
        )])))
        .unwrap();
    for _ in 0..100 {
        backend.publish(&workspace);
        push_event(
            &probe,
            pi_event(&id, 0, diagnostic_event("foreign legacy generation")),
        );
    }
    let result = drain_all(&probe, cx);
    assert_eq!(result.processed, EVENT_QUOTA);
    assert!(result.deferred > 0 && result.needs_frame);
    let outcome = probe.controller.borrow_mut().poll_typed_catalog().unwrap();
    assert_eq!(outcome.request, original);
    assert_eq!(outcome.generation, 27);
    assert_eq!(outcome.result.unwrap().len(), 1);
    assert_eq!(probe.controller.borrow().open_count(), 1);
    assert_eq!(probe.controller.borrow().focused(), Some(&id));
    assert_eq!(
        resource_entity(&probe, &id).entity_id(),
        resource.entity_id()
    );
    assert_eq!(
        probe.controller.borrow().panel(&id).unwrap().entity_id(),
        panel.entity_id()
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "unsubmitted exact draft"
    );
    backend.hub.close().unwrap();
    for _ in 0..10 {
        drain_all(&probe, cx);
        run_jobs(&probe);
    }
    assert!(!drain_all(&probe, cx).needs_frame);
    assert_eq!(
        resource_entity(&probe, &id).entity_id(),
        resource.entity_id()
    );
    assert_eq!(probe.owner.runtime.lock().unwrap().stop_calls.len(), 0);
    probe.controller.borrow_mut().detach_typed_client();
    assert!(
        probe.controller.borrow().typed_client_scope().is_some(),
        "suspension retains the observed typed scope"
    );
    assert!(!drain_all(&probe, cx).needs_frame);
}

#[gpui_kit::test]
fn actual_busy_bootstrap_pending_and_empty_observation_never_spin_frames(cx: &mut TestAppContext) {
    let (backend, workspace) = CatalogBackend::new(4);
    let (probe, cx) = super::probe_with_backend(cx, backend.handle(), workspace.clone());
    // The retained bootstrap observation is adopted once.
    drain_all(&probe, cx);
    assert!(!drain_all(&probe, cx).needs_frame);
    backend
        .hub
        .publish(|_| BackendEvent::WorkspaceReleased(workspace.clone()))
        .unwrap();
    assert_eq!(
        probe.controller.borrow().typed_client_scope(),
        Some((&workspace, &backend.service))
    );
    assert!(drain_all(&probe, cx).needs_frame);
    probe
        .controller
        .borrow_mut()
        .discover_typed_catalog(6)
        .unwrap();
    let admitted = backend.admitted();
    for _ in 0..4 {
        run_jobs(&probe);
        assert!(!drain_all(&probe, cx).needs_frame);
        assert!(probe.controller.borrow_mut().poll_typed_catalog().is_none());
    }
    assert_eq!(backend.queries.load(Ordering::SeqCst), 1);
    admitted
        .completion
        .complete(Ok(QueryResult::Sessions(Vec::new())))
        .unwrap();
    let now = Instant::now();
    assert!(
        probe
            .controller
            .borrow_mut()
            .drain_with_budget(Duration::ZERO, || now, cx)
            .needs_frame
    );
    assert!(probe.controller.borrow_mut().poll_typed_catalog().is_some());
    assert!(!drain_all(&probe, cx).needs_frame);
}

#[test]
fn zero_epoch_and_atomic_foreign_service_bootstrap_are_refused_without_adoption() {
    let (mut backend, workspace) = CatalogBackend::new(4);
    Arc::get_mut(&mut backend).unwrap().service.epoch = 0;
    assert_eq!(
        code(TypedSessionClient::new(
            backend.handle(),
            workspace.clone(),
            None
        )),
        ErrorCode::StaleService
    );
    assert_eq!(backend.snapshots.load(Ordering::SeqCst), 0);
    Arc::get_mut(&mut backend).unwrap().service.epoch = 20;
    let mut client = TypedSessionClient::new(backend.handle(), workspace, None).unwrap();
    assert_eq!(code(client.bootstrap()), ErrorCode::StaleService);
    assert_eq!(code(client.poll_observation()), ErrorCode::StaleService);
    assert_eq!(code(client.bootstrap()), ErrorCode::StaleService);
    assert_eq!(backend.snapshots.load(Ordering::SeqCst), 1);
    assert!(!client.recovery_ready());
    client.refresh_observations();
    assert_eq!(code(client.poll_observation()), ErrorCode::StaleService);
    assert_eq!(backend.snapshots.load(Ordering::SeqCst), 2);
    assert_eq!(backend.queries.load(Ordering::SeqCst), 0);
}

#[gpui_kit::test]
fn overflow_atomic_resync_and_zero_budget_leave_retained_client_state_in_place(
    cx: &mut TestAppContext,
) {
    let (backend, workspace) = CatalogBackend::new(1);
    let (probe, cx) = super::probe_with_backend(cx, backend.handle(), workspace.clone());
    let id = SessionId::new("overflow-retained");
    open(&probe, cx, "overflow-retained");
    run_jobs(&probe);
    drain_all(&probe, cx);
    let resource = resource_entity(&probe, &id);
    let panel = probe.controller.borrow().panel(&id).unwrap().clone();
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "prompt survives overflow".into();
        resource.drafts_mut().steer = "steer survives overflow".into();
        resource.drafts_mut().follow_up = "follow-up survives overflow".into();
    });
    probe
        .controller
        .borrow_mut()
        .discover_typed_catalog(34)
        .unwrap();
    let admitted = backend.admitted();
    backend.publish(&workspace);
    backend.publish(&workspace);
    backend.busy_bootstrap.store(true, Ordering::SeqCst);
    assert!(!drain_all(&probe, cx).needs_frame);
    backend.busy_bootstrap.store(false, Ordering::SeqCst);
    assert!(drain_all(&probe, cx).needs_frame);
    assert!(probe.controller.borrow_mut().poll_typed_catalog().is_none());
    backend.publish(&workspace);
    let now = Instant::now();
    let result = probe
        .controller
        .borrow_mut()
        .drain_with_budget(Duration::ZERO, || now, cx);
    assert!(result.processed > 0 && result.processed <= EVENT_QUOTA);
    assert_eq!(
        resource_entity(&probe, &id).entity_id(),
        resource.entity_id()
    );
    assert_eq!(
        probe.controller.borrow().panel(&id).unwrap().entity_id(),
        panel.entity_id()
    );
    assert_eq!(probe.controller.borrow().focused(), Some(&id));
    resource.read_with(cx, |resource, _| {
        let drafts = resource.drafts();
        assert_eq!(drafts.prompt, "prompt survives overflow");
        assert_eq!(drafts.steer, "steer survives overflow");
        assert_eq!(drafts.follow_up, "follow-up survives overflow");
    });
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
    assert_eq!(probe.owner.runtime.lock().unwrap().stop_calls.len(), 0);
    admitted
        .completion
        .complete(Ok(QueryResult::Sessions(Vec::new())))
        .unwrap();
    drain_all(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .poll_typed_catalog()
            .unwrap()
            .request,
        *admitted.completion.id()
    );
    assert_eq!(backend.queries.load(Ordering::SeqCst), 1);
}

#[gpui_kit::test]
fn typed_close_cancellation_waits_for_the_original_preparation(cx: &mut TestAppContext) {
    use octarium_api::identity::PreparationToken;

    use super::super::typed_client::tests::CommandBackend;
    let backend = CommandBackend::new(8);
    let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("cancel-before-prepared");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(opened_summary(&probe, &id, cx), true, None);
    backend.mutate_session(&id, |snapshot| {
        snapshot.runtime = crate::domain::RuntimeState::Running;
    });
    drain_all(&probe, cx);
    let entity = resource_entity(&probe, &id);
    entity.update(cx, |resource, _| {
        resource.set_draft(
            crate::domain::session::DraftMode::Prompt,
            "keep this draft".into(),
        )
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .request_close(&id, Instant::now(), cx),
        Some(super::super::CloseRequest::AwaitDecision)
    );
    let preparation = backend.next();
    assert!(
        matches!(preparation.payload, Command::PrepareSessionCloseAtBy { ref session, incarnation: 1, ref lease, .. } if session == &backend.session(&id.0) && lease == &Some(backend.lease(&id.0, 41)))
    );
    assert!(probe.controller.borrow_mut().cancel_close(&id, cx));
    drain_all(&probe, cx);
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 2);
    {
        let cancellations = backend.close_cancellations.lock().unwrap();
        assert!(!cancellations.is_empty());
        assert!(cancellations.iter().all(|(request, phase, cancellation)| {
            request == preparation.completion.id()
                && *phase == octarium_api::requests::RequestPhase::Executing
                && *cancellation == octarium_api::Cancellation::OutcomeUncertain
        }));
    }
    let token = PreparationToken {
        service: backend.service.clone(),
        sequence: 7,
        revision: 7,
    };
    preparation
        .completion
        .complete(Ok(CommandResult::SessionClosePrepared {
            token: token.clone(),
            session: backend.session(&id.0),
            lease: Some(backend.lease(&id.0, 41)),
        }))
        .unwrap();
    drain_all(&probe, cx);
    let cancel = backend.next();
    assert!(
        matches!(cancel.payload, Command::CancelSessionClose { token: ref original } if original == &token)
    );
    assert!(probe.controller.borrow().is_open(&id));
    cancel
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    drain_all(&probe, cx);
    assert_eq!(resource_entity(&probe, &id).entity_id(), entity.entity_id());
    assert_eq!(
        entity.read_with(cx, |resource, _| resource.close_phase()),
        super::super::ClosePhase::Open
    );
    assert_eq!(
        entity.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "keep this draft"
    );
    assert_eq!(
        entity.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(41)
    );
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 3);
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
    assert_eq!(run_jobs(&probe), 0);
}

#[gpui_kit::test]
fn typed_close_commit_survives_on_close_and_removes_only_after_receipt(cx: &mut TestAppContext) {
    use octarium_api::identity::PreparationToken;

    use super::super::typed_client::tests::CommandBackend;
    let backend = CommandBackend::new(8);
    let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("commit-before-prepared");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(opened_summary(&probe, &id, cx), true, None);
    backend.mutate_session(&id, |snapshot| {
        snapshot.runtime = crate::domain::RuntimeState::Running;
    });
    drain_all(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .request_close(&id, Instant::now(), cx),
        Some(super::super::CloseRequest::AwaitDecision)
    );
    let preparation = backend.next();
    let key = probe.controller.borrow().backend_close_key(&id).unwrap();
    probe
        .controller
        .borrow_mut()
        .commit_close_intent(&key, Instant::now(), cx)
        .unwrap();
    assert!(!probe.controller.borrow_mut().cancel_close_intent(&key, cx));
    let token = PreparationToken {
        service: backend.service.clone(),
        sequence: 8,
        revision: 8,
    };
    preparation
        .completion
        .complete(Ok(CommandResult::SessionClosePrepared {
            token: token.clone(),
            session: backend.session(&id.0),
            lease: Some(backend.lease(&id.0, 41)),
        }))
        .unwrap();
    drain_all(&probe, cx);
    let commit = backend.next();
    assert!(
        matches!(commit.payload, Command::CommitSessionClose { token: ref original } if original == &token)
    );
    assert!(probe.controller.borrow().is_open(&id));
    assert!(!probe.controller.borrow_mut().cancel_close_intent(&key, cx));
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .commit_close_intent(&key, Instant::now(), cx),
        Ok(super::super::StopDirective::AlreadyStopping)
    );
    drain_all(&probe, cx);
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 3);
    commit
        .completion
        .complete(Ok(CommandResult::Released {
            lease: backend.lease(&id.0, 41),
        }))
        .unwrap();
    drain_all(&probe, cx);
    assert!(!probe.controller.borrow().is_open(&id));
    assert_eq!(backend.admitted.load(Ordering::SeqCst), 3);
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
    assert_eq!(run_jobs(&probe), 0);
}

#[gpui_kit::test]
fn typed_close_preserves_uncertain_effects_and_recovers_only_from_original_refusal(
    cx: &mut TestAppContext,
) {
    use octarium_api::identity::PreparationToken;

    use super::super::typed_client::tests::CommandBackend;
    for original_refusal in [false, true] {
        let backend = CommandBackend::new(8);
        let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
        let id = SessionId::new(if original_refusal {
            "refused-original-close"
        } else {
            "uncertain-close-result"
        });
        open(&probe, cx, &id.0);
        backend
            .next()
            .completion
            .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
            .unwrap();
        backend.publish_session(opened_summary(&probe, &id, cx), true, None);
        drain_all(&probe, cx);
        let entity = resource_entity(&probe, &id);
        entity.update(cx, |resource, _| {
            resource.set_draft(
                crate::domain::session::DraftMode::Prompt,
                "retained through refusal".into(),
            )
        });
        probe
            .controller
            .borrow_mut()
            .request_close(&id, Instant::now(), cx);
        let prepare = backend.next();
        let token = PreparationToken {
            service: backend.service.clone(),
            sequence: 9,
            revision: 9,
        };
        prepare
            .completion
            .complete(Ok(CommandResult::SessionClosePrepared {
                token: token.clone(),
                session: backend.session(&id.0),
                lease: Some(backend.lease(&id.0, 41)),
            }))
            .unwrap();
        drain_all(&probe, cx);
        let key = probe.controller.borrow().backend_close_key(&id).unwrap();
        probe
            .controller
            .borrow_mut()
            .commit_close_intent(&key, Instant::now(), cx)
            .unwrap();
        let commit = backend.next();
        if original_refusal {
            backend.publish_session_generation(
                opened_summary(&probe, &id, cx),
                false,
                None,
                Some(42),
            );
            drain_all(&probe, cx);
            commit
                .completion
                .complete(Err(BackendError::new(
                    ErrorCode::StaleGeneration,
                    "original runtime changed",
                )))
                .unwrap();
            drain_all(&probe, cx);
            // The original terminal refusal authorizes a scoped user Cancel;
            // it does not automatically withdraw or replay the preparation.
            assert!(probe.controller.borrow_mut().cancel_close_intent(&key, cx));
            let cancel = backend.next();
            assert!(
                matches!(cancel.payload, Command::CancelSessionClose { token: ref original } if original == &token)
            );
            cancel
                .completion
                .complete(Ok(CommandResult::Applied { revision: 0 }))
                .unwrap();
            drain_all(&probe, cx);
            assert_eq!(backend.admitted.load(Ordering::SeqCst), 4);
            assert!(probe.controller.borrow().backend_close_key(&id).is_none());
            assert_eq!(
                entity.read_with(cx, |resource, _| resource.close_phase()),
                super::super::ClosePhase::Open
            );
            assert_eq!(
                entity.read_with(cx, |resource, _| resource.runtime_generation()),
                Some(42)
            );
        } else {
            // An invalid success can follow real effects. It is not a producer
            // refusal and must not trigger cancellation, release or replay.
            commit
                .completion
                .complete(Ok(CommandResult::Applied { revision: 0 }))
                .unwrap();
            drain_all(&probe, cx);
            assert_eq!(backend.admitted.load(Ordering::SeqCst), 3);
            assert_eq!(
                probe.controller.borrow().backend_close_key(&id),
                Some(key.clone())
            );
            assert!(!probe.controller.borrow_mut().cancel_close_intent(&key, cx));
            assert!(matches!(
                entity.read_with(cx, |resource, _| resource.close_phase()),
                super::super::ClosePhase::Stopping { generation: 41, .. }
            ));
        }
        assert_eq!(resource_entity(&probe, &id).entity_id(), entity.entity_id());
        assert_eq!(
            entity.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
            "retained through refusal"
        );
        assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
        assert_eq!(run_jobs(&probe), 0);
    }
}

#[gpui_kit::test]
fn typed_backend_opening_keeps_explicit_history_provenance(cx: &mut TestAppContext) {
    use octarium_api::commands::SessionOpenSource;

    use super::super::typed_client::tests::CommandBackend;
    for path in [
        Some(std::path::PathBuf::from(
            "/previous-session-root/original.jsonl",
        )),
        None,
    ] {
        let backend = CommandBackend::new(8);
        let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
        let id = SessionId::new("explicit-source");
        let mut original = summary(&id.0);
        original.session_file = path.clone();
        probe.root.update_in(cx, |_, window, cx| {
            probe
                .controller
                .borrow_mut()
                .open_retained(original, window, cx)
        });
        let opening = backend.next();
        let actual = match opening.payload {
            Command::OpenSessionAt {
                session,
                source,
                workspace_root,
            } => {
                assert_eq!(session, backend.session(&id.0));
                assert_eq!(workspace_root, summary(&id.0).workspace_root);
                Some(match source {
                    SessionOpenSource::SavedFile(path) => Some(path),
                    SessionOpenSource::Pathless => None,
                    SessionOpenSource::Discovered(_) => {
                        panic!("explicit capture has no discovery intent")
                    }
                })
            }
            Command::OpenSession { .. } => None,
            _ => panic!("expected a Session opening"),
        };
        assert_eq!(actual, Some(path));
        opening
            .completion
            .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
            .unwrap();
        assert_eq!(run_jobs(&probe), 0);
        assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
    }
}

#[gpui_kit::test]
fn backend_authority_opens_and_delivers_through_original_handles_without_legacy_jobs(
    cx: &mut TestAppContext,
) {
    use octarium_api::commands::DeliveryReceipt;

    use super::super::{CommandFeedback, typed_client::tests::CommandBackend};
    let backend = CommandBackend::new(8);
    let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("backend-parent");
    open(&probe, cx, &id.0);
    assert!(!probe.controller.borrow().initial_sessions_ready());
    let opening = backend.next();
    assert!(
        matches!(opening.payload, Command::OpenSessionAt { ref session, source: octarium_api::commands::SessionOpenSource::Pathless, .. } if session == &backend.session(&id.0))
    );
    let resource = resource_entity(&probe, &id);
    let panel = probe.controller.borrow().panel(&id).unwrap().clone();
    resource.update(cx, |resource, _| {
        resource.set_draft(
            crate::domain::session::DraftMode::Prompt,
            "original submitted text".into(),
        )
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "original submitted text", cx),
        Err(CommandFeedback::Deferred)
    );
    opening
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(opened_summary(&probe, &id, cx), true, None);
    drain_all(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "original submitted text", cx),
        Err(CommandFeedback::Deferred)
    );
    backend.publish_session(opened_summary(&probe, &id, cx), false, None);
    drain_all(&probe, cx);
    assert!(probe.controller.borrow().initial_sessions_ready());
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "original submitted text", cx),
        Err(CommandFeedback::Deferred)
    );
    let original = backend.next();
    let request = original.completion.id().clone();
    assert!(
        matches!(original.payload, Command::PromptWithImages { ref text, ref images, .. } if text == "original submitted text" && images.is_empty())
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "original submitted text", cx),
        Err(CommandFeedback::Deferred)
    );
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "original submitted text"
    );
    let identical = [backend.next(), backend.next(), backend.next()];
    for admission in &identical {
        assert_ne!(admission.completion.id(), &request);
        assert!(
            matches!(&admission.payload, Command::PromptWithImages { text, images, .. } if text == "original submitted text" && images.is_empty())
        );
    }
    original
        .completion
        .complete(Ok(CommandResult::Delivered(DeliveryReceipt {
            lease: backend.lease(&id.0, 41),
            request,
            prompt_version: Some(1),
        })))
        .unwrap();
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "original submitted text"
    );
    for admission in identical {
        admission
            .completion
            .complete(Ok(CommandResult::Delivered(DeliveryReceipt {
                lease: backend.lease(&id.0, 41),
                request: admission.completion.id().clone(),
                prompt_version: Some(1),
            })))
            .unwrap();
    }
    // Four admitted observers require multiple ordinary quota-two frames.
    super::settle_backend(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        ""
    );
    assert_eq!(
        resource_entity(&probe, &id).entity_id(),
        resource.entity_id()
    );
    assert_eq!(
        probe.controller.borrow().panel(&id).unwrap().entity_id(),
        panel.entity_id()
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(41)
    );
    assert_eq!(run_jobs(&probe), 0);
    let legacy = probe.owner.runtime.lock().unwrap();
    assert_eq!(legacy.start_calls, 0);
    assert!(legacy.commands.is_empty());
    assert!(legacy.stop_calls.is_empty());
    assert!(legacy.extension_calls.is_empty());
    drop(legacy);
    assert_eq!(
        probe.owner.jobs.lock().expect("worker job queue").len(),
        0,
        "no legacy execution is scheduled"
    );
}

#[gpui_kit::test]
fn backend_refusal_restores_original_payload_beside_edits_and_preserves_settings_uncertainty(
    cx: &mut TestAppContext,
) {
    use super::super::{CommandFeedback, typed_client::tests::CommandBackend};
    let backend = CommandBackend::new(8);
    let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("backend-refusal");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(
        opened_summary(&probe, &id, cx),
        false,
        Some(BackendError::new(
            ErrorCode::SynchronizationFailed,
            "original uncertainty",
        )),
    );
    drain_all(&probe, cx);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.set_draft(
            crate::domain::session::DraftMode::Prompt,
            "submitted text".into(),
        )
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "submitted text", cx),
        Err(CommandFeedback::Deferred)
    );
    let prompt = backend.next();
    resource.update(cx, |resource, _| {
        resource.set_draft(
            crate::domain::session::DraftMode::Prompt,
            "new user edit".into(),
        )
    });
    prompt
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::Busy,
            "settings outcome uncertain",
        )))
        .unwrap();
    drain_all(&probe, cx);
    resource.read_with(cx, |resource, _| {
        assert_eq!(resource.drafts().prompt, "new user edit\n\nsubmitted text");
        let failure = resource
            .settings()
            .and_then(|settings| settings.failure.as_ref())
            .expect("the retained settings failure");
        assert_eq!(failure.code, ErrorCode::SynchronizationFailed);
        assert_eq!(failure.detail, "original uncertainty");
    });
    assert_eq!(run_jobs(&probe), 0);
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 0);
}

#[gpui_kit::test]
fn backend_authority_refuses_adoption_over_an_existing_legacy_resource(cx: &mut TestAppContext) {
    use gpui_kit::AppContext as _;

    use super::super::typed_client::tests::CommandBackend;
    // This pre-binding guard needs a fresh owner, not the already-bound probe.
    // Match the original initializer; never withdraw an existing authority.
    cx.update(gpui_kit::init);
    let session_root = tempfile::tempdir().unwrap();
    let owner = super::owner::FixtureOwner::new(session_root.path());
    let controller = std::rc::Rc::new(std::cell::RefCell::new(super::TestController {
        inner: super::SessionController {
            inspections: Default::default(),
            typed_client: None,
            backend_authority: None,
            draft_persistence: None,
            sessions: Default::default(),
            focused: None,
            locale: Default::default(),
            next_load_token: 0,
            restore_batch: None,
            performance: Default::default(),
        },
        jobs: owner.jobs.clone(),
        worker: Some(owner.worker.clone()),
        runtime: Some(owner.runtime.clone()),
    }));
    let mut original = summary("legacy-retained");
    original.workspace_root = session_root.path().to_path_buf();
    let (root, cx) = cx.add_window_view(|window, cx| {
        let id = original.id.clone();
        let opening_workspace_root = original.workspace_root.clone();
        let resource = cx.new(|_| super::SessionResource::new(original));
        let panel =
            cx.new(|cx| crate::panel::SessionPanel::new(id.clone(), resource.clone(), window, cx));
        let mut fresh = controller.borrow_mut();
        fresh.next_load_token += 1;
        let open_token = fresh.next_load_token;
        fresh.sessions.insert(
            id,
            super::super::OwnedSession {
                resource,
                panel,
                feedback: None,
                open_token,
                initial_state: None,
                opening_source: Ok(octarium_api::commands::SessionOpenSource::Pathless),
                opening_workspace_root,
                history_loading: false,
                history_loaded: false,
                open_log_scope: None,
            },
        );
        super::Harness {
            panels: Vec::new(),
            renders: Default::default(),
        }
    });
    let probe = super::Probe {
        root,
        answered_startup: Default::default(),
        controller,
        owner,
        _session_root: session_root,
    };
    let backend = CommandBackend::new(1);
    let before = resource_entity(&probe, &SessionId::new("legacy-retained"));
    assert!(before.read_with(cx, |resource, _| resource.typed_observation().is_none()));
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .bind_backend_authority(backend.clone(), backend.workspace.clone(), None)
            .unwrap_err()
            .code,
        ErrorCode::Busy
    );
    assert!(probe.controller.borrow().backend_authority.is_none());
    assert!(probe.controller.borrow().typed_client_scope().is_none());
    assert_eq!(
        resource_entity(&probe, &SessionId::new("legacy-retained")).entity_id(),
        before.entity_id()
    );
}

#[gpui_kit::test]
fn observation_refresh_retirement_notifies_the_original_presentation_after_receipt_settles(
    cx: &mut TestAppContext,
) {
    use std::{cell::RefCell, rc::Rc};

    use super::super::typed_client::tests::CommandBackend;

    let backend = CommandBackend::new(16);
    let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("refresh-retired-notification");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(opened_summary(&probe, &id, cx), false, None);
    drain_all(&probe, cx);
    let entity = resource_entity(&probe, &id);
    let receipt = probe
        .controller
        .borrow_mut()
        .refresh_subagent_observation(&id)
        .unwrap();
    let original = backend.next();
    backend.mutate_session(&id, |snapshot| snapshot.generation = None);
    drain_all(&probe, cx);
    assert!(receipt.outcome().is_none());

    // Subscribe only after retirement adoption so that event cannot satisfy the
    // assertion. The terminal receipt must itself wake the retained surface.
    let observed = Rc::new(RefCell::new(None));
    let output = observed.clone();
    let _subscription = probe.root.update(cx, |_, cx| {
        cx.observe(&entity, move |_, _, _| {
            *output.borrow_mut() = receipt.outcome();
        })
    });
    original
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::NotRunning,
            "runtime exited",
        )))
        .unwrap();
    drain_all(&probe, cx);
    assert!(matches!(
        observed.borrow().as_ref(),
        Some(Err(BackendError {
            code: ErrorCode::StaleGeneration,
            ..
        }))
    ));
}

#[gpui_kit::test]
fn backend_command_adapters_keep_images_exact_drafts_settings_queue_and_editor_ownership(
    cx: &mut TestAppContext,
) {
    use octarium_api::commands::{
        DeliveryReceipt, ExtensionAnswer, QueueControlKind, QueueControlReceipt, QueuedText,
    };

    use super::super::{CommandFeedback, typed_client::tests::CommandBackend};
    use crate::domain::session::{DraftMode, PromptImage};
    let backend = CommandBackend::new(16);
    let (probe, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("typed-payloads");
    open(&probe, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    backend.publish_session(opened_summary(&probe, &id, cx), false, None);
    drain_all(&probe, cx);
    let entity = resource_entity(&probe, &id);
    let image = PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("exact.png".into()),
    };
    let text = "  exact\nUnicode 文  ";
    entity.update(cx, |resource, _| {
        resource.set_draft(DraftMode::Prompt, text.into());
        resource.set_draft_images(DraftMode::Prompt, vec![image.clone()]);
    });
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt_with_images(&id, text, vec![image.clone()], cx),
        Err(CommandFeedback::Deferred)
    );
    let prompt = backend.next();
    assert!(
        matches!(prompt.payload, Command::PromptWithImages { ref text, ref images, .. } if text == "  exact\nUnicode 文  " && images == std::slice::from_ref(&image))
    );
    entity.update(cx, |resource, _| {
        resource.set_draft(DraftMode::Prompt, "later edit".into())
    });
    prompt
        .completion
        .complete(Ok(CommandResult::Delivered(DeliveryReceipt {
            lease: backend.lease(&id.0, 41),
            request: prompt.completion.id().clone(),
            prompt_version: Some(1),
        })))
        .unwrap();
    drain_all(&probe, cx);
    entity.read_with(cx, |resource, _| {
        assert_eq!(resource.drafts().prompt, "later edit");
        assert_eq!(
            resource.draft_images(DraftMode::Prompt),
            std::slice::from_ref(&image)
        );
    });
    for intent in [
        octarium_api::commands::SettingsIntent::Refresh,
        octarium_api::commands::SettingsIntent::Retry,
        octarium_api::commands::SettingsIntent::Thinking(octarium_api::commands::ThinkingChoice(
            "high".into(),
        )),
    ] {
        probe
            .controller
            .borrow_mut()
            .settings_intent(&id, intent, cx);
        let setting = backend.next();
        assert!(
            matches!(setting.payload, Command::Settings { ref session, .. } if session == &backend.session(&id.0))
        );
        setting
            .completion
            .complete(Ok(CommandResult::Applied { revision: 0 }))
            .unwrap();
        drain_all(&probe, cx);
    }
    // Queue-slot assertions below require a live turn; settled ordinary returns
    // now belong to visible Prompt (covered by the actual Root late-stop test).
    backend.mutate_session(&id, |snapshot| {
        snapshot.runtime = super::RuntimeState::Running;
    });
    drain_all(&probe, cx);
    probe
        .controller
        .borrow_mut()
        .backend_queue_command(&id, false)
        .unwrap();
    let clear = backend.next();
    assert!(
        matches!(clear.payload, Command::ClearQueue { ref lease } if lease == &backend.lease(&id.0, 41))
    );
    let original = clear.completion.id().clone();
    clear
        .completion
        .complete(Ok(CommandResult::QueueControlled(QueueControlReceipt {
            kind: QueueControlKind::ClearQueue,
            recovery: octarium_api::QueueControlRecovery::ControlClear,
            lease: backend.lease(&id.0, 41),
            request: original.clone(),
            operation: original,
            clear: Ok(QueuedText {
                steering: vec![" queued 文 ".into()],
                steering_images: vec![image.clone()],
                ..Default::default()
            }),
            abort: None,
        })))
        .unwrap();
    drain_all(&probe, cx);
    entity.read_with(cx, |resource, _| {
        assert_eq!(resource.drafts().steer, " queued 文 ");
        assert_eq!(
            resource.draft_images(DraftMode::Steer),
            std::slice::from_ref(&image)
        );
    });
    let lease = backend.lease(&id.0, 41);
    backend.mutate_session(&id, |snapshot| {
        snapshot.editor_text = Some(octarium_api::snapshots::EditorTextObservation {
            lease: lease.clone(),
            version: octarium_api::identity::EditorTextVersion::new(
                std::num::NonZeroU64::new(1).unwrap(),
            ),
            text: "editor 文".into(),
        });
        snapshot.extension_request_version =
            Some(octarium_api::identity::ExtensionRequestVersion::new(
                std::num::NonZeroU64::new(1).unwrap(),
            ));
        snapshot.conversation.pending_extension_request = Some(super::ExtensionRequest {
            id: "typed-dialog".into(),
            method: super::ExtensionMethod::Input,
            title: None,
            message: None,
            options: Vec::new(),
            placeholder: None,
            prefill: None,
            timeout_ms: None,
            raw: serde_json::json!({}),
        });
    });
    drain_all(&probe, cx);
    assert_eq!(
        entity.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "editor 文"
    );
    probe
        .controller
        .borrow_mut()
        .respond_to_extension(&id, ExtensionAnswer::Text("  exact reply 文  ".into()), cx)
        .unwrap();
    let answer = backend.next();
    assert!(
        matches!(answer.payload, Command::RespondToExtension { ref lease, ref request, ref answer, .. } if lease == &backend.lease(&id.0, 41) && request == "typed-dialog" && answer == &octarium_api::commands::ExtensionAnswer::Text("  exact reply 文  ".into()))
    );
    answer
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    drain_all(&probe, cx);
    assert_eq!(run_jobs(&probe), 0);
    let _controller = probe.controller.borrow();
    let legacy = probe.owner.runtime.lock().unwrap();
    assert_eq!(legacy.start_calls, 0);
    assert!(legacy.commands.is_empty());
    assert!(legacy.extension_calls.is_empty());
    assert!(legacy.stop_calls.is_empty());
}

#[gpui_kit::test]
fn saved_dormant_rename_dispatches_one_retained_backend_intent(cx: &mut TestAppContext) {
    use super::super::typed_client::tests::CommandBackend;
    let backend = CommandBackend::new(16);
    let (p, cx) = super::probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    let id = SessionId::new("saved-rename");
    open(&p, cx, &id.0);
    backend
        .next()
        .completion
        .complete(Ok(CommandResult::SessionOpened(backend.session(&id.0))))
        .unwrap();
    p.controller.borrow_mut().drain(cx);
    p.controller
        .borrow_mut()
        .inner
        .rename_session(&id, "Persisted B".into(), true)
        .unwrap();
    let rename = backend.next();
    assert!(
        matches!(rename.payload, Command::RenameSession { ref session, ref name } if session == &backend.session(&id.0) && name == "Persisted B")
    );
    // Neither polling the pending request nor its terminal result sends a second command.
    p.controller.borrow_mut().drain(cx);
    assert!(backend.try_next().is_none());
    rename
        .completion
        .complete(Ok(CommandResult::Applied { revision: 1 }))
        .unwrap();
    p.controller.borrow_mut().drain(cx);
    assert!(backend.try_next().is_none());
}

#[test]
fn discovered_opening_eligibility_requires_exact_current_scoped_success() {
    let (backend, workspace) = CatalogBackend::new(8);
    let mut client = TypedSessionClient::new(backend.handle(), workspace.clone(), None).unwrap();
    let candidate = record(&workspace, "opaque-candidate");
    assert!(!client.is_discovered(&candidate.summary));
    client.start_catalog(1).unwrap();
    backend
        .admitted()
        .completion
        .complete(Ok(QueryResult::Sessions(vec![candidate.clone()])))
        .unwrap();
    assert!(client.poll_catalog_completion());
    client.take_catalog().unwrap();
    assert!(client.is_discovered(&candidate.summary));
    let mut changed = candidate.summary.clone();
    changed.workspace_root = "/different-workspace".into();
    assert_eq!(
        client.discovered_source(&changed).unwrap_err().code,
        ErrorCode::Rejected
    );
    changed = candidate.summary.clone();
    changed.name = Some("different-provenance".into());
    assert_eq!(
        client.discovered_source(&changed).unwrap_err().code,
        ErrorCode::Rejected
    );
    assert_eq!(
        client.start_catalog(1).unwrap_err().code,
        ErrorCode::StaleRevision
    );
    let replacement = TypedSessionClient::new(backend.handle(), workspace.clone(), None).unwrap();
    assert!(
        !replacement.is_discovered(&candidate.summary),
        "binding replacement clears eligibility"
    );
    client.start_catalog(2).unwrap();
    assert!(
        !client.is_discovered(&candidate.summary),
        "pending refresh clears old eligibility"
    );
    let mut foreign = candidate.clone();
    foreign.key.workspace.workspace = WorkspaceId::parse("foreign").unwrap();
    backend
        .admitted()
        .completion
        .complete(Ok(QueryResult::Sessions(vec![foreign])))
        .unwrap();
    assert!(client.poll_catalog_completion());
    assert!(client.take_catalog().unwrap().result.is_err());
    assert!(!client.is_discovered(&candidate.summary));
    client.start_catalog(3).unwrap();
    backend
        .admitted()
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::ReadFailed,
            "failed discovery",
        )))
        .unwrap();
    assert!(client.poll_catalog_completion());
    assert!(client.take_catalog().unwrap().result.is_err());
    assert!(!client.is_discovered(&candidate.summary));
    client.start_catalog(4).unwrap();
    let pending = backend.admitted();
    client
        .accept_event(octarium_api::events::Event {
            cursor: EventCursor {
                service: backend.service.clone(),
                revision: 1,
            },
            value: BackendEvent::WorkspaceReleased(workspace.clone()),
        })
        .unwrap();
    pending
        .completion
        .complete(Ok(QueryResult::Sessions(vec![candidate.clone()])))
        .unwrap();
    assert!(client.poll_catalog_completion());
    assert!(
        !client.is_discovered(&candidate.summary),
        "late result cannot regain retired eligibility"
    );
}
