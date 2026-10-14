use super::{
    Arc, Duration, EmptyHarness, Instant, Rc, RefCell, RuntimeSupervisor, SessionController,
    TestAppContext, drain_until, fake_pi_for_event_batch, init_themed_app, next_frame,
    open_idle_session, run_ready_tasks, thread, wait_for_file,
};

#[gpui_kit::test]
fn worker_wakes_coalesce_into_one_real_frame_callback(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = crate::ui::test_support::app::new_isolated_app(window, cx);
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
        let mut view = crate::ui::test_support::app::new_isolated_app(window, cx);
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
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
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
        let mut view = crate::ui::test_support::app::new_isolated_app(window, cx);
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
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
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
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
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
    let directory = tempfile::tempdir().unwrap();
    let (view, cx) = super::close::backend_root_fixture(cx, directory.path());
    let id = super::close::backend_idle_session(
        &view,
        cx,
        directory.path().to_path_buf(),
        "expired-dialog",
    );
    let resource = view.read_with(cx, |view, _| view.session_resource(&id).unwrap());
    view.update(cx, |view, cx| {
        let result = view
            .session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow_mut()
            .submit_prompt(&id, "fixture-expired-extension", cx);
        assert!(matches!(
            result,
            Ok(_) | Err(crate::ui::sessions::controller::CommandFeedback::Deferred)
        ));
    });
    super::close::backend_wait(&view, cx, |_, cx| {
        resource
            .read(cx)
            .conversation()
            .pending_extension_request
            .is_some()
            && resource
                .read(cx)
                .conversation()
                .pending_extension_deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
    });
    // Expiry is a real versioned backend admission, never a presentation edit.
    // The shell tick adopts its published result without further runtime events.
    let (handle, workspace) = view.read_with(cx, |view, _| view.catalog_source().unwrap());
    let session = minipi_api::SessionKey {
        workspace,
        session: id.clone(),
    };
    let minipi_api::RequestPoll::Ready(Ok(minipi_api::QueryResult::Session(snapshot))) = handle
        .query(minipi_api::Query::Session {
            session: session.clone(),
        })
        .unwrap()
        .wait_timeout(Duration::from_secs(2))
        .unwrap()
    else {
        panic!("actual extension snapshot must settle")
    };
    let result = handle
        .command(minipi_api::Command::RespondToExtension {
            lease: minipi_api::identity::RuntimeLease {
                session,
                service: handle.identity(),
                generation: snapshot.generation.unwrap(),
            },
            request: "expired".into(),
            version: snapshot.extension_request_version.unwrap(),
            answer: minipi_api::commands::ExtensionAnswer::Cancel,
        })
        .unwrap()
        .wait_timeout(Duration::from_secs(2))
        .unwrap();
    assert!(
        matches!(result, minipi_api::RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::DeadlineExceeded)
    );
    view.update_in(cx, |view, window, cx| {
        view.poll_updates(window, cx);
    });
    super::close::backend_wait(&view, cx, |_, cx| {
        resource
            .read(cx)
            .conversation()
            .pending_extension_request
            .is_none()
    });
    assert!(resource.read_with(cx, |resource, _| {
        resource.conversation().pending_extension_request.is_none()
    }));
    std::fs::write(directory.path().join(format!("release-stop-{}", id.0)), "").unwrap();
    let owner = view.read_with(cx, |view, _| view.saved.backend_owner.clone().unwrap());
    owner
        .lock()
        .unwrap()
        .begin_shutdown(Duration::from_secs(2))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match owner.lock().unwrap().poll_shutdown().unwrap() {
            minipi_backend::app::OwnerShutdownPoll::Complete => break,
            minipi_backend::app::OwnerShutdownPoll::Failed(error) => panic!("{error}"),
            minipi_backend::app::OwnerShutdownPoll::Pending => {
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(2));
            }
        }
    }
}

mod typed_catalog {
    use super::super::startup::typed_discovery::fixture;
    use super::{EmptyHarness, TestAppContext, next_frame, run_ready_tasks};
    use crate::ui::sessions::controller::TypedCatalogOutcome;
    use crate::ui::shell::background::BackgroundEvent;
    use minipi_api::{BackendError, ErrorCode, Query, QueryResult, RequestPoll};
    use std::time::Duration;

    #[gpui_kit::test]
    fn guarded_consumer_rejects_foreign_service_workset_generation_and_record_keys(
        cx: &mut TestAppContext,
    ) {
        let directory = tempfile::tempdir().unwrap();
        let (view, _, cx) = fixture(cx, directory.path(), false);
        let (workspace, service, request, records) = view.read_with(cx, |view, _| {
            let (handle, workspace) = view.catalog_source().unwrap();
            let service = handle.identity();
            let request = handle
                .query(Query::DiscoverSessions {
                    workspace: workspace.clone(),
                })
                .unwrap();
            let RequestPoll::Ready(Ok(QueryResult::Sessions(records))) =
                request.wait_timeout(Duration::from_secs(2)).unwrap()
            else {
                panic!("actual discovery must finish");
            };
            (workspace, service, request.id().clone(), records)
        });
        for invalid in 0..8 {
            let mut outcome = TypedCatalogOutcome {
                workspace: workspace.clone(),
                service: service.clone(),
                generation: 1,
                request: request.clone(),
                result: Ok(records.clone()),
            };
            match invalid {
                0 => outcome.service.epoch += 1,
                1 => {
                    outcome.workspace.workspace =
                        crate::domain::workspace::WorkspaceId::parse("foreign-workset").unwrap()
                }
                2 => outcome.generation += 1,
                3 => outcome.request.service.epoch += 1,
                4 => outcome.result.as_mut().unwrap()[0].key.session.0 = "wrong-header".into(),
                5 => {
                    outcome.result.as_mut().unwrap()[0].key.workspace.workspace =
                        crate::domain::workspace::WorkspaceId::parse("foreign-record").unwrap()
                }
                6 => {
                    outcome.workspace.backend =
                        minipi_api::BackendId::parse("foreign-backend").unwrap()
                }
                _ => outcome.request.sequence = 0,
            }
            view.update_in(cx, |view, window, cx| {
                view.shell.clear_banner();
                view.apply_background_event(BackgroundEvent::TypedSessions(outcome), window, cx);
            });
            view.read_with(cx, |view, _| {
                assert!(view.session_ui.catalog.sessions.is_empty());
                assert_eq!(
                    view.session_ui
                        .sessions
                        .as_ref()
                        .unwrap()
                        .borrow()
                        .open_count(),
                    0
                );
                if !(4..6).contains(&invalid) {
                    assert!(view.shell.latest_banner().is_none());
                } else {
                    assert!(
                        view.shell
                            .latest_banner()
                            .unwrap()
                            .contains("catalog record")
                    );
                }
            });
        }
        view.update_in(cx, |view, window, cx| {
            view.shell.clear_banner();
            view.apply_background_event(
                BackgroundEvent::TypedSessions(TypedCatalogOutcome {
                    workspace,
                    service,
                    generation: 1,
                    request,
                    result: Err(BackendError::new(
                        ErrorCode::Busy,
                        "current typed discovery error",
                    )),
                }),
                window,
                cx,
            );
        });
        view.read_with(cx, |view, _| {
            assert!(
                view.shell
                    .latest_banner()
                    .unwrap()
                    .contains("current typed discovery error")
            );
            assert!(view.background.background_rx.try_recv().is_err());
        });
    }

    #[gpui_kit::test]
    fn conflicting_discovery_keeps_original_generation_and_exhaustion_refuses_work(
        cx: &mut TestAppContext,
    ) {
        let directory = tempfile::tempdir().unwrap();
        let (view, _, cx) = fixture(cx, directory.path(), false);
        view.update_in(cx, |view, _, _| view.start_catalog_load());
        view.read_with(cx, |view, _| {
            assert_eq!(view.background.catalog_generation, 1);
            assert!(
                view.shell
                    .latest_banner()
                    .unwrap()
                    .contains("already retained")
            );
            assert!(view.background.background_rx.try_recv().is_err());
        });
        super::super::drain_until(&view, cx, |view, _| {
            !view.session_ui.catalog.sessions.is_empty()
        });
        view.update_in(cx, |view, _, _| {
            view.background.catalog_generation = u64::MAX;
            view.start_catalog_load();
        });
        view.read_with(cx, |view, _| {
            assert_eq!(view.background.catalog_generation, u64::MAX);
            assert!(
                view.shell
                    .latest_banner()
                    .unwrap()
                    .contains("generation exhausted")
            );
            assert!(view.background.background_rx.try_recv().is_err());
        });
    }

    #[gpui_kit::test]
    fn actual_admitted_directory_failure_uses_typed_error_consumer_without_fallback(
        cx: &mut TestAppContext,
    ) {
        let directory = tempfile::tempdir().unwrap();
        let (view, _, cx) = fixture(cx, directory.path(), false);
        super::super::drain_until(&view, cx, |view, _| {
            !view.session_ui.catalog.sessions.is_empty()
        });
        let sessions = directory.path().join("exact-sessions");
        std::fs::remove_dir_all(&sessions).unwrap();
        std::fs::write(&sessions, "not a directory").unwrap();
        view.update_in(cx, |view, _, _| {
            view.shell.clear_banner();
            view.start_catalog_load();
        });
        super::super::drain_until(&view, cx, |view, _| {
            view.shell
                .latest_banner()
                .is_some_and(|message| message.contains("failed to read Pi session directory"))
        });
        view.read_with(cx, |view, _| {
            assert_eq!(view.background.catalog_generation, 2);
            assert!(view.background.background_rx.try_recv().is_err());
            assert!(
                view.session_ui
                    .sessions
                    .as_ref()
                    .unwrap()
                    .borrow()
                    .typed_client_scope()
                    .is_some()
            );
            assert_eq!(view.session_ui.catalog.sessions.len(), 1);
            assert_eq!(
                view.session_ui
                    .sessions
                    .as_ref()
                    .unwrap()
                    .borrow()
                    .open_count(),
                0
            );
        });
        assert_eq!(std::fs::read(sessions).unwrap(), b"not a directory");
    }

    #[gpui_kit::test]
    fn source_mismatch_detaches_before_intake_and_suppresses_old_errors(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let (view, _, cx) = fixture(cx, directory.path(), false);
        let (workspace, service, request) = view.read_with(cx, |view, _| {
            let (handle, workspace) = view.catalog_source().unwrap();
            let request = handle
                .query(Query::DiscoverSessions {
                    workspace: workspace.clone(),
                })
                .unwrap();
            (workspace, handle.identity(), request.id().clone())
        });
        view.update_in(cx, |view, window, cx| {
            view.saved.metadata.active_workspace = None;
            view.shell.clear_banner();
            view.drain_session_updates(window, cx);
            view.start_catalog_load();
            // None invalidates the selected catalog consumer, while approved
            // retention keeps this controller's original scoped authority.
            assert!(
                view.session_ui
                    .sessions
                    .as_ref()
                    .unwrap()
                    .borrow()
                    .typed_client_scope()
                    .is_some()
            );
            view.apply_background_event(
                BackgroundEvent::TypedSessions(TypedCatalogOutcome {
                    workspace,
                    service,
                    generation: 1,
                    request,
                    result: Err(BackendError::new(ErrorCode::Closed, "old source error")),
                }),
                window,
                cx,
            );
        });
        view.read_with(cx, |view, _| {
            assert!(view.shell.latest_banner().is_none());
            assert!(view.session_ui.catalog.sessions.is_empty());
            assert_eq!(
                view.session_ui
                    .sessions
                    .as_ref()
                    .unwrap()
                    .borrow()
                    .open_count(),
                0
            );
        });
    }

    #[gpui_kit::test]
    fn typed_observation_coalesces_frames_and_empty_intake_stays_parked(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let (view, _, cx) = fixture(cx, directory.path(), false);
        super::super::drain_until(&view, cx, |view, _| {
            !view.session_ui.catalog.sessions.is_empty()
        });
        // Finish this window's real syntax startup before counting session wakes.
        // Initial errors and changed preference owners fail explicitly.
        super::super::drain_until(&view, cx, |view, cx| {
            view.syntax_startup_settled(cx)
                .expect("syntax startup must settle for the actual fixture owner")
        });
        // Forward only the real worker-posted token held by the headless bridge.
        // Otherwise a full channel can leave its withheld waiter parked.
        view.read_with(cx, |view, _| {
            view.background.session_wake.deliver_worker_wake();
        });
        run_ready_tasks(cx);
        while next_frame(cx) != 0 {
            run_ready_tasks(cx);
        }
        let wake = view.read_with(cx, |view, _| view.background.session_wake.clone());
        for _ in 0..128 {
            wake.send();
        }
        run_ready_tasks(cx);
        assert_eq!(next_frame(cx), 1);
        for _ in 0..4 {
            view.update_in(cx, |view, window, cx| {
                view.drain_session_updates(window, cx);
            });
            run_ready_tasks(cx);
            assert_eq!(next_frame(cx), 0);
        }
        cx.update(|window, cx| {
            window.replace_root(cx, |_, _| EmptyHarness);
        });
        let weak = view.downgrade();
        drop(view);
        run_ready_tasks(cx);
        assert!(weak.upgrade().is_none());
        wake.send();
        run_ready_tasks(cx);
        assert_eq!(next_frame(cx), 0);
    }
}
