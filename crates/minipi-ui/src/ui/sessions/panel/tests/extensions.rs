use super::{
    ActivityItem, ActivityKind, ActivityState, ConversationPhase, ExtensionMethod, ExtensionSink,
    ExtensionWidgetState, Rc, RefCell, RuntimeState, TestAppContext, Value, activate,
    extension_request, focus_extension_input, json, render_frame, set_extension_request, setup,
    setup_ab,
};

use gpui_kit::test::TestWindowExt as _;

#[gpui_kit::test]
fn two_panels_keep_independent_extension_dialogs_and_drafts(cx: &mut TestAppContext) {
    let (_root, resource_a, resource_b, panel_a, panel_b, cx) = setup_ab(cx);
    set_extension_request(
        &resource_a,
        extension_request("req-a", ExtensionMethod::Input),
        cx,
    );
    set_extension_request(
        &resource_b,
        extension_request("req-b", ExtensionMethod::Input),
        cx,
    );
    render_frame(cx);

    assert!(panel_a.read_with(cx, |panel, cx| {
        panel.extension_binding.answer_eligible(
            "req-a",
            resource_a
                .read(cx)
                .conversation()
                .pending_extension_request
                .as_ref(),
        )
    }));
    assert!(panel_b.read_with(cx, |panel, cx| {
        panel.extension_binding.answer_eligible(
            "req-b",
            resource_b
                .read(cx)
                .conversation()
                .pending_extension_request
                .as_ref(),
        )
    }));

    focus_extension_input(&panel_a, cx);
    cx.update(|window, cx| window.input("typed into A", cx));
    assert_eq!(
        panel_a.read_with(cx, |panel, cx| panel
            .extension_input
            .read(cx)
            .value()
            .to_string()),
        "typed into A"
    );
    assert_eq!(
        panel_b.read_with(cx, |panel, cx| panel
            .extension_input
            .read(cx)
            .value()
            .to_string()),
        "",
        "typing in one panel must not reach another panel's dialog"
    );

    // The retained Editor has its own unsent bytes even for the same request.
    panel_a.update_in(cx, |panel, window, cx| {
        panel.extension_editor.update(cx, |editor, cx| {
            editor.set_value("editor A\t\n\n".to_owned(), window, cx);
        });
    });

    set_extension_request(
        &resource_a,
        extension_request("req-a-2", ExtensionMethod::Input),
        cx,
    );
    render_frame(cx);
    assert_eq!(
        panel_a.read_with(cx, |panel, cx| panel
            .extension_input
            .read(cx)
            .value()
            .to_string()),
        "",
        "a superseding request starts from its own prefill"
    );
    assert!(!panel_a.read_with(cx, |panel, cx| {
        panel.extension_binding.answer_eligible(
            "req-a",
            resource_a
                .read(cx)
                .conversation()
                .pending_extension_request
                .as_ref(),
        )
    }));

    set_extension_request(
        &resource_a,
        extension_request("req-a", ExtensionMethod::Input),
        cx,
    );
    render_frame(cx);
    assert_eq!(
        panel_a.read_with(cx, |panel, cx| panel
            .extension_input
            .read(cx)
            .value()
            .to_string()),
        "typed into A",
        "returning to an earlier request restores that request's own draft"
    );
    assert_eq!(
        panel_a.read_with(cx, |panel, cx| panel
            .extension_editor
            .read(cx)
            .value()
            .to_string()),
        "editor A\t\n\n",
        "Editor restoration must remain independent of the Input draft"
    );
    assert_eq!(
        panel_b.read_with(cx, |panel, cx| panel
            .extension_input
            .read(cx)
            .value()
            .to_string()),
        "",
        "panel B is untouched by panel A's request churn"
    );
}

#[gpui_kit::test]
fn extension_dialog_controls_route_replies_through_the_injected_sink(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    let replies: Rc<RefCell<Vec<(String, Value)>>> = Rc::new(RefCell::new(Vec::new()));
    let log = replies.clone();
    let sink_resource = resource.clone();
    panel.update(cx, |panel, _| {
        let sink: ExtensionSink = Rc::new(move |session_id, value, cx| {
            log.borrow_mut().push((session_id.0.clone(), value));
            sink_resource.update(cx, |resource, cx| {
                let conversation = resource.conversation_mut();
                conversation.pending_extension_request = None;
                conversation.pending_extension_deadline = None;
                cx.notify();
            });
            true
        });
        panel.set_extension_sink(sink);
    });

    set_extension_request(
        &resource,
        extension_request("sel-1", ExtensionMethod::Select),
        cx,
    );
    render_frame(cx);
    cx.update(|window, cx| window.click("extension-option-1", cx));
    assert_eq!(
        replies.borrow().last().map(|(_, value)| value.clone()),
        Some(json!({ "value": "beta" }))
    );

    set_extension_request(
        &resource,
        extension_request("confirm-1", ExtensionMethod::Confirm),
        cx,
    );
    render_frame(cx);
    cx.update(|window, cx| window.click("extension-confirm", cx));
    assert_eq!(
        replies.borrow().last().map(|(_, value)| value.clone()),
        Some(json!({ "confirmed": true }))
    );

    set_extension_request(
        &resource,
        extension_request("confirm-2", ExtensionMethod::Confirm),
        cx,
    );
    render_frame(cx);
    cx.update(|window, cx| window.click("extension-decline", cx));
    assert_eq!(
        replies.borrow().last().map(|(_, value)| value.clone()),
        Some(json!({ "confirmed": false }))
    );

    set_extension_request(
        &resource,
        extension_request("input-1", ExtensionMethod::Input),
        cx,
    );
    render_frame(cx);
    focus_extension_input(&panel, cx);
    cx.update(|window, cx| window.input("typed answer", cx));
    cx.update(|window, cx| window.click("extension-input-submit", cx));
    assert_eq!(
        replies.borrow().last().map(|(_, value)| value.clone()),
        Some(json!({ "value": "typed answer" }))
    );

    set_extension_request(
        &resource,
        extension_request("editor-1", ExtensionMethod::Editor),
        cx,
    );
    render_frame(cx);
    let editor_focus = panel.read_with(cx, |panel, cx| {
        panel
            .extension_editor
            .read(cx)
            .presentation()
            .focus_handle()
            .clone()
    });
    cx.update(|window, cx| {
        editor_focus.focus(window, cx);
        window.input("multi line", cx);
    });
    cx.update(|window, cx| window.click("extension-editor-submit", cx));
    assert_eq!(
        replies.borrow().last().map(|(_, value)| value.clone()),
        Some(json!({ "value": "multi line" }))
    );
}

#[gpui_kit::test]
fn rejected_extension_reply_keeps_the_typed_text_and_the_request(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    panel.update(cx, |panel, _| {
        let sink: ExtensionSink = Rc::new(|_, _, _| false);
        panel.set_extension_sink(sink);
    });
    set_extension_request(
        &resource,
        extension_request("reject-1", ExtensionMethod::Input),
        cx,
    );
    render_frame(cx);
    focus_extension_input(&panel, cx);
    cx.update(|window, cx| window.input("do not lose me", cx));
    cx.update(|window, cx| window.click("extension-input-submit", cx));
    assert_eq!(
        panel.read_with(cx, |panel, cx| panel
            .extension_input
            .read(cx)
            .value()
            .to_string()),
        "do not lose me",
        "a refused reply must keep the typed text"
    );
    assert!(panel.read_with(cx, |panel, _| panel.notice.is_some()));
    assert!(
        resource.read_with(cx, |resource, _| resource
            .conversation()
            .pending_extension_request
            .is_some()),
        "a refused reply leaves the request pending"
    );
}

#[gpui_kit::test]
fn status_widgets_model_and_thinking_render_on_the_panel(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 2);
    resource.update(cx, |resource, cx| {
        let conversation = resource.conversation_mut();
        conversation.current_provider = Some("anthropic".into());
        conversation.current_model = Some("claude-opus".into());
        conversation.current_thinking_level = Some("high".into());
        conversation
            .extension_statuses
            .insert("linter".into(), "clean".into());
        conversation.extension_widgets.insert(
            "tasks".into(),
            ExtensionWidgetState {
                lines: vec!["one".into(), "two".into()],
                placement: None,
            },
        );
        conversation.activities.insert(
            "bg-1".into(),
            ActivityItem {
                id: "bg-1".into(),
                label: "Background run".into(),
                kind: ActivityKind::BackgroundTask,
                state: ActivityState::Running,
                external_id: Some("task-1234567890abcdef".into()),
                source_tool_call_id: None,
                latest: Some(json!({ "status": "running" })),
                history_derived: false,
            },
        );
        conversation.phase = ConversationPhase::Streaming;
        resource.set_runtime_state(RuntimeState::Running);
        cx.notify();
    });
    activate(&panel, true, cx);
    render_frame(cx);

    let retained_status = resource.read_with(cx, |resource, _| {
        resource
            .conversation()
            .extension_statuses
            .get("linter")
            .cloned()
    });
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-model-context").label(),
            Some("Choose model: anthropic / claude-opus")
        );
        assert_eq!(
            window.find("session-thinking-level").label(),
            Some("Choose thinking level: High")
        );
        assert!(window.try_find("session-activity-shelf").is_none());
        assert!(window.try_find("session-activity-bg-1").is_none());
        assert!(window.try_find("session-extension-status-linter").is_none());
        assert_eq!(
            retained_status,
            Some("clean".into()),
            "extension status stays retained even though its shelf presentation is intentionally hidden"
        );
        assert_eq!(
            window.find("session-extension-widget-tasks").label(),
            Some("one\ntwo")
        );
    });
}
