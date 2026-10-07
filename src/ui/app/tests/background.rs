use super::{
    AppView, Arc, ConversationPhase, Duration, EmptyHarness, ExtensionMethod, ExtensionRequest,
    Instant, Rc, RefCell, RuntimeSupervisor, SessionController, TestAppContext, drain_until,
    fake_pi_for_event_batch, init_themed_app, next_frame, open_idle_session, run_ready_tasks,
    thread, wait_for_file,
};

#[gpui_kit::test]
fn worker_wakes_coalesce_into_one_real_frame_callback(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = AppView::new(window, cx);
        view.saved.startup_metadata_request = None;
        view
    });
    run_ready_tasks(cx);
    while next_frame(cx) != 0 {
        run_ready_tasks(cx);
    }
    let wake = view.read_with(cx, |view, _| Arc::clone(&view.background.session_wake));
    for _ in 0..128 {
        wake.send();
    }
    run_ready_tasks(cx);
    // A second burst while the frame is scheduled must not add a callback.
    for _ in 0..128 {
        wake.send();
        run_ready_tasks(cx);
    }
    assert_eq!(next_frame(cx), 1);
    assert_eq!(next_frame(cx), 0);
    drop(view);
}

#[gpui_kit::test]
fn empty_poll_does_not_request_another_frame(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = AppView::new(window, cx);
        view.saved.startup_metadata_request = None;
        view
    });
    run_ready_tasks(cx);
    while next_frame(cx) != 0 {
        run_ready_tasks(cx);
    }
    let wake = view.read_with(cx, |view, _| Arc::clone(&view.background.session_wake));
    wake.send();
    run_ready_tasks(cx);
    assert_eq!(next_frame(cx), 1);
    run_ready_tasks(cx);
    assert_eq!(next_frame(cx), 0, "an empty drain cannot spin frames");
}

#[cfg(unix)]
/// A live runtime with no output yet. The frame requests a poll, the poll
/// returns an empty batch, and nothing schedules another frame: only a
/// worker result or deferred work may do that, never the empty poll itself.

#[gpui_kit::test]
fn empty_poll_from_a_live_runtime_does_not_request_another_frame(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let script = fake_pi_for_event_batch(directory.path());
    let (view, cx) = cx.add_window_view(AppView::new);
    view.update_in(cx, |view, _, _| {
        view.saved.startup_metadata_request = None;
        view.session_ui.sessions = Some(Rc::new(RefCell::new(SessionController::new(
            RuntimeSupervisor::new(script),
            directory.path().join("sessions"),
        ))));
    });
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "quiet-batch");
    view.update_in(cx, |view, _, cx| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow_mut()
            .ensure_runtime(&id, cx)
            .unwrap();
    });
    wait_for_file(&directory.path().join("ready-batch"));
    drain_until(&view, cx, |view, cx| {
        view.session_resource(&id)
            .unwrap()
            .read_with(cx, |resource, _| resource.runtime_generation().is_some())
    });
    run_ready_tasks(cx);
    while next_frame(cx) != 0 {
        run_ready_tasks(cx);
    }
    view.update_in(cx, |view, window, cx| {
        view.schedule_session_frame(window, cx)
    });
    run_ready_tasks(cx);
    assert_eq!(next_frame(cx), 1, "the probe frame must run once");
    run_ready_tasks(cx);
    assert_eq!(
        next_frame(cx),
        0,
        "an empty poll result cannot schedule another frame"
    );
}

#[gpui_kit::test]
fn dropping_view_with_pending_worker_wake_is_safe(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = AppView::new(window, cx);
        view.saved.startup_metadata_request = None;
        view
    });
    run_ready_tasks(cx);
    while next_frame(cx) != 0 {
        run_ready_tasks(cx);
    }
    let wake = view.read_with(cx, |view, _| Arc::clone(&view.background.session_wake));
    wake.send();
    run_ready_tasks(cx);
    cx.update(|window, cx| {
        window.replace_root(cx, |_, _| EmptyHarness);
    });
    let weak = view.downgrade();
    drop(view);
    run_ready_tasks(cx);
    assert!(
        weak.upgrade().is_none(),
        "the callback must not retain AppView"
    );
    assert_eq!(next_frame(cx), 1, "the weak callback is harmless");
    assert_eq!(next_frame(cx), 0);
    // A wake after the receiver has gone is a no-op, not a worker panic.
    wake.send();
}

#[cfg(unix)]
/// A batch exceeding one quota projects across several frames without a per-chunk tick.
#[gpui_kit::test]
fn deferred_batch_advances_on_frames_without_a_tick_per_chunk(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let script = fake_pi_for_event_batch(directory.path());
    let (view, cx) = cx.add_window_view(AppView::new);
    view.update_in(cx, |view, _, _| {
        view.saved.startup_metadata_request = None;
        view.session_ui.sessions = Some(Rc::new(RefCell::new(SessionController::new(
            RuntimeSupervisor::new(script),
            directory.path().join("sessions"),
        ))));
        let wake = Arc::clone(&view.background.session_wake);
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow_mut()
            .set_worker_wake(Arc::new(move || wake.send()));
    });
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "frame-batch");
    view.update_in(cx, |view, _, cx| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow_mut()
            .ensure_runtime(&id, cx)
            .unwrap();
    });
    wait_for_file(&directory.path().join("ready-batch"));
    // Initial runtime start is asynchronous; this controlled drain attaches
    // its generation before the fake process releases the event batch.
    drain_until(&view, cx, |view, cx| {
        view.session_resource(&id)
            .unwrap()
            .read_with(cx, |resource, _| resource.runtime_generation().is_some())
    });
    // Finish startup's pending frames before releasing output, so the
    // explicit frame below probes the runtime rather than coalescing with
    // an already scheduled startup callback.
    run_ready_tasks(cx);
    while next_frame(cx) != 0 {
        run_ready_tasks(cx);
    }
    std::fs::write(directory.path().join("release-batch"), "").unwrap();
    // The fake process writes the whole batch and exits. Its exit marker
    // precedes the separate stdout reader; give that reader a chance to
    // enqueue the records. An early empty poll can still race it, so the
    // maintenance fallback below remains part of the test contract.
    wait_for_file(&directory.path().join("batch-exited"));
    thread::sleep(Duration::from_millis(100));
    let wake = view.read_with(cx, |view, _| Arc::clone(&view.background.session_wake));
    // One frame starts the poll chain. Every later frame is produced by the
    // controller (deferred intake) or by the poll worker's wake token.
    view.update_in(cx, |view, window, cx| {
        view.schedule_session_frame(window, cx)
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut drained = 0;
    let mut frames_seen = 0;
    let mut discovery_ticks = 0;
    while drained < 130 {
        assert!(
            Instant::now() < deadline,
            "the batch did not project: rows={drained} frames={frames_seen} ticks={discovery_ticks}"
        );
        // Forward only a token the poll worker actually posted.
        wake.deliver_worker_wake();
        run_ready_tasks(cx);
        let frames = next_frame(cx);
        frames_seen += frames;
        if frames > 0 {
            drained = view.read_with(cx, |view, cx| {
                view.session_resource(&id)
                    .unwrap()
                    .read_with(cx, |resource, _| resource.conversation().timeline.len())
            });
            continue;
        }
        // No worker wake produced a frame. The stdout reader may not have
        // queued the batch yet, and an empty poll deliberately posts no
        // wake, so retry discovery through the maintenance tick. Every
        // nonempty batch still schedules its own frame, which is why the
        // frame count below must exceed the single initial probe.
        discovery_ticks += 1;
        view.update_in(cx, |view, window, cx| {
            view.poll_updates(window, cx);
        });
        thread::sleep(Duration::from_millis(2));
    }
    assert!(
        frames_seen >= 2,
        "a batch over one event quota must span several frames"
    );
    let mut callbacks = 0;
    loop {
        let count = next_frame(cx);
        callbacks += count;
        if count == 0 {
            break;
        }
        assert!(callbacks < 10, "empty frames must not spin");
    }
}

#[cfg(unix)]
/// The tick notices output arriving after a nonblocking empty poll.
#[gpui_kit::test]
fn maintenance_tick_discovers_output_that_arrives_after_an_empty_poll(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let script = fake_pi_for_event_batch(directory.path());
    let (view, cx) = cx.add_window_view(AppView::new);
    view.update_in(cx, |view, _, _| {
        view.saved.startup_metadata_request = None;
        view.session_ui.sessions = Some(Rc::new(RefCell::new(SessionController::new(
            RuntimeSupervisor::new(script),
            directory.path().join("sessions"),
        ))));
    });
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "tick-batch");
    view.update_in(cx, |view, _, cx| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow_mut()
            .ensure_runtime(&id, cx)
            .unwrap();
    });
    wait_for_file(&directory.path().join("ready-batch"));
    drain_until(&view, cx, |view, cx| {
        view.session_resource(&id)
            .unwrap()
            .read_with(cx, |resource, _| resource.runtime_generation().is_some())
    });
    view.update_in(cx, |view, window, cx| {
        view.poll_updates(window, cx);
    });
    let initial_rows = view.read_with(cx, |view, cx| {
        view.session_resource(&id)
            .unwrap()
            .read_with(cx, |resource, _| resource.conversation().timeline.len())
    });
    assert_eq!(
        initial_rows, 0,
        "the gated fake process has written nothing yet"
    );

    std::fs::write(directory.path().join("release-batch"), "").unwrap();
    wait_for_file(&directory.path().join("batch-written"));
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut rows = initial_rows;
    let mut frames_seen = 0;
    while rows < 130 {
        assert!(
            Instant::now() < deadline,
            "the maintenance tick must discover later output: rows={rows} frames={frames_seen} marker={} queued={}",
            directory.path().join("batch-written").exists(),
            view.read_with(cx, |view, _| {
                view.session_ui
                    .sessions
                    .as_ref()
                    .unwrap()
                    .borrow()
                    .queued_events()
            })
        );
        // Complete ready GPUI tasks before and after the maintenance pass;
        // frame callbacks cannot re-enter the AppView update below.
        run_ready_tasks(cx);
        frames_seen += next_frame(cx);
        view.update_in(cx, |view, window, cx| {
            view.poll_updates(window, cx);
        });
        run_ready_tasks(cx);
        frames_seen += next_frame(cx);
        thread::sleep(Duration::from_millis(2));
        rows = view.read_with(cx, |view, cx| {
            view.session_resource(&id)
                .unwrap()
                .read_with(cx, |resource, _| resource.conversation().timeline.len())
        });
    }
    assert!(
        frames_seen > 0,
        "deferred events must schedule a GPUI frame"
    );
}

#[gpui_kit::test]
fn shell_tick_expires_extension_dialog_even_without_runtime_events(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let (view, cx) = cx.add_window_view(AppView::new);
    view.update_in(cx, |view, _, _| view.saved.startup_metadata_request = None);
    let id = open_idle_session(&view, cx, directory.path().to_path_buf(), "expired-dialog");
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    resource.update(cx, |resource, _| {
        resource.conversation_mut().pending_extension_request = Some(ExtensionRequest {
            id: "expired".into(),
            method: ExtensionMethod::Input,
            title: None,
            message: None,
            options: vec![],
            placeholder: None,
            prefill: None,
            timeout_ms: None,
            raw: serde_json::Value::Null,
        });
        resource.conversation_mut().pending_extension_deadline =
            Some(Instant::now() - Duration::from_secs(1));
        resource.conversation_mut().phase = ConversationPhase::WaitingForInput;
    });
    view.update_in(cx, |view, window, cx| {
        view.poll_updates(window, cx);
    });
    assert!(resource.read_with(cx, |resource, _| {
        resource.conversation().pending_extension_request.is_none()
    }));
}
