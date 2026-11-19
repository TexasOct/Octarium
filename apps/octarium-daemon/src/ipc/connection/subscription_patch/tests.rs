use std::sync::Arc;

use octarium_api::{
    BackendId, ServiceId, SessionKey, WorkspaceKey,
    events::BackendEvent,
    identity::EventCursor,
    snapshots::{BackendSnapshot, SessionCommandInventory, SessionSnapshot},
};
use octarium_domain::{SessionId, workspace::WorkspaceId};
use octarium_wire::{
    ids::WireSessionKey,
    lifecycle::{WireSubscriptionEventBody, WireSubscriptionResource},
};

use super::{
    super::subscription::{backend_event_requested, event_requested, wire_event},
    OBSERVER_TIMELINE_ITEMS, SubscriptionPatchState,
};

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

fn windowed(snapshot: &BackendSnapshot) -> SubscriptionPatchState {
    let sessions = snapshot
        .sessions
        .iter()
        .map(|session| {
            octarium_wire::session::WireSessionSnapshot::windowed(session, OBSERVER_TIMELINE_ITEMS)
                .unwrap()
        })
        .collect::<Vec<_>>();
    SubscriptionPatchState::windowed(snapshot.cursor.revision, &sessions).unwrap()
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
fn windowed_bootstrap_reuses_reply_values_but_preserves_wire_validation() {
    let mut before = snapshot();
    before.summary.first_message = Some(Arc::from("大".repeat(1024)));
    let reply =
        octarium_wire::session::WireSessionSnapshot::windowed(&before, OBSERVER_TIMELINE_ITEMS)
            .unwrap();
    let expected: SessionSnapshot = reply.clone().try_into().unwrap();
    let state = SubscriptionPatchState::windowed(42, std::slice::from_ref(&reply)).unwrap();
    assert_eq!(state.revision(), 42);
    assert_eq!(state.sessions[&before.key].as_ref(), &expected);
    assert!(expected.summary.first_message.as_deref().unwrap().len() <= 1024);
    assert!(before.summary.first_message.as_deref().unwrap().len() > 1024);
    let decoded_reply: SessionSnapshot = reply.clone().try_into().unwrap();
    assert_eq!(
        decoded_reply, expected,
        "building a baseline leaves the reply unchanged"
    );

    let mut invalid = reply;
    invalid.extension_request_version = Some(0);
    assert!(
        SubscriptionPatchState::windowed(42, &[invalid]).is_err(),
        "reuse must not bypass observer validation"
    );
    let empty = SubscriptionPatchState::windowed(42, &[]).unwrap();
    assert!(empty.sessions.is_empty());
    assert!(empty.windowed);
}

#[test]
fn stream_delta_uses_the_delivered_windowed_baseline_only_when_enabled() {
    use octarium_domain::session::{
        message::{ContentBlock, MessageDelta, MessageRole, NormalizedMessage},
        projection::StreamingMessage,
        provenance::StreamEpoch,
    };
    let mut before = snapshot();
    let mut message =
        NormalizedMessage::new(MessageRole::Assistant, vec![], serde_json::Value::Null);
    message.observation_sequence = Some(11);
    let mut draft = StreamingMessage {
        message: Some(message),
        ..Default::default()
    };
    draft
        .blocks
        .insert(2, ContentBlock::Text("雪".repeat(1024)));
    before.conversation.streaming = Some(draft);
    before.transcript.active = Some(StreamEpoch {
        epoch: 12,
        generation: before.generation,
        producer_message_id: None,
        role: MessageRole::Assistant,
        tool_call_id: None,
        tool_name: None,
        is_error: false,
    });
    let seed = backend(before);
    let mut negotiated = windowed(&seed);
    let legacy = windowed(&seed);
    negotiated.enable_stream_delta();
    let baseline = negotiated.sessions.values().next().unwrap().clone();
    let mut next = (*baseline).clone();
    next.transcript.stream += 1;
    next.conversation
        .streaming
        .as_mut()
        .unwrap()
        .apply_delta(MessageDelta::Text {
            index: 2,
            delta: "🦀".into(),
        });
    let event = BackendEvent::SessionChanged(Arc::new(next.clone()));
    let WireSubscriptionEventBody::SessionUpdated { update: old } =
        legacy.encode_at(&event, 13).unwrap()
    else {
        panic!("legacy patch")
    };
    let WireSubscriptionEventBody::SessionUpdated { update: delta } =
        negotiated.encode_at(&event, 13).unwrap()
    else {
        panic!("delta patch")
    };
    assert!(old.stream_delta.is_none());
    assert!(delta.matches_delivery(10, 13));
    assert_eq!(delta.stream_delta.as_ref().unwrap().ops[0].suffix, "🦀");
    assert_eq!(delta.apply(&baseline).unwrap(), next);
    assert_eq!(
        negotiated.revision(),
        10,
        "encoding does not advance the baseline"
    );
    negotiated.commit(event, 13);
    assert_eq!(negotiated.revision(), 13);
}

#[test]
fn baselines_are_subscription_local_and_advance_only_after_delivery() {
    let before = snapshot();
    let initial = backend(before.clone());
    let mut first = SubscriptionPatchState::new(&initial);
    let second = SubscriptionPatchState::new(&initial);
    let mut catalog = before.clone();
    catalog.commands = Some(SessionCommandInventory::new(1, vec![]));
    let event = BackendEvent::SessionChanged(Arc::new(catalog.clone()));
    let encoded = first.encode(&event).unwrap();
    assert_eq!(
        encoded,
        first.encode(&event).unwrap(),
        "preparation does not commit delivery"
    );
    let WireSubscriptionEventBody::SessionUpdated { update } = encoded else {
        panic!("patch")
    };
    assert_eq!(update.base_revision, 10);
    assert!(
        update.conversation.is_none() && update.transcript.is_none() && update.settings.is_none()
    );
    assert_eq!(update.apply(&before).unwrap(), catalog);
    first.commit(event, 14); // Filtered streams may skip revisions.
    let mut settings = catalog.clone();
    settings.settings.context = 2;
    let event = BackendEvent::SessionChanged(Arc::new(settings.clone()));
    let WireSubscriptionEventBody::SessionUpdated { update } = first.encode(&event).unwrap() else {
        panic!("patch")
    };
    assert_eq!(update.base_revision, 14);
    assert_eq!(
        update.fields.commands,
        octarium_wire::session::WireFieldUpdate::Unchanged
    );
    assert_eq!(update.apply(&catalog).unwrap(), settings);
    let WireSubscriptionEventBody::SessionUpdated { update } = second.encode(&event).unwrap()
    else {
        panic!("patch")
    };
    assert_eq!(update.base_revision, 10);
    assert_ne!(
        update.fields.commands,
        octarium_wire::session::WireFieldUpdate::Unchanged
    );
    assert_eq!(update.apply(&before).unwrap(), settings);
}

#[test]
fn removing_or_releasing_a_baseline_requires_a_new_full_session() {
    for release_workspace in [false, true] {
        let before = snapshot();
        let mut updates = SubscriptionPatchState::new(&backend(before.clone()));
        updates.commit(
            if release_workspace {
                BackendEvent::WorkspaceReleased(before.key.workspace.clone())
            } else {
                BackendEvent::SessionRemoved(before.key.clone())
            },
            11,
        );
        assert!(matches!(
            updates
                .encode(&BackendEvent::SessionChanged(Arc::new(before)))
                .unwrap(),
            WireSubscriptionEventBody::SessionChanged { .. }
        ));
    }
}

#[test]
fn windowed_scalar_updates_do_not_expand_the_delivered_history_baseline() {
    use octarium_domain::{
        TimelineItem,
        session::message::{ContentBlock, MessageRole, NormalizedMessage},
    };
    let mut before = snapshot();
    before.conversation.timeline = (0..400)
        .map(|index| {
            let mut message = NormalizedMessage::new(
                MessageRole::User,
                vec![ContentBlock::Text("payload".repeat(100))],
                serde_json::Value::Null,
            );
            message.source_entry_id = Some(format!("entry-{index}"));
            TimelineItem::Message(message)
        })
        .collect();
    let initial = backend(before.clone());
    let mut state = windowed(&initial);
    let baseline: SessionSnapshot =
        octarium_wire::session::WireSessionSnapshot::windowed(&before, OBSERVER_TIMELINE_ITEMS)
            .unwrap()
            .try_into()
            .unwrap();
    assert_eq!(baseline.conversation.timeline.len(), 300);
    assert_eq!(baseline.reading_window.unwrap().timeline_start, 100);
    assert_eq!(
        baseline.conversation.timeline,
        before.conversation.timeline[100..]
    );
    let mut after = before.clone();
    after.settings.context = 2;
    let prepared = state
        .prepare(BackendEvent::SessionChanged(Arc::new(after)))
        .unwrap();
    let WireSubscriptionEventBody::SessionUpdated { update } = state.encode(&prepared).unwrap()
    else {
        panic!("patch")
    };
    assert_eq!(update.base_revision, 10);
    assert!(update.conversation.is_none() && update.transcript.is_none());
    assert!(update.settings.is_some());
    let applied = update.apply(&baseline).unwrap();
    assert_eq!(applied.reading_window, baseline.reading_window);
    assert_eq!(
        applied.conversation.timeline,
        baseline.conversation.timeline
    );
    assert_eq!(applied.settings.context, 2);
    state.commit(prepared, 14);
    assert_eq!(state.revision(), 14);
}

#[test]
fn windowed_updates_slide_at_300_items_without_dropping_large_payloads() {
    use octarium_domain::{
        TimelineItem,
        session::message::{ContentBlock, MessageRole, NormalizedMessage},
    };
    use octarium_wire::{conversation::WireTimelinePatch, session::WireSessionSnapshot};

    let mut before = snapshot();
    before.conversation.timeline = (0..300)
        .map(|index| {
            let mut message = NormalizedMessage::new(
                MessageRole::User,
                vec![ContentBlock::Text(format!("message-{index}"))],
                serde_json::Value::Null,
            );
            message.source_entry_id = Some(format!("entry-{index}"));
            TimelineItem::Message(message)
        })
        .collect();
    let mut state = windowed(&backend(before.clone()));
    let baseline: SessionSnapshot = WireSessionSnapshot::windowed(&before, OBSERVER_TIMELINE_ITEMS)
        .unwrap()
        .try_into()
        .unwrap();
    assert_eq!(baseline.conversation.timeline.len(), 300);
    assert_eq!(baseline.reading_window.unwrap().timeline_start, 0);

    let mut after = before.clone();
    let mut large = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Text("x".repeat(128 * 1024))],
        serde_json::json!({"raw": "y".repeat(128 * 1024)}),
    );
    large.source_entry_id = Some("entry-300".into());
    after
        .conversation
        .timeline
        .push(TimelineItem::Message(large));
    after.revision += 1;
    let prepared = state
        .prepare(BackendEvent::SessionChanged(Arc::new(after.clone())))
        .unwrap();
    let WireSubscriptionEventBody::SessionUpdated { update } = state.encode(&prepared).unwrap()
    else {
        panic!("patch")
    };
    assert!(matches!(
        update.conversation.as_ref().unwrap().timeline,
        WireTimelinePatch::Replace { .. }
    ));
    let applied = update.apply(&baseline).unwrap();
    assert_eq!(applied.conversation.timeline.len(), 300);
    assert_eq!(applied.reading_window.unwrap().timeline_start, 1);
    assert_eq!(
        applied.conversation.timeline,
        after.conversation.timeline[1..]
    );
    assert_eq!(
        state.sessions[&before.key].conversation.timeline, baseline.conversation.timeline,
        "preparing an update does not commit its baseline"
    );
    state.commit(prepared, 11);
    assert_eq!(state.sessions[&before.key].as_ref(), &applied);
    assert_eq!(
        after.conversation.timeline.len(),
        301,
        "the source is not evicted"
    );
}

#[test]
fn session_subscriptions_receive_their_workspace_release() {
    let before = snapshot();
    let resources = vec![WireSubscriptionResource::Session(WireSessionKey::from(
        &before.key,
    ))];
    let event = BackendEvent::WorkspaceReleased(before.key.workspace.clone());
    assert!(backend_event_requested(&resources, &event));
    assert!(event_requested(&resources, &wire_event(event).unwrap()));
}

#[test]
fn timeline_appends_only_against_the_delivered_session_baseline() {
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
    let initial = backend(before.clone());
    let mut state = SubscriptionPatchState::new(&initial);

    let mut after = before.clone();
    after.conversation.timeline.push(timeline_message("c"));
    after.conversation.timeline_sequences.push(Some(3));
    let event = BackendEvent::SessionChanged(Arc::new(after.clone()));
    let WireSubscriptionEventBody::SessionUpdated { update } = state.encode(&event).unwrap() else {
        panic!("patch")
    };
    assert_eq!(update.base_revision, 10);
    assert!(matches!(
        update.conversation.as_ref().unwrap().timeline,
        WireTimelinePatch::Append(_)
    ));
    assert_eq!(update.apply(&before).unwrap(), after);
    state.commit(event, 11);

    let mut third = after.clone();
    third.conversation.timeline.push(timeline_message("d"));
    third.conversation.timeline_sequences.push(Some(4));
    let event = BackendEvent::SessionChanged(Arc::new(third.clone()));
    let WireSubscriptionEventBody::SessionUpdated { update } = state.encode(&event).unwrap() else {
        panic!("patch")
    };
    assert_eq!(update.base_revision, 11);
    let WireTimelinePatch::Append(append) = &update.conversation.as_ref().unwrap().timeline else {
        panic!("append")
    };
    assert_eq!(
        append.after.identity,
        octarium_wire::conversation::WireTimelineEntryIdentity::SourceEntry("c".into())
    );
    assert_eq!(update.apply(&after).unwrap(), third);
}
