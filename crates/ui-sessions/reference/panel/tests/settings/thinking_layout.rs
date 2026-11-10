use octarium_domain::session::settings::SessionOptionChoice;

use super::*;

#[gpui_kit::test]
fn advertised_thinking_rows_are_single_line_and_descriptions_only_appear_on_hover(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.resource.attach_runtime(1).unwrap();
    source
        .resource
        .set_runtime_state(crate::domain::RuntimeState::Idle);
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

    for rem in [16., 20.] {
        for descriptions in [
            [None, None],
            [Some(""), Some("")],
            [Some(" \n\t "), Some(" \n\t ")],
            [
                Some("Advertised effort detail"),
                Some("Advertised effort detail"),
            ],
            [None, Some("Advertised effort detail")],
            [Some("Advertised effort detail"), None],
        ] {
            let mut selection = crate::panel::tests::decode_agent_selection(json!({
                "sessionId":"session-probe",
                "model":{"provider":"p","id":"a","name":"Model A","reasoning":true},
                "thinkingLevel":"high"
            }))
            .unwrap();
            let levels = vec![ThinkingLevel::Low, ThinkingLevel::High];
            selection.settings = Some(
                octarium_agent_protocol::SessionSettingsFacts::discovered(
                    7,
                    vec![model("p", "a", "Model A")],
                    true,
                    true,
                )
                .with_thinking_levels(levels.clone())
                .with_choices(
                    vec![],
                    vec![
                        SessionOptionChoice::new("low", "Low")
                            .with_details(descriptions[0].map(str::to_owned), None),
                        SessionOptionChoice::new("high", "High")
                            .with_details(descriptions[1].map(str::to_owned), None),
                    ],
                ),
            );
            source.resource.settings.levels = levels;
            source.resource.settings.levels_model = Some(model("p", "a", "Model A").identity());
            source.resource.settings.confirmed = Some(selection);
            source.resource.settings.runtime_confirmed = true;
            source.publish(&resource, cx);
            cx.update(|w, _| w.set_rem_size(gpui_kit::px(rem)));
            paint(&panel, cx);
            cx.update(|w, cx| w.click("session-thinking-level", cx));
            cx.run_until_parked();
            paint(&panel, cx);
            cx.update(|w, _| {
                let popup = w.find("session-thinking-menu").bounds();
                let low = w.find("session-thinking-option-low").bounds();
                let high = w.find("session-thinking-option-high").bounds();
                for row in [low, high] {
                    let expected_height = crate::theme::typography::BODY_SMALL.line_height
                        + crate::theme::spacing::SM * 2.;
                    assert!(row.size.height > gpui_kit::px(0.));
                    assert!((row.size.height - expected_height).abs() <= gpui_kit::px(1.),
                        "reasoning choices always stay single-line: rem={rem} descriptions={descriptions:?} row={row:?} popup={popup:?}");
                    assert!(row.top() >= popup.top() && row.bottom() <= popup.bottom(),
                        "both choices remain fully visible: {row:?} {popup:?}");
                }
                assert!(low.bottom() <= high.top());
                assert!(!w.find("session-thinking-option-low").label().unwrap().contains("Advertised effort detail"));
                assert!(!w.find("session-thinking-option-high").label().unwrap().contains("Advertised effort detail"));
                assert!(w.try_find("session-thinking-option-low-tooltip").is_none());
                assert!(w.try_find("session-thinking-option-high-tooltip").is_none());
            });
            let before_hover = intents.borrow().len();
            for (value, description) in ["low", "high"].into_iter().zip(descriptions) {
                cx.update(|w, cx| w.hover(format!("session-thinking-option-{value}"), cx));
                cx.executor()
                    .advance_clock(std::time::Duration::from_millis(600));
                cx.run_until_parked();
                paint(&panel, cx);
                cx.update(|w, _| {
                    let id = format!("session-thinking-option-{value}-tooltip");
                    if let Some(description) = description.filter(|value| !value.trim().is_empty())
                    {
                        assert_eq!(w.find(id).label(), Some(description));
                    } else {
                        assert!(w.try_find(id).is_none());
                    }
                });
                assert_eq!(
                    intents.borrow().len(),
                    before_hover,
                    "hover cannot apply a setting"
                );
                assert_eq!(visible_draft(&panel, cx), "retained");
                cx.update(|w, cx| w.hover("session-composer-input", cx));
                cx.executor()
                    .advance_clock(std::time::Duration::from_millis(600));
                cx.run_until_parked();
                paint(&panel, cx);
                cx.update(|w, _| {
                    assert!(
                        w.try_find(format!("session-thinking-option-{value}-tooltip"))
                            .is_none()
                    );
                });
            }
            cx.update(|w, cx| w.click("session-thinking-option-low", cx));
            cx.run_until_parked();
            assert_eq!(visible_draft(&panel, cx), "retained");
            assert!(!panel.read_with(cx, |p, cx| p.thinking_picker.read(cx).open()));
            cx.update(|window, cx| {
                assert!(
                    panel
                        .read(cx)
                        .composer_state
                        .composer
                        .read(cx)
                        .focus_handle(cx)
                        .is_focused(window)
                );
            });
            assert!(
                matches!(intents.borrow().last(), Some(octarium_api::commands::SettingsIntent::Fenced {
                fence, change: octarium_api::commands::SettingsChange::Thinking(octarium_api::commands::ThinkingChoice(value))
            }) if fence.revision == 7 && value == "low")
            );
        }
    }
    assert_eq!(intents.borrow().len(), 12);
}
