use octarium_api::{
    BackendId, SessionKey, WorkspaceKey,
    commands::{ModelChoice, ThinkingChoice},
    snapshots::{Selection, SessionCommandInventory, SessionSettingsAvailability},
};
use octarium_domain::{SessionId, workspace::WorkspaceId};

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

fn roundtrip(before: &SessionSnapshot, after: &SessionSnapshot) -> serde_json::Value {
    let update = WireSessionUpdate::between(before, after, 7).unwrap();
    let bytes = serde_json::to_vec(&update).unwrap();
    let decoded: WireSessionUpdate = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(decoded.apply(before).unwrap(), *after);
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn slash_update_contains_neither_settings_nor_history_and_can_clear_catalog() {
    let before = snapshot();
    let mut after = before.clone();
    after.commands = Some(SessionCommandInventory::new(1, vec![]));
    let encoded = roundtrip(&before, &after);
    assert_eq!(encoded["base_revision"], 7);
    assert!(encoded.get("settings").is_none());
    assert!(encoded.get("conversation").is_none());
    assert!(encoded.get("transcript").is_none());
    assert_eq!(encoded["fields"].as_object().unwrap().len(), 1);
    roundtrip(&after, &before);
}

#[test]
fn catalog_update_does_not_convert_unrelated_fields() {
    let mut before = snapshot();
    // Full summary conversion rejects this path. A catalog-only update must
    // never visit it, or rebuild the unchanged summary while applying the patch.
    before.summary.workspace_root = Default::default();
    let mut after = before.clone();
    after.commands = Some(SessionCommandInventory::new(1, vec![]));
    let encoded = roundtrip(&before, &after);
    assert!(encoded.get("settings").is_none());
}

#[test]
fn model_and_thinking_updates_do_not_resend_each_others_catalog_or_history() {
    let mut before = snapshot();
    before.settings.confirmed = Some(Selection {
        model: Some(ModelChoice {
            provider: "p".into(),
            id: "a".into(),
        }),
        thinking: Some(ThinkingChoice("high".into())),
        ..Default::default()
    });
    before.settings.session_settings = Some(
        SessionSettingsAvailability::new(1, true, true).with_choices(
            vec![octarium_domain::session::settings::SessionOptionChoice::new("a", "Model A")],
            vec![octarium_domain::session::settings::SessionOptionChoice::new("high", "High")],
        ),
    );
    let mut thinking = before.clone();
    thinking.settings.confirmed.as_mut().unwrap().thinking = Some(ThinkingChoice("low".into()));
    let availability = thinking.settings.session_settings.as_mut().unwrap();
    availability.revision = 2;
    availability.thinking_choices =
        vec![octarium_domain::session::settings::SessionOptionChoice::new("low", "Low")];
    let encoded = roundtrip(&before, &thinking);
    let text = encoded.to_string();
    for unrelated in [
        "\"model\"",
        "\"models\"",
        "model_choices",
        "selected_model",
        "commands",
        "conversation",
        "transcript",
    ] {
        assert!(
            !text.contains(unrelated),
            "unrelated field {unrelated}: {text}"
        );
    }
    let mut model = before.clone();
    model
        .settings
        .confirmed
        .as_mut()
        .unwrap()
        .model
        .as_mut()
        .unwrap()
        .id = "b".into();
    let encoded = roundtrip(&before, &model);
    let text = encoded.to_string();
    for unrelated in [
        "thinking",
        "levels",
        "commands",
        "conversation",
        "transcript",
    ] {
        assert!(
            !text.contains(unrelated),
            "unrelated field {unrelated}: {text}"
        );
    }
}

#[test]
fn history_update_preserves_settings_and_slash_inventory() {
    let mut before = snapshot();
    before.commands = Some(SessionCommandInventory::new(3, vec![]));
    let mut after = before.clone();
    after.conversation.current_model = Some("history-model".into());
    let encoded = roundtrip(&before, &after);
    assert!(encoded.get("conversation").is_some());
    assert!(encoded.get("settings").is_none());
    assert_eq!(encoded["fields"], serde_json::json!({}));
}

#[test]
fn mismatched_identity_and_missing_nested_baseline_are_rejected() {
    let before = snapshot();
    let mut after = before.clone();
    after.key.session = SessionId::new("other");
    assert!(WireSessionUpdate::between(&before, &after, 7).is_err());
    let mut update = WireSessionUpdate::between(&before, &before, 7).unwrap();
    update.key.session = "other".into();
    assert!(update.apply(&before).is_err());
    let mut populated = before.clone();
    populated.settings.confirmed = Some(Selection::default());
    let mut changed = populated.clone();
    changed.settings.confirmed.as_mut().unwrap().thinking = Some(ThinkingChoice("high".into()));
    let update = WireSessionUpdate::between(&populated, &changed, 7).unwrap();
    assert!(update.apply(&before).is_err());
}
