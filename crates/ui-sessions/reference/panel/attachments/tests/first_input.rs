//! Staging before discovery is not authority to send an unsupported payload.
use super::*;

#[gpui_kit::test]
fn disconnected_first_input_uses_enter_and_click_without_losing_refused_payloads(
    cx: &mut TestAppContext,
) {
    for click in [false, true] {
        for with_images in [false, true] {
            // Each scenario initializes Kit. Avoid accumulating its stock Enter
            // bindings in the shared test context and submitting a refusal twice.
            cx.update(|cx| cx.clear_key_bindings());
            let (mut source, resource, panel, cx) = setup_source(cx, 0);
            source.session_settings_required = true;
            source.publish(&resource, cx);
            let captured = Rc::new(RefCell::new(Vec::<(String, Vec<PromptImage>)>::new()));
            let accepted = Rc::new(Cell::new(false));
            let text_calls = captured.clone();
            let text_accepted = accepted.clone();
            let image_calls = captured.clone();
            let image_accepted = accepted.clone();
            panel.update(cx, |panel, _| {
                panel.set_submit_sink(Rc::new(move |_, text, _| {
                    text_calls.borrow_mut().push((text, vec![]));
                    text_accepted.get()
                }));
                panel.set_image_submit_sink(Rc::new(move |_, text, images, _| {
                    image_calls.borrow_mut().push((text, images));
                    image_accepted.get()
                }));
            });
            activate(&panel, true, cx);
            focus_composer(&panel, cx);
            let text = "  first 文\t ";
            cx.update(|window, cx| window.input(text, cx));
            if with_images {
                panel.update(cx, |panel, cx| {
                    panel.import_images(
                        DraftSlot::Prompt,
                        vec![
                            ImageSource::Clipboard(bytes(A)),
                            ImageSource::Clipboard(bytes(B)),
                        ],
                        cx,
                    );
                });
                cx.run_until_parked();
            }
            let images = resource.read_with(cx, |r, _| r.draft_images(DraftMode::Prompt).to_vec());
            assert_eq!(images.len(), if with_images { 2 } else { 0 });
            for acceptance in [false, true] {
                accepted.set(acceptance);
                paint(&panel, cx);
                cx.update(|window, cx| {
                    assert_ne!(window.find("session-composer-send").disabled(), Some(true));
                    if click {
                        window.click("session-composer-send", cx);
                    } else {
                        window.press("enter", cx);
                    }
                });
                assert_eq!(
                    captured.borrow().last(),
                    Some(&(text.to_owned(), images.clone()))
                );
                let expected = if acceptance { "" } else { text };
                assert_eq!(
                    panel.read_with(cx, |p, cx| p
                        .composer_state
                        .composer
                        .read(cx)
                        .value()
                        .to_string()),
                    expected
                );
                resource.read_with(cx, |r, _| {
                    assert_eq!(r.drafts().prompt, expected);
                    assert_eq!(
                        r.draft_images(DraftMode::Prompt),
                        if acceptance {
                            &[][..]
                        } else {
                            images.as_slice()
                        }
                    );
                    assert!(
                        r.settings().unwrap().confirmed_lease.is_none(),
                        "panel does not manufacture a runtime lease"
                    );
                });
            }
            assert_eq!(captured.borrow().len(), 2);
        }
    }
}

#[gpui_kit::test]
fn connected_session_with_missing_or_unsupported_policy_does_not_stage_images(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, _panel, cx) = setup_source(cx, 0);
    source.session_settings_required = true;
    source.resource.attach_runtime(1).unwrap();
    source.resource.settings.runtime_confirmed = true;
    source.resource.settings.confirmed = Some(octarium_agent_protocol::SessionSelection {
        settings: Some(octarium_agent_protocol::SessionSettingsFacts::discovered(
            1,
            vec![],
            false,
            false,
        )),
        ..Default::default()
    });
    source.publish(&resource, cx);
    let image = loaded(A).payload;
    resource.read_with(cx, |r, _| {
        assert!(!r.images_available());
        assert_eq!(
            r.validate_input("", std::slice::from_ref(&image)),
            Err(octarium_domain::session::prompt::PromptInputError::DiscoveryRequired)
        );
    });
}
