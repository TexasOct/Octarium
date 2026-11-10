//! ATTACHMENT_DRAFT deterministic persisted-image/remove/send controls.
use octarium_api::{commands::DeliveryReceipt, requests::RequestQueue};

use super::*;

fn image() -> PromptImage {
    PromptImage {
        mime_type: "image/png".into(),
        data: "YQ==".into(),
        display_name: Some("equal.png".into()),
    }
}
fn loaded() -> (
    SessionKey,
    Composers,
    octarium_api::requests::RequestReceiver<SessionDraft, SessionDraft>,
) {
    let (key, mut state, receiver) = tests::local_state();
    state.drafts.prompt = "  original caption\n".into();
    state.drafts.prompt_images = vec![image(); 3];
    state.attachments.hydrate(&state.drafts);
    state.document = Some(SessionDraft::new(7, state.drafts.clone(), vec![]));
    state.bound = Some(DraftMode::Prompt);
    state.opened = Some(service(&key));
    (
        key.clone(),
        Composers {
            states: HashMap::from([(key, state)]),
            ..Composers::without_persistence()
        },
        receiver,
    )
}
fn service(key: &SessionKey) -> ServiceId {
    ServiceId {
        backend: key.workspace.backend.clone(),
        epoch: 1,
    }
}
fn intent(key: &SessionKey, view: &ComposerView) -> SendIntent {
    SendIntent {
        submission: 1,
        key: key.clone(),
        service: service(key),
        generation: Some(1),
        incarnation: Some(1),
        slot: view.slot,
        mode: view.mode.unwrap(),
        text: view.text.clone(),
        images: view.images.clone(),
        occurrences: view
            .attachments
            .iter()
            .map(|image| image.occurrence)
            .collect(),
        binding: view.binding,
        restoration: view.restoration,
        durable_revision: view.durable_revision.unwrap(),
    }
}
fn removal(key: &SessionKey, view: &ComposerView, at: usize) -> RemoveAttachment {
    RemoveAttachment {
        key: key.clone(),
        slot: view.slot,
        binding: view.binding,
        restoration: view.restoration,
        occurrence: view.attachments[at].occurrence,
    }
}
#[test]
fn equal_duplicate_remove_one_never_retargets_shifted_or_returned_occurrences() {
    let (key, mut composers, _) = loaded();
    let snapshot = test_snapshot(&key);
    let before = composers.view(&snapshot, Some(&service(&key)));
    let first = removal(&key, &before, 0);
    let second = removal(&key, &before, 1);
    composers.remove_attachment(first.clone()).unwrap();
    assert!(composers.remove_attachment(first).is_err());
    composers.remove_attachment(second).unwrap();
    let after = composers.view(&snapshot, Some(&service(&key)));
    assert_eq!(after.images, vec![image()]);
    assert_eq!(after.attachments, vec![before.attachments[2].clone()]);
    assert!(!after.sendable);
    assert_eq!(after.durable_revision, None);
}
#[test]
fn remove_fences_key_slot_binding_restoration_but_not_observation_epoch_or_policy() {
    let (key, mut composers, _) = loaded();
    let snapshot = test_snapshot(&key);
    let view = composers.view(&snapshot, Some(&service(&key)));
    let target = removal(&key, &view, 1);
    let mut wrong = target.clone();
    wrong.binding += 1;
    assert!(composers.remove_attachment(wrong).is_err());
    let mut wrong = target.clone();
    wrong.restoration += 1;
    assert!(composers.remove_attachment(wrong).is_err());
    let mut wrong = target.clone();
    wrong.slot = DraftMode::FollowUp;
    assert!(composers.remove_attachment(wrong).is_err());
    let mut wrong = target.clone();
    wrong.key.session = octarium_domain::SessionId::new("other");
    assert!(composers.remove_attachment(wrong).is_err());
    composers.states.get_mut(&key).unwrap().uncertain = true;
    assert!(composers.view(&snapshot, None).removable);
    composers.remove_attachment(target).unwrap();
    assert_eq!(composers.states[&key].drafts.prompt_images.len(), 2);
}
#[test]
fn removed_draft_waits_for_exact_durable_commit_and_retains_import_proof() {
    let (key, mut composers, receiver) = loaded();
    let snapshot = test_snapshot(&key);
    let before = composers.view(&snapshot, Some(&service(&key)));
    let state = composers.states.get_mut(&key).unwrap();
    let proof = octarium_api::QueueRecoveryKey {
        operation: octarium_api::RequestId {
            service: service(&key),
            sequence: 9,
        },
        lease: octarium_api::identity::RuntimeLease {
            service: service(&key),
            session: key.clone(),
            generation: 1,
        },
    };
    state.imported.push(proof.clone());
    state.document = Some(SessionDraft::new(
        7,
        state.drafts.clone(),
        vec![proof.clone()],
    ));
    composers
        .remove_attachment(removal(&key, &before, 0))
        .unwrap();
    let now = Instant::now();
    composers.states.get_mut(&key).unwrap().poll_disk(&key, now);
    let request = receiver.try_recv().unwrap();
    assert!(request.completion.begin_execution().unwrap());
    assert_eq!(request.payload.revision(), 7);
    assert_eq!(request.payload.drafts().prompt_images, vec![image(); 2]);
    assert!(!composers.view(&snapshot, Some(&service(&key))).sendable);
    request
        .completion
        .complete(Ok(SessionDraft::new(
            8,
            request.payload.drafts().clone(),
            request.payload.imported().to_vec(),
        )))
        .unwrap();
    composers.states.get_mut(&key).unwrap().poll_disk(&key, now);
    let after = composers.view(&snapshot, Some(&service(&key)));
    assert!(after.sendable);
    assert_eq!(after.durable_revision, Some(8));
    assert_eq!(
        composers.states[&key].document.as_ref().unwrap().imported(),
        &[proof]
    );
}
#[test]
fn frozen_image_send_keeps_caption_and_order_accepted_receipt_preserves_later_work() {
    let (key, mut composers, _) = loaded();
    let snapshot = test_snapshot(&key);
    let before = composers.view(&snapshot, Some(&service(&key)));
    assert!(before.sendable);
    let frozen = intent(&key, &before);
    let Command::PromptWithImages { text, images, .. } = frozen.command() else {
        panic!("image command")
    };
    assert_eq!(text, "  original caption\n");
    assert_eq!(images, vec![image(); 3]);
    let (queue, receiver) = RequestQueue::<(), CommandResult>::bounded(
        service(&key),
        std::num::NonZeroUsize::new(2).unwrap(),
    );
    let handle = queue.submit(()).unwrap();
    let id = handle.id().clone();
    let request = receiver.try_recv().unwrap();
    assert!(request.completion.begin_execution().unwrap());
    let state = composers.states.get_mut(&key).unwrap();
    state.send = Some(PendingSend {
        handle,
        intent: frozen,
        terminal: false,
    });
    state
        .apply_edit(
            DraftMode::Prompt,
            before.binding,
            before.restoration,
            "later edit".into(),
        )
        .unwrap();
    state.attachments.remove(
        &mut state.drafts,
        DraftMode::Prompt,
        before.attachments[1].occurrence,
    );
    let mut later = state.drafts.prompt_images.clone();
    later.push(image());
    state.drafts.prompt_images = later;
    state.attachments.append(DraftMode::Prompt, 1);
    let returned = *state.attachments.ids(DraftMode::Prompt).last().unwrap();
    request
        .completion
        .complete(Ok(CommandResult::Delivered(DeliveryReceipt {
            request: id,
            lease: octarium_api::identity::RuntimeLease {
                service: service(&key),
                session: key.clone(),
                generation: 1,
            },
            prompt_version: Some(1),
        })))
        .unwrap();
    assert!(state.poll_send());
    assert_eq!(state.drafts.prompt, "later edit");
    assert_eq!(state.drafts.prompt_images, vec![image()]);
    assert_eq!(state.attachments.ids(DraftMode::Prompt), &[returned]);
    assert!(state.send.is_none());
}
#[test]
fn uncertain_original_is_retained_never_replayed_even_after_local_removal() {
    let (key, mut composers, _) = loaded();
    let snapshot = test_snapshot(&key);
    let before = composers.view(&snapshot, Some(&service(&key)));
    let frozen = intent(&key, &before);
    let (queue, receiver) = RequestQueue::<(), CommandResult>::bounded(
        service(&key),
        std::num::NonZeroUsize::new(2).unwrap(),
    );
    let handle = queue.submit(()).unwrap();
    let id = handle.id().clone();
    let request = receiver.try_recv().unwrap();
    assert!(request.completion.begin_execution().unwrap());
    composers.states.get_mut(&key).unwrap().send = Some(PendingSend {
        handle,
        intent: frozen,
        terminal: false,
    });
    request
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::UnknownOutcome,
            "lost receipt",
        )))
        .unwrap();
    assert!(composers.states.get_mut(&key).unwrap().poll_send());
    composers
        .remove_attachment(removal(&key, &before, 1))
        .unwrap();
    for _ in 0..3 {
        composers.tick();
    }
    let original = composers.states[&key].send.as_ref().unwrap();
    assert_eq!(original.handle.id(), &id);
    assert_eq!(original.intent.images, vec![image(); 3]);
    assert_eq!(original.intent.text, before.text);
    assert!(!composers.view(&snapshot, Some(&service(&key))).sendable);
    assert!(receiver.try_recv().is_err());
}
#[test]
fn queue_settlement_moves_occurrence_ids_and_stale_tray_cannot_remove_prompt() {
    let (key, mut composers, _) = loaded();
    let state = composers.states.get_mut(&key).unwrap();
    state.bound = Some(DraftMode::FollowUp);
    state.drafts.follow_up_images = vec![image(); 2];
    state.attachments.append(DraftMode::FollowUp, 2);
    let snapshot = test_snapshot(&key);
    let old = composers.view(&snapshot, None);
    let target = removal(&key, &old, 1);
    assert!(composers.reconcile(&snapshot, None, false));
    let new = composers.view(&snapshot, None);
    assert_eq!(new.images, vec![image(); 5]);
    assert_eq!(new.attachments[1].occurrence, target.occurrence);
    assert!(composers.remove_attachment(target).is_err());
}

#[test]
fn image_send_revalidates_durable_revision_order_and_exact_source() {
    let (key, composers, _) = loaded();
    let snapshot = test_snapshot(&key);
    let before = composers.view(&snapshot, Some(&service(&key)));
    let frozen = intent(&key, &before);
    assert!(frozen.validate(&snapshot, &service(&key), &before).is_ok());
    let mut changed = before.clone();
    changed.durable_revision = None;
    assert!(
        frozen
            .validate(&snapshot, &service(&key), &changed)
            .is_err()
    );
    let mut changed = before.clone();
    changed.durable_revision = Some(8);
    assert!(
        frozen
            .validate(&snapshot, &service(&key), &changed)
            .is_err()
    );
    let mut changed = before.clone();
    changed.attachments.swap(0, 1);
    assert!(
        frozen
            .validate(&snapshot, &service(&key), &changed)
            .is_err()
    );
    let mut changed = before.clone();
    changed.images[0].data = "changed bytes".into();
    assert!(
        frozen
            .validate(&snapshot, &service(&key), &changed)
            .is_err()
    );
    let mut changed = before.clone();
    changed.binding += 1;
    assert!(
        frozen
            .validate(&snapshot, &service(&key), &changed)
            .is_err()
    );
    let mut changed = before.clone();
    changed.restoration += 1;
    assert!(
        frozen
            .validate(&snapshot, &service(&key), &changed)
            .is_err()
    );
    let mut changed = snapshot.clone();
    changed.generation = Some(2);
    assert!(frozen.validate(&changed, &service(&key), &before).is_err());
    let mut changed = service(&key);
    changed.epoch += 1;
    assert!(frozen.validate(&snapshot, &changed, &before).is_err());
}
#[test]
fn accepted_unchanged_caption_clears_sent_occurrences_only_and_preserves_proofs() {
    let (key, mut composers, _) = loaded();
    let snapshot = test_snapshot(&key);
    let frozen = intent(&key, &composers.view(&snapshot, Some(&service(&key))));
    let state = composers.states.get_mut(&key).unwrap();
    let document = state.document.clone();
    state.accept_sent(&frozen);
    assert!(state.drafts.prompt.is_empty());
    assert!(state.drafts.prompt_images.is_empty());
    assert!(state.attachments.ids(DraftMode::Prompt).is_empty());
    assert_eq!(state.document, document); // mutation still needs its own durable commit
    assert!(!state.settled());
}

#[test]
fn returned_equal_image_gets_fresh_occurrence_and_stale_restoration_is_rejected() {
    let (key, mut composers, _) = loaded();
    let snapshot = test_snapshot(&key);
    let before = composers.view(&snapshot, None);
    let stale = removal(&key, &before, 1);
    let proof = octarium_api::QueueRecoveryKey {
        operation: octarium_api::RequestId {
            service: service(&key),
            sequence: 50,
        },
        lease: octarium_api::identity::RuntimeLease {
            service: service(&key),
            session: key.clone(),
            generation: 1,
        },
    };
    assert!(composers.import_recovery(
        &proof,
        &[octarium_api::commands::QueuePayload {
            text: "returned".into(),
            images: vec![image()],
            mode: PromptMode::FollowUp,
        }],
        &snapshot,
        true
    ));
    let after = composers.view(&snapshot, None);
    assert_eq!(after.attachments[..3], before.attachments);
    assert!(
        !before
            .attachments
            .iter()
            .any(|image| image.occurrence == after.attachments[3].occurrence)
    );
    assert!(composers.remove_attachment(stale).is_err());
    composers
        .remove_attachment(removal(&key, &after, 1))
        .unwrap();
    let remaining = composers.view(&snapshot, None);
    assert_eq!(
        remaining.attachments,
        vec![
            after.attachments[0].clone(),
            after.attachments[2].clone(),
            after.attachments[3].clone()
        ]
    );
    assert_eq!(
        composers.states[&key]
            .staged
            .front()
            .unwrap()
            .drafts()
            .prompt_images
            .len(),
        4
    );
}

#[test]
fn image_only_send_obeys_discovered_policy_and_removal_stays_available() {
    let (key, mut composers, _) = loaded();
    let state = composers.states.get_mut(&key).unwrap();
    state.drafts.prompt = "  ".into();
    state.document = Some(SessionDraft::new(7, state.drafts.clone(), vec![]));
    let mut snapshot = test_snapshot(&key);
    assert!(composers.view(&snapshot, Some(&service(&key))).sendable);
    snapshot.settings.session_settings_required = true;
    let blocked = composers.view(&snapshot, Some(&service(&key)));
    assert!(!blocked.sendable);
    assert!(blocked.removable);
    assert!(blocked.status.contains("DiscoveryRequired"));
    composers
        .remove_attachment(removal(&key, &blocked, 0))
        .unwrap();
    assert_eq!(
        composers.states[&key].drafts.prompt_images,
        vec![image(); 2]
    );
}

#[test]
fn frozen_payload_keeps_ordered_encoded_bytes_not_preview_or_trimmed_caption() {
    let (key, mut composers, _) = loaded();
    let state = composers.states.get_mut(&key).unwrap();
    state.drafts.prompt_images[1].data = "Yg==".into();
    state.drafts.prompt_images[2].mime_type = "image/jpeg".into();
    state.document = Some(SessionDraft::new(7, state.drafts.clone(), vec![]));
    let view = composers.view(&test_snapshot(&key), Some(&service(&key)));
    let frozen = intent(&key, &view);
    let Command::PromptWithImages { images, text, .. } = frozen.command() else {
        panic!("image command")
    };
    assert_eq!(text, "  original caption\n");
    assert_eq!(
        images
            .iter()
            .map(|image| image.data.as_ref())
            .collect::<Vec<_>>(),
        vec!["YQ==", "Yg==", "YQ=="]
    );
    assert_eq!(images[2].mime_type, "image/jpeg");
    assert_eq!(images, view.images);
}

#[test]
fn invalid_delivered_wire_identity_retains_original_after_remove_tick_and_observation_replacement()
{
    let (key, mut composers, disk_receiver) = loaded();
    let snapshot = test_snapshot(&key);
    // Distinct bytes within an otherwise duplicate-bearing persisted payload
    // make both sequence and occurrence custody observable.
    let state = composers.states.get_mut(&key).unwrap();
    state.drafts.prompt_images[1].data = "Yg==".into();
    state.document = Some(SessionDraft::new(7, state.drafts.clone(), vec![]));
    let before = composers.view(&snapshot, Some(&service(&key)));
    assert!(before.sendable);
    let frozen = intent(&key, &before);
    let occurrences = frozen.occurrences.clone();
    let (queue, receiver) = RequestQueue::<(), CommandResult>::bounded(
        service(&key),
        std::num::NonZeroUsize::new(2).unwrap(),
    );
    let handle = queue.submit(()).unwrap();
    let id = handle.id().clone();
    let request = receiver.try_recv().unwrap();
    assert!(request.completion.begin_execution().unwrap());
    composers.states.get_mut(&key).unwrap().send = Some(PendingSend {
        handle,
        intent: frozen,
        terminal: false,
    });

    let receipt = DeliveryReceipt {
        request: id.clone(),
        lease: octarium_api::identity::RuntimeLease {
            service: service(&key),
            session: key.clone(),
            generation: 1,
        },
        prompt_version: Some(1),
    };
    let mut wire_receipt = octarium_wire::WireDeliveryReceipt::from(&receipt);
    wire_receipt.lease.service.backend.value.clear();
    let wire_result = octarium_wire::WireCommandResult::Delivered(wire_receipt);
    // The received Completed body deserializes, but API identity validation
    // fails exactly as RemoteBackend::execute_command does after the response.
    let body = serde_json::to_value(wire_result).unwrap();
    let completed: octarium_wire::WireCommandResult = serde_json::from_value(body).unwrap();
    let converted = completed.to_api().map_err(|error| error.to_api());
    assert_eq!(
        converted.as_ref().unwrap_err().code,
        ErrorCode::InvalidInput
    );
    request.completion.complete(converted).unwrap();
    assert!(composers.states.get_mut(&key).unwrap().poll_send());
    {
        let state = &composers.states[&key];
        assert!(state.uncertain);
        let original = state
            .send
            .as_ref()
            .expect("malformed success retains original");
        assert!(original.terminal);
        assert_eq!(original.handle.id(), &id);
    }
    let blocked = composers.view(&snapshot, Some(&service(&key)));
    assert!(blocked.pending);
    assert!(!blocked.sendable);
    assert!(
        intent(&key, &before)
            .validate(&snapshot, &service(&key), &blocked)
            .is_err()
    );

    composers
        .remove_attachment(removal(&key, &before, 1))
        .unwrap();
    // Confirm the local removal durably, so dirty-draft gating cannot mask
    // accidental reopening of Send after the unknown original outcome.
    composers.tick();
    let disk = disk_receiver.try_recv().unwrap();
    assert!(disk.completion.begin_execution().unwrap());
    disk.completion
        .complete(Ok(SessionDraft::new(
            8,
            disk.payload.drafts().clone(),
            disk.payload.imported().to_vec(),
        )))
        .unwrap();
    composers.tick();
    assert!(composers.states[&key].settled());
    let mut replacement = snapshot.clone();
    replacement.generation = Some(2);
    replacement.opening.as_mut().unwrap().incarnation += 1;
    let mut replacement_service = service(&key);
    replacement_service.epoch += 1;
    assert!(composers.fence_context(&replacement, Some(&replacement_service)));
    assert!(!composers.reconcile(&replacement, Some(&replacement_service), false));
    // Model a successfully reopened observation, independently of old Send.
    composers.states.get_mut(&key).unwrap().opened = Some(replacement_service.clone());
    for _ in 0..3 {
        composers.tick();
    }
    let after = composers.view(&replacement, Some(&replacement_service));
    assert_eq!(after.durable_revision, Some(8));
    assert!(after.pending);
    assert!(!after.sendable);
    let mut resubmission = intent(&key, &after);
    resubmission.service = replacement_service.clone();
    resubmission.generation = replacement.generation;
    resubmission.incarnation = replacement
        .opening
        .as_ref()
        .map(|opening| opening.incarnation);
    assert!(
        resubmission
            .validate(&replacement, &replacement_service, &after)
            .is_err()
    );
    let state = &composers.states[&key];
    assert!(state.uncertain);
    let original = state.send.as_ref().unwrap();
    assert!(original.terminal);
    assert_eq!(original.handle.id(), &id);
    assert_eq!(original.intent.text, before.text);
    assert_eq!(original.intent.images, before.images);
    assert_eq!(original.intent.occurrences, occurrences);
    assert_eq!(original.intent.binding, before.binding);
    assert_eq!(original.intent.restoration, before.restoration);
    assert_eq!(original.intent.durable_revision, 7);
    assert_eq!(after.images.len(), 2);
    assert!(receiver.try_recv().is_err());
}

#[test]
fn explicit_rejected_receipt_still_allows_later_explicit_send() {
    let (key, mut composers, _) = loaded();
    let snapshot = test_snapshot(&key);
    let before = composers.view(&snapshot, Some(&service(&key)));
    let (queue, receiver) = RequestQueue::<(), CommandResult>::bounded(
        service(&key),
        std::num::NonZeroUsize::new(2).unwrap(),
    );
    let handle = queue.submit(()).unwrap();
    let request = receiver.try_recv().unwrap();
    assert!(request.completion.begin_execution().unwrap());
    composers.states.get_mut(&key).unwrap().send = Some(PendingSend {
        handle,
        intent: intent(&key, &before),
        terminal: false,
    });
    let definitive = octarium_wire::WireBackendError::new(
        octarium_wire::WireErrorCode::Rejected,
        "explicit refusal",
    )
    .to_api();
    request.completion.complete(Err(definitive)).unwrap();
    assert!(composers.states.get_mut(&key).unwrap().poll_send());
    let state = &composers.states[&key];
    assert!(!state.uncertain);
    assert!(state.send.is_none());
    assert_eq!(state.drafts.prompt, before.text);
    assert_eq!(state.drafts.prompt_images, before.images);
    let after = composers.view(&snapshot, Some(&service(&key)));
    assert!(after.sendable);
    assert!(!after.pending);
    assert!(
        intent(&key, &after)
            .validate(&snapshot, &service(&key), &after)
            .is_ok()
    );
    assert!(receiver.try_recv().is_err()); // no automatic replay of refusal either
}
