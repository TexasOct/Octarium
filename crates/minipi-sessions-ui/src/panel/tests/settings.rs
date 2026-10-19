use super::setup_source;
use super::{
    Rc, RefCell, TestAppContext, activate, focus_composer, paint, setup, setup_ab, visible_draft,
};
use crate::domain::ConversationPhase;
use crate::pi::protocol::{ThinkingLevel, decode_model};
use crate::resource::fixture::PresentationSource;
use gpui_kit::test::TestWindowExt as _;
use serde_json::json;

fn model(provider: &str, id: &str, name: &str) -> crate::pi::protocol::AvailableModel {
    decode_model(json!({"provider":provider,"id":id,"name":name,"reasoning":true})).unwrap()
}

#[gpui_kit::test]
fn unknown_thinking_label_preserves_value_and_identifies_unknown_state(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 0);
    panel.update(cx, |p, _| {
        let label = p.thinking_label(&minipi_api::commands::ThinkingChoice("ultra".into()));
        assert_eq!(
            label,
            format!(
                "{}: ultra",
                p.text(crate::i18n::message::MessageId::SessionThinkingUnknown)
            )
        );
        assert_ne!(label, "ultra");
    });
}

#[gpui_kit::test]
fn pointer_search_keyboard_confirm_escape_preserve_draft(cx: &mut TestAppContext) {
    use minipi_api::commands::SettingsIntent;
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.resource.settings.models = vec![
        model("alpha", "same", "Alpha model"),
        model("beta", "same", "Beta model"),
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
    assert!(!panel.read_with(cx, |p, _| p.model_open));
    assert_eq!(
        intents
            .borrow()
            .iter()
            .filter(|(_, i)| matches!(i, SettingsIntent::Model(_)))
            .count(),
        1
    );
    let trigger = panel.read_with(cx, |p, _| p.model_trigger_focus.clone());
    cx.update(|w, _| assert!(trigger.is_focused(w), "Escape must focus model trigger"));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    paint(&panel, cx);
    assert!(panel.read_with(cx, |p, _| p.model_open));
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
fn pointer_confirmation_rechecks_busy_and_targets_originating_panel(cx: &mut TestAppContext) {
    use minipi_api::commands::SettingsIntent;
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
    if pa.read_with(cx, |p, _| p.model_open) {
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
    }
    presentation_source.resource.conversation_mut().phase = ConversationPhase::Settled;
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
fn checked_thinking_menu_pointer_and_keyboard_keep_input_focus(cx: &mut TestAppContext) {
    use minipi_api::commands::SettingsIntent;
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    {
        let r = &mut presentation_source.resource;
        r.settings.local=Some(crate::pi::protocol::decode_selection(json!({"sessionId":"session-probe","model":{"provider":"p","id":"a","name":"Model A","reasoning":true},"thinkingLevel":"high"})).unwrap());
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
    cx.update(|w, cx| w.click("session-thinking-level", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|w, cx| w.within("popup-menu").click(2usize, cx));
    cx.run_until_parked();
    paint(&panel, cx);
    assert_eq!(
        *intents.borrow(),
        vec![SettingsIntent::Thinking(
            minipi_api::commands::ThinkingChoice(ThinkingLevel::Max.as_str().to_owned())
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
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    paint(&panel, cx);
    assert!(panel.read_with(cx, |p, _| p.thinking_open));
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
    assert!(panel.read_with(cx, |p, _| p.thinking_open));
    activate(&panel, false, cx);
    cx.run_until_parked();
    activate(&panel, true, cx);
    paint(&panel, cx);
    assert!(!panel.read_with(cx, |p, _| p.thinking_open));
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
    assert!(!panel.read_with(cx, |p, _| p.thinking_open));
    assert!(visible_draft(&panel, cx).contains("retained"));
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
    let list_id = pa.read_with(cx, |p, _| p.model_list.entity_id());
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
    assert_eq!(list_id, pa.read_with(cx, |p, _| p.model_list.entity_id()));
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
    assert!(!pa.read_with(cx, |p, _| p.model_open));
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
    });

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
