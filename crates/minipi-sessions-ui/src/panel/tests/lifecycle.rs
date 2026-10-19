use super::{
    CloseRequest, Rc, RefCell, RuntimeState, SESSION_PANEL_NAME, SessionId, StopSink,
    TestAppContext, WorkspacePanelPayload, activate, encode_panel_state, render_frame,
    setup_source, setup_with_source,
};

use gpui_kit::component::dock::{BasePanel as _, Panel as _};

use gpui_kit::test::TestWindowExt as _;

#[gpui_kit::test]
fn panel_identity_dump_and_activation_retain_the_resource(cx: &mut TestAppContext) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 3);
    let resource_id = resource.entity_id();
    let scroller_id = panel.read_with(cx, |panel, _| panel.scroller().entity_id());
    assert!(presentation_source.resource.attach_runtime(9).is_ok());
    presentation_source.publish(&resource, cx);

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
        resource.read_with(cx, |resource, _| resource
            .conversation()
            .unwrap()
            .timeline
            .len()),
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
    let (mut presentation_source, resource, _panel, cx) = setup_source(cx, 0);
    let request = presentation_source
        .resource
        .request_close(std::time::Instant::now());
    let phase = presentation_source.resource.close_phase();
    presentation_source.publish(&resource, cx);
    resource.update(cx, |resource, _| resource.present_backend_close(phase));
    assert_eq!(request, CloseRequest::ReleaseImmediately);
    assert!(resource.read_with(cx, |resource, _| resource.is_disposed()));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        None
    );

    let (mut presentation_source, resource, _panel, cx) = setup_source(cx, 0);
    assert!(presentation_source.resource.attach_runtime(3).is_ok());
    presentation_source
        .resource
        .set_runtime_state(RuntimeState::Idle);
    presentation_source.publish(&resource, cx);
    let request = presentation_source
        .resource
        .request_close(std::time::Instant::now());
    let phase = presentation_source.resource.close_phase();
    resource.update(cx, |resource, _| resource.present_backend_close(phase));
    assert_eq!(request, CloseRequest::ReleaseRuntime { generation: 3 });
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(3),
        "the panel reports a release directive without detaching the process"
    );
    assert!(!resource.read_with(cx, |resource, _| resource.is_disposed()));
    assert!(!presentation_source.resource.note_stopped(2));
    assert!(!resource.read_with(cx, |resource, _| resource.is_disposed()));
    assert!(presentation_source.resource.note_stopped(3));
    let phase = presentation_source.resource.close_phase();
    presentation_source.publish(&resource, cx);
    resource.update(cx, |resource, _| resource.present_backend_close(phase));
    assert!(resource.read_with(cx, |resource, _| resource.is_disposed()));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        None
    );

    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    assert!(presentation_source.resource.attach_runtime(3).is_ok());
    presentation_source
        .resource
        .conversation_mut()
        .steering_queue
        .push("queued".into());
    presentation_source.publish(&resource, cx);
    let request = presentation_source
        .resource
        .request_close(std::time::Instant::now());
    assert_eq!(request, CloseRequest::AwaitDecision);
    assert!(presentation_source.resource.cancel_close());
    let phase = presentation_source.resource.close_phase();
    presentation_source.publish(&resource, cx);
    resource.update(cx, |resource, _| resource.present_backend_close(phase));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        Some(3),
        "cancelling an active close must leave the runtime generation untouched"
    );
    assert!(!resource.read_with(cx, |resource, _| resource.is_disposed()));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource
            .conversation()
            .unwrap()
            .steering_queue
            .clone()),
        vec!["queued"]
    );
    assert!(panel.read_with(cx, |panel, _| panel.matches_resource(&resource)));
}

#[gpui_kit::test]
fn stop_reaches_the_injected_sink(cx: &mut TestAppContext) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    let stops: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let stop_log = stops.clone();
    panel.update(cx, |panel, _| {
        let stop: StopSink =
            Rc::new(move |session_id, _| stop_log.borrow_mut().push(session_id.0.clone()));
        panel.set_stop_sink(stop);
    });
    activate(&panel, true, cx);
    render_frame(cx);
    // A settled session offers no Stop, because there is no active work to abort.
    cx.update(|window, _| {
        assert!(window.try_find("session-stop").is_none());
    });
    assert!(stops.borrow().is_empty());

    presentation_source
        .resource
        .set_runtime_state(RuntimeState::Running);
    presentation_source.publish(&resource, cx);
    cx.run_until_parked();
    render_frame(cx);
    cx.update(|window, _| {
        assert!(
            window.try_find("session-composer-send").is_none(),
            "running runtime without a draft hides Send"
        );
        assert_eq!(
            window.find("session-stop").label(),
            Some("Stop active work")
        );
    });
    presentation_source.resource.conversation_mut().phase =
        crate::domain::ConversationPhase::Streaming;
    presentation_source.publish(&resource, cx);
    cx.run_until_parked();
    render_frame(cx);
    cx.update(|window, _| {
        assert!(
            window.try_find("session-composer-send").is_none(),
            "empty input keeps Send hidden while generating"
        );
        assert!(window.try_find("session-stop").is_some());
    });
    cx.update(|window, cx| {
        window.click("session-composer-input", cx);
        window.input("queued while running", cx);
    });
    render_frame(cx);
    cx.update(|window, _| {
        assert!(window.try_find("session-composer-send").is_some());
        assert!(window.try_find("session-stop").is_some());
    });
    cx.update(|window, cx| window.click("session-stop", cx));
    assert_eq!(stops.borrow().as_slice(), ["session-probe".to_owned()]);
}

#[gpui_kit::test]
fn retrying_and_compacting_offer_send_alongside_runtime_stop(cx: &mut TestAppContext) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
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
        // The queued draft is written before the publish that notifies the panel,
        // so the composer rebinds to the queue slot already holding it.
        resource.update(cx, |resource, _| {
            resource.drafts_mut().steer = "queued draft".into()
        });
        presentation_source
            .resource
            .set_runtime_state(RuntimeState::Running);
        presentation_source.resource.conversation_mut().phase = phase;
        presentation_source.publish(&resource, cx);
        cx.run_until_parked();
        render_frame(cx);
        cx.update(|window, _| {
            assert_eq!(
                window.find("session-composer-send").label(),
                Some("Add message to queue")
            );
            let stop = window.find("session-stop");
            assert_eq!(stop.label(), Some("Stop active work"));
        });
        cx.update(|window, cx| window.click("session-stop", cx));
        assert_eq!(stops.borrow().len(), index + 1);
    }
}

#[gpui_kit::test]
fn moving_the_panel_between_panes_never_stops_the_runtime(cx: &mut TestAppContext) {
    let (root, mut presentation_source, resource, panel, cx) = setup_with_source(cx, 4);
    let stops: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let log = stops.clone();
    panel.update(cx, |panel, _| {
        let stop: StopSink =
            Rc::new(move |session_id, _| log.borrow_mut().push(session_id.0.clone()));
        panel.set_stop_sink(stop);
    });
    activate(&panel, true, cx);
    assert!(presentation_source.resource.attach_runtime(5).is_ok());
    presentation_source
        .resource
        .set_runtime_state(RuntimeState::Running);
    presentation_source.publish(&resource, cx);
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
