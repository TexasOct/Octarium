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
    SubscriptionPatchState,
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
fn session_subscriptions_receive_their_workspace_release() {
    let before = snapshot();
    let resources = vec![WireSubscriptionResource::Session(WireSessionKey::from(
        &before.key,
    ))];
    let event = BackendEvent::WorkspaceReleased(before.key.workspace.clone());
    assert!(backend_event_requested(&resources, &event));
    assert!(event_requested(&resources, &wire_event(event).unwrap()));
}
