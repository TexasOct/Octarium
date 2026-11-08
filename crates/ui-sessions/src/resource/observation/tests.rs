use std::{num::NonZeroU64, path::PathBuf};

use octarium_api::{
    BackendError, BackendId, ErrorCode, ServiceId, SessionKey, WorkspaceKey,
    identity::{EditorTextVersion, EventCursor, RuntimeLease},
    snapshots::{EditorTextObservation, OpeningSnapshot, SessionSnapshot, SettingsSnapshot},
};

use crate::{
    domain::{
        ConversationState, RuntimeState, SessionId, SessionSummary, session::DraftMode,
        workspace::WorkspaceId,
    },
    resource::{ComposerMode, SessionResource, StoredRevision},
};

fn snapshot(revision: u64) -> (EventCursor, SessionSnapshot) {
    let backend = BackendId::parse("observation").unwrap();
    let service = ServiceId {
        backend: backend.clone(),
        epoch: 61,
    };
    let key = SessionKey {
        workspace: WorkspaceKey {
            backend,
            workspace: WorkspaceId::parse("workspace").unwrap(),
        },
        session: SessionId::new("parent"),
    };
    let summary = SessionSummary {
        id: key.session.clone(),
        session_file: None,
        workspace_root: PathBuf::from("/typed-project"),
        name: Some("original name".into()),
        name_display: None,
        first_message: None,
        last_activity: 7,
        runtime_state: RuntimeState::Idle,
        unread_activity: true,
    };
    let conversation = ConversationState::default();
    let cursor = EventCursor { service, revision };
    (
        cursor,
        SessionSnapshot {
            key,
            summary,
            opening: Some(OpeningSnapshot {
                incarnation: 1,
                history_loading: false,
                history_error: None,
                source_revision: 8,
            }),
            generation: Some(41),
            input_capabilities: None,
            permissions: Vec::new(),
            permission_timeout: None,
            commands: None,
            transition_prepared: false,
            extension_request_version: None,
            editor_text: None,
            queue: Vec::new(),
            queue_state: None,
            revision: 8,
            transcript: crate::domain::session::provenance::TranscriptSnapshot {
                sources: 8,
                stream: 12,
                active: None,
                retained: None,
                completed: Vec::new(),
            },
            conversation: (&conversation).into(),
            settings: SettingsSnapshot::default(),
            runtime: RuntimeState::Idle,
        },
    )
}

fn editor(snapshot: &mut SessionSnapshot, cursor: &EventCursor, version: u64, text: &str) {
    snapshot.editor_text = Some(EditorTextObservation {
        lease: RuntimeLease {
            service: cursor.service.clone(),
            session: snapshot.key.clone(),
            generation: 41,
        },
        version: EditorTextVersion::new(NonZeroU64::new(version).unwrap()),
        text: text.into(),
    });
}

#[test]
fn shared_observation_retains_identity_without_mutating_backend_summary() {
    let (cursor, snapshot) = snapshot(1);
    let snapshot = std::sync::Arc::new(snapshot);
    let mut resource = SessionResource::new(snapshot.summary.clone());
    resource.set_active(true);
    assert!(
        resource
            .adopt_typed_observation(cursor, snapshot.clone())
            .unwrap()
    );
    assert!(std::ptr::eq(
        resource.presentation.snapshot().unwrap(),
        snapshot.as_ref()
    ));
    assert!(snapshot.summary.unread_activity);
    assert!(!resource.summary().unread_activity);
    resource.set_active(false);
    resource.set_active(true);
    assert!(std::ptr::eq(
        resource.presentation.snapshot().unwrap(),
        snapshot.as_ref()
    ));
    assert!(snapshot.summary.unread_activity);
}

#[test]
fn observation_preserves_all_client_drafts_and_presentation_with_exact_transcript_stamps() {
    let (cursor, mut snapshot) = snapshot(1);
    let mut resource = SessionResource::new(snapshot.summary.clone());
    resource.set_active(true);
    resource.set_composer_mode(ComposerMode::FollowUp);
    resource.set_expanded("retained disclosure", true);
    resource.set_draft(DraftMode::Prompt, "unsubmitted prompt".into());
    resource.set_draft(DraftMode::Steer, "unsubmitted steer".into());
    resource.set_draft(DraftMode::FollowUp, "unsubmitted follow-up".into());
    let image = crate::domain::session::PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("retained.png".into()),
    };
    for slot in [DraftMode::Prompt, DraftMode::Steer, DraftMode::FollowUp] {
        resource.set_draft_images(slot, vec![image.clone()]);
    }
    snapshot.conversation.steering_queue = vec!["backend queued text".into()];
    assert!(resource.adopt_typed_observation(cursor, snapshot).unwrap());
    assert_eq!(resource.drafts().prompt, "unsubmitted prompt");
    assert_eq!(resource.drafts().steer, "unsubmitted steer");
    assert_eq!(resource.drafts().follow_up, "unsubmitted follow-up");
    assert_eq!(
        resource.conversation().unwrap().steering_queue,
        ["backend queued text"]
    );
    assert_eq!(resource.runtime_generation(), Some(41));
    assert!(resource.is_active());
    assert!(!resource.summary().unread_activity);
    assert_eq!(resource.composer_mode(), ComposerMode::FollowUp);
    assert!(resource.is_expanded("retained disclosure"));
    for slot in [DraftMode::Prompt, DraftMode::Steer, DraftMode::FollowUp] {
        assert_eq!(resource.draft_images(slot), std::slice::from_ref(&image));
        assert!(std::sync::Arc::ptr_eq(
            &resource.draft_images(slot)[0].data,
            &image.data
        ));
    }
    let read = resource.transcript_read().unwrap();
    assert!(read.sources.matches(&StoredRevision::Canonical(8)));
    assert!(read.stream.matches(&StoredRevision::Canonical(12)));
}

#[test]
fn draft_hydration_preserves_the_latest_editor_intent_in_both_event_orders() {
    use octarium_api::SessionDraft;
    use octarium_domain::{ConversationDrafts, session::PromptImage};

    for hydrate_first in [false, true] {
        for latest in ["latest editor text", ""] {
            let (cursor, mut observed) = snapshot(1);
            let mut resource = SessionResource::new(observed.summary.clone());
            resource.begin_draft_loading();
            let image = PromptImage {
                mime_type: "image/png".into(),
                data: "YWJj".into(),
                display_name: None,
            };
            let persisted = SessionDraft::new(
                3,
                ConversationDrafts {
                    prompt: "persisted prompt".into(),
                    steer: "persisted steer".into(),
                    follow_up: "persisted follow-up".into(),
                    prompt_images: vec![image.clone(), image.clone()],
                    ..Default::default()
                },
                Vec::new(),
            );
            if hydrate_first {
                resource.hydrate_drafts(&persisted);
            }
            for (version, text) in [(1, "first editor text"), (2, latest)] {
                let cursor = EventCursor {
                    revision: version,
                    ..cursor.clone()
                };
                editor(&mut observed, &cursor, version, text);
                resource
                    .adopt_typed_observation(cursor, observed.clone())
                    .unwrap();
            }
            if !hydrate_first {
                resource.hydrate_drafts(&persisted);
            }
            assert_eq!(resource.drafts().prompt, latest);
            assert_eq!(resource.drafts().steer, "persisted steer");
            assert_eq!(resource.drafts().follow_up, "persisted follow-up");
            assert_eq!(resource.drafts().prompt_images, vec![image.clone(), image]);
            resource.set_draft(DraftMode::Prompt, "later local edit".into());
            resource
                .adopt_typed_observation(
                    EventCursor {
                        revision: 3,
                        ..cursor.clone()
                    },
                    observed.clone(),
                )
                .unwrap();
            assert_eq!(resource.drafts().prompt, "later local edit");
            editor(&mut observed, &cursor, 1, "old editor text");
            resource
                .adopt_typed_observation(
                    EventCursor {
                        revision: 4,
                        ..cursor.clone()
                    },
                    observed.clone(),
                )
                .unwrap();
            assert_eq!(resource.drafts().prompt, "later local edit");
        }
    }
}

#[test]
fn editor_intent_is_consumed_once_even_after_edits_and_observed_clear_is_exact() {
    let (cursor, mut initial) = snapshot(1);
    let mut resource = SessionResource::new(initial.summary.clone());
    editor(&mut initial, &cursor, 1, "extension text");
    resource
        .adopt_typed_observation(cursor.clone(), initial.clone())
        .unwrap();
    assert_eq!(resource.drafts().prompt, "extension text");
    resource.set_draft(DraftMode::Prompt, "later user edit".into());
    let next = EventCursor {
        revision: 2,
        ..cursor.clone()
    };
    resource
        .adopt_typed_observation(next.clone(), initial.clone())
        .unwrap();
    assert_eq!(resource.drafts().prompt, "later user edit");
    editor(&mut initial, &next, 2, "");
    resource
        .adopt_typed_observation(
            EventCursor {
                revision: 3,
                ..next.clone()
            },
            initial.clone(),
        )
        .unwrap();
    assert_eq!(resource.drafts().prompt, "");
    resource.set_draft(DraftMode::Prompt, "edit after clear".into());
    assert!(
        !resource
            .adopt_typed_observation(next.clone(), initial.clone())
            .unwrap()
    );
    assert_eq!(resource.drafts().prompt, "edit after clear");
    initial.generation = None;
    initial.editor_text = None;
    initial.runtime = RuntimeState::Crashed {
        reason: "unexpected exit".into(),
    };
    resource
        .adopt_typed_observation(
            EventCursor {
                revision: 4,
                ..next
            },
            initial,
        )
        .unwrap();
    assert_eq!(resource.drafts().prompt, "edit after clear");
    assert_eq!(resource.runtime_generation(), None);
}

#[test]
fn foreign_lifetime_and_replacement_editor_lease_cannot_mutate_retained_state() {
    let (cursor, initial) = snapshot(1);
    let mut resource = SessionResource::new(initial.summary.clone());
    resource
        .adopt_typed_observation(cursor.clone(), initial.clone())
        .unwrap();
    resource.set_draft(DraftMode::Prompt, "protected draft".into());
    let mut next = EventCursor {
        revision: 2,
        ..cursor.clone()
    };
    next.service.epoch = 62;
    assert_eq!(
        resource
            .adopt_typed_observation(next, initial.clone())
            .unwrap_err()
            .code,
        ErrorCode::StaleService
    );
    let next = EventCursor {
        revision: 2,
        ..cursor
    };
    let mut replacement = initial.clone();
    editor(&mut replacement, &next, 1, "stale editor text");
    replacement.editor_text.as_mut().unwrap().lease.generation = 42;
    assert_eq!(
        resource
            .adopt_typed_observation(next.clone(), replacement)
            .unwrap_err()
            .code,
        ErrorCode::StaleGeneration
    );
    let mut regressed = initial;
    regressed.generation = Some(40);
    assert_eq!(
        resource
            .adopt_typed_observation(next, regressed)
            .unwrap_err()
            .code,
        ErrorCode::StaleGeneration
    );
    assert_eq!(resource.runtime_generation(), Some(41));
    assert_eq!(resource.drafts().prompt, "protected draft");
    assert_eq!(resource.presentation.cursor().unwrap().revision, 1);
    assert!(
        resource
            .transcript_read()
            .unwrap()
            .sources
            .matches(&StoredRevision::Canonical(8))
    );
}

#[test]
fn initial_loading_waits_for_history_and_catalog_then_stays_settled_during_later_work() {
    let (cursor, mut initial) = snapshot(1);
    let mut resource = SessionResource::new(initial.summary.clone());
    initial.opening.as_mut().unwrap().history_loading = true;
    initial.settings.catalog_loading = true;
    resource
        .adopt_typed_observation(cursor.clone(), initial.clone())
        .unwrap();
    assert!(!resource.typed_observation().unwrap().initial_ready);
    initial.settings.catalog_loading = false;
    resource
        .adopt_typed_observation(
            EventCursor {
                revision: 2,
                ..cursor.clone()
            },
            initial.clone(),
        )
        .unwrap();
    assert!(!resource.typed_observation().unwrap().initial_ready);
    initial.opening.as_mut().unwrap().history_loading = false;
    initial.opening.as_mut().unwrap().history_error = Some(BackendError::new(
        ErrorCode::ReadFailed,
        "missing history settles visibly",
    ));
    initial.settings.failure = Some(BackendError::new(
        ErrorCode::UnknownOutcome,
        "selection outcome uncertain",
    ));
    resource
        .adopt_typed_observation(
            EventCursor {
                revision: 3,
                ..cursor.clone()
            },
            initial.clone(),
        )
        .unwrap();
    assert!(resource.typed_observation().unwrap().initial_ready);
    assert_eq!(
        resource.settings().unwrap().failure.as_ref().unwrap().code,
        ErrorCode::UnknownOutcome
    );
    initial.settings.catalog_loading = true;
    initial.runtime = RuntimeState::Running;
    resource
        .adopt_typed_observation(
            EventCursor {
                revision: 4,
                ..cursor
            },
            initial,
        )
        .unwrap();
    assert!(resource.typed_observation().unwrap().initial_ready);
    assert_eq!(
        resource.settings().unwrap().failure.as_ref().unwrap().code,
        ErrorCode::UnknownOutcome
    );
}
