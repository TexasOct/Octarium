//! Agent capability facts control presence, not transient mutation readiness.
use octarium_agent_protocol::SessionSettingsFacts;
use octarium_domain::session::settings::SessionOption;

use super::*;

#[gpui_kit::test]
fn session_controls_follow_live_agent_facts_and_stay_visible_while_synchronizing(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.resource.attach_runtime(1).unwrap();
    source
        .resource
        .set_runtime_state(crate::domain::RuntimeState::Idle);
    source.session_settings_required = true;
    source.agent = Some("fixture-agent".into());
    source.agents = vec![octarium_api::snapshots::AgentOption::new(
        "fixture-agent",
        "Agent",
        true,
        None,
    )];
    let selection = super::super::decode_agent_selection(json!({
        "sessionId":"session-probe", "model":{"provider":"fixture","id":"m","name":"Model","reasoning":true},
        "thinkingLevel":"high"
    })).unwrap();
    source.resource.settings.levels_model = selection.model.as_ref().map(|model| model.identity());
    source.resource.settings.levels = vec![ThinkingLevel::High];
    source.resource.settings.models = vec![
        model("fixture", "m", "Model"),
        model("fixture", "other", "Other model"),
    ];
    source.resource.settings.runtime_confirmed = true;
    let intents = Rc::new(RefCell::new(Vec::new()));
    let received = intents.clone();
    panel.update(cx, |panel, _| {
        panel.set_settings_sink(Rc::new(move |_, intent, _| {
            received.borrow_mut().push(intent);
        }))
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("keep capability draft", cx));
    for (model, thinking, options) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
        (false, false, false),
        (true, true, true),
    ] {
        let mut selected = selection.clone();
        selected.settings = Some(
            SessionSettingsFacts::discovered(9, vec![], model, thinking).with_options(if options {
                vec![SessionOption::boolean("fast", "Fast", false)]
            } else {
                vec![]
            }),
        );
        source.resource.settings.confirmed = Some(selected);
        source.publish(&resource, cx);
        paint(&panel, cx);
        cx.update(|window, _| {
            assert!(window.try_find("session-agent").is_some());
            assert_eq!(window.try_find("session-model-context").is_some(), model);
            assert_eq!(
                window.try_find("session-thinking-level").is_some(),
                thinking
            );
            assert_eq!(
                window.try_find("session-thinking-divider").is_some(),
                model && thinking
            );
            assert_eq!(
                window.try_find("session-options-trigger").is_some(),
                options
            );
            assert!(window.try_find("session-settings-connect").is_none());
            assert!(
                window
                    .try_find("session-composer-additional-settings")
                    .is_none()
            );
        });
    }
    source.resource.settings.begin(
        octarium_sessions::SettingsStage::Synchronizing,
        std::time::Instant::now(),
    );
    source.publish(&resource, cx);
    paint(&panel, cx);
    // The model trigger intentionally remains inspectable during reads (its
    // catalog also owns loading/error feedback); mutation eligibility and every
    // offered choice are disabled independently of that trigger's chrome.
    cx.update(|window, _| {
        assert!(window.try_find("session-model-context").is_some());
        assert_eq!(window.find("session-thinking-level").disabled(), Some(true));
        assert!(window.try_find("session-options-trigger").is_some());
    });
    cx.update(|window, cx| window.click("session-model-context", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|window, cx| {
        window.find("session-model-option-7-fixture-other");
        window.click("session-model-option-7-fixture-other", cx);
    });
    cx.run_until_parked();
    paint(&panel, cx);
    assert!(
        intents.borrow().is_empty(),
        "synchronizing rejects the unselected model"
    );
    cx.update(|window, _| {
        window.find("session-model-popup");
    });
    cx.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            panel
                .model_picker
                .update(cx, |picker, cx| picker.close(window, cx))
        });
    });
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-options-trigger", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|window, cx| {
        window.find("session-option-4-fast-true");
        window.click("session-option-4-fast-true", cx);
    });
    cx.run_until_parked();
    paint(&panel, cx);
    assert!(intents.borrow().is_empty());
    assert!(
        panel.read_with(cx, |panel, _| panel.pending_settings.is_none()),
        "a blocked option cannot request confirmation"
    );
    cx.update(|window, _| {
        window.find("session-options-menu");
    });
    assert_eq!(visible_draft(&panel, cx), "keep capability draft");
}

#[gpui_kit::test]
fn disconnected_session_discovery_and_unsupported_offline_agents_do_not_show_placeholder_settings(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.agent = Some("not-a-special-case-name".into());
    source.agents = vec![octarium_api::snapshots::AgentOption::new(
        "not-a-special-case-name",
        "Agent",
        true,
        None,
    )];
    source.session_settings_required = true;
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    paint(&panel, cx);
    cx.update(|window, _| {
        assert!(window.try_find("session-agent").is_some());
        assert!(window.try_find("session-settings-connect").is_some());
        for id in [
            "session-model-context",
            "session-thinking-level",
            "session-thinking-divider",
            "session-options-trigger",
        ] {
            assert!(
                window.try_find(id).is_none(),
                "disconnected discovery has no {id}"
            );
        }
    });
    source.session_settings_required = false;
    for (model, thinking) in [(false, false), (true, false), (false, true), (true, true)] {
        source.input_capabilities = Some(
            octarium_api::snapshots::InputCapabilities::default().with_settings(model, thinking),
        );
        source.publish(&resource, cx);
        paint(&panel, cx);
        cx.update(|window, _| {
            assert_eq!(window.try_find("session-model-context").is_some(), model);
            assert_eq!(
                window.try_find("session-thinking-level").is_some(),
                thinking
            );
            assert_eq!(
                window.try_find("session-thinking-divider").is_some(),
                model && thinking
            );
            assert!(window.try_find("session-settings-connect").is_none());
        });
    }
}
