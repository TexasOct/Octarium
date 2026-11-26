use octarium_api::{
    BackendId, ServiceId, SessionKey, WorkspaceKey,
    commands::ModelChoice,
    identity::RuntimeLease,
    snapshots::{AgentOption, ModelOption, Selection, SessionSettingsAvailability},
};
use octarium_domain::{
    SessionId,
    session::settings::{SessionOption, SessionOptionChoice},
    workspace::{ProjectId, WorkspaceId},
};

use super::*;

fn key() -> SessionKey {
    SessionKey {
        workspace: WorkspaceKey {
            backend: BackendId::parse("local").unwrap(),
            workspace: WorkspaceId::parse("controls").unwrap(),
        },
        session: SessionId::new("session"),
    }
}

fn settings(key: &SessionKey) -> SettingsSnapshot {
    let model = ModelChoice {
        provider: "unfamiliar-provider".into(),
        id: "opaque/model".into(),
    };
    SettingsSnapshot {
        agent: Some("unfamiliar-agent".into()),
        project: Some(ProjectId::from_persisted_path(std::path::Path::new("/project")).unwrap()),
        agents: vec![AgentOption::new(
            "unfamiliar-agent",
            "Backend agent name",
            true,
            None,
        )],
        confirmed_lease: Some(RuntimeLease {
            service: ServiceId {
                backend: key.workspace.backend.clone(),
                epoch: 8,
            },
            session: key.clone(),
            generation: 3,
        }),
        confirmed: Some(Selection {
            model: Some(model.clone()),
            thinking: Some(ThinkingChoice("opaque-level".into())),
            ..Default::default()
        }),
        models: vec![ModelOption {
            supports_image_input: false,
            identity: model,
            name: "Backend model name".into(),
            reasoning: true,
            context_window: None,
            levels: Vec::new(),
        }],
        levels: vec![ThinkingChoice("opaque-level".into())],
        session_settings: Some(
            SessionSettingsAvailability::new(41, true, true)
                .with_choices(
                    Vec::new(),
                    vec![
                        SessionOptionChoice::new("opaque-level", "Backend level label")
                            .with_details(Some("Hover explanation".into()), None),
                    ],
                )
                .with_options(vec![SessionOption::new(
                    "opaque-option",
                    "Backend option label",
                    "opaque-current",
                    vec![SessionOptionChoice::new(
                        "opaque-next",
                        "Backend choice label",
                    )],
                )]),
        ),
        ..Default::default()
    }
}

#[test]
fn live_inventory_preserves_opaque_values_labels_and_original_fences() {
    let key = key();
    let mut settings = settings(&key);
    project_settings_controls(&mut settings, None, None, &key, true, false);
    let controls = &settings.controls;
    assert_eq!(controls.agent.as_ref().unwrap().value, "Backend agent name");
    assert_eq!(controls.model.as_ref().unwrap().value, "Backend model name");
    let thinking = controls.thinking.as_ref().unwrap();
    assert_eq!(thinking.value, "Backend level label");
    assert_eq!(
        thinking.choices[0].tooltip.as_deref(),
        Some("Hover explanation")
    );
    assert!(thinking.choices[0].description.is_none());
    let expected = SettingsIntent::Fenced {
        fence: SessionSettingsFence::new(settings.confirmed_lease.clone().unwrap(), 41),
        change: SettingsChange::Thinking(ThinkingChoice("opaque-level".into())),
    };
    assert_eq!(
        thinking.choices[0].action,
        SettingAction::Settings(expected)
    );
    let options = controls.options.as_ref().unwrap();
    assert_eq!(options.choices[0].label, "Backend choice label");
    assert!(
        matches!(&options.choices[0].action, SettingAction::Settings(SettingsIntent::Fenced { change: SettingsChange::Option(change), .. }) if change.id == "opaque-option" && change.value == "opaque-next")
    );
    settings.pending = true;
    project_settings_controls(&mut settings, None, None, &key, true, false);
    assert!(!settings.controls.model.as_ref().unwrap().enabled);
    assert!(!settings.controls.thinking.as_ref().unwrap().enabled);
    assert!(!settings.controls.options.as_ref().unwrap().enabled);
}

#[test]
fn current_model_label_and_same_agent_eligibility_are_backend_owned() {
    let key = key();
    let mut settings = settings(&key);
    settings.session_settings.as_mut().unwrap().model_choices = vec![SessionOptionChoice::new(
        "opaque/model",
        "Advertised current model",
    )];
    project_settings_controls(&mut settings, None, None, &key, true, false);
    let model = settings.controls.model.as_ref().unwrap();
    assert_eq!(model.value, "Advertised current model");
    assert_eq!(model.choices[0].label, model.value);
    assert!(!settings.controls.agent.as_ref().unwrap().choices[0].enabled);
}

#[test]
fn disconnected_inventory_advertises_explicit_connection_without_fabricated_choices() {
    let key = key();
    let mut settings = SettingsSnapshot {
        session_settings_required: true,
        ..Default::default()
    };
    project_settings_controls(&mut settings, None, None, &key, false, false);
    let connect = settings.controls.connect.as_ref().unwrap();
    assert!(connect.enabled);
    assert_eq!(
        connect.action,
        SettingAction::EnsureRuntime { session: key }
    );
    assert!(settings.controls.model.is_none());
    assert!(settings.controls.thinking.is_none());
    assert!(settings.controls.options.is_none());
}

#[test]
fn an_automatically_starting_session_reports_progress_instead_of_a_connect_action() {
    let key = key();
    let mut settings = SettingsSnapshot {
        session_settings_required: true,
        ..Default::default()
    };
    project_settings_controls(&mut settings, None, None, &key, false, true);
    let connect = settings.controls.connect.as_ref().unwrap();
    assert!(connect.loading);
    assert!(!connect.enabled);
    assert_eq!(
        connect.action,
        SettingAction::EnsureRuntime { session: key }
    );
}
