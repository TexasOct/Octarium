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
        op.levels_done = true;
        s.finish_if_ready();
        assert!(s.uncertain());
        s.operation.as_mut().unwrap().history_done = true;
        s.finish_if_ready();
        assert!(s.failure.is_none());
        assert!(s.recovery_context.is_none());
    }
}
#[test]
fn synchronization_accounts_for_all_three_outcomes_and_exit_is_honest() {
    let mut s = SessionSettings::default();
    let first = s.begin(SettingsStage::Synchronizing, Instant::now());
    let op = s.operation.as_mut().unwrap();
    op.state_done = true;
    op.history_done = true;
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
        recorded: Some(minipi_agent_protocol::RecordedSelection {
            model: Some(minipi_agent_protocol::ModelIdentity {
                provider: "removed".into(),
                id: "old".into(),
            }),
            thinking: Some(minipi_agent_protocol::ThinkingLevel::High),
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

#[test]
fn unreadable_catalog_leaves_saved_startup_resolution_to_pi() {
    let mut s = SessionSettings {
        recorded: Some(minipi_agent_protocol::RecordedSelection {
            model: Some(minipi_agent_protocol::ModelIdentity {
                provider: "physical".into(),
                id: "answer".into(),
            }),
            preceding_model_change: Some(minipi_agent_protocol::ModelIdentity {
                provider: "router".into(),
                id: "auto".into(),
            }),
            thinking: Some(minipi_agent_protocol::ThinkingLevel::High),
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
        Some(minipi_agent_protocol::ThinkingLevel::Max)
    );
}
