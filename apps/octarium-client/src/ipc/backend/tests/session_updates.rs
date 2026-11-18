use octarium_api::{
    BackendId, ServiceId, SessionKey, WorkspaceKey,
    identity::EventCursor,
    snapshots::{BackendSnapshot, SessionCommandInventory, SessionSnapshot},
};
use octarium_domain::{SessionId, workspace::WorkspaceId};
use octarium_wire::session::WireSessionUpdate;

use super::*;

fn snapshot() -> SessionSnapshot {
    let key = SessionKey {
        workspace: WorkspaceKey {
            backend: BackendId::parse("local").unwrap(),
            workspace: WorkspaceId::new(),
        },
        session: SessionId::new("session"),
    };
    SessionSnapshot {
        reading_window: None,
        read_state: Default::default(),
        summary: octarium_domain::SessionSummary {
            id: key.session.clone(),
            session_file: None,
            workspace_root: "/tmp/session-update".into(),
            name: None,
            name_display: None,
            first_message: None,
            last_activity: 0,
            runtime_state: octarium_domain::RuntimeState::Idle,
            unread_activity: false,
        },
        key,
        opening: None,
        generation: Some(1),
        input_capabilities: None,
        permissions: vec![],
        permission_timeout: None,
        commands: None,
        transition_prepared: false,
        extension_request_version: None,
        editor_text: None,
        revision: 1,
        transcript: Default::default(),
        conversation: (&octarium_domain::ConversationState::default()).into(),
        settings: Default::default(),
        runtime: octarium_domain::RuntimeState::Idle,
        queue: vec![],
        queue_state: None,
    }
}

fn backend(session: SessionSnapshot) -> BackendSnapshot {
    BackendSnapshot {
        cursor: EventCursor {
            service: ServiceId {
                backend: session.key.workspace.backend.clone(),
                epoch: 7,
            },
            revision: 10,
        },
        registry: Default::default(),
        sessions: vec![Arc::new(session)],
        terminal_agents: vec![],
        queue_recoveries: vec![],
    }
}

#[test]
fn partial_events_merge_without_losing_independent_state() {
    let before = snapshot();
    let mut cache = backend(before.clone());
    let mut after = before.clone();
    after.commands = Some(SessionCommandInventory::new(1, vec![]));
    let patch = WireSessionUpdate::between(&before, &after, 10).unwrap();
    assert!(matches!(
        apply_event(
            &mut cache,
            WireSubscriptionEventBody::SessionUpdated {
                update: Box::new(patch)
            }
        )
        .unwrap(),
        Some(BackendEvent::SessionChanged(_))
    ));
    assert_eq!(*cache.sessions[0], after);
    assert_eq!(
        cache.cursor.revision, 10,
        "only the caller commits the event cursor"
    );
    cache.cursor.revision = 14;
    let mut thinking = after.clone();
    thinking.settings.context = 3;
    let patch = WireSessionUpdate::between(&after, &thinking, 14).unwrap();
    apply_event(
        &mut cache,
        WireSubscriptionEventBody::SessionUpdated {
            update: Box::new(patch),
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(*cache.sessions[0], thinking);
}

#[test]
fn missing_or_wrong_cursor_baseline_requests_resync_without_mutation() {
    let before = snapshot();
    for missing in [false, true] {
        let mut cache = backend(before.clone());
        if missing {
            cache.sessions.clear();
        }
        let patch =
            WireSessionUpdate::between(&before, &before, if missing { 10 } else { 9 }).unwrap();
        assert!(
            apply_event(
                &mut cache,
                WireSubscriptionEventBody::SessionUpdated {
                    update: Box::new(patch)
                }
            )
            .unwrap()
            .is_none()
        );
        assert_eq!(cache.cursor.revision, 10);
        assert_eq!(cache.sessions.len(), usize::from(!missing));
        if !missing {
            assert_eq!(*cache.sessions[0], before);
        }
    }
}

#[test]
fn resubscription_cannot_mix_service_lifetimes_or_rewind_the_baseline() {
    let before = backend(snapshot());
    let mut fresh = before.clone();
    assert!(validate_fresh_snapshot(&before, &fresh).is_ok());
    fresh.cursor.revision = 9;
    assert!(validate_fresh_snapshot(&before, &fresh).is_err());
    fresh.cursor.revision = 11;
    fresh.cursor.service.epoch += 1;
    assert!(validate_fresh_snapshot(&before, &fresh).is_err());
}

#[test]
fn workspace_release_removes_cached_sessions() {
    let before = snapshot();
    let mut cache = backend(before.clone());
    apply_event(
        &mut cache,
        WireSubscriptionEventBody::WorkspaceReleased {
            workspace: WireWorkspaceKey::from(&before.key.workspace),
        },
    )
    .unwrap()
    .unwrap();
    assert!(cache.sessions.is_empty());
}

#[test]
fn conversation_timeline_append_merges_into_the_cached_session_and_rejects_bad_anchors() {
    use octarium_domain::{
        TimelineItem,
        session::message::{ContentBlock, MessageRole, NormalizedMessage},
    };
    use octarium_wire::conversation::WireTimelinePatch;

    fn timeline_message(id: &str) -> TimelineItem {
        let mut message = NormalizedMessage::new(
            MessageRole::Assistant,
            vec![ContentBlock::Text(id.into())],
            serde_json::json!({}),
        );
        message.source_entry_id = Some(id.into());
        TimelineItem::Message(message)
    }

    let mut before = snapshot();
    before.conversation.timeline = vec![timeline_message("a"), timeline_message("b")];
    before.conversation.timeline_sequences = vec![Some(1), Some(2)];
    let mut cache = backend(before.clone());

    let mut after = before.clone();
    after.conversation.timeline.push(timeline_message("c"));
    after.conversation.timeline_sequences.push(Some(3));
    let patch = WireSessionUpdate::between(&before, &after, 10).unwrap();
    assert!(matches!(
        patch.conversation.as_ref().unwrap().timeline,
        WireTimelinePatch::Append(_)
    ));
    assert!(
        apply_event(
            &mut cache,
            WireSubscriptionEventBody::SessionUpdated {
                update: Box::new(patch)
            }
        )
        .unwrap()
        .is_some()
    );
    assert_eq!(*cache.sessions[0], after);
    assert_eq!(cache.cursor.revision, 10);

    cache.cursor.revision = 11;
    let mut third = after.clone();
    third.conversation.timeline.push(timeline_message("d"));
    third.conversation.timeline_sequences.push(Some(4));
    let mut bad = WireSessionUpdate::between(&after, &third, 11).unwrap();
    let Some(conversation) = bad.conversation.as_mut() else {
        panic!("conversation patch")
    };
    let WireTimelinePatch::Append(append) = &mut conversation.timeline else {
        panic!("append")
    };
    append.after.sequence = 99;
    assert!(
        apply_event(
            &mut cache,
            WireSubscriptionEventBody::SessionUpdated {
                update: Box::new(bad)
            }
        )
        .is_err()
    );
    assert_eq!(
        *cache.sessions[0], after,
        "a rejected append must not mutate the cached baseline"
    );
    assert_eq!(cache.cursor.revision, 11);
}
