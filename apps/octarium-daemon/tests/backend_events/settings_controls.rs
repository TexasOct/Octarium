use octarium_api::{
    commands::{SessionSettingsFence, SettingsChange, SettingsIntent, ThinkingChoice},
    snapshots::{SettingAction, SettingsControls},
};

use super::*;

fn assert_inventory(controls: &SettingsControls, fixture: &Fixture) {
    let agent = controls.agent.as_ref().expect("a backend agent slot");
    assert_eq!(agent.value, "Fixture agent");
    assert!(agent.choices.iter().any(|choice| matches!(&choice.action, SettingAction::NewAgentSession { agent, .. } if agent == "fixture")));
    let model = controls.model.as_ref().expect("a backend model slot");
    assert_eq!(model.value, "Backend fixture model");
    let thinking = controls.thinking.as_ref().expect("a backend level slot");
    assert_eq!(thinking.value, "Backend fixture level");
    assert!(thinking.enabled);
    assert_eq!(thinking.choices[0].label, "Backend fixture level");
    assert_eq!(
        thinking.choices[0].action,
        SettingAction::Settings(SettingsIntent::Fenced {
            fence: SessionSettingsFence::new(fixture.lease.clone(), 19),
            change: SettingsChange::Thinking(ThinkingChoice("opaque-level".into())),
        })
    );
    let options = controls.options.as_ref().expect("a backend options slot");
    assert_eq!(options.choices[0].label, "Backend fixture choice");
    assert!(
        matches!(&options.choices[0].action, SettingAction::Settings(SettingsIntent::Fenced { change: SettingsChange::Option(value), .. }) if value.id == "opaque-option" && value.value == "new-value")
    );
}

#[test]
fn session_settings_inventory_crosses_real_socket_in_events_queries_and_resnapshots() {
    let temp = tempfile::tempdir().unwrap();
    let fixture = open_fixture_with_environment(
        temp.path(),
        "settings-controls",
        &[("OCTARIUM_DAEMON_FIXTURE_SETTINGS", "1")],
    );
    let backend = fixture.remote.backend();
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        match fixture.subscription.subscription.try_poll() {
            Ok(SubscriptionPoll::Event(event)) => {
                if let BackendEvent::SessionChanged(snapshot) = event.value
                    && snapshot.key == fixture.session
                    && snapshot.settings.controls.options.is_some()
                    && !snapshot.settings.pending
                    && snapshot.settings.operation.is_none()
                    && !snapshot.settings.catalog_loading
                {
                    assert_inventory(&snapshot.settings.controls, &fixture);
                    break;
                }
            }
            Ok(SubscriptionPoll::ResyncRequired { .. }) => {
                panic!("a tiny settings fixture should not overflow")
            }
            Ok(SubscriptionPoll::Closed) => panic!("the settings subscription closed"),
            Ok(SubscriptionPoll::Empty) => thread::sleep(Duration::from_millis(5)),
            Err(error) if error.code == ErrorCode::Busy => thread::sleep(Duration::from_millis(5)),
            Err(error) => panic!("settings event failed: {error}"),
        }
        assert!(
            Instant::now() < deadline,
            "settings controls never reached the client event stream"
        );
    }
    let result = wait(
        backend
            .query(Query::Session {
                session: fixture.session.clone(),
            })
            .unwrap(),
    )
    .unwrap();
    let QueryResult::Session(snapshot) = result else {
        panic!("expected a session snapshot")
    };
    assert_inventory(&snapshot.settings.controls, &fixture);
    let fresh = backend
        .snapshot_subscribe(
            vec![octarium_api::identity::ResourceKey::Session(
                fixture.session.clone(),
            )],
            None,
        )
        .unwrap();
    let snapshot = fresh
        .snapshot
        .sessions
        .iter()
        .find(|snapshot| snapshot.key == fixture.session)
        .unwrap();
    assert_inventory(&snapshot.settings.controls, &fixture);
}
