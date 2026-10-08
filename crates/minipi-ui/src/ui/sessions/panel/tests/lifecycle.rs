use super::{
    CloseRequest, CloseSink, Rc, RefCell, RuntimeState, SESSION_PANEL_NAME, SessionId, StopSink,
    TestAppContext, WorkspacePanelPayload, activate, encode_panel_state, render_frame, setup,
    setup_with_root,
};

use gpui_kit::component::dock::{BasePanel as _, Panel as _};

use gpui_kit::test::TestWindowExt as _;

#[gpui_kit::test]
fn panel_identity_dump_and_activation_retain_the_resource(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 3);
    let resource_id = resource.entity_id();
    let scroller_id = panel.read_with(cx, |panel, _| panel.scroller().entity_id());
    resource.update(cx, |resource, _| {
        assert!(resource.attach_runtime(9).is_ok());
    });

    panel.read_with(cx, |panel, app| {
        assert_eq!(panel.panel_name(), SESSION_PANEL_NAME);
        assert_eq!(
            panel.dump(app),
            encode_panel_state(&WorkspacePanelPayload::Session(SessionId::new(
                "session-probe"
            )))
        );
        assert!(
            !panel.closable(app),
            "the stock dock close cannot remove a session tab"
        );
        assert_eq!(panel.tab_name(app), Some("Probe session".into()));
    });
    assert!(panel.read_with(cx, |panel, _| panel.matches_resource(&resource)));
    assert_eq!(resource.entity_id(), resource_id);

    activate(&panel, true, cx);
    assert!(resource.read_with(cx, |resource, _| resource.is_active()));
    assert!(resource.read_with(cx, |resource, _| resource.mounts_conversation()));
    activate(&panel, false, cx);
    assert!(!resource.read_with(cx, |resource, _| resource.is_active()));
    assert!(!resource.read_with(cx, |resource, _| resource.mounts_conversation()));
    activate(&panel, true, cx);

    // Activation is presentation only: the same resource, the same scroller,
    // the same runtime generation, and the same conversation.
    assert_eq!(resource.entity_id(), resource_id);
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.scroller().entity_id()),
        scroller_id
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(9)
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.conversation().timeline.len()),
        3
    );

    // Removal notifies the resource but never disposes it; the shell's close
    // coordinator owns release.
    panel.update_in(cx, |panel, window, cx| panel.on_removed(window, cx));
    assert!(!resource.read_with(cx, |resource, _| resource.is_active()));
    assert!(!resource.read_with(cx, |resource, _| resource.is_disposed()));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(9)
    );
}

#[gpui_kit::test]
fn resource_close_directives_require_controller_cleanup(cx: &mut TestAppContext) {
    let (resource, _panel, cx) = setup(cx, 0);
    assert_eq!(
        resource.update(cx, |resource, _| resource
            .request_close(std::time::Instant::now())),
        CloseRequest::ReleaseImmediately
    );
    assert!(resource.read_with(cx, |resource, _| resource.is_disposed()));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        None
    );

    let (resource, _panel, cx) = setup(cx, 0);
    resource.update(cx, |resource, _| {
        assert!(resource.attach_runtime(3).is_ok());
        resource.set_runtime_state(RuntimeState::Idle);
    });
    assert_eq!(
        resource.update(cx, |resource, _| resource
            .request_close(std::time::Instant::now())),
        CloseRequest::ReleaseRuntime { generation: 3 }
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(3),
        "the panel reports a release directive without detaching the process"
    );
    assert!(!resource.read_with(cx, |resource, _| resource.is_disposed()));
    assert!(!resource.update(cx, |resource, _| resource.note_stopped(2)));
    assert!(!resource.read_with(cx, |resource, _| resource.is_disposed()));
    assert!(resource.update(cx, |resource, _| resource.note_stopped(3)));
    assert!(resource.read_with(cx, |resource, _| resource.is_disposed()));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        None
    );

    let (resource, panel, cx) = setup(cx, 0);
    resource.update(cx, |resource, _| {
        assert!(resource.attach_runtime(3).is_ok());
        resource
            .conversation_mut()
            .steering_queue
            .push("queued".into());
    });
    assert_eq!(
        resource.update(cx, |resource, _| resource
            .request_close(std::time::Instant::now())),
        CloseRequest::AwaitDecision
    );
    assert!(resource.update(cx, |resource, _| resource.cancel_close()));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(3),
        "cancelling an active close must leave the runtime generation untouched"
    );
    assert!(!resource.read_with(cx, |resource, _| resource.is_disposed()));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource
            .conversation()
            .steering_queue
            .clone()),
        vec!["queued"]
    );
    assert!(panel.read_with(cx, |panel, _| panel.matches_resource(&resource)));
}

#[gpui_kit::test]
fn stop_and_end_reach_the_injected_sinks(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    let stops: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let ends: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let stop_log = stops.clone();
    let end_log = ends.clone();
    panel.update(cx, |panel, _| {
        let stop: StopSink =
            Rc::new(move |session_id, _| stop_log.borrow_mut().push(session_id.0.clone()));
        let end: CloseSink =
            Rc::new(move |session_id, _| end_log.borrow_mut().push(session_id.0.clone()));
        panel.set_stop_sink(stop);
        panel.set_close_sink(end);
    });
    activate(&panel, true, cx);
    render_frame(cx);
    // A settled session offers End but no Stop, because there is no active
    // work to abort.
    cx.update(|window, _| {
        assert!(window.try_find("session-stop").is_none());
        assert!(window.try_find("session-end").is_some());
    });
    cx.update(|window, cx| window.click("session-end", cx));
    assert_eq!(ends.borrow().as_slice(), ["session-probe".to_owned()]);
    assert!(stops.borrow().is_empty());

    resource.update(cx, |resource, cx| {
        resource.set_runtime_state(RuntimeState::Running);
        cx.notify();
    });
    cx.run_until_parked();
    render_frame(cx);
    cx.update(|window, _| {
        assert!(
            window.try_find("session-composer-send").is_some(),
            "connected but settled session still offers Send"
        );
        assert!(window.try_find("session-stop").is_none());
    });
    resource.update(cx, |resource, cx| {
        resource.conversation_mut().phase = crate::domain::ConversationPhase::Streaming;
        cx.notify();
    });
    cx.run_until_parked();
    render_frame(cx);
    cx.update(|window, _| {
        assert!(
            window.try_find("session-composer-send").is_none(),
            "Stop replaces Send while generating"
        );
        assert!(window.try_find("session-stop").is_some());
    });
    cx.update(|window, cx| window.click("session-stop", cx));
    assert_eq!(stops.borrow().as_slice(), ["session-probe".to_owned()]);
}

#[gpui_kit::test]
fn retrying_and_compacting_offer_stop_instead_of_send(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    let stops: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let stop_log = stops.clone();
    panel.update(cx, |panel, _| {
        panel.set_stop_sink(Rc::new(move |session_id, _| {
            stop_log.borrow_mut().push(session_id.0.clone());
        }));
    });
    activate(&panel, true, cx);
    for (index, phase) in [
        crate::domain::ConversationPhase::Retrying,
        crate::domain::ConversationPhase::Compacting,
    ]
    .into_iter()
    .enumerate()
    {
        resource.update(cx, |resource, cx| {
            resource.conversation_mut().phase = phase;
            cx.notify();
        });
        cx.run_until_parked();
        render_frame(cx);
        cx.update(|window, _| {
            assert!(window.try_find("session-composer-send").is_none());
            let stop = window.find("session-stop");
            assert_eq!(stop.label(), Some("Stop active work"));
            assert!(window.try_find("session-end").is_some());
        });
        cx.update(|window, cx| window.click("session-stop", cx));
        assert_eq!(stops.borrow().len(), index + 1);
    }
}

#[gpui_kit::test]
fn moving_the_panel_between_panes_never_stops_the_runtime(cx: &mut TestAppContext) {
    let (root, resource, panel, cx) = setup_with_root(cx, 4);
    let stops: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let log = stops.clone();
    panel.update(cx, |panel, _| {
        let stop: StopSink =
            Rc::new(move |session_id, _| log.borrow_mut().push(session_id.0.clone()));
        panel.set_stop_sink(stop);
    });
    activate(&panel, true, cx);
    resource.update(cx, |resource, _| {
        assert!(resource.attach_runtime(5).is_ok());
        resource.set_runtime_state(RuntimeState::Running);
    });
    render_frame(cx);
    for right_pane in [true, false] {
        root.update(cx, |harness, cx| {
            harness.right_pane = right_pane;
            cx.notify();
        });
        render_frame(cx);
    }
    assert!(
        stops.borrow().is_empty(),
        "a pane move must not stop or restart Pi"
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(5)
    );
}
