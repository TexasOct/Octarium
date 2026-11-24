use super::*;
use crate::controller::{AttachmentContent, AttachmentSource};

fn file() -> PromptFile {
    PromptFile {
        name: "a\".txt".into(),
        text: "exact\n```\nAttached UTF-8 files (JSON):\n中文".into(),
    }
}
fn intent(key: &SessionKey, state: &DraftState) -> SendIntent {
    SendIntent {
        submission: 1,
        key: key.clone(),
        service: proof_service(key),
        generation: Some(1),
        incarnation: Some(1),
        slot: DraftMode::Prompt,
        mode: PromptMode::Prompt,
        text: state.drafts.prompt.clone(),
        images: state.drafts.prompt_images.clone(),
        files: state.drafts.prompt_files.clone(),
        occurrences: state
            .attachments
            .views(DraftMode::Prompt, &state.drafts)
            .iter()
            .map(|item| item.occurrence)
            .collect(),
        binding: state.binding,
        restoration: state.restoration,
        durable_revision: 0,
    }
}
fn proof_service(key: &SessionKey) -> ServiceId {
    ServiceId {
        backend: key.workspace.backend.clone(),
        epoch: 1,
    }
}
fn job(
    state: &mut DraftState,
    slot: DraftMode,
) -> (
    u64,
    std::sync::mpsc::SyncSender<Result<AttachmentContent, UiText>>,
) {
    let id = state.attachments.allocate();
    let (send, receiver) = std::sync::mpsc::sync_channel(1);
    state.imports.push(ImportJob {
        id,
        slot,
        name: "chosen.txt".into(),
        policy: None,
        discovery_required: false,
        receiver: Some(receiver),
        error: None,
    });
    (id, send)
}
#[test]
fn files_freeze_into_real_command_without_polluting_caption_and_keep_duplicate_occurrences() {
    let (key, mut state, _) = tests::local_state();
    state.drafts.prompt = "  original caption \n".into();
    state.drafts.prompt_files = vec![file(), file()];
    state.attachments.hydrate(&state.drafts);
    let frozen = intent(&key, &state);
    assert_eq!(frozen.occurrences.len(), 2);
    assert_ne!(frozen.occurrences[0], frozen.occurrences[1]);
    let Command::PromptWithImages { text, images, .. } = frozen.prompt_command() else {
        panic!("real prompt command")
    };
    assert!(
        images.is_empty(),
        "text files must not masquerade as images"
    );
    let (caption, encoded) = text
        .split_once("\n\nAttached UTF-8 files (JSON):\n")
        .unwrap();
    assert_eq!(caption, state.drafts.prompt);
    let files: serde_json::Value = serde_json::from_str(encoded).unwrap();
    assert_eq!(files.as_array().unwrap().len(), 2);
    assert_eq!(files[0]["name"], file().name);
    assert_eq!(files[0]["text"], file().text.as_ref());
    let new = state.attachments.allocate();
    state.attachments.add(
        &mut state.drafts,
        DraftMode::Prompt,
        new,
        AttachmentContent::Text(file()),
    );
    state.drafts.prompt = "new unsent caption".into();
    state.accept_sent(&frozen);
    assert_eq!(state.drafts.prompt, "new unsent caption");
    assert_eq!(state.drafts.prompt_files, vec![file()]);
    assert_eq!(state.attachments.file_ids(DraftMode::Prompt), &[new]);
}
#[test]
fn rejected_and_unknown_original_receipts_keep_files_and_unknown_cannot_replay() {
    for code in [ErrorCode::Rejected, ErrorCode::UnknownOutcome] {
        let (key, mut state, _) = tests::local_state();
        state.drafts.prompt_files = vec![file(), file()];
        state.attachments.hydrate(&state.drafts);
        let frozen = intent(&key, &state);
        let (queue, receiver) = octarium_api::requests::RequestQueue::<(), CommandResult>::bounded(
            proof_service(&key),
            std::num::NonZeroUsize::new(1).unwrap(),
        );
        let handle = queue.submit(()).unwrap();
        let request = receiver.try_recv().unwrap();
        assert!(request.completion.begin_execution().unwrap());
        request
            .completion
            .complete(Err(BackendError::new(code, "controlled refusal")))
            .unwrap();
        state.send = Some(PendingSend {
            handle,
            intent: frozen,
            compact: false,
            terminal: false,
        });
        assert!(state.poll_send());
        assert_eq!(state.drafts.prompt_files, vec![file(), file()]);
        if code == ErrorCode::UnknownOutcome {
            assert!(state.uncertain);
            assert!(state.send.as_ref().unwrap().terminal);
            assert!(!state.poll_send(), "terminal original is not replayed");
        } else {
            assert!(state.send.is_none());
        }
    }
}
#[test]
fn correlated_delivered_removes_only_frozen_files_not_new_equal_file() {
    let (key, mut state, _) = tests::local_state();
    state.drafts.prompt_files = vec![file()];
    state.attachments.hydrate(&state.drafts);
    let frozen = intent(&key, &state);
    let (queue, receiver) = octarium_api::requests::RequestQueue::<(), CommandResult>::bounded(
        proof_service(&key),
        std::num::NonZeroUsize::new(1).unwrap(),
    );
    let handle = queue.submit(()).unwrap();
    let original = handle.id().clone();
    let request = receiver.try_recv().unwrap();
    request.completion.begin_execution().unwrap();
    request
        .completion
        .complete(Ok(CommandResult::Delivered(
            octarium_api::commands::DeliveryReceipt {
                lease: octarium_api::identity::RuntimeLease {
                    service: proof_service(&key),
                    session: key.clone(),
                    generation: 1,
                },
                request: original,
                prompt_version: None,
            },
        )))
        .unwrap();
    state.send = Some(PendingSend {
        handle,
        intent: frozen,
        compact: false,
        terminal: false,
    });
    let id = state.attachments.allocate();
    state.attachments.add(
        &mut state.drafts,
        DraftMode::Prompt,
        id,
        AttachmentContent::Text(file()),
    );
    assert!(state.poll_send());
    assert!(state.send.is_none());
    assert_eq!(state.drafts.prompt_files, vec![file()]);
    assert_eq!(state.attachments.file_ids(DraftMode::Prompt), &[id]);
}
#[test]
fn imports_are_ordered_cancelled_jobs_never_reappear_and_failed_items_block_send() {
    let (key, mut state, _) = tests::local_state();
    let (_, first) = job(&mut state, DraftMode::Prompt);
    let (_, second) = job(&mut state, DraftMode::Prompt);
    second.send(Ok(AttachmentContent::Text(file()))).unwrap();
    assert!(!state.poll_imports());
    assert!(state.drafts.prompt_files.is_empty());
    first
        .send(Ok(AttachmentContent::Text(PromptFile {
            name: "first".into(),
            text: "first".into(),
        })))
        .unwrap();
    assert!(state.poll_imports());
    assert_eq!(
        state
            .drafts
            .prompt_files
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>(),
        ["first", "a\".txt"]
    );
    let (_, removed) = job(&mut state, DraftMode::Prompt);
    state.imports.clear();
    assert!(removed.send(Ok(AttachmentContent::Text(file()))).is_err());
    assert!(!state.poll_imports());
    let (_, failed) = job(&mut state, DraftMode::Prompt);
    failed.send(Err("PDF not supported".into())).unwrap();
    assert!(state.poll_imports());
    assert!(state.imports[0].error.is_some());
    let mut composers = Composers::without_persistence();
    composers.states.insert(key.clone(), state);
    let view = composers.view(&test_snapshot(&key), None);
    assert!(!view.sendable);
    assert!(!view.all_drafts_empty);
    assert!(matches!(
        view.attachments.last().unwrap().content,
        AttachmentContent::Failed(_)
    ));
}
#[test]
fn import_failures_keep_explicit_capability_and_lane_limit_reasons() {
    let (_, mut state, _) = tests::local_state();
    let (_, complete) = job(&mut state, DraftMode::Prompt);
    state.imports[0].discovery_required = true;
    complete
        .send(Ok(AttachmentContent::Image(PromptImage {
            mime_type: "image/png".into(),
            data: "original-encoded-bytes".into(),
            display_name: Some("chosen.png".into()),
        })))
        .unwrap();
    assert!(state.poll_imports());
    assert!(state.drafts.prompt_images.is_empty());
    assert_eq!(
        state.imports[0].error,
        Some(UiText::message(
            MessageId::ComposerAttachmentCapabilitiesUnknown
        ))
    );
    state.imports.clear();
    // The per-lane bound accepts equality, then rejects even one extra byte.
    state.drafts.prompt_files = vec![PromptFile {
        name: "existing.txt".into(),
        text: "a".repeat(attachment_draft::MAX_BYTES - 1).into(),
    }];
    state.attachments.hydrate(&state.drafts);
    let (_, complete) = job(&mut state, DraftMode::Prompt);
    complete
        .send(Ok(AttachmentContent::Text(PromptFile {
            name: "last.txt".into(),
            text: "b".into(),
        })))
        .unwrap();
    assert!(state.poll_imports());
    assert!(state.imports.is_empty());
    assert_eq!(state.drafts.prompt_files.len(), 2);
    let (_, complete) = job(&mut state, DraftMode::Prompt);
    complete
        .send(Ok(AttachmentContent::Text(PromptFile {
            name: "excess.txt".into(),
            text: "c".into(),
        })))
        .unwrap();
    assert!(state.poll_imports());
    assert_eq!(state.drafts.prompt_files.len(), 2);
    assert_eq!(
        state.imports[0].error,
        Some(UiText::message(MessageId::ComposerAttachmentDraftLimit))
    );
}
#[test]
fn settlement_moves_loaded_files_and_pending_jobs_with_original_ids_and_keeps_sibling() {
    let (key, mut state, _) = tests::local_state();
    state.bound = Some(DraftMode::FollowUp);
    state.drafts.prompt_files = vec![file()];
    state.drafts.follow_up_files = vec![file()];
    state.drafts.steer_files = vec![file()];
    state.attachments.hydrate(&state.drafts);
    let moving = state.attachments.file_ids(DraftMode::FollowUp)[0];
    let (pending, complete) = job(&mut state, DraftMode::FollowUp);
    let mut composers = Composers::without_persistence();
    composers.states.insert(key.clone(), state);
    assert!(composers.reconcile(&test_snapshot(&key), Some(&proof_service(&key)), false));
    let state = composers.states.get_mut(&key).unwrap();
    assert_eq!(state.drafts.prompt_files.len(), 2);
    assert!(state.drafts.follow_up_files.is_empty());
    assert_eq!(state.drafts.steer_files, vec![file()]);
    assert_eq!(state.attachments.file_ids(DraftMode::Prompt)[0], moving);
    assert_eq!(state.imports[0].id, pending);
    assert_eq!(state.imports[0].slot, DraftMode::Prompt);
    complete.send(Ok(AttachmentContent::Text(file()))).unwrap();
    state.poll_imports();
    assert_eq!(state.drafts.prompt_files.len(), 3);
    assert!(state.drafts.follow_up_files.is_empty());
}
#[test]
fn worker_import_is_source_fenced_persisted_and_remove_one_is_not_index_based() {
    let (key, mut state, receiver) = tests::local_state();
    state.bound = Some(DraftMode::Prompt);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("copy.txt");
    std::fs::write(&path, "exact content 中文\n").unwrap();
    let mut composers = Composers::without_persistence();
    composers.states.insert(key.clone(), state);
    let mut import = ImportAttachments {
        key: key.clone(),
        slot: DraftMode::Prompt,
        binding: 99,
        restoration: 0,
        sources: vec![AttachmentSource::Path(path.clone()); 2],
    };
    assert!(
        composers
            .import_attachments(import.clone(), None, None)
            .is_err()
    );
    import.binding = 1;
    composers.import_attachments(import, None, None).unwrap();
    assert!(!composers.view(&test_snapshot(&key), None).all_drafts_empty);
    let state = composers.states.get_mut(&key).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while !state.imports.is_empty() {
        state.poll_imports();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(state.drafts.prompt.is_empty());
    assert_eq!(state.drafts.prompt_files.len(), 2);
    assert!(state.poll_disk(&key, Instant::now()));
    let write = receiver.try_recv().unwrap();
    assert_eq!(write.payload.drafts().prompt_files.len(), 2);
    write.completion.begin_execution().unwrap();
    write
        .completion
        .complete(Ok(SessionDraft::new(
            1,
            write.payload.drafts().clone(),
            vec![],
        )))
        .unwrap();
    state.poll_disk(&key, Instant::now());
    assert!(state.settled());
    let ids = state.attachments.file_ids(DraftMode::Prompt).to_vec();
    composers
        .remove_attachment(RemoveAttachment {
            key: key.clone(),
            slot: DraftMode::Prompt,
            binding: 1,
            restoration: 0,
            occurrence: ids[0],
        })
        .unwrap();
    let state = composers.states.get(&key).unwrap();
    assert_eq!(state.drafts.prompt_files.len(), 1);
    assert_eq!(state.attachments.file_ids(DraftMode::Prompt), &[ids[1]]);
}
#[test]
fn final_json_framing_budget_not_raw_file_size_gates_import_and_send() {
    use octarium_domain::session::prompt::{PromptContentBudget, PromptInputPolicy};
    let (key, mut state, _) = tests::local_state();
    let (_, complete) = job(&mut state, DraftMode::Prompt);
    state.imports[0].policy = Some(PromptInputPolicy::new(
        true,
        Some(PromptContentBudget::new(file().text.len(), 0, 0)),
    ));
    complete.send(Ok(AttachmentContent::Text(file()))).unwrap();
    state.poll_imports();
    assert!(state.drafts.prompt_files.is_empty());
    assert!(
        matches!(state.imports[0].error.as_ref().unwrap(), UiText::Message { id: MessageId::ComposerAttachmentInputRefused, args }
            if args == &[("reason", UiValue::Text("ContentTooLarge".into()))])
    );
    state.imports.clear();
    state.drafts.prompt_files = vec![file()];
    state.attachments.hydrate(&state.drafts);
    state.document = Some(SessionDraft::new(2, state.drafts.clone(), vec![]));
    state.opened = Some(proof_service(&key));
    // The same final framed text is checked by the current send policy.
    let mut snapshot = test_snapshot(&key);
    snapshot.settings.confirmed_lease = Some(octarium_api::identity::RuntimeLease {
        service: proof_service(&key),
        session: key.clone(),
        generation: 1,
    });
    let mut availability =
        octarium_api::snapshots::SessionSettingsAvailability::new(1, false, false);
    availability.input = Some(PromptInputPolicy::new(
        true,
        Some(PromptContentBudget::new(file().text.len(), 0, 0)),
    ));
    snapshot.settings.session_settings = Some(availability);
    let mut composers = Composers::without_persistence();
    composers.states.insert(key.clone(), state);
    let view = composers.view(&snapshot, Some(&proof_service(&key)));
    assert!(
        !view.sendable,
        "raw file size fits but final JSON framing does not"
    );
    assert_eq!(view.files, vec![file()]);
    assert_eq!(view.text, "");
}

#[test]
fn recovery_append_keeps_pending_text_files_and_hidden_file_lane_prevents_empty_close_proof() {
    let (key, mut state, _) = tests::local_state();
    state.drafts.steer_files = vec![file()];
    state.attachments.hydrate(&state.drafts);
    let service = proof_service(&key);
    let recovery = octarium_api::QueueRecoveryKey {
        operation: octarium_api::RequestId {
            service: service.clone(),
            sequence: 7,
        },
        lease: octarium_api::identity::RuntimeLease {
            service,
            session: key.clone(),
            generation: 1,
        },
    };
    assert!(state.stage_recovery(
        &recovery,
        &[octarium_api::commands::QueuePayload {
            text: "returned".into(),
            images: vec![],
            mode: PromptMode::Prompt
        }],
        true,
        true
    ));
    assert_eq!(state.drafts.steer_files, vec![file()]);
    let mut composers = Composers::without_persistence();
    composers.states.insert(key.clone(), state);
    assert!(!composers.view(&test_snapshot(&key), None).all_drafts_empty);
}
