use super::*;

#[gpui_kit::test]
fn typed_dialog_answers_preserve_exact_text_and_cancel_each_method(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let replies = Rc::new(RefCell::new(Vec::new()));
    let log = replies.clone();
    panel.update(cx, |panel, _| {
        panel.set_extension_sink(Rc::new(move |session, answer, _| {
            log.borrow_mut().push((session.clone(), answer));
            true
        }));
    });
    let session = resource.read_with(cx, |resource, _| resource.summary().id.clone());
    let exact = "  原样 文\t\n\n";
    let mut expected = Vec::new();
    for (index, method) in [ExtensionMethod::Input, ExtensionMethod::Editor]
        .into_iter()
        .enumerate()
    {
        // Input is deliberately single-line; Textarea retains newlines. The
        // reply must preserve the respective widget's bytes, not normalize them.
        let sample = match method {
            ExtensionMethod::Input => "  原样 文\t",
            ExtensionMethod::Editor => exact,
            _ => unreachable!(),
        };
        for (sample_index, value) in ["", sample].into_iter().enumerate() {
            let mut request =
                extension_request(&format!("text-{index}-{sample_index}"), method.clone());
            request.prefill = Some(value.into());
            set_extension_request(&mut source, &resource, request, cx);
            render_frame(cx);
            let control = match method {
                ExtensionMethod::Input => "extension-input-submit",
                ExtensionMethod::Editor => "extension-editor-submit",
                _ => unreachable!(),
            };
            cx.update(|window, cx| window.click(control, cx));
            expected.push((session.clone(), ExtensionAnswer::Text(value.into())));
            assert_eq!(*replies.borrow(), expected);
        }
    }
    let mut select = extension_request("select-exact", ExtensionMethod::Select);
    select.options = vec![exact.into()];
    set_extension_request(&mut source, &resource, select, cx);
    render_frame(cx);
    cx.update(|window, cx| window.click("extension-option-0", cx));
    expected.push((session.clone(), ExtensionAnswer::Text(exact.into())));
    assert_eq!(*replies.borrow(), expected);

    for (index, method) in [
        ExtensionMethod::Select,
        ExtensionMethod::Confirm,
        ExtensionMethod::Input,
        ExtensionMethod::Editor,
    ]
    .into_iter()
    .enumerate()
    {
        set_extension_request(
            &mut source,
            &resource,
            extension_request(&format!("cancel-{index}"), method),
            cx,
        );
        render_frame(cx);
        cx.update(|window, cx| window.click("extension-cancel", cx));
        expected.push((session.clone(), ExtensionAnswer::Cancel));
        assert_eq!(*replies.borrow(), expected);
    }
}

#[gpui_kit::test]
fn stale_typed_dialog_answer_never_reaches_the_sink(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let replies = Rc::new(RefCell::new(Vec::new()));
    let log = replies.clone();
    panel.update(cx, |panel, _| {
        panel.set_extension_sink(Rc::new(move |_, answer, _| {
            log.borrow_mut().push(answer);
            true
        }));
    });
    set_extension_request(
        &mut source,
        &resource,
        extension_request("old", ExtensionMethod::Input),
        cx,
    );
    render_frame(cx);
    let mut current = extension_request("current", ExtensionMethod::Input);
    current.prefill = Some("keep current 文\t".into());
    set_extension_request(&mut source, &resource, current, cx);
    render_frame(cx);
    panel.update(cx, |panel, cx| {
        panel.answer_extension("old", ExtensionAnswer::Text("old answer".into()), cx);
    });
    assert!(replies.borrow().is_empty());
    assert_eq!(
        panel.read_with(cx, |panel, cx| panel
            .extension_input
            .read(cx)
            .value()
            .to_string()),
        "keep current 文\t"
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource
            .conversation()
            .unwrap()
            .pending_extension_request
            .as_ref()
            .unwrap()
            .id
            .clone()),
        "current"
    );
    assert!(panel.read_with(cx, |panel, _| panel.notice.is_some()));
}
