use gpui_kit::{Focusable as _, test::TestWindowExt as _};
use octarium_agent_protocol::ThinkingLevel;
use serde_json::json;

use super::decode_agent_model as decode_model;

mod confirmation;
mod observations;
mod search_field;
mod thinking_layout;
mod visibility;

use super::{
    Rc, RefCell, TestAppContext, activate, focus_composer, paint, setup, setup_ab, setup_source,
    visible_draft,
};
use crate::{domain::ConversationPhase, resource::fixture::PresentationSource};

fn model(provider: &str, id: &str, name: &str) -> octarium_agent_protocol::AvailableModel {
    decode_model(json!({"provider":provider,"id":id,"name":name,"reasoning":true})).unwrap()
}

#[gpui_kit::test]
fn connected_settings_failure_offers_a_read_retry_without_consuming_the_draft(
    cx: &mut TestAppContext,
) {
    use octarium_sessions::{SettingsFailure, SettingsFailureKind};
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.session_settings_required = true;
    source.resource.attach_runtime(1).unwrap();
    source
        .resource
        .set_runtime_state(crate::domain::RuntimeState::Idle);
    source.resource.settings.failure = Some(SettingsFailure {
        kind: SettingsFailureKind::Read,
        detail: "fixture read refused".into(),
    });
    source.publish(&resource, cx);
    let intents = Rc::new(RefCell::new(Vec::new()));
    let received = intents.clone();
    panel.update(cx, |panel, _| {
        panel.set_settings_sink(Rc::new(move |_, intent, _| {
            received.borrow_mut().push(intent);
        }))
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("retained while settings failed", cx));
    paint(&panel, cx);
    cx.update(|window, cx| {
        let retry = window.find("session-settings-connect");
        assert_ne!(retry.disabled(), Some(true));
        assert!(retry.label().is_some_and(|label| label.contains("Retry")));
        window.click("session-settings-connect", cx);
    });
    cx.run_until_parked();
    assert_eq!(
        *intents.borrow(),
        vec![octarium_api::commands::SettingsIntent::Retry]
    );
    assert_eq!(visible_draft(&panel, cx), "retained while settings failed");
}

#[gpui_kit::test]
fn unknown_thinking_label_is_rendered_from_the_backend(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.resource.settings.local = Some(
        crate::panel::tests::decode_agent_selection(json!({
            "sessionId":"session-probe", "thinkingLevel":"ultra"
        }))
        .unwrap(),
    );
    source.resource.settings.levels = vec![ThinkingLevel::from("ultra")];
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    paint(&panel, cx);
    cx.update(|window, _| assert_eq!(window.find("session-thinking-value").label(), Some("ultra")));
}

#[gpui_kit::test]
fn pointer_search_keyboard_confirm_escape_preserve_draft(cx: &mut TestAppContext) {
    use octarium_api::commands::SettingsIntent;
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.resource.settings.models = vec![
        model("alpha", "same", "Shared model"),
        model("beta", "same", "Shared model"),
    ];
    source.publish(&resource, cx);
    let intents = Rc::new(RefCell::new(Vec::new()));
    let received = intents.clone();
    let submissions = Rc::new(std::cell::Cell::new(0));
    let submitted = submissions.clone();
    panel.update(cx, |p, _| {
        p.set_submit_sink(Rc::new(move |_, _, _| {
            submitted.set(submitted.get() + 1);
            true
        }));
        p.set_settings_sink(Rc::new(move |id, intent, _| {
            received.borrow_mut().push((id.clone(), intent))
        }))
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("my draft", cx));
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-model-context", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|window, _| {
        assert!(
            window
                .try_find("session-model-option-5-alpha-same")
                .is_some()
        );
        assert!(
            window
                .try_find("session-model-option-4-beta-same")
                .is_some()
        );
    });
    cx.update(|w, cx| w.input("beta", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|window, _| {
        assert!(
            window
                .try_find("session-model-option-5-alpha-same")
                .is_none()
        );
        assert!(
            window
                .try_find("session-model-option-4-beta-same")
                .is_some()
        );
    });
    // A refreshed catalog must preserve the user's active search and exclude
    // newly arrived nonmatching models without remounting the selector.
    source.resource.settings.models[1] = model("beta", "same", "Renamed shared model");
    source
        .resource
        .settings
        .models
        .push(model("alpha", "new", "New model"));
    source.publish(&resource, cx);
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|window, _| {
        assert!(
            window
                .try_find("session-model-option-5-alpha-same")
                .is_none()
        );
        assert!(
            window
                .try_find("session-model-option-5-alpha-new")
                .is_none()
        );
        assert!(
            window
                .try_find("session-model-option-4-beta-same")
                .is_some()
        );
    });
    cx.update(|window, cx| {
        assert_eq!(
            window.find("session-model-option-4-beta-same").label(),
            Some("beta / Renamed shared model (same)")
        );
        assert!(panel.read(cx).model_picker.read(cx).open());
    });
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    paint(&panel, cx);
    assert_eq!(
        intents
            .borrow()
            .iter()
            .filter(|(_, i)| matches!(i, SettingsIntent::Model(_)))
            .count(),
        1
    );
    assert!(intents.borrow().iter().any(
        |(_, i)| matches!(i,SettingsIntent::Model(pair) if pair.provider=="beta" && pair.id=="same")
    ));
    assert_eq!(visible_draft(&panel, cx), "my draft");
    cx.update(|window, cx| window.input("!", cx));
    assert!(visible_draft(&panel, cx).contains('!'));
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-model-context", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    paint(&panel, cx);
    assert!(!panel.read_with(cx, |p, cx| p.model_picker.read(cx).open()));
    assert_eq!(
        intents
            .borrow()
            .iter()
            .filter(|(_, i)| matches!(i, SettingsIntent::Model(_)))
            .count(),
        1
    );
    let trigger = panel.read_with(cx, |p, cx| p.model_picker.read(cx).trigger_focus());
    cx.update(|w, _| assert!(trigger.is_focused(w), "Escape must focus model trigger"));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    paint(&panel, cx);
    assert!(panel.read_with(cx, |p, cx| p.model_picker.read(cx).open()));
    assert_eq!(
        submissions.get(),
        0,
        "Popup Enter must not submit the composer"
    );
    assert_eq!(
        visible_draft(&panel, cx)
            .chars()
            .filter(|c| *c == '!')
            .count(),
        1
    );
    cx.simulate_keystrokes("escape");
}

#[gpui_kit::test]
fn pointer_confirmation_rechecks_settings_operation_and_targets_originating_panel(
    cx: &mut TestAppContext,
) {
    use octarium_api::commands::SettingsIntent;
    let (_, ra, rb, pa, pb, cx) = setup_ab(cx);
    let mut presentation_source =
        PresentationSource::new(ra.read_with(cx, |r, _| r.summary().clone()));
    let mut other_source = PresentationSource::new(rb.read_with(cx, |r, _| r.summary().clone()));
    presentation_source.resource.settings.models = vec![model("p", "a", "Model A")];
    presentation_source.publish(&ra, cx);
    other_source.publish(&rb, cx);
    let intents = Rc::new(RefCell::new(Vec::new()));
    let got = intents.clone();
    pa.update(cx, |p, _| {
        p.set_settings_sink(Rc::new(move |id, intent, _| {
            got.borrow_mut().push((id.clone(), intent))
        }))
    });
    activate(&pa, true, cx);
    activate(&pb, true, cx);
    focus_composer(&pa, cx);
    cx.update(|w, cx| w.input("A draft", cx));
    focus_composer(&pb, cx);
    cx.update(|w, cx| w.input("B draft", cx));
    paint(&pa, cx);
    // Scope the shared trigger ID to the owning pane.
    cx.update(|w, cx| w.within("ab-pane-a").click("session-model-context", cx));
    cx.run_until_parked();
    paint(&pa, cx);
    presentation_source.resource.conversation_mut().phase = ConversationPhase::Retrying;
    presentation_source.resource.settings.begin(
        crate::sessions::SettingsStage::Setting,
        std::time::Instant::now(),
    );
    presentation_source.publish(&ra, cx);
    cx.run_until_parked();
    paint(&pa, cx);
    cx.update(|w, cx| w.click("session-model-option-1-p-a", cx));
    cx.run_until_parked();
    assert!(
        !intents
            .borrow()
            .iter()
            .any(|(_, i)| matches!(i, SettingsIntent::Model(_)))
    );
    assert_eq!(visible_draft(&pa, cx), "A draft");
    assert_eq!(visible_draft(&pb, cx), "B draft");
    if pa.read_with(cx, |p, cx| p.model_picker.read(cx).open()) {
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
    }
    presentation_source.resource.settings.operation = None;
    presentation_source.publish(&ra, cx);
    paint(&pa, cx);
    cx.update(|w, cx| w.within("ab-pane-a").click("session-model-context", cx));
    cx.run_until_parked();
    paint(&pa, cx);
    cx.update(|w, cx| w.click("session-model-option-1-p-a", cx));
    cx.run_until_parked();
    assert!(
        intents
            .borrow()
            .iter()
            .any(|(id, i)| id.0 == "session-a" && matches!(i, SettingsIntent::Model(_)))
    );
    assert!(rb.read_with(cx, |r, _| r.settings().unwrap().confirmed.is_none()));
}

#[gpui_kit::test]
fn active_work_allows_model_and_thinking_pointer_and_keyboard_changes(cx: &mut TestAppContext) {
    use octarium_api::commands::{ModelChoice, SettingsIntent, ThinkingChoice};
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.resource.settings.models = vec![model("p", "a", "Model A"), model("p", "b", "Model B")];
    source.resource.settings.local = Some(
        crate::panel::tests::decode_agent_selection(json!({
            "sessionId":"session-probe", "model":{"provider":"p","id":"a","name":"Model A","reasoning":true}, "thinkingLevel":"high"
        }))
        .unwrap(),
    );
    source.resource.settings.levels =
        vec![ThinkingLevel::Off, ThinkingLevel::High, ThinkingLevel::Max];
    source.resource.settings.levels_model = Some(model("p", "a", "Model A").identity());
    source.publish(&resource, cx);
    let intents = Rc::new(RefCell::new(Vec::new()));
    let received = intents.clone();
    panel.update(cx, |p, _| {
        p.set_settings_sink(Rc::new(move |_, intent, _| {
            received.borrow_mut().push(intent)
        }))
    });
    activate(&panel, true, cx);
    for phase in [
        ConversationPhase::Streaming,
        ConversationPhase::Retrying,
        ConversationPhase::Compacting,
    ] {
        resource.update(cx, |r, _| {
            r.drafts_mut().prompt = "prompt".into();
            r.drafts_mut().steer = "steer".into();
            r.drafts_mut().follow_up = "follow up".into();
        });
        paint(&panel, cx);
        cx.update(|w, cx| w.click("session-model-context", cx));
        cx.run_until_parked();
        // Work beginning or changing phase while the popup is open must not
        // invalidate its selection, unlike a concurrent settings operation.
        source.resource.conversation_mut().phase = phase;
        source
            .resource
            .set_runtime_state(crate::domain::RuntimeState::Running);
        source.publish(&resource, cx);
        cx.run_until_parked();
        paint(&panel, cx);
        cx.update(|w, cx| w.click("session-model-option-1-p-b", cx));
        cx.run_until_parked();
        assert_eq!(
            intents.borrow().last(),
            Some(&SettingsIntent::Model(ModelChoice {
                provider: "p".into(),
                id: "b".into()
            }))
        );
        assert!(!panel.read_with(cx, |p, cx| p.model_picker.read(cx).open()));
        assert_eq!(visible_draft(&panel, cx), "steer");
        cx.update(|w, cx| {
            assert!(
                panel
                    .read(cx)
                    .composer_state
                    .composer
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(w)
            )
        });

        paint(&panel, cx);
        cx.update(|w, cx| w.click("session-model-context", cx));
        cx.run_until_parked();
        cx.update(|w, cx| w.input("Model B", cx));
        cx.run_until_parked();
        paint(&panel, cx);
        let count = intents.borrow().len();
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        assert_eq!(intents.borrow().len(), count + 1);
        assert_eq!(
            intents.borrow().last(),
            Some(&SettingsIntent::Model(ModelChoice {
                provider: "p".into(),
                id: "b".into()
            }))
        );

        paint(&panel, cx);
        cx.update(|w, cx| w.click("session-thinking-level", cx));
        cx.run_until_parked();
        paint(&panel, cx);
        cx.update(|w, cx| w.click("session-thinking-option-max", cx));
        cx.run_until_parked();
        assert_eq!(
            intents.borrow().last(),
            Some(&SettingsIntent::Thinking(ThinkingChoice("max".into())))
        );
        paint(&panel, cx);
        cx.update(|w, cx| w.click("session-thinking-level", cx));
        cx.run_until_parked();
        let count = intents.borrow().len();
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        assert_eq!(intents.borrow().len(), count + 1);
        assert!(matches!(
            intents.borrow().last(),
            Some(SettingsIntent::Thinking(_))
        ));
        assert!(!panel.read_with(cx, |p, cx| p.thinking_picker.read(cx).open()));
        assert_eq!(visible_draft(&panel, cx), "steer");
        resource.read_with(cx, |r, _| {
            assert_eq!(r.drafts().prompt, "prompt");
            assert_eq!(r.drafts().steer, "steer");
            assert_eq!(r.drafts().follow_up, "follow up");
        });
    }
}

#[gpui_kit::test]
fn advertised_opaque_thinking_is_fenced_and_preserves_the_draft(cx: &mut TestAppContext) {
    use octarium_api::commands::{SettingsChange, SettingsIntent, ThinkingChoice};
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let level = ThinkingLevel::from("balanced");
    let r = &mut source.resource;
    r.attach_runtime(1).unwrap();
    r.set_runtime_state(crate::domain::RuntimeState::Idle);
    let mut selection = crate::panel::tests::decode_agent_selection(json!({"sessionId":"session-probe","model":{"provider":"p","id":"a","name":"Model A","reasoning":true},"thinkingLevel":"balanced"})).unwrap();
    selection.settings = Some(
        octarium_agent_protocol::SessionSettingsFacts::discovered(
            7,
            vec![model("p", "a", "Model A")],
            true,
            true,
        )
        .with_thinking_levels(vec![level.clone()])
        .with_choices(
            vec![],
            vec![
                octarium_domain::session::settings::SessionOptionChoice::new(
                    "balanced",
                    "Server balanced",
                )
                .with_details(
                    Some("Server effort detail".into()),
                    Some("Server efforts".into()),
                ),
            ],
        ),
    );
    r.settings.levels = vec![level];
    r.settings.levels_model = Some(model("p", "a", "Model A").identity());
    r.settings.confirmed = Some(selection);
    r.settings.runtime_confirmed = true;
    source.publish(&resource, cx);
    let lease = resource.read_with(cx, |r, _| {
        r.settings().unwrap().confirmed_lease.clone().unwrap()
    });
    let intents = Rc::new(RefCell::new(Vec::new()));
    let received = intents.clone();
    panel.update(cx, |p, _| {
        p.set_settings_sink(Rc::new(move |_, intent, _| {
            received.borrow_mut().push(intent)
        }))
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|w, cx| w.input("retained", cx));
    paint(&panel, cx);
    cx.update(|w, cx| {
        assert_eq!(
            w.find("session-thinking-value").label(),
            Some("Server balanced")
        );
        w.click("session-thinking-level", cx);
    });
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|w, cx| {
        assert!(
            w.find("session-thinking-option-balanced")
                .label()
                .is_some_and(|label| label.contains("Server balanced"))
        );
        w.click("session-thinking-option-balanced", cx);
    });
    cx.run_until_parked();
    assert!(
        matches!(&intents.borrow()[..], [SettingsIntent::Fenced { fence, change: SettingsChange::Thinking(ThinkingChoice(value)) }] if fence.lease == lease && fence.revision == 7 && value == "balanced")
    );
    assert_eq!(visible_draft(&panel, cx), "retained");
    assert!(!panel.read_with(cx, |p, cx| p.thinking_picker.read(cx).open()));
    cx.update(|w, cx| {
        assert!(
            panel
                .read(cx)
                .composer_state
                .composer
                .read(cx)
                .focus_handle(cx)
                .is_focused(w)
        )
    });
}

#[gpui_kit::test]
fn additional_settings_show_committed_values_and_fence_pointer_and_keyboard_changes(
    cx: &mut TestAppContext,
) {
    use octarium_api::commands::{SettingsChange, SettingsIntent};
    use octarium_domain::session::settings::{
        SessionOption, SessionOptionChange, SessionOptionChoice,
    };
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.resource.attach_runtime(1).unwrap();
    source
        .resource
        .set_runtime_state(crate::domain::RuntimeState::Idle);
    let options = vec![
        SessionOption::new(
            "policy",
            "Approval policy",
            "safe",
            vec![
                SessionOptionChoice::new("safe", "Ask first"),
                SessionOptionChoice::new("auto", "Automatic"),
            ],
        ),
        SessionOption::boolean("fast", "Fast mode", false),
    ];
    let mut selection = octarium_agent_protocol::SessionSelection {
        session_id: "session-probe".into(),
        ..Default::default()
    };
    selection.settings = Some(
        octarium_agent_protocol::SessionSettingsFacts::discovered(9, vec![], false, false)
            .with_options(options),
    );
    source.resource.settings.confirmed = Some(selection);
    source.resource.settings.runtime_confirmed = true;
    source.publish(&resource, cx);
    let lease = resource.read_with(cx, |r, _| {
        r.settings().unwrap().confirmed_lease.clone().unwrap()
    });
    let intents = Rc::new(RefCell::new(Vec::new()));
    let received = intents.clone();
    panel.update(cx, |p, _| {
        p.set_settings_sink(Rc::new(move |_, intent, _| {
            received.borrow_mut().push(intent)
        }))
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|w, cx| w.input("do not send", cx));
    paint(&panel, cx);
    cx.update(|w, cx| w.click("session-options-trigger", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|w, cx| {
        assert_eq!(
            w.find("session-option-6-policy-safe").selected(),
            Some(true)
        );
        assert_eq!(w.find("session-option-4-fast-false").selected(), Some(true));
        assert_ne!(w.find("session-option-4-fast-true").selected(), Some(true));
        w.click("session-option-4-fast-true", cx);
    });
    cx.run_until_parked();
    assert!(
        intents.borrow().is_empty(),
        "choosing an option only requests a decision"
    );
    assert_eq!(visible_draft(&panel, cx), "do not send");
    assert!(!panel.read_with(cx, |p, cx| p.options_picker.read(cx).open()));
    paint(&panel, cx);
    cx.update(|w, cx| {
        assert!(
            panel.read(cx).settings_cancel_focus.is_focused(w),
            "safe default action owns focus"
        );
        assert!(w.try_find("session-settings-confirmation").is_some());
    });
    // Stock Button activates on release; simulate_keystrokes sends KeyDown only.
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui_kit::KeyUpEvent {
        keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
    });
    cx.run_until_parked();
    assert!(
        intents.borrow().is_empty(),
        "default Enter cancels, never applies policy"
    );
    assert!(panel.read_with(cx, |p, _| p.pending_settings.is_none()));
    paint(&panel, cx);
    cx.update(|w, cx| w.click("session-options-trigger", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|w, cx| w.click("session-option-4-fast-true", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|w, cx| w.click("session-settings-apply", cx));
    cx.run_until_parked();
    assert!(
        matches!(&intents.borrow()[..], [SettingsIntent::Fenced { fence, change: SettingsChange::Option(change) }] if fence.lease == lease && fence.revision == 9 && *change == SessionOptionChange::new("fast", "true"))
    );
    cx.update(|w, cx| {
        assert!(
            panel
                .read(cx)
                .composer_state
                .composer
                .read(cx)
                .focus_handle(cx)
                .is_focused(w)
        )
    });
    paint(&panel, cx);
    cx.update(|w, cx| w.click("session-options-trigger", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|w, cx| w.input("Automatic", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    assert_eq!(
        intents.borrow().len(),
        1,
        "keyboard selection also requires explicit Apply"
    );
    assert_eq!(visible_draft(&panel, cx), "do not send");
    paint(&panel, cx);
    cx.update(|w, cx| w.click("session-settings-apply", cx));
    cx.run_until_parked();
    assert!(
        matches!(intents.borrow().last(), Some(SettingsIntent::Fenced { change: SettingsChange::Option(change), .. }) if *change == SessionOptionChange::new("policy", "auto"))
    );
    paint(&panel, cx);
    cx.update(|w, cx| w.click("session-options-trigger", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!panel.read_with(cx, |p, cx| p.options_picker.read(cx).open()));
    assert_eq!(intents.borrow().len(), 2);
    cx.update(|w, cx| {
        assert!(
            panel
                .read(cx)
                .options_picker
                .read(cx)
                .trigger_focus()
                .is_focused(w)
        )
    });
}

#[gpui_kit::test]
fn checked_thinking_menu_pointer_and_keyboard_keep_input_focus(cx: &mut TestAppContext) {
    use octarium_api::commands::SettingsIntent;
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    {
        let r = &mut presentation_source.resource;
        r.settings.local=Some(crate::panel::tests::decode_agent_selection(json!({"sessionId":"session-probe","model":{"provider":"p","id":"a","name":"Model A","reasoning":true},"thinkingLevel":"high"})).unwrap());
        r.settings.levels = vec![ThinkingLevel::Off, ThinkingLevel::High, ThinkingLevel::Max];
        r.settings.levels_model = Some(model("p", "a", "Model A").identity());
    }
    presentation_source.publish(&resource, cx);
    let intents = Rc::new(RefCell::new(Vec::new()));
    let received = intents.clone();
    panel.update(cx, |p, _| {
        p.set_settings_sink(Rc::new(move |_, intent, _| {
            received.borrow_mut().push(intent)
        }))
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|w, cx| w.input("retained", cx));
    paint(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-thinking-icon").label(),
            Some("Thinking")
        );
        assert!(window.try_find("session-thinking-caption").is_none());
        assert_eq!(window.find("session-thinking-value").label(), Some("High"));
        let caption = window.find("session-thinking-icon").bounds();
        let value = window.find("session-thinking-value").bounds();
        let trigger = window.find("session-thinking-level").bounds();
        assert!(caption.right() < value.left());
        assert!(caption.left() >= trigger.left() && value.right() <= trigger.right());
    });
    cx.update(|w, cx| w.click("session-thinking-level", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|w, cx| {
        assert!(panel.read(cx).thinking_picker.read(cx).open());
        let popup = w.find("session-thinking-menu").bounds();
        assert!(
            popup.size.width <= gpui_kit::rems(11.).to_pixels(w.rem_size()),
            "short level menu keeps its compact width: {popup:?}"
        );
        assert!(
            popup.size.height < gpui_kit::rems(8.5).to_pixels(w.rem_size()),
            "short level menu fits its three rows: {popup:?}"
        );
        let model = w.find("session-model-context").bounds();
        let thinking = w.find("session-thinking-level").bounds();
        assert!(
            thinking.left() - model.right() <= gpui_kit::rems(1.5).to_pixels(w.rem_size()),
            "model and thinking triggers stay adjacent: {model:?} {thinking:?}"
        );
        w.click("session-thinking-option-max", cx);
    });
    cx.run_until_parked();
    paint(&panel, cx);
    assert_eq!(
        *intents.borrow(),
        vec![SettingsIntent::Thinking(
            octarium_api::commands::ThinkingChoice(ThinkingLevel::Max.as_str().to_owned())
        )]
    );
    cx.update(|w, cx| w.input("!", cx));
    assert!(visible_draft(&panel, cx).contains('!'));
    paint(&panel, cx);
    cx.update(|w, cx| w.click("session-thinking-level", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    paint(&panel, cx);
    assert_eq!(intents.borrow().len(), 1);
    assert!(visible_draft(&panel, cx).contains("retained"));
    cx.update(|window, cx| {
        assert!(
            panel
                .read(cx)
                .thinking_picker
                .read(cx)
                .trigger_focus()
                .is_focused(window)
        );
        assert!(!panel.read(cx).thinking_picker.read(cx).open());
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    paint(&panel, cx);
    assert!(panel.read_with(cx, |p, cx| p.thinking_picker.read(cx).open()));
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    paint(&panel, cx);
    assert_eq!(intents.borrow().len(), 2);
    cx.update(|w, cx| w.input("keyboard", cx));
    assert!(visible_draft(&panel, cx).contains("keyboard"));
    assert!(visible_draft(&panel, cx).contains("retained"));
    cx.update(|w, cx| w.click("session-thinking-level", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    assert!(panel.read_with(cx, |p, cx| p.thinking_picker.read(cx).open()));
    activate(&panel, false, cx);
    cx.run_until_parked();
    activate(&panel, true, cx);
    paint(&panel, cx);
    assert!(!panel.read_with(cx, |p, cx| p.thinking_picker.read(cx).open()));
    cx.update(|w, cx| w.click("session-thinking-level", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    panel.update_in(cx, |p, w, cx| {
        p.set_locale(
            crate::domain::settings::locale::SupportedLocale::ZhCn,
            w,
            cx,
        )
    });
    cx.run_until_parked();
    paint(&panel, cx);
    assert!(!panel.read_with(cx, |p, cx| p.thinking_picker.read(cx).open()));
    assert!(visible_draft(&panel, cx).contains("retained"));
    cx.update(|window, _| {
        assert_eq!(window.find("session-thinking-icon").label(), Some("思考中"));
        assert!(window.try_find("session-thinking-caption").is_none());
        assert_eq!(window.find("session-thinking-value").label(), Some("High"));
        for id in ["session-thinking-icon", "session-thinking-value"] {
            let label = window.find(id).label().unwrap().to_owned();
            assert!(!label.contains(':') && !label.contains('：'));
        }
    });
}

#[gpui_kit::test]
fn thinking_level_names_are_english_in_every_ui_locale(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    for locale in [
        crate::domain::settings::locale::SupportedLocale::EnUs,
        crate::domain::settings::locale::SupportedLocale::ZhCn,
    ] {
        panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
        for (wire, label) in [
            ("off", "Off"),
            ("minimal", "Minimal"),
            ("low", "Low"),
            ("medium", "Medium"),
            ("high", "High"),
            ("xhigh", "Xhigh"),
            ("max", "Max"),
        ] {
            source.resource.settings.local = Some(
                crate::panel::tests::decode_agent_selection(json!({
                    "sessionId":"session-probe", "thinkingLevel":wire
                }))
                .unwrap(),
            );
            source.resource.settings.levels = vec![ThinkingLevel::from(wire)];
            source.publish(&resource, cx);
            activate(&panel, true, cx);
            paint(&panel, cx);
            cx.update(|window, _| {
                assert_eq!(window.find("session-thinking-value").label(), Some(label))
            });
        }
    }
}

#[gpui_kit::test]
fn outside_click_preserves_destination_focus_and_locale_keeps_list_and_draft(
    cx: &mut TestAppContext,
) {
    let (_, ra, rb, pa, pb, cx) = setup_ab(cx);
    let mut presentation_source =
        PresentationSource::new(ra.read_with(cx, |r, _| r.summary().clone()));
    let mut other_source = PresentationSource::new(rb.read_with(cx, |r, _| r.summary().clone()));
    presentation_source.resource.settings.models = vec![model("p", "a", "Model A")];
    presentation_source.publish(&ra, cx);
    other_source.publish(&rb, cx);
    activate(&pa, true, cx);
    activate(&pb, true, cx);
    focus_composer(&pa, cx);
    cx.update(|w, cx| w.input("A", cx));
    focus_composer(&pb, cx);
    cx.update(|w, cx| w.input("B", cx));
    paint(&pa, cx);
    let list_id = pa.read_with(cx, |p, cx| p.model_picker.read(cx).list_entity_id());
    cx.update(|w, cx| w.within("ab-pane-a").click("session-model-context", cx));
    cx.run_until_parked();
    paint(&pa, cx);
    pa.update_in(cx, |p, w, cx| {
        p.set_locale(
            crate::domain::settings::locale::SupportedLocale::ZhCn,
            w,
            cx,
        )
    });
    cx.run_until_parked();
    paint(&pa, cx);
    assert_eq!(
        list_id,
        pa.read_with(cx, |p, cx| p.model_picker.read(cx).list_entity_id())
    );
    assert_eq!(visible_draft(&pa, cx), "A");
    let click = cx.update(|w, _| {
        let bounds = w
            .within("ab-pane-b")
            .find("session-composer-column")
            .bounds();
        gpui_kit::point(
            bounds.origin.x + gpui_kit::px(30.),
            bounds.origin.y + gpui_kit::px(20.),
        )
    });
    cx.simulate_click(click, Default::default());
    cx.run_until_parked();
    paint(&pa, cx);
    assert!(!pa.read_with(cx, |p, cx| p.model_picker.read(cx).open()));
    cx.update(|w, cx| w.input("!", cx));
    assert!(visible_draft(&pb, cx).contains('!'));
    assert_eq!(visible_draft(&pa, cx), "A");
}

#[gpui_kit::test]
fn browsing_while_running_preserves_prompt_steer_and_follow_up_slots(cx: &mut TestAppContext) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    presentation_source.resource.settings.models = vec![model("p", "a", "Model A")];
    presentation_source.resource.conversation_mut().phase = ConversationPhase::Streaming;
    presentation_source
        .resource
        .set_runtime_state(crate::domain::RuntimeState::Running);
    presentation_source.publish(&resource, cx);
    resource.update(cx, |r, _| {
        r.drafts_mut().prompt = "prompt".into();
        r.drafts_mut().steer = "steer".into();
        r.drafts_mut().follow_up = "follow up".into();
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    assert_eq!(visible_draft(&panel, cx), "steer");
    for slot in ["steer", "follow up"] {
        paint(&panel, cx);
        cx.update(|w, cx| w.click("session-model-context", cx));
        cx.run_until_parked();
        paint(&panel, cx);
        cx.update(|w, cx| w.input("p", cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        paint(&panel, cx);
        assert_eq!(visible_draft(&panel, cx), slot);
        if slot == "steer" {
            resource.update(cx, |r, cx| {
                r.set_composer_mode(crate::resource::ComposerMode::FollowUp);
                cx.notify();
            });
            cx.run_until_parked();
            paint(&panel, cx);
        }
    }
    presentation_source.resource.conversation_mut().phase = ConversationPhase::Settled;
    presentation_source
        .resource
        .set_runtime_state(crate::domain::RuntimeState::Idle);
    presentation_source.publish(&resource, cx);
    cx.run_until_parked();
    paint(&panel, cx);
    assert_eq!(visible_draft(&panel, cx), "follow up\n\nprompt");
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().steer.clone()),
        "steer"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
        ""
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "follow up\n\nprompt"
    );
}

#[gpui_kit::test]
fn context_ring_needs_tokens_and_a_model_context_window(cx: &mut TestAppContext) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    {
        let r = &mut presentation_source.resource;
        r.settings.models = vec![
            decode_model(json!({
                "provider": "alpha",
                "id": "wide",
                "name": "Wide",
                "reasoning": true,
                "contextWindow": 100000
            }))
            .unwrap(),
        ];
        let conversation = r.conversation_mut();
        conversation.current_provider = Some("alpha".into());
        conversation.current_model = Some("wide".into());
        conversation.context_tokens = Some(50000);
    }
    presentation_source.publish(&resource, cx);
    activate(&panel, true, cx);
    paint(&panel, cx);
    cx.update(|window, _| {
        assert!(window.find("session-context-usage").visible());
        assert!(
            window
                .find("session-context-usage")
                .label()
                .unwrap()
                .contains("50%")
        );
        assert!(
            window.find("session-context-usage").bounds().right()
                <= window.find("session-composer-send").bounds().left()
        );
    });

    // Selection snapshots can omit metadata already supplied by the matching
    // catalog. These are real facts, not a fallback preview percentage.
    presentation_source.resource.settings.local = Some(
        crate::panel::tests::decode_agent_selection(json!({
            "sessionId": "session-probe",
            "model": {"provider":"alpha","id":"wide","name":"Wide","reasoning":true},
            "thinkingLevel":"high"
        }))
        .unwrap(),
    );
    presentation_source.publish(&resource, cx);
    paint(&panel, cx);
    cx.update(|window, _| assert!(window.find("session-context-usage").visible()));

    // A zero capacity is not a usable window even with reported token usage.
    presentation_source.resource.settings.models = vec![
        decode_model(json!({
            "provider":"alpha","id":"wide","name":"Wide","reasoning":true,"contextWindow":0
        }))
        .unwrap(),
    ];
    presentation_source.publish(&resource, cx);
    paint(&panel, cx);
    cx.update(|window, _| assert!(window.try_find("session-context-usage").is_none()));
    presentation_source.resource.settings.models = vec![
        decode_model(json!({
            "provider":"alpha","id":"wide","name":"Wide","reasoning":true,"contextWindow":100000
        }))
        .unwrap(),
    ];

    // A genuinely reported zero is still factual and visible.
    presentation_source
        .resource
        .conversation_mut()
        .context_tokens = Some(0);
    presentation_source.publish(&resource, cx);
    paint(&panel, cx);
    cx.update(|window, _| {
        assert!(
            window
                .find("session-context-usage")
                .label()
                .unwrap()
                .contains("0%")
        );
    });

    // Never borrow another model's window from the old conversation.
    presentation_source.resource.settings.local = Some(
        crate::panel::tests::decode_agent_selection(json!({
            "sessionId":"session-probe",
            "model":{"provider":"beta","id":"other","name":"Other","reasoning":true},
            "thinkingLevel":"high"
        }))
        .unwrap(),
    );
    presentation_source.publish(&resource, cx);
    paint(&panel, cx);
    cx.update(|window, _| assert!(window.try_find("session-context-usage").is_none()));
    presentation_source.resource.settings.local = None;

    // No reported prompt tokens hides the ring rather than showing 0%.
    presentation_source
        .resource
        .conversation_mut()
        .context_tokens = None;
    presentation_source.publish(&resource, cx);
    paint(&panel, cx);
    cx.update(|window, _| {
        assert!(window.try_find("session-context-usage").is_none());
    });

    // Tokens without a model window also hide it.
    {
        let r = &mut presentation_source.resource;
        r.settings.models.clear();
        let conversation = r.conversation_mut();
        conversation.current_provider = None;
        conversation.current_model = None;
        conversation.context_tokens = Some(50000);
    }
    presentation_source.publish(&resource, cx);
    paint(&panel, cx);
    cx.update(|window, _| {
        assert!(window.try_find("session-context-usage").is_none());
    });
}

#[gpui_kit::test]
fn context_ring_restores_from_saved_history_usage(cx: &mut TestAppContext) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    {
        let r = &mut presentation_source.resource;
        r.settings.models = vec![
            decode_model(json!({
                "provider": "deepseek",
                "id": "deepseek-v4",
                "name": "DeepSeek V4",
                "reasoning": true,
                "contextWindow": 100000
            }))
            .unwrap(),
        ];
        let batch = crate::pi::history::entry::decode_history_batch(json!({
            "leafId": "assistant-1",
            "entries": [
                {"type": "model_change", "id": "m1", "provider": "deepseek", "modelId": "deepseek-v4"},
                {"type": "thinking_level_change", "id": "t1", "thinkingLevel": "high"},
                {"type": "message", "id": "user-1", "message": {"role": "user", "content": "hello"}},
                {
                    "type": "message",
                    "id": "assistant-1",
                    "parentId": "user-1",
                    "message": {
                        "role": "assistant",
                        "content": [{"type": "text", "text": "hi"}],
                        "usage": {"input": 40000, "cacheRead": 0, "cacheWrite": 0, "totalTokens": 40050}
                    }
                }
            ]
        }));
        r.conversation_mut().apply_history_batch(
            batch,
            crate::domain::session::conversation::HistoryApplyMode::Full,
        );
    }
    presentation_source.publish(&resource, cx);
    activate(&panel, true, cx);
    paint(&panel, cx);
    cx.update(|window, _| {
        assert!(
            window.find("session-context-usage").visible(),
            "opening a saved session must restore the context ring"
        );
        assert!(
            window
                .find("session-thinking-level")
                .label()
                .is_some_and(|label| label.contains("High")),
            "the saved thinking level is restored"
        );
        assert!(
            window
                .find("session-model-context")
                .label()
                .is_some_and(|model| model.contains("deepseek-v4")),
            "the saved model is restored"
        );
    });
    resource.read_with(cx, |r, _| {
        assert_eq!(r.conversation().unwrap().context_tokens, Some(40000));
    });
}
