use octarium_api::commands::{SessionSettingsFence, SettingsChange, SettingsIntent};
use octarium_domain::session::settings::{SessionOption, SessionOptionChange};

use super::*;

#[gpui_kit::test]
fn generic_settings_confirmation_cancels_and_cannot_rebase_after_observation_changes(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.resource.attach_runtime(1).unwrap();
    source
        .resource
        .set_runtime_state(crate::domain::RuntimeState::Idle);
    let mut selection = octarium_agent_protocol::SessionSelection {
        session_id: "session-probe".into(),
        ..Default::default()
    };
    selection.settings = Some(
        octarium_agent_protocol::SessionSettingsFacts::discovered(9, vec![], false, false)
            .with_options(vec![SessionOption::boolean("fast", "Fast mode", false)]),
    );
    source.resource.settings.confirmed = Some(selection);
    source.resource.settings.runtime_confirmed = true;
    source.publish(&resource, cx);
    let lease = resource.read_with(cx, |resource, _| {
        resource
            .settings()
            .unwrap()
            .confirmed_lease
            .clone()
            .unwrap()
    });
    let intent = SettingsIntent::Fenced {
        fence: SessionSettingsFence::new(lease, 9),
        change: SettingsChange::Option(SessionOptionChange::new("fast", "true")),
    };
    let received = Rc::new(RefCell::new(Vec::new()));
    let sent = received.clone();
    panel.update(cx, |panel, _| {
        panel.set_settings_sink(Rc::new(move |_, intent, _| sent.borrow_mut().push(intent)))
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("draft survives decisions", cx));
    for key in ["escape", "space"] {
        panel.update_in(cx, |panel, window, cx| {
            panel.request_option_confirmation(intent.clone(), window, cx)
        });
        cx.run_until_parked();
        paint(&panel, cx);
        assert!(panel.read_with(cx, |panel, _| panel.pending_settings.is_some()));
        cx.simulate_keystrokes(key);
        if key == "space" {
            cx.simulate_event(gpui_kit::KeyUpEvent {
                keystroke: gpui_kit::Keystroke::parse(key).unwrap(),
            });
        }
        cx.run_until_parked();
        assert!(panel.read_with(cx, |panel, _| panel.pending_settings.is_none()));
        assert!(received.borrow().is_empty());
        assert_eq!(visible_draft(&panel, cx), "draft survives decisions");
    }
    panel.update_in(cx, |panel, window, cx| {
        panel.request_option_confirmation(intent.clone(), window, cx)
    });
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-settings-cancel", cx));
    cx.run_until_parked();
    assert!(received.borrow().is_empty());
    assert_eq!(visible_draft(&panel, cx), "draft survives decisions");

    panel.update_in(cx, |panel, window, cx| {
        panel.request_option_confirmation(intent.clone(), window, cx)
    });
    cx.run_until_parked();
    paint(&panel, cx);
    // Submit is also denied if focus was deliberately returned to the editor.
    panel.update_in(cx, |panel, window, cx| panel.submit_draft(window, cx));
    assert_eq!(visible_draft(&panel, cx), "draft survives decisions");
    assert!(panel.read_with(cx, |panel, _| panel.pending_settings.is_some()));
    source
        .resource
        .settings
        .confirmed
        .as_mut()
        .unwrap()
        .settings
        .as_mut()
        .unwrap()
        .revision = 10;
    source.publish(&resource, cx);
    cx.run_until_parked();
    paint(&panel, cx);
    assert!(panel.read_with(cx, |panel, _| panel.pending_settings.is_none()));
    assert!(
        received.borrow().is_empty(),
        "stale decision cannot rebuild a fresh fence"
    );
    panel.update_in(cx, |panel, window, cx| {
        panel.request_option_confirmation(intent.clone(), window, cx)
    });
    assert!(
        panel.read_with(cx, |panel, _| panel.pending_settings.is_none()),
        "stale request is refused before presentation"
    );

    let mut current = intent;
    if let SettingsIntent::Fenced { fence, .. } = &mut current {
        fence.revision = 10;
    }
    panel.update_in(cx, |panel, window, cx| {
        panel.request_option_confirmation(current, window, cx)
    });
    cx.run_until_parked();
    assert!(panel.read_with(cx, |panel, _| panel.pending_settings.is_some()));
    activate(&panel, false, cx);
    assert!(panel.read_with(cx, |panel, _| panel.pending_settings.is_none()));
    assert!(received.borrow().is_empty());
}
