use std::time::Instant;

use super::{SessionSettings, SettingsFailureKind, SettingsStage};
#[test]
fn only_successful_explicit_current_context_recovers_uncertain_failure() {
    for kind in [
        SettingsFailureKind::Sync,
        SettingsFailureKind::UnknownOutcome,
    ] {
        let mut s = SessionSettings::default();
        s.fail(kind.clone(), "original accepted setter provenance");
        s.begin(SettingsStage::Synchronizing, Instant::now());
        s.arm_explicit_recovery();
        assert_eq!(s.failure.as_ref().unwrap().kind, kind);
        s.fail(SettingsFailureKind::Read, "failed recovery read");
        assert_eq!(
            s.failure.as_ref().unwrap().detail,
            "original accepted setter provenance"
        );
        // A background operation is not authorized to discharge recovery.
        s.begin(SettingsStage::Synchronizing, Instant::now());
        let op = s.operation.as_mut().unwrap();
        op.state_done = true;
        op.levels_done = true;
        op.history_done = true;
        s.finish_if_ready();
        assert!(s.uncertain());
        s.begin(SettingsStage::Synchronizing, Instant::now());
        s.arm_explicit_recovery();
        let op = s.operation.as_mut().unwrap();
        op.state_done = true;
        assert!(
            op.history_done,
            "ordinary recovery does not wait for history"
        );
        s.finish_if_ready();
        assert!(s.uncertain());
        s.operation.as_mut().unwrap().levels_done = true;
        s.finish_if_ready();
        assert!(s.failure.is_none());
        assert!(s.recovery_context.is_none());
    }
}
#[test]
fn attachment_synchronization_accounts_for_all_three_outcomes_and_exit_is_honest() {
    let mut s = SessionSettings::default();
    let first = s.begin(SettingsStage::Synchronizing, Instant::now());
    let op = s.operation.as_mut().unwrap();
    op.history_done = false; // Attachment explicitly requests the history fence.
    op.state_done = true;
    s.finish_if_ready();
    assert!(s.operation.is_some());
    s.operation.as_mut().unwrap().history_done = true;
    s.finish_if_ready();
    assert!(s.operation.is_some());
    s.operation.as_mut().unwrap().levels_done = true;
    s.finish_if_ready();
    assert!(s.operation.is_none());
    assert!(s.begin(SettingsStage::Setting, Instant::now()) > first);
    s.runtime_confirmed = true;
    s.invalidate_runtime();
    assert!(!s.runtime_confirmed);
    assert!(s.operation.is_none());
    assert_eq!(s.failure.unwrap().kind, SettingsFailureKind::UnknownOutcome);
}

#[test]
fn startup_keeps_the_resolved_snapshot_without_restoring_unavailable_recorded_fields() {
    let s = SessionSettings {
        recorded: Some(octarium_agent_protocol::RecordedSelection {
            model: Some(octarium_agent_protocol::ModelIdentity {
                provider: "removed".into(),
                id: "old".into(),
            }),
            thinking: Some(octarium_agent_protocol::ThinkingLevel::High),
            ..Default::default()
        }),
        local: Some(
            crate::test_support::decode_agent_selection(serde_json::json!({"sessionId":"s"}))
                .unwrap(),
        ),
        ..Default::default()
    };
    let selected = s.startup_selection();
    assert!(selected.model.is_none());
    assert!(selected.thinking.is_none());
}

fn discovered(revision: u64, model: &str) -> octarium_agent_protocol::SessionSelection {
    let model = octarium_agent_protocol::AvailableModel {
        provider: "session-only".into(),
        id: model.into(),
        name: model.into(),
        reasoning: true,
        metadata: Default::default(),
    };
    octarium_agent_protocol::SessionSelection {
        session_id: "remote".into(),
        model: Some(model.clone()),
        thinking_level: Some(octarium_agent_protocol::ThinkingLevel::from(
            "opaque-effort".to_string(),
        )),
        settings: Some(
            octarium_agent_protocol::SessionSettingsFacts::discovered(
                revision,
                vec![model],
                true,
                true,
            )
            .with_thinking_levels(vec![octarium_agent_protocol::ThinkingLevel::from(
                "opaque-effort".to_string(),
            )]),
        ),
        ..Default::default()
    }
}

#[test]
fn discovered_observations_replace_atomically_without_settlement_or_recovery() {
    let mut settings = SessionSettings::default();
    settings.fail(
        SettingsFailureKind::UnknownOutcome,
        "setter outcome unknown",
    );
    settings.begin(SettingsStage::Synchronizing, Instant::now());
    settings.arm_explicit_recovery();
    let current = discovered(4, "new");
    assert!(settings.accepts_selection(&current, true));
    settings.observe_selection(current.clone());
    assert_eq!(settings.models[0].id, "new");
    assert_eq!(settings.levels[0].as_str(), "opaque-effort");
    assert!(settings.catalog_loaded);
    assert!(settings.operation.is_some());
    assert!(settings.uncertain());
    assert!(!settings.accepts_selection(&discovered(3, "old"), false));
    assert!(!settings.accepts_selection(&current, true));
    assert!(settings.accepts_selection(&current, false));
    let operation = settings.operation.as_mut().unwrap();
    operation.state_done = true;
    operation.levels_done = true;
    operation.history_done = true;
    settings.finish_if_ready();
    assert!(settings.operation.is_none());
    assert!(
        settings.uncertain(),
        "cached discovery cannot discharge an unknown remote effect"
    );
    assert!(
        settings.startup_selection().is_empty(),
        "session-only opaque choices are not launch defaults"
    );
    settings.invalidate_runtime();
    assert!(settings.startup_selection().is_empty());
}

#[test]
fn unreadable_catalog_leaves_saved_startup_resolution_to_pi() {
    let mut s = SessionSettings {
        recorded: Some(octarium_agent_protocol::RecordedSelection {
            model: Some(octarium_agent_protocol::ModelIdentity {
                provider: "physical".into(),
                id: "answer".into(),
            }),
            preceding_model_change: Some(octarium_agent_protocol::ModelIdentity {
                provider: "router".into(),
                id: "auto".into(),
            }),
            thinking: Some(octarium_agent_protocol::ThinkingLevel::High),
            has_messages: true,
        }),
        catalog_error: Some("settings could not be read".into()),
        ..Default::default()
    };
    let selected = s.startup_selection();
    assert!(selected.model.is_none());
    assert!(selected.thinking.is_none());
    s.local = Some(crate::test_support::decode_agent_selection(serde_json::json!({
        "sessionId":"s","model":{"provider":"chosen","id":"local","name":"Local","reasoning":true},
        "thinkingLevel":"max"
    })).unwrap());
    let selected = s.startup_selection();
    assert_eq!(selected.model.unwrap().id, "local");
    assert_eq!(
        selected.thinking,
        Some(octarium_agent_protocol::ThinkingLevel::Max)
    );
}
