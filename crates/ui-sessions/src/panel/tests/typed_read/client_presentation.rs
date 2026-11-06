//! The future retained client state consumes actual public Backend observations.
use std::{sync::Arc, time::Instant};

use octarium_api::{
    Backend, Command, CommandResult, ErrorCode, Query, QueryResult, identity::EventCursor,
    snapshots::SessionSnapshot,
};
use octarium_pi::protocol::PiEvent;
use serde_json::json;

use super::{BOUND, Fixture, Presentation};
use crate::{
    domain::session::{
        DraftMode, PromptImage,
        message::{ContentBlock, MessageDelta, MessageRole, NormalizedMessage},
    },
    resource::{SessionsViewPolicy, client::ClientPresentation},
};

fn observe(fixture: &mut Fixture) -> (EventCursor, Arc<SessionSnapshot>) {
    fixture.observation()
}

fn wait_observation(
    fixture: &mut Fixture,
    ready: impl Fn(&SessionSnapshot) -> bool,
) -> (EventCursor, Arc<SessionSnapshot>) {
    let deadline = Instant::now() + BOUND;
    loop {
        let observation = observe(fixture);
        if ready(&observation.1) {
            return observation;
        }
        assert!(Instant::now() < deadline, "public observation deadline");
        std::thread::yield_now();
    }
}

fn attach(fixture: &mut Fixture) {
    let prompt = fixture
        .backend
        .command(Command::Prompt {
            session: fixture.key.clone(),
            text: "fixture prompt".into(),
            mode: octarium_api::commands::PromptMode::Prompt,
        })
        .unwrap();
    assert!(matches!(
        fixture.complete(&prompt),
        CommandResult::Delivered(_)
    ));
}

#[test]
fn client_presentation_owns_observation_buffers_and_independent_draft_images() {
    // This case owns buffers, not adapter contention. Keep only its jobs ordered.
    let mut fixture = Fixture::with_inline_jobs(true);
    fixture.open();
    let (cursor, snapshot) = observe(&mut fixture);
    let mut client = ClientPresentation::new(snapshot.summary.clone(), SessionsViewPolicy::Live);
    assert!(client.snapshot().is_none());
    assert!(client.transcript_read().is_none());
    assert!(client.cursor().is_none());
    assert!(!client.initial_ready());
    assert_eq!(client.summary().id, fixture.key.session);
    let image = PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("retained.png".into()),
    };
    for slot in [DraftMode::Prompt, DraftMode::Steer, DraftMode::FollowUp] {
        client
            .drafts_mut()
            .set_draft(slot, format!("unsubmitted {slot:?}\n\t"));
        client
            .drafts_mut()
            .set_draft_images(slot, vec![image.clone()]);
    }
    client.set_active(true);
    client.set_composer_mode(DraftMode::FollowUp);
    client.set_expanded("retained disclosure", true);
    let timeline = snapshot.conversation.timeline.as_ptr();
    let completed = snapshot.transcript.completed.as_ptr();
    assert!(
        client
            .adopt_typed_observation(cursor.clone(), snapshot)
            .unwrap()
    );
    assert_eq!(client.cursor(), Some(&cursor));
    assert!(client.is_active());
    assert!(!client.summary().unread_activity);
    assert_eq!(client.composer_mode(), DraftMode::FollowUp);
    assert!(client.is_expanded("retained disclosure"));
    assert!(client.initial_ready());
    for slot in [DraftMode::Prompt, DraftMode::Steer, DraftMode::FollowUp] {
        assert_eq!(
            client.drafts().draft(slot),
            format!("unsubmitted {slot:?}\n\t")
        );
        assert!(std::sync::Arc::ptr_eq(
            &client.drafts().draft_images(slot)[0].data,
            &image.data
        ));
    }
    let read = client.transcript_read().unwrap();
    assert_eq!(read.timeline.as_ptr(), timeline);
    assert_eq!(read.completed.as_ptr(), completed);
    let mut presentation = Presentation::default();
    presentation.update_read(read, |_, _| true);
    let rows = presentation.rows.clone();
    let counters = (
        presentation.committed_visits(),
        presentation.formatted_atoms(),
    );
    assert!(!presentation.update_read(client.transcript_read().unwrap(), |_, _| true));
    assert_eq!(presentation.rows, rows);
    assert_eq!(
        (
            presentation.committed_visits(),
            presentation.formatted_atoms()
        ),
        counters
    );
    assert_eq!(
        client.snapshot().unwrap().settings.context,
        fixture.snapshot().settings.context
    );
    client.set_active(false);
    client.set_expanded("retained disclosure", false);
    assert!(!client.is_active());
    assert!(!client.is_expanded("retained disclosure"));
    assert_eq!(fixture.trace.lock().unwrap().starts, 0);
    assert!(fixture.trace.lock().unwrap().commands.is_empty());
    assert_eq!(std::fs::read(&fixture.saved).unwrap(), fixture.bytes);
}

#[test]
fn client_presentation_preserves_sparse_stream_cache_and_completion_source_keys() {
    let mut fixture = Fixture::new();
    fixture.open();
    attach(&mut fixture);
    let (cursor, snapshot) = observe(&mut fixture);
    let mut client = ClientPresentation::new(snapshot.summary.clone(), SessionsViewPolicy::Live);
    client.adopt_typed_observation(cursor, snapshot).unwrap();
    let mut projection = Presentation::default();
    projection.update_read(client.transcript_read().unwrap(), |_, _| true);
    let visits = projection.committed_visits();
    let mut key = None;
    for (event, sparse) in [
        (
            PiEvent::MessageUpdate {
                delta: MessageDelta::Text {
                    index: 7,
                    delta: "中文 exact".into(),
                },
            },
            true,
        ),
        (
            PiEvent::MessageUpdate {
                delta: MessageDelta::Text {
                    index: 7,
                    delta: "\n\ttoken 🦀".into(),
                },
            },
            true,
        ),
        (
            PiEvent::MessageEnd {
                message: NormalizedMessage::new(
                    MessageRole::Assistant,
                    vec![ContentBlock::Text("中文 exact\n\ttoken 🦀".into())],
                    json!({"role":"assistant"}),
                ),
            },
            true,
        ),
        (
            PiEvent::MessageStart {
                message: NormalizedMessage::new(
                    MessageRole::Assistant,
                    vec![ContentBlock::Text("verified handoff".into())],
                    json!({"role":"assistant"}),
                ),
            },
            false,
        ),
        (
            PiEvent::MessageEnd {
                message: NormalizedMessage::new(
                    MessageRole::Assistant,
                    vec![ContentBlock::Text("verified handoff exact".into())],
                    json!({"role":"assistant"}),
                ),
            },
            false,
        ),
    ] {
        let stream = client.snapshot().unwrap().transcript.stream;
        fixture.event(event);
        let (cursor, snapshot) =
            wait_observation(&mut fixture, |snapshot| snapshot.transcript.stream > stream);
        let mut direct = Presentation::default();
        direct.update_read(
            crate::resource::TranscriptRead::from_snapshot(&snapshot),
            |_, _| true,
        );
        let streaming = snapshot.conversation.streaming.is_some();
        client.adopt_typed_observation(cursor, snapshot).unwrap();
        projection.update_read(client.transcript_read().unwrap(), |_, _| true);
        // Compare content/source topology with a fresh read, while the retained
        // projector additionally owns completion key transfers and its caches.
        assert_eq!(
            projection
                .rows
                .iter()
                .map(|row| &row.body)
                .collect::<Vec<_>>(),
            direct.rows.iter().map(|row| &row.body).collect::<Vec<_>>()
        );
        if streaming {
            if sparse {
                assert_eq!(projection.committed_visits(), visits);
                assert_eq!(
                    projection
                        .rows
                        .iter()
                        .rev()
                        .find(|row| !row.sources.is_empty())
                        .unwrap()
                        .sources[0]
                        .block_index,
                    7
                );
            }
            key = Some(
                projection
                    .rows
                    .iter()
                    .rev()
                    .find(|row| !row.sources.is_empty())
                    .unwrap()
                    .key,
            );
        } else if !sparse {
            assert!(!client.snapshot().unwrap().transcript.completed.is_empty());
            let (row, _) = projection
                .source_location(
                    client.snapshot().unwrap().conversation.timeline.len() - 1,
                    0,
                )
                .expect("completed final source is reachable");
            assert_eq!(Some(projection.rows[row].key), key);
        } else {
            // Sparse index7 does not prove dense final index0 correspondence.
            assert!(client.snapshot().unwrap().transcript.completed.is_empty());
        }
    }
    assert_eq!(fixture.trace.lock().unwrap().starts, 1);
    assert_eq!(std::fs::read(&fixture.saved).unwrap(), fixture.bytes);
}

#[test]
fn client_presentation_editor_versions_and_rejected_fences_preserve_local_edits() {
    // Version/fence adoption does not exercise opening-worker contention.
    // Keep its original requests ordered; held-reader tests stay threaded.
    let mut fixture = Fixture::with_inline_jobs(true);
    fixture.open();
    attach(&mut fixture);
    let (cursor, snapshot) = observe(&mut fixture);
    let mut client = ClientPresentation::new(snapshot.summary.clone(), SessionsViewPolicy::Live);
    client.adopt_typed_observation(cursor, snapshot).unwrap();
    client
        .drafts_mut()
        .set_draft(DraftMode::Steer, "independent steer".into());
    client
        .drafts_mut()
        .set_draft(DraftMode::FollowUp, "independent follow-up".into());
    for text in ["extension exact\n\t🦀", "extension exact\n\t🦀", ""] {
        let previous = client
            .snapshot()
            .unwrap()
            .editor_text
            .as_ref()
            .map(|editor| editor.version);
        fixture.event(PiEvent::ExtensionEditorText {
            text: text.into(),
            raw: json!({"method":"set_editor_text","text":text}),
        });
        let (cursor, snapshot) = wait_observation(&mut fixture, |snapshot| {
            snapshot
                .editor_text
                .as_ref()
                .is_some_and(|editor| Some(editor.version) != previous)
        });
        let old_transcript = format!("{:?}", client.snapshot().unwrap().transcript);
        let before = snapshot.clone();
        client
            .adopt_typed_observation(cursor.clone(), snapshot)
            .unwrap();
        assert_eq!(client.drafts().prompt, text);
        assert_eq!(
            format!("{:?}", client.snapshot().unwrap().transcript),
            old_transcript
        );
        client
            .drafts_mut()
            .set_draft(DraftMode::Prompt, "later user edit".into());
        assert!(
            !client
                .adopt_typed_observation(cursor.clone(), before.clone())
                .unwrap()
        );
        assert_eq!(client.drafts().prompt, "later user edit");
        let mut wrong = cursor.clone();
        wrong.service.epoch += 1;
        assert_eq!(
            client
                .adopt_typed_observation(wrong, before)
                .unwrap_err()
                .code,
            ErrorCode::StaleService
        );
        assert_eq!(client.cursor(), Some(&cursor));
    }
    // A genuine new publication retains the same editor version. It must not
    // replay editor text into the newer local Prompt draft.
    let previous = client.cursor().unwrap().revision;
    fixture.event(PiEvent::MessageUpdate {
        delta: MessageDelta::Text {
            index: 7,
            delta: "unrelated output".into(),
        },
    });
    let (cursor, snapshot) = wait_observation(&mut fixture, |snapshot| {
        snapshot.conversation.streaming.is_some()
    });
    assert!(cursor.revision > previous);
    let mut invalid = snapshot.clone();
    Arc::make_mut(&mut invalid)
        .editor_text
        .as_mut()
        .unwrap()
        .lease
        .generation += 1;
    assert_eq!(
        client
            .adopt_typed_observation(cursor.clone(), invalid)
            .unwrap_err()
            .code,
        ErrorCode::StaleGeneration
    );
    let mut invalid = snapshot.clone();
    Arc::make_mut(&mut invalid).editor_text = None;
    Arc::make_mut(&mut invalid).generation = Some(0);
    assert_eq!(
        client
            .adopt_typed_observation(cursor.clone(), invalid)
            .unwrap_err()
            .code,
        ErrorCode::StaleGeneration
    );
    let mut invalid = snapshot.clone();
    Arc::make_mut(&mut invalid).summary.id = crate::domain::SessionId::new("foreign");
    assert_eq!(
        client
            .adopt_typed_observation(cursor.clone(), invalid)
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );
    let mut invalid = snapshot.clone();
    let mut confirmed = snapshot.editor_text.as_ref().unwrap().lease.clone();
    confirmed.generation += 1;
    Arc::make_mut(&mut invalid).settings.confirmed_lease = Some(confirmed);
    assert_eq!(
        client
            .adopt_typed_observation(cursor.clone(), invalid)
            .unwrap_err()
            .code,
        ErrorCode::StaleGeneration
    );
    assert!(client.adopt_typed_observation(cursor, snapshot).unwrap());
    assert_eq!(client.drafts().prompt, "later user edit");
    assert_eq!(client.drafts().steer, "independent steer");
    assert_eq!(client.drafts().follow_up, "independent follow-up");
    {
        let mut trace = fixture.trace.lock().unwrap();
        trace.running = false;
        trace.events.push(super::RuntimeEvent {
            observation: octarium_agent_protocol::AgentObservation::synthetic(),
            session_id: fixture.key.session.clone(),
            generation: 1,
            kind: super::RuntimeEventKind::Exited { code: None },
        });
    }
    let (cursor, snapshot) = wait_observation(&mut fixture, |snapshot| {
        snapshot.generation.is_none() && snapshot.editor_text.is_none()
    });
    client.adopt_typed_observation(cursor, snapshot).unwrap();
    assert_eq!(client.drafts().prompt, "later user edit");
    assert!(client.transcript_read().unwrap().active.is_none());
}

#[test]
fn client_presentation_initial_ready_uses_actual_held_history_and_catalog() {
    let mut fixture = Fixture::new();
    let discovery = fixture
        .backend
        .query(Query::DiscoverSessions {
            workspace: fixture.key.workspace.clone(),
        })
        .unwrap();
    assert!(matches!(
        fixture.complete(&discovery),
        QueryResult::Sessions(_)
    ));
    let open = fixture
        .backend
        .command(Command::OpenSession {
            session: fixture.key.clone(),
        })
        .unwrap();
    fixture.complete(&open);
    fixture.entered.recv_timeout(BOUND).unwrap();
    let (cursor, snapshot) = observe(&mut fixture);
    assert!(snapshot.settings.catalog_loading);
    let mut client = ClientPresentation::new(snapshot.summary.clone(), SessionsViewPolicy::Live);
    client.adopt_typed_observation(cursor, snapshot).unwrap();
    assert!(!client.initial_ready());
    drop(
        fixture
            .release
            .0
            .take()
            .map(|sender| super::Release(Some(sender))),
    );
    let (cursor, snapshot) = wait_observation(&mut fixture, |snapshot| {
        !snapshot.settings.catalog_loading
            && snapshot
                .opening
                .as_ref()
                .is_some_and(|opening| !opening.history_loading)
    });
    client.adopt_typed_observation(cursor, snapshot).unwrap();
    assert!(client.initial_ready());
    attach(&mut fixture);
    let (cursor, snapshot) = observe(&mut fixture);
    client.adopt_typed_observation(cursor, snapshot).unwrap();
    assert!(
        client.initial_ready(),
        "later runtime work cannot hide a revealed dock"
    );
}
