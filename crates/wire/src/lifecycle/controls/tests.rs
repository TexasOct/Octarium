use octarium_api::{
    BackendId, ServiceId, SessionKey, WorkspaceKey,
    commands::{SessionSettingsFence, SettingsChange, SettingsIntent, ThinkingChoice},
    identity::RuntimeLease,
};
use octarium_domain::{SessionId, workspace::WorkspaceId};

use super::*;

#[test]
fn advertised_controls_round_trip_labels_metadata_and_exact_authority() {
    let key = SessionKey {
        workspace: WorkspaceKey {
            backend: BackendId::parse("local").unwrap(),
            workspace: WorkspaceId::parse("controls").unwrap(),
        },
        session: SessionId::new("session"),
    };
    let lease = RuntimeLease {
        service: ServiceId {
            backend: key.workspace.backend.clone(),
            epoch: 7,
        },
        session: key.clone(),
        generation: 2,
    };
    let action = SettingAction::Settings(SettingsIntent::Fenced {
        fence: SessionSettingsFence::new(lease, 91),
        change: SettingsChange::Thinking(ThinkingChoice("opaque-level".into())),
    });
    let mut choice = SettingChoice::new("backend-row-id", "Backend label, not the value", action);
    choice.tooltip = Some("Hover-only description".into());
    choice.aria_label = Some("Backend accessible name".into());
    choice.group = Some("Backend group".into());
    choice.selected = true;
    let mut controls = SettingsControls::default();
    controls.thinking = Some(SettingControl::new(
        "Backend label, not the value",
        true,
        vec![choice],
    ));
    controls.connect = Some(SettingConnection::new(
        SettingAction::EnsureRuntime { session: key },
        true,
        false,
        None,
    ));
    controls.refresh = Some(SettingsIntent::Refresh);
    let wire = WireSettingsControls::try_from(&controls).unwrap();
    let json = serde_json::to_value(&wire).unwrap();
    assert_eq!(json["thinking"]["choices"][0]["action"]["kind"], "settings");
    assert_eq!(json["connect"]["action"]["kind"], "ensure_runtime");
    let decoded: WireSettingsControls = serde_json::from_value(json).unwrap();
    assert_eq!(decoded.to_api().unwrap(), controls);
}
