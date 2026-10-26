use minipi_api::Backend as _;

use super::{
    CloseRequest, CommandFeedback, ConversationPhase, Duration, ExtensionMethod, ExtensionRequest,
    Instant, PiEvent, RuntimeState, SessionId, TestAppContext, WorkerCell, diagnostics, generation,
    json, open, pi_event, probe_with_lifetime, push_event, resource_entity, run_jobs,
    settle_backend as drain_all,
};

fn attach(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext, id: &SessionId) {
    super::attach(probe, cx, id);
    super::settle_settings(probe, id, cx);
}

/// Backend-owned idle grace these cases drive.
///
/// Settlement, the grace deadline and the exact-stop reservation all live in
/// `minipi_backend::backend::idle` and use real time, so the fixture supplies a
/// millisecond policy instead of a wall-clock wait.
fn idle_probe(cx: &mut TestAppContext) -> (super::Probe, &mut gpui_kit::VisualTestContext) {
    probe_with_lifetime(
        cx,
        minipi_api::LocalLifetimePolicy {
            idle_grace: Duration::from_millis(2),
            ..minipi_api::LocalLifetimePolicy::desktop()
        },
    )
}

fn job_count(probe: &super::Probe) -> usize {
    probe.owner.jobs.lock().expect("worker job queue").len()
}

fn stop_observation(
    probe: &super::Probe,
    lease: &minipi_api::identity::RuntimeLease,
) -> minipi_backend::sessions::service::TestStopObservation {
    probe
        .owner
        .worker
        .borrow_mut()
        .test_observe_stop(lease)
        .expect("original exact stop record")
}

fn held_idle_job(
    probe: &super::Probe,
    cx: &mut gpui_kit::VisualTestContext,
    id: &SessionId,
) -> (
    minipi_api::identity::RuntimeLease,
    minipi_backend::sessions::service::WorkerJob,
) {
    open(probe, cx, &id.0);
    attach(probe, cx, id);
    let live = generation(probe, id);
    let lease = resource_entity(probe, id).read_with(cx, |r, _| {
        r.typed_observation().unwrap().lease.clone().unwrap()
    });
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    probe
        .owner
        .worker
        .borrow_mut()
        .test_capture_next_stop(lease.clone(), sender);
    push_event(probe, pi_event(id, live, PiEvent::AgentSettled));
    drain_all(probe, cx);
    schedule_idle_stop(probe, cx);
    assert!(
        probe
            .owner
            .worker
            .borrow_mut()
            .test_idle_stop_pending(&lease.session, live)
    );
    let job = receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("genuine exact stop producer handoff");
    let observed = stop_observation(probe, &lease);
    assert_eq!(observed.lease, lease);
    assert!(observed.submitted && observed.owns_generation);
    assert_eq!(observed.execution_stage, 0);
    assert!(observed.result.is_none());
    (lease, job)
}

fn held_idle(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext, id: &SessionId) -> u64 {
    let (lease, job) = held_idle_job(probe, cx, id);
    probe.owner.jobs.lock().unwrap().push_back(job);
    lease.generation
}

#[gpui_kit::test]
fn idle_uncertain_stop_preserves_ui_slots_and_never_replays(cx: &mut TestAppContext) {
    for mode in [
        "absent",
        "projected-absent",
        "timeout",
        "terminal-timeout",
        "replacement",
        "stale-timeout",
    ] {
        uncertain_stop_slots(cx, mode, false);
    }
}

/// Same-phase companion: newer payload exists BEFORE refusal adoption.
/// This deliberately records current merge behavior; legacy empty-slot-only
/// restoration and automatic continuation equivalence remain unresolved.
#[gpui_kit::test]
fn uncertain_stop_refusal_merges_original_images_once_before_adoption(cx: &mut TestAppContext) {
    for mode in [
        "absent",
        "projected-absent",
        "timeout",
        "terminal-timeout",
        "replacement",
        "stale-timeout",
    ] {
        uncertain_stop_slots(cx, mode, true);
    }
}

fn uncertain_stop_slots(cx: &mut TestAppContext, mode: &str, before_adoption: bool) {
    use crate::domain::session::{DraftMode, PromptImage};
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new(mode);
    let (lease, stop) = held_idle_job(&probe, cx, &id);
    let live = lease.generation;
    let original = stop_observation(&probe, &lease);
    let resource = resource_entity(&probe, &id);
    let entity = resource.entity_id();
    let image = PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("original.png".into()),
    };
    let mut later_image = image.clone();
    later_image.data = "ZGVm".into();
    later_image.display_name = Some("later.png".into());
    resource.update(cx, |r, _| r.drafts_mut().prompt = "held".into());
    assert_eq!(
        probe.controller.borrow_mut().submit_prompt_with_images(
            &id,
            "held",
            vec![image.clone()],
            cx
        ),
        Err(CommandFeedback::Deferred)
    );
    let prompt = probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(&id);
    let request = prompt.id().clone();
    if before_adoption {
        resource.update(cx, |r, _| {
            r.set_draft(DraftMode::Prompt, "later edit".into());
            r.set_draft_images(DraftMode::Prompt, vec![later_image.clone()]);
            r.set_draft(DraftMode::FollowUp, "other slot".into());
            r.set_draft_images(
                DraftMode::FollowUp,
                vec![image.clone(), later_image.clone()],
            );
        });
    }
    for _ in 0..4 {
        pump_without_jobs(&probe, cx);
    }
    assert!(matches!(
        prompt.try_poll().unwrap(),
        minipi_api::RequestPoll::Pending
    ));
    assert_eq!(stop_observation(&probe, &lease).execution_stage, 0);
    {
        let runtime = probe.owner.runtime.lock().unwrap();
        assert_eq!(runtime.start_calls, 1);
        assert!(runtime.commands.iter().all(|c| c["type"] != "prompt"));
    }
    if before_adoption {
        resource.read_with(cx, |r, _| {
            assert_eq!(r.drafts().prompt, "later edit");
            assert_eq!(r.draft_images(DraftMode::Prompt), &[later_image.clone()]);
            assert_eq!(r.drafts().follow_up, "other slot");
            assert_eq!(
                r.draft_images(DraftMode::FollowUp),
                &[image.clone(), later_image.clone()]
            );
        });
    }
    {
        let mut runtime = probe.owner.runtime.lock().unwrap();
        match mode {
            "absent" | "projected-absent" => {
                runtime.running.remove(&id);
            }
            "replacement" => {
                runtime.running.insert(id.clone(), live + 1);
            }
            "timeout" | "terminal-timeout" => {
                runtime.stop_outcome = Some(super::RuntimeStopOutcome::TimedOut {
                    session_id: id.clone(),
                    generation: live,
                })
            }
            "stale-timeout" => {
                runtime.stop_outcome = Some(super::RuntimeStopOutcome::TimedOut {
                    session_id: id.clone(),
                    generation: live + 1,
                })
            }
            _ => unreachable!(),
        }
        if matches!(mode, "projected-absent" | "timeout") {
            // Exact projected exit permits continuation. Exercise restoration
            // by refusing that actual replacement start, not by reclassifying
            // successful termination as an uncertain stop.
            runtime.start_error = Some("restart denied".into());
            runtime.enqueue_event(super::exited(&id, live));
        }
    }
    let projected = matches!(mode, "projected-absent" | "timeout");
    if projected {
        run_jobs(&probe);
        pump_without_jobs(&probe, cx);
        assert_eq!(probe.owner.runtime.lock().unwrap().test_pending_events(), 0);
        assert!(!resource.read_with(cx, |r, _| r.has_runtime()));
        let checkpoint = stop_observation(&probe, &lease);
        assert_eq!(checkpoint.execution_stage, 0);
        assert!(matches!(checkpoint.result, Some(Ok(()))));
        assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
    }
    stop();
    drain_all(&probe, cx);
    let terminal = stop_observation(&probe, &lease);
    assert_eq!(terminal.lease, lease);
    assert_eq!(terminal.deadline, original.deadline);
    assert_eq!(terminal.execution_stage, 2);
    assert!(terminal.submitted);
    assert_eq!(
        terminal.owns_generation, !projected,
        "{mode}: retired generation must not reattach"
    );
    let result = terminal
        .result
        .clone()
        .expect("original stop receipt adopted");
    let expected = match mode {
        "absent" => Err(minipi_api::ErrorCode::NotRunning),
        "replacement" => Err(minipi_api::ErrorCode::StaleGeneration),
        "terminal-timeout" => Err(minipi_api::ErrorCode::DeadlineExceeded),
        "stale-timeout" => Err(minipi_api::ErrorCode::UnknownOutcome),
        "projected-absent" | "timeout" => Ok(()),
        _ => unreachable!(),
    };
    assert_eq!(result.as_ref().map(|_| ()).map_err(|e| e.code), expected);
    let outcome = prompt.try_poll().unwrap();
    let minipi_api::RequestPoll::Ready(Err(refusal)) = outcome else {
        panic!("original {mode} refusal missing: {outcome:?}")
    };
    assert_eq!(
        refusal.code,
        match mode {
            "projected-absent" => minipi_api::ErrorCode::WorkerFailed,
            "timeout" => minipi_api::ErrorCode::Stopping,
            _ => expected.unwrap_err(),
        }
    );
    resource.read_with(cx, |r, _| {
        assert_eq!(
            r.drafts().prompt,
            if before_adoption {
                "later edit\n\nheld"
            } else {
                "held"
            }
        );
        assert_eq!(
            r.draft_images(DraftMode::Prompt),
            if before_adoption {
                vec![later_image.clone(), image.clone()]
            } else {
                vec![image.clone()]
            }
            .as_slice()
        );
    });
    if !before_adoption {
        resource.update(cx, |r, _| {
            r.set_draft(DraftMode::Prompt, "later edit".into());
            r.set_draft_images(DraftMode::Prompt, vec![later_image.clone()]);
            r.set_draft(DraftMode::FollowUp, "other slot".into());
            r.set_draft_images(
                DraftMode::FollowUp,
                vec![image.clone(), later_image.clone()],
            );
        });
    }
    let expected_starts = if mode == "projected-absent" { 2 } else { 1 };
    let counts = {
        let runtime = probe.owner.runtime.lock().unwrap();
        assert_eq!(runtime.start_calls, expected_starts);
        assert_eq!(runtime.start_attempts.len(), expected_starts);
        if mode == "projected-absent" {
            assert_eq!(
                runtime.start_attempts.last().unwrap().result,
                Err("restart denied".into())
            );
        }
        assert!(runtime.commands.iter().all(|c| c["type"] != "prompt"));
        assert_eq!(
            runtime.stop_calls,
            if matches!(mode, "timeout" | "terminal-timeout" | "stale-timeout") {
                vec![(id.clone(), live)]
            } else {
                vec![]
            }
        );
        if mode == "replacement" {
            assert_eq!(runtime.running.get(&id), Some(&(live + 1)));
        }
        (
            runtime.commands.clone(),
            runtime.command_sessions.clone(),
            runtime.extension_calls.clone(),
            runtime.running.clone(),
            runtime.reserved.clone(),
            runtime.stop_calls.clone(),
        )
    };
    // Adopt repeatedly after matching/foreign stop and after a foreign old exit.
    for stale in [false, true] {
        if stale {
            push_event(&probe, super::exited(&id, live.saturating_sub(1)));
        }
        drain_all(&probe, cx);
        probe.controller.borrow_mut().adopt(cx);
        probe.controller.borrow_mut().adopt(cx);
        let after = stop_observation(&probe, &lease);
        assert_eq!(after.lease, lease);
        assert_eq!(after.deadline, original.deadline);
        assert_eq!(after.result, Some(result.clone()));
        assert_eq!(after.execution_stage, 2);
        assert!(after.submitted);
        assert_eq!(after.owns_generation, !projected);
        assert_eq!(prompt.id(), &request);
        assert!(
            matches!(prompt.try_poll().unwrap(), minipi_api::RequestPoll::Ready(Err(error)) if error == refusal)
        );
        assert!(probe.controller.borrow().is_open(&id));
        assert_eq!(resource_entity(&probe, &id).entity_id(), entity);
        assert_eq!(
            resource.read_with(cx, |r, _| r.typed_observation().unwrap().lease.clone()),
            if projected { None } else { Some(lease.clone()) }
        );
        assert_eq!(
            resource.read_with(cx, |r, _| r.runtime_generation()),
            if projected { None } else { Some(live) }
        );
        assert_eq!(resource.read_with(cx, |r, _| r.has_runtime()), !projected);
        resource.read_with(cx, |r, _| {
            assert_eq!(
                r.drafts().prompt,
                if before_adoption {
                    "later edit\n\nheld"
                } else {
                    "later edit"
                }
            );
            assert_eq!(
                r.draft_images(DraftMode::Prompt),
                if before_adoption {
                    vec![later_image.clone(), image.clone()]
                } else {
                    vec![later_image.clone()]
                }
                .as_slice()
            );
            assert_eq!(r.drafts().follow_up, "other slot");
            assert_eq!(
                r.draft_images(DraftMode::FollowUp),
                &[image.clone(), later_image.clone()]
            );
        });
        let runtime = probe.owner.runtime.lock().unwrap();
        assert_eq!(runtime.start_calls, expected_starts);
        assert_eq!(runtime.start_attempts.len(), expected_starts);
        assert_eq!(
            (
                runtime.commands.clone(),
                runtime.command_sessions.clone(),
                runtime.extension_calls.clone(),
                runtime.running.clone(),
                runtime.reserved.clone(),
                runtime.stop_calls.clone()
            ),
            counts
        );
    }
    if mode == "terminal-timeout" {
        {
            let mut runtime = probe.owner.runtime.lock().unwrap();
            runtime.running.remove(&id);
            runtime.reserved.remove(&id);
            runtime.enqueue_event(super::exited(&id, live));
        }
        drain_all(&probe, cx);
        probe.controller.borrow_mut().adopt(cx);
        let late = stop_observation(&probe, &lease);
        assert_eq!(late.result, Some(result));
        assert_eq!(late.deadline, original.deadline);
        assert_eq!(late.execution_stage, 2);
        assert!(!late.owns_generation);
        assert_eq!(resource_entity(&probe, &id).entity_id(), entity);
        assert!(probe.controller.borrow().is_open(&id));
        resource.read_with(cx, |r, _| {
            assert_eq!(
                r.drafts().prompt,
                if before_adoption {
                    "later edit\n\nheld"
                } else {
                    "later edit"
                }
            );
            assert_eq!(
                r.draft_images(DraftMode::Prompt),
                if before_adoption {
                    vec![later_image.clone(), image.clone()]
                } else {
                    vec![later_image.clone()]
                }
                .as_slice()
            );
            assert_eq!(r.drafts().follow_up, "other slot");
            assert_eq!(
                r.draft_images(DraftMode::FollowUp),
                &[image.clone(), later_image.clone()]
            );
        });
        assert!(
            matches!(prompt.try_poll().unwrap(), minipi_api::RequestPoll::Ready(Err(error)) if error == refusal)
        );
        let runtime = probe.owner.runtime.lock().unwrap();
        assert_eq!(runtime.start_calls, 1);
        assert_eq!(runtime.start_attempts.len(), 1);
        assert_eq!(runtime.stop_calls, [(id.clone(), live)]);
        assert!(runtime.commands.iter().all(|c| c["type"] != "prompt"));
    }
}

#[gpui_kit::test]
fn idle_absence_refusal_restores_empty_original_prompt_slot(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("absent-slot");
    let live = held_idle(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |r, _| r.drafts_mut().prompt = "held".into());
    assert_eq!(
        probe.controller.borrow_mut().submit_prompt(&id, "held", cx),
        Err(CommandFeedback::Deferred)
    );
    resource.update(cx, |r, _| {
        r.drafts_mut().prompt.clear();
        r.drafts_mut().follow_up = "other slot".into();
    });
    {
        let mut runtime = probe.owner.runtime.lock().unwrap();
        runtime.running.remove(&id);
        runtime.start_error = Some("restart denied".into());
    }
    run_jobs(&probe);
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "held"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
        "other slot"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_generation()),
        Some(live)
    );
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert!(runtime.commands.iter().all(|c| c["type"] != "prompt"));
}

#[gpui_kit::test]
fn explicit_restart_after_exact_idle_stop_failure_restores_original_slot(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("failed-explicit-restart");
    let live = held_idle(&probe, cx, &id);
    finish_idle_stop(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    probe.owner.runtime.lock().unwrap().start_error = Some("restart denied".into());
    resource.update(cx, |r, _| {
        r.drafts_mut().prompt = "held".into();
        r.drafts_mut().follow_up = "other slot".into();
    });
    assert_eq!(
        probe.controller.borrow_mut().submit_prompt(&id, "held", cx),
        Err(CommandFeedback::Deferred)
    );
    let original_prompt = probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(&id);
    resource.update(cx, |r, _| r.drafts_mut().prompt.clear());
    for _ in 0..16 {
        if matches!(
            original_prompt.try_poll().unwrap(),
            minipi_api::RequestPoll::Ready(_)
        ) {
            break;
        }
        probe.controller.borrow_mut().advance(cx);
    }
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "held"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
        "other slot"
    );
    assert!(probe.controller.borrow().is_open(&id));
    let runtime = probe.owner.runtime.lock().unwrap();
    assert!(runtime.start_attempts.len() >= 2);
    let first = &runtime.start_attempts[0];
    let failed = runtime.start_attempts.last().unwrap();
    assert_eq!(failed.session, id);
    assert_eq!(failed.workspace, first.workspace);
    assert_eq!(failed.root, first.root);
    assert_eq!(failed.source, first.source);
    assert_eq!(failed.selection, first.selection);
    assert_eq!(failed.workspace, probe._session_root.path());
    assert_eq!(failed.root, probe._session_root.path());
    assert_eq!(
        failed.source,
        resource.read_with(cx, |r, _| r.summary().session_file.clone())
    );
    assert_eq!(first.result, Ok(live));
    assert_eq!(failed.result.as_ref().unwrap_err(), "restart denied");
    let minipi_api::RequestPoll::Ready(Err(failure)) = original_prompt.try_poll().unwrap() else {
        panic!("original failed-start request not terminal")
    };
    assert!(failure.detail.contains("restart denied"));
    probe
        .owner
        .backend
        .identity()
        .validate_request(original_prompt.id())
        .unwrap();
    assert!(!runtime.running.contains_key(&id));
    assert!(!runtime.reserved.contains_key(&id));
    assert!(
        matches!(probe.controller.borrow().feedback(&id), Some(CommandFeedback::StartFailed(message)) if message.contains("restart denied"))
    );
    assert_eq!(runtime.stop_calls, [(id, live)]);
    assert!(runtime.commands.iter().all(|c| c["type"] != "prompt"));
}

#[gpui_kit::test]
fn contended_idle_stop_keeps_original_job_without_absence_recheck(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("held-contention");
    let (lease, job) = held_idle_job(&probe, cx, &id);
    let live = lease.generation;
    let resource = resource_entity(&probe, &id);
    run_jobs(&probe);
    let original = stop_observation(&probe, &lease);
    let runtime = probe.owner.runtime_admission.clone();
    std::thread::scope(|scope| {
        let guard = runtime.lock().unwrap();
        let (done, receive) = std::sync::mpsc::sync_channel(1);
        let worker = scope.spawn(move || {
            job();
            done.send(()).unwrap();
        });
        let entered_deadline = Instant::now() + Duration::from_millis(100);
        while stop_observation(&probe, &lease).execution_stage == 0 {
            assert!(Instant::now() < entered_deadline);
            std::thread::yield_now();
        }
        assert_eq!(stop_observation(&probe, &lease).execution_stage, 1);
        pump_without_jobs(&probe, cx);
        assert!(matches!(
            receive.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        ));
        assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
        assert_eq!(stop_observation(&probe, &lease).deadline, original.deadline);
        drop(guard);
        worker.join().expect("same original stop worker joined");
        receive.recv_timeout(Duration::from_secs(2)).unwrap();
    });
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_generation()),
        Some(live)
    );
    drain_all(&probe, cx);
    let terminal = stop_observation(&probe, &lease);
    assert_eq!(terminal.deadline, original.deadline);
    assert_eq!(terminal.lease, lease);
    assert_eq!(terminal.execution_stage, 2);
    assert!(matches!(terminal.result, Some(Ok(()))));
    assert!(!terminal.owns_generation);
    assert!(!resource.read_with(cx, |r, _| r.has_runtime()));
    assert_eq!(probe.owner.runtime.lock().unwrap().stop_calls, [(id, live)]);
}

#[gpui_kit::test]
fn late_activity_while_idle_stop_is_held_cannot_reopen_delivery(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("held-late-activity");
    let (lease, held) = held_idle_job(&probe, cx, &id);
    let original_stop = stop_observation(&probe, &lease);
    let live = lease.generation;
    push_event(&probe, pi_event(&id, live, PiEvent::AgentStart));
    pump_without_jobs(&probe, cx);
    run_jobs(&probe);
    pump_without_jobs(&probe, cx);
    let resource = resource_entity(&probe, &id);
    let entity = resource.entity_id();
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Running,
        "real late AgentStart projected while stop held"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_generation()),
        Some(live)
    );
    assert!(
        probe
            .owner
            .worker
            .borrow_mut()
            .test_idle_stop_pending(&lease.session, live)
    );
    assert_eq!(stop_observation(&probe, &lease).execution_stage, 0);
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
    assert_eq!(
        probe.controller.borrow_mut().submit_prompt(&id, "late", cx),
        Err(CommandFeedback::Deferred)
    );
    pump_without_jobs(&probe, cx);
    let prompt = probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(&id);
    assert!(matches!(
        prompt.try_poll().unwrap(),
        minipi_api::RequestPoll::Pending
    ));
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
    assert_eq!(stop_observation(&probe, &lease).execution_stage, 0);
    assert!(
        probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .all(|c| c["type"] != "prompt")
    );
    held();
    drain_all(&probe, cx);
    super::settle_settings(&probe, &id, cx);
    drain_all(&probe, cx);
    assert!(probe.controller.borrow().is_open(&id));
    let replacement = generation(&probe, &id);
    assert_ne!(replacement, live);
    let delivery = |poll| match poll {
        minipi_api::RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(receipt))) => {
            (receipt.lease, receipt.request, receipt.prompt_version)
        }
        other => panic!("original delivery: {other:?}"),
    };
    let delivered = delivery(prompt.try_poll().unwrap());
    assert_eq!(delivered.0.service, lease.service);
    assert_eq!(delivered.0.session, lease.session);
    assert_eq!(delivered.0.generation, replacement);
    assert_eq!(&delivered.1, prompt.id());
    for _ in 0..2 {
        push_event(&probe, pi_event(&id, live, PiEvent::AgentStart));
        push_event(&probe, super::exited(&id, live));
        drain_all(&probe, cx);
        assert_eq!(resource_entity(&probe, &id).entity_id(), entity);
        assert_eq!(
            resource.read_with(cx, |r, _| r.runtime_generation()),
            Some(replacement)
        );
        assert_eq!(delivery(prompt.try_poll().unwrap()), delivered);
        let stop = stop_observation(&probe, &lease);
        assert_eq!(stop.deadline, original_stop.deadline);
        assert_eq!(stop.lease, lease);
        assert_eq!(stop.execution_stage, 2);
        assert_eq!(stop.result, Some(Ok(())));
        let runtime = probe.owner.runtime.lock().unwrap();
        assert_eq!(runtime.stop_calls, [(id.clone(), live)]);
        assert_eq!(runtime.start_calls, 2);
        let prompts: Vec<_> = runtime
            .commands
            .iter()
            .filter(|c| c["type"] == "prompt")
            .collect();
        assert_eq!(prompts.len(), 1);
        assert_eq!(prompts[0]["message"], "late");
    }
}

#[gpui_kit::test]
fn expired_extension_is_refused_at_response_without_idle_release(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("late-extension-response");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    let resource = resource_entity(&probe, &id);
    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    push_event(
        &probe,
        pi_event(
            &id,
            live,
            PiEvent::ExtensionRequest(ExtensionRequest {
                id: "expired".into(),
                method: ExtensionMethod::Confirm,
                title: None,
                message: None,
                options: Vec::new(),
                placeholder: None,
                prefill: None,
                timeout_ms: Some(0),
                raw: json!({}),
            }),
        ),
    );
    drain_all(&probe, cx);
    elapse_grace_without_stop(&probe, cx);
    assert!(resource.read_with(cx, |r, _| {
        r.conversation()
            .unwrap()
            .pending_extension_request
            .is_some()
    }));
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .respond_to_extension(&id, json!({"confirmed":true}), cx),
        Ok(())
    );
    drain_all(&probe, cx);
    assert!(
        matches!(probe.controller.borrow().feedback(&id), Some(CommandFeedback::StartFailed(message)) if message.contains("DeadlineExceeded"))
    );
    assert!(resource.read_with(cx, |r, _| {
        r.conversation()
            .unwrap()
            .pending_extension_request
            .is_none()
    }));
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_generation()),
        Some(live)
    );
    assert!(
        diagnostics(&resource, cx)
            .iter()
            .any(|message| message.contains("expired"))
    );
    let lease = resource.read_with(cx, |r, _| {
        r.typed_observation().unwrap().lease.clone().unwrap()
    });
    assert_eq!(lease.service, probe.owner.backend.identity());
    assert_eq!(lease.session.session, id);
    assert_eq!(lease.session.workspace, probe.owner.workspace);
    assert_eq!(lease.generation, live);
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Running
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().unwrap().phase.clone()),
        ConversationPhase::Streaming
    );
    let entity = resource.entity_id();
    let counts = {
        let runtime = probe.owner.runtime.lock().unwrap();
        (
            runtime.start_calls,
            runtime.commands.len(),
            runtime.extension_calls.len(),
            runtime.stop_calls.len(),
        )
    };
    elapse_grace_without_stop(&probe, cx);
    assert_eq!(resource_entity(&probe, &id).entity_id(), entity);
    assert_eq!(
        resource.read_with(cx, |r, _| r.typed_observation().unwrap().lease.clone()),
        Some(lease)
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Running
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.conversation().unwrap().phase.clone()),
        ConversationPhase::Streaming
    );
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(
        (
            runtime.start_calls,
            runtime.commands.len(),
            runtime.extension_calls.len(),
            runtime.stop_calls.len()
        ),
        counts
    );
    assert!(runtime.extension_calls.is_empty());
    assert!(runtime.stop_calls.is_empty());
}

#[gpui_kit::test]
fn real_reserved_stop_restores_dirty_images_and_foreign_ack_cannot_restart(
    cx: &mut TestAppContext,
) {
    use crate::domain::session::{DraftMode, PromptImage};
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("retiring-real-ui-images");
    let (lease, physical_stop) = held_idle_job(&probe, cx, &id);
    let initial_stop = stop_observation(&probe, &lease);
    let resource = resource_entity(&probe, &id);
    let entity = resource.entity_id();
    let original_image = PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj".into(),
        display_name: Some("original.png".into()),
    };
    let mut later_image = original_image.clone();
    later_image.data = "ZGVm".into();
    assert_eq!(
        probe.controller.borrow_mut().submit_prompt_with_images(
            &id,
            "retiring original",
            vec![original_image.clone()],
            cx
        ),
        Err(CommandFeedback::Deferred)
    );
    let original = probe
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(&id);
    resource.update(cx, |r, _| {
        r.set_draft(DraftMode::Prompt, "dirty later".into());
        r.set_draft_images(DraftMode::Prompt, vec![later_image.clone()]);
        r.set_draft(DraftMode::FollowUp, "other dirty".into());
    });
    probe.owner.worker.borrow_mut().run_once();
    assert!(matches!(
        original.try_poll().unwrap(),
        minipi_api::RequestPoll::Pending
    ));
    probe.controller.borrow_mut().adopt(cx);
    resource.read_with(cx, |r, _| {
        assert_eq!(r.drafts().prompt, "dirty later");
        assert_eq!(r.draft_images(DraftMode::Prompt), &[later_image.clone()]);
        assert_eq!(r.drafts().follow_up, "other dirty");
        assert_eq!(r.typed_observation().unwrap().lease, Some(lease.clone()));
    });
    assert_eq!(stop_observation(&probe, &lease).execution_stage, 0);
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
    // Only the result of the original exact producer can settle this intent.
    probe.owner.runtime.lock().unwrap().stop_outcome = Some(super::RuntimeStopOutcome::Stopped {
        session_id: id.clone(),
        generation: lease.generation + 1,
        code: Some(0),
    });
    physical_stop();
    for _ in 0..8 {
        pump_without_jobs(&probe, cx);
    }
    let terminal = stop_observation(&probe, &lease);
    assert_eq!(terminal.lease, lease);
    assert_eq!(terminal.deadline, initial_stop.deadline);
    assert_eq!(terminal.execution_stage, 2);
    let minipi_api::RequestPoll::Ready(Err(refusal)) = original.try_poll().unwrap() else {
        panic!("foreign stop must settle original request")
    };
    assert_eq!(refusal.code, minipi_api::ErrorCode::UnknownOutcome);
    for _ in 0..4 {
        pump_without_jobs(&probe, cx);
        assert!(
            matches!(original.try_poll().unwrap(), minipi_api::RequestPoll::Ready(Err(error)) if error == refusal)
        );
        assert_eq!(resource_entity(&probe, &id).entity_id(), entity);
        assert_eq!(stop_observation(&probe, &lease).result, terminal.result);
    }
    resource.read_with(cx, |r, _| {
        assert_eq!(r.drafts().prompt, "dirty later\n\nretiring original");
        assert_eq!(r.draft_images(DraftMode::Prompt).len(), 2);
        assert_eq!(r.typed_observation().unwrap().lease, Some(lease.clone()));
    });
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert_eq!(runtime.stop_calls, vec![(id.clone(), lease.generation)]);
    assert_eq!(runtime.running.get(&id), Some(&lease.generation));
    assert!(
        runtime
            .commands
            .iter()
            .all(|command| command["type"] != "prompt")
    );
    assert!(
        matches!(original.try_poll().unwrap(), minipi_api::RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::UnknownOutcome)
    );
}

/// One bounded Backend step without executing queued worker jobs, so a case can
/// plant an exact stop outcome before the stop worker runs.
fn pump_without_jobs(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext) {
    probe.owner.worker.borrow_mut().pump();
    probe.controller.borrow_mut().adopt(cx);
}

/// Elapses the real grace and lets the Backend reserve the exact idle stop; the
/// queued stop worker is the reservation.
fn schedule_idle_stop(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext) -> usize {
    let pending = || {
        let running = probe.owner.runtime.lock().unwrap().running.clone();
        running.iter().any(|(id, generation)| {
            probe.owner.worker.borrow_mut().test_idle_stop_pending(
                &minipi_api::SessionKey {
                    workspace: probe.owner.workspace.clone(),
                    session: id.clone(),
                },
                *generation,
            )
        })
    };
    for _ in 0..8 {
        if pending() {
            return job_count(probe);
        }
        run_jobs(probe); // ordinary polls may otherwise block idle admission
        std::thread::sleep(Duration::from_millis(2));
        pump_without_jobs(probe, cx);
        if pending() {
            return job_count(probe);
        }
    }
    panic!("the Backend never scheduled the exact idle stop");
}

/// Runs the reserved exact stop and its acknowledgement until the Backend has
/// detached the generation; bounded so a missing release fails fast.
fn finish_idle_stop(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext, id: &SessionId) {
    for _ in 0..8 {
        probe.controller.borrow_mut().advance(cx);
        if !resource_entity(probe, id).read_with(cx, |resource, _| resource.has_runtime()) {
            return;
        }
    }
    panic!("the reserved idle stop never detached the generation");
}

/// Elapses the grace several times over. A session that still owns retained work
/// must not reserve any exact stop inside that window.
fn elapse_grace_without_stop(probe: &super::Probe, cx: &mut gpui_kit::VisualTestContext) {
    for _ in 0..4 {
        std::thread::sleep(Duration::from_millis(3));
        probe.controller.borrow_mut().advance(cx);
    }
}

fn reserve_idle_stop(
    probe: &super::Probe,
    cx: &mut gpui_kit::VisualTestContext,
    id: &SessionId,
) -> u64 {
    open(probe, cx, &id.0);
    attach(probe, cx, id);
    let live = generation(probe, id);
    probe
        .controller
        .borrow_mut()
        .route_event(pi_event(id, live, PiEvent::AgentSettled), cx);
    schedule_idle_stop(probe, cx);
    assert_eq!(
        probe.controller.borrow_mut().submit_prompt(id, "held", cx),
        Err(CommandFeedback::Deferred)
    );
    resource_entity(probe, id).update(cx, |r, _| r.drafts_mut().prompt.clear());
    live
}

#[gpui_kit::test]
#[ignore = "B5: idle NotRunning repair moved to minipi_backend::backend::idle; see backend::idle::tests::repair_actual_not_running_at_due_preserves_origin_and_authority; authority-owner port required"]
fn idle_stop_recovery_not_running_ack_delivers_retained_prompt(cx: &mut TestAppContext) {
    for projected in [false, true] {
        let (probe, cx) = idle_probe(cx);
        let id = SessionId::new("not-running-ack");
        let live = reserve_idle_stop(&probe, cx, &id);
        let resource = resource_entity(&probe, &id);
        resource.update(cx, |r, _| {
            if projected {
                r.drafts_mut().prompt = "later edit".into();
            }
            r.drafts_mut().follow_up = "other slot".into();
        });
        probe.owner.runtime.lock().unwrap().stop_outcome =
            Some(super::RuntimeStopOutcome::NotRunning {
                session_id: id.clone(),
            });
        run_jobs(&probe);
        {
            let mut runtime = probe.owner.runtime.lock().unwrap();
            runtime.running.remove(&id);
            runtime.stop_outcome = None;
        }
        if projected {
            probe
                .controller
                .borrow_mut()
                .route_event(super::exited(&id, live), cx);
        }
        probe.controller.borrow_mut().receive_workers(cx);
        probe
            .controller
            .borrow_mut()
            .tick_startups(Instant::now(), cx);
        run_jobs(&probe);
        probe.controller.borrow_mut().receive_workers(cx);
        let runtime = probe.owner.runtime.lock().unwrap();
        assert_eq!(runtime.start_calls, 2);
        let prompts: Vec<_> = runtime
            .commands
            .iter()
            .filter(|c| c["type"] == "prompt")
            .collect();
        assert_eq!(prompts.len(), 1);
        assert_eq!(prompts[0]["message"], "held");
        drop(runtime);
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
            if projected { "later edit" } else { "" }
        );
        assert_eq!(
            resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
            "other slot"
        );
    }
}

#[gpui_kit::test]
#[ignore = "B5: idle release guards moved to minipi_backend::backend::idle and sessions::service::apply_stop_outcome (host quarantine, workspace-switch, idle_release_generation are private); authority-owner port required"]
fn idle_stop_recovery_not_running_respects_owner_guards(cx: &mut TestAppContext) {
    // The quarantine, workspace-switch and attached-resource-replacement guards
    // belong to the Backend's own idle admission; only the guards a client can
    // still express are driven here.
    for guard in ["close", "transport-replacement", "live", "stale-timeout"] {
        let (probe, cx) = idle_probe(cx);
        let id = SessionId::new("idle-stop-guard");
        let live = reserve_idle_stop(&probe, cx, &id);
        let resource = resource_entity(&probe, &id);
        if guard != "live" {
            probe.owner.runtime.lock().unwrap().running.remove(&id);
        }
        match guard {
            "close" => {
                probe
                    .controller
                    .borrow_mut()
                    .request_close(&id, Instant::now(), cx);
            }
            "transport-replacement" => {
                probe
                    .owner
                    .runtime
                    .lock()
                    .unwrap()
                    .running
                    .insert(id.clone(), live + 1);
            }
            _ => {}
        }
        let before = resource.read_with(cx, |r, _| r.runtime_generation());
        let jobs = job_count(&probe);
        let outcome = if guard == "stale-timeout" {
            super::RuntimeStopOutcome::TimedOut {
                session_id: id.clone(),
                generation: live + 1,
            }
        } else {
            super::RuntimeStopOutcome::NotRunning {
                session_id: id.clone(),
            }
        };
        probe.owner.runtime.lock().unwrap().stop_outcome = Some(outcome);
        run_jobs(&probe);
        probe.owner.runtime.lock().unwrap().stop_outcome = None;
        probe.controller.borrow_mut().receive_workers(cx);
        assert_eq!(
            resource.read_with(cx, |r, _| r.runtime_generation()),
            before,
            "{guard}"
        );
        assert_eq!(job_count(&probe), jobs, "{guard}");
    }
}

#[gpui_kit::test]
#[ignore = "B5: the off-frame absence re-check lived in the UI controller; its owner is minipi_backend::backend::idle (idle_release_generation/jobs bookkeeping); authority-owner port required"]
fn idle_stop_recovery_busy_ack_rechecks_absence_off_frame(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("idle-stop-busy");
    let live = reserve_idle_stop(&probe, cx, &id);
    probe.owner.runtime.lock().unwrap().stop_outcome =
        Some(super::RuntimeStopOutcome::NotRunning {
            session_id: id.clone(),
        });
    run_jobs(&probe);
    let runtime = std::sync::Arc::clone(&probe.owner.runtime);
    let mut guard = runtime.lock().unwrap();
    guard.running.remove(&id);
    guard.stop_outcome = None;
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(job_count(&probe), 1);
    drop(guard);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert!(resource_entity(&probe, &id).read_with(cx, |r, _| r.has_runtime()));
    assert_eq!(live, generation(&probe, &id));
}

#[gpui_kit::test]
#[ignore = "B5: the failed-restart slot restoration is owned by minipi_backend::backend::prompt (PromptFailure + reject_prompt); it depends on the removed idle NotRunning repair; authority-owner port required"]
fn idle_stop_recovery_failed_restart_restores_original_slot(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("idle-stop-fail");
    reserve_idle_stop(&probe, cx, &id);
    {
        let mut runtime = probe.owner.runtime.lock().unwrap();
        runtime.running.remove(&id);
        runtime.start_error = Some("restart denied".into());
    }
    probe.owner.runtime.lock().unwrap().stop_outcome =
        Some(super::RuntimeStopOutcome::NotRunning {
            session_id: id.clone(),
        });
    run_jobs(&probe);
    probe.owner.runtime.lock().unwrap().stop_outcome = None;
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |r, _| r.drafts().prompt.clone()),
        "held"
    );
    assert!(
        probe
            .owner
            .runtime
            .lock()
            .unwrap()
            .commands
            .iter()
            .all(|c| c["type"] != "prompt"),
        "a failed restart never replays the retained prompt"
    );
}

#[gpui_kit::test]
#[ignore = "B5: a timed-out exact stop is no longer retried; that authority moved to minipi_backend::backend::idle; see backend::idle::tests::foreign_undrained_and_timed_out_real_stop_results_never_detach_or_retry; authority-owner port required"]
fn idle_stop_recovery_timeout_after_projected_exit_retries_exact_stop(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("timeout-projected");
    let live = reserve_idle_stop(&probe, cx, &id);
    probe
        .controller
        .borrow_mut()
        .route_event(super::exited(&id, live), cx);
    probe.owner.runtime.lock().unwrap().stop_outcome = Some(super::RuntimeStopOutcome::TimedOut {
        session_id: id.clone(),
        generation: live,
    });
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        job_count(&probe),
        1,
        "the exact retirement still owns cleanup after projected exit"
    );
    probe.owner.runtime.lock().unwrap().stop_outcome = None;
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(
        runtime.stop_calls,
        vec![(id.clone(), live), (id.clone(), live)]
    );
    assert_eq!(runtime.start_calls, 2);
    assert_eq!(
        runtime
            .commands
            .iter()
            .filter(|c| c["type"] == "prompt")
            .count(),
        1
    );
}

#[gpui_kit::test]
fn continue_prompt_waits_for_exact_idle_retirement(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("continue-idle");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    let live = generation(&probe, &id);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "first", cx),
        Err(CommandFeedback::Deferred)
    );
    drain_all(&probe, cx);
    let request = probe.owner.runtime.lock().unwrap().request_id_for("prompt");
    push_event(
        &probe,
        super::response_event(&id, live, Some(&request), "prompt", true, None, None),
    );
    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    schedule_idle_stop(&probe, cx);
    resource.update(cx, |r, _| r.drafts_mut().prompt = "continue".into());
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "continue", cx),
        Err(CommandFeedback::Deferred)
    );
    // The composer clears an admitted draft. Exact automatic retirement must
    // resume this retained intent, without restoring it for a second submit.
    resource.update(cx, |r, _| r.drafts_mut().prompt.clear());
    // The reserved retirement still owns the identity: no second start yet.
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
    for _ in 0..8 {
        probe.controller.borrow_mut().advance(cx);
        if resource.read_with(cx, |resource, _| resource.runtime_generation()) != Some(live) {
            break;
        }
    }
    assert_eq!(
        probe.owner.runtime.lock().unwrap().stop_calls,
        [(id.clone(), live)]
    );
    for _ in 0..8 {
        probe.controller.borrow_mut().advance(cx);
    }
    assert!(resource.read_with(cx, |r, _| r.drafts().prompt.is_empty()));
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 2);
    assert_eq!(
        runtime
            .commands
            .iter()
            .filter(|c| c["type"] == "prompt")
            .count(),
        2
    );
    assert_eq!(runtime.last_command()["message"], "continue");
    drop(runtime);
    assert_eq!(
        resource_entity(&probe, &id).entity_id(),
        resource.entity_id()
    );
}

#[gpui_kit::test]
#[ignore = "B5: retained prompt intent versions moved to minipi_backend::sessions::runtime::host PromptReceipt.version; no UI-observable intent identity remains; authority-owner port required"]
fn continue_prompt_retirement_keeps_latest_intent_and_waits_past_projected_exit(
    cx: &mut TestAppContext,
) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("continue-latest");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    let live = generation(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .route_event(pi_event(&id, live, PiEvent::AgentSettled), cx);
    schedule_idle_stop(&probe, cx);
    assert_eq!(
        probe.controller.borrow_mut().submit_prompt(&id, "old", cx),
        Err(CommandFeedback::Deferred)
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "latest", cx),
        Err(CommandFeedback::Deferred)
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "latest", cx),
        Err(CommandFeedback::Deferred)
    );
    resource.update(cx, |r, _| {
        r.drafts_mut().prompt = "later edit".into();
        r.drafts_mut().follow_up = "other slot".into();
    });
    probe
        .controller
        .borrow_mut()
        .route_event(super::exited(&id, live), cx);
    probe.owner.runtime.lock().unwrap().stop_outcome = Some(super::RuntimeStopOutcome::Stopped {
        session_id: id.clone(),
        generation: live + 1,
        code: Some(0),
    });
    for _ in 0..10 {
        probe
            .controller
            .borrow_mut()
            .tick_startups(Instant::now(), cx);
    }
    assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    probe
        .controller
        .borrow_mut()
        .tick_startups(Instant::now(), cx);
    run_jobs(&probe);
    probe.controller.borrow_mut().receive_workers(cx);
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 2);
    let prompts: Vec<_> = runtime
        .commands
        .iter()
        .filter(|c| c["type"] == "prompt")
        .collect();
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0]["message"], "latest");
    drop(runtime);
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "later edit"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().follow_up.clone()),
        "other slot"
    );
}

#[gpui_kit::test]
fn continue_prompt_close_during_retirement_cannot_restart_from_late_ack(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("continue-close");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    probe
        .controller
        .borrow_mut()
        .route_event(pi_event(&id, live, PiEvent::AgentSettled), cx);
    schedule_idle_stop(&probe, cx);
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "cancelled", cx),
        Err(CommandFeedback::Deferred)
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .request_close(&id, Instant::now(), cx),
        Some(CloseRequest::ReleaseRuntime { generation: live })
    );
    assert_eq!(
        probe
            .controller
            .borrow_mut()
            .submit_prompt(&id, "refused", cx),
        Err(CommandFeedback::Stopping)
    );
    // Admit the captured close before delivering its exact stop acknowledgement.
    // A generation change before preparation correctly requires fresh approval.
    for _ in 0..4 {
        pump_without_jobs(&probe, cx);
    }
    probe
        .controller
        .borrow_mut()
        .route_event(super::exited(&id, live), cx);
    for _ in 0..8 {
        probe.controller.borrow_mut().advance(cx);
        if !probe.controller.borrow().is_open(&id) {
            break;
        }
    }
    assert!(
        !probe.controller.borrow().is_open(&id),
        "the close intent completed"
    );
    let runtime = probe.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert!(runtime.commands.iter().all(|c| c["type"] != "prompt"));
}

#[gpui_kit::test]
fn settled_runtime_releases_after_grace_but_retains_session_state(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    open(&probe, cx, "idle-release");
    let id = SessionId::new("idle-release");
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "kept draft".to_owned();
    });
    let generation = generation(&probe, &id);
    push_event(&probe, pi_event(&id, generation, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    schedule_idle_stop(&probe, cx);
    finish_idle_stop(&probe, cx, &id);
    assert!(probe.controller.borrow().is_open(&id));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "kept draft"
    );
    assert_eq!(
        resource_entity(&probe, &id).entity_id(),
        resource.entity_id()
    );
}

#[gpui_kit::test]
fn settled_timer_waits_for_grace_and_new_work_cancels_it(cx: &mut TestAppContext) {
    // A wider grace, so the boundary itself is observable: nothing releases
    // before it elapses, and a cancelled settlement releases nothing after it.
    let (probe, cx) = probe_with_lifetime(
        cx,
        minipi_api::LocalLifetimePolicy {
            idle_grace: Duration::from_millis(50),
            ..minipi_api::LocalLifetimePolicy::desktop()
        },
    );
    open(&probe, cx, "work-cancels");
    let id = SessionId::new("work-cancels");
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    assert!(
        probe.owner.runtime.lock().unwrap().stop_calls.is_empty(),
        "a settlement alone releases nothing inside the grace"
    );
    push_event(&probe, pi_event(&id, live, PiEvent::AgentStart));
    drain_all(&probe, cx);
    std::thread::sleep(Duration::from_millis(60));
    probe.controller.borrow_mut().advance(cx);
    assert!(
        probe.owner.runtime.lock().unwrap().stop_calls.is_empty(),
        "new work cancels the settlement timer"
    );
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Running
    );

    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    std::thread::sleep(Duration::from_millis(60));
    probe.controller.borrow_mut().advance(cx);
    assert_eq!(
        probe.owner.runtime.lock().unwrap().stop_calls,
        [(id.clone(), live)],
        "a fresh settlement releases after the grace"
    );
    finish_idle_stop(&probe, cx, &id);
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
}

fn async_snapshot(runs: serde_json::Value, omitted: serde_json::Value) -> PiEvent {
    let snapshot = serde_json::from_value(json!({
        "kind":"pi-subagents.async-status-snapshot", "version":1, "generatedAt":1,
        "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,
            "maxStringLength":160,"maxSerializedBytes":32768},
        "omitted":omitted,"runs":runs
    }))
    .unwrap();
    PiEvent::Subagents(minipi_domain::session::subagents::SubagentEvent::Snapshot(
        Some(Box::new(snapshot)),
    ))
}

fn async_runs(runs: serde_json::Value) -> PiEvent {
    async_snapshot(
        runs,
        json!({"runs":0,"children":0,"byteLimitExceeded":false}),
    )
}

fn async_node(state: &str) -> serde_json::Value {
    json!({"id":"run","kind":"subagent","label":"worker","state":state,"children":[]})
}

fn assert_async_retains_parent(cx: &mut TestAppContext, node: serde_json::Value, late: bool) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("async-parent");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    let settled = pi_event(&id, live, PiEvent::AgentSettled);
    let snapshot = pi_event(&id, live, async_runs(json!([node])));
    if late {
        push_event(&probe, settled);
        drain_all(&probe, cx);
        push_event(&probe, snapshot);
    } else {
        push_event(&probe, snapshot);
        push_event(&probe, settled);
    }
    drain_all(&probe, cx);
    let resource = resource_entity(&probe, &id);
    assert!(
        resource.read_with(cx, |r, _| r.conversation().unwrap().activities.is_empty()),
        "the status snapshot must protect its parent without ordinary activities"
    );
    assert!(
        !resource.read_with(cx, |r, _| r.has_active_work()),
        "snapshot-only work"
    );
    assert!(resource.read_with(cx, |r, _| r.has_retained_work()));
    elapse_grace_without_stop(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_generation()),
        Some(live)
    );
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
    assert_eq!(job_count(&probe), 0);
}

#[gpui_kit::test]
fn async_running_before_settlement_retains_parent(cx: &mut TestAppContext) {
    assert_async_retains_parent(cx, async_node("running"), false);
}

#[gpui_kit::test]
fn async_queued_before_settlement_retains_parent(cx: &mut TestAppContext) {
    assert_async_retains_parent(cx, async_node("queued"), false);
}

#[gpui_kit::test]
fn async_running_after_settlement_clears_timer(cx: &mut TestAppContext) {
    assert_async_retains_parent(cx, async_node("running"), true);
}

#[gpui_kit::test]
fn async_queued_after_settlement_clears_timer(cx: &mut TestAppContext) {
    assert_async_retains_parent(cx, async_node("queued"), true);
}

#[gpui_kit::test]
fn async_terminal_root_with_nested_work_retains_parent(cx: &mut TestAppContext) {
    let mut root = async_node("complete");
    root["kind"] = json!("workflow");
    let mut step = async_node("failed");
    step["kind"] = json!("step");
    step["children"] = json!([async_node("running")]);
    root["children"] = json!([step]);
    assert_async_retains_parent(cx, root, false);
}

#[gpui_kit::test]
fn two_sessions_have_independent_settlement_timers(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let a = SessionId::new("a");
    let b = SessionId::new("b");
    open(&probe, cx, "a");
    attach(&probe, cx, &a);
    open(&probe, cx, "b");
    attach(&probe, cx, &b);
    push_event(
        &probe,
        pi_event(&a, generation(&probe, &a), PiEvent::AgentSettled),
    );
    drain_all(&probe, cx);
    let a_generation = generation(&probe, &a);
    let b_generation = generation(&probe, &b);
    schedule_idle_stop(&probe, cx);
    finish_idle_stop(&probe, cx, &a);
    assert_eq!(
        resource_entity(&probe, &a).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
    assert!(resource_entity(&probe, &b).read_with(cx, |resource, _| resource.has_runtime()));
    assert_eq!(
        probe.owner.runtime.lock().unwrap().stop_calls,
        [(a.clone(), a_generation)],
        "only the settled session was released"
    );
    push_event(
        &probe,
        pi_event(&b, generation(&probe, &b), PiEvent::AgentSettled),
    );
    drain_all(&probe, cx);
    schedule_idle_stop(&probe, cx);
    finish_idle_stop(&probe, cx, &b);
    assert_eq!(
        resource_entity(&probe, &b).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
    assert_eq!(
        probe.owner.runtime.lock().unwrap().stop_calls,
        [(a, a_generation), (b, b_generation)]
    );
}

#[gpui_kit::test]
fn queue_dialog_and_running_activity_prevent_idle_release(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let queued = SessionId::new("queued");
    let dialog = SessionId::new("dialog");
    let activity = SessionId::new("activity");
    for id in [&queued, &dialog, &activity] {
        open(&probe, cx, &id.0);
        attach(&probe, cx, id);
    }
    let queued_generation = generation(&probe, &queued);
    push_event(
        &probe,
        pi_event(&queued, queued_generation, PiEvent::AgentSettled),
    );
    push_event(
        &probe,
        pi_event(
            &queued,
            queued_generation,
            PiEvent::QueueUpdate {
                steering: vec!["next prompt".into()],
                follow_up: vec![],
            },
        ),
    );
    let dialog_generation = generation(&probe, &dialog);
    push_event(
        &probe,
        pi_event(&dialog, dialog_generation, PiEvent::AgentSettled),
    );
    push_event(
        &probe,
        pi_event(
            &dialog,
            dialog_generation,
            PiEvent::ExtensionRequest(ExtensionRequest {
                id: "request".into(),
                method: ExtensionMethod::Confirm,
                title: None,
                message: None,
                options: Vec::new(),
                placeholder: None,
                prefill: None,
                timeout_ms: None,
                raw: json!({}),
            }),
        ),
    );
    let activity_generation = generation(&probe, &activity);
    push_event(
        &probe,
        pi_event(&activity, activity_generation, PiEvent::AgentSettled),
    );
    push_event(
        &probe,
        pi_event(
            &activity,
            activity_generation,
            PiEvent::ToolStart {
                tool_call_id: "tool".into(),
                tool_name: "bash".into(),
                args: json!({}),
            },
        ),
    );
    drain_all(&probe, cx);
    elapse_grace_without_stop(&probe, cx);
    for id in [&queued, &dialog, &activity] {
        assert!(resource_entity(&probe, id).read_with(cx, |resource, _| resource.has_runtime()));
    }
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
}

#[gpui_kit::test]
#[ignore = "B5: idle reservation holds are owned by minipi_backend::backend::idle; see backend::idle::tests::late_applied_activity_cannot_reopen_admission_after_idle_reservation; a prompt is no longer refused synchronously by the UI; authority-owner port required"]
fn late_active_event_cannot_clear_an_idle_stop_reservation(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("late-active");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    schedule_idle_stop(&probe, cx);
    push_event(&probe, pi_event(&id, live, PiEvent::AgentStart));
    drain_all(&probe, cx);
    finish_idle_stop(&probe, cx, &id);
    assert!(probe.controller.borrow().is_open(&id));
    assert!(!resource_entity(&probe, &id).read_with(cx, |resource, _| resource.has_runtime()));
    assert_eq!(probe.owner.runtime.lock().unwrap().stop_calls, [(id, live)]);
}

#[gpui_kit::test]
#[ignore = "B5: extension deadline expiry now happens at response time in minipi_backend::backend::extension (DeadlineExceeded); no periodic sweeper owner"]
fn idle_tick_expires_extension_deadline_without_releasing_live_work(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("expired-dialog");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let resource = resource_entity(&probe, &id);
    let live = generation(&probe, &id);
    let now = Instant::now();
    // A dialog that is already due enters through the real event producer.
    push_event(
        &probe,
        pi_event(
            &id,
            live,
            PiEvent::ExtensionRequest(ExtensionRequest {
                id: "expired".into(),
                method: ExtensionMethod::Confirm,
                title: None,
                message: None,
                options: Vec::new(),
                placeholder: None,
                prefill: None,
                timeout_ms: Some(0),
                raw: json!({}),
            }),
        ),
    );
    drain_all(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource
            .conversation()
            .unwrap()
            .phase
            .clone()),
        ConversationPhase::WaitingForInput
    );
    probe
        .controller
        .borrow_mut()
        .tick_idle(now, Duration::ZERO, cx);
    assert!(resource.read_with(cx, |resource, _| {
        resource
            .conversation()
            .unwrap()
            .pending_extension_request
            .is_none()
    }));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Running
    );
    assert!(resource.read_with(cx, |resource, _| resource.has_runtime()));
    assert!(
        diagnostics(&resource, cx)
            .iter()
            .any(|message| message.contains("expired"))
    );
}

#[gpui_kit::test]
fn idle_tick_defers_busy_runtime_lock_and_retries_without_losing_timer(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    open(&probe, cx, "busy-idle");
    let id = SessionId::new("busy-idle");
    attach(&probe, cx, &id);
    let generation = generation(&probe, &id);
    push_event(&probe, pi_event(&id, generation, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    // The shared runtime mutex is the Backend's own contention point: while it
    // is held no exact stop can be scheduled and the settlement is retained.
    let runtime = std::sync::Arc::clone(&probe.owner.runtime_admission);
    let guard = runtime.lock().expect("runtime lock");
    let before = job_count(&probe);
    std::thread::sleep(Duration::from_millis(6));
    pump_without_jobs(&probe, cx);
    let pending = job_count(&probe);
    assert_eq!(
        pending,
        before + 1,
        "only the ordinary poll can be queued while contended"
    );
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
    drop(guard);
    schedule_idle_stop(&probe, cx);
    assert!(probe.owner.worker.borrow_mut().test_idle_stop_pending(
        &minipi_api::SessionKey {
            workspace: probe.owner.workspace.clone(),
            session: id.clone()
        },
        generation
    ));
    finish_idle_stop(&probe, cx, &id);
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |resource, _| resource.runtime_state().clone()),
        RuntimeState::Dormant
    );
}

fn native_liveness(id: &SessionId, active: bool, registered: bool) -> PiEvent {
    let raw = json!({"type":"extension_ui_request","method":"setStatus",
        "statusKey":"minipi-session-liveness",
        "statusText":json!({"kind":"minipi.session-liveness","version":1,
            "sessionId":id.0,"active":active,"subagentsRegistered":registered}).to_string()});
    let super::DecodedRecord::Event(event) = crate::pi::protocol::decode_record(raw) else {
        panic!("expected typed liveness observation")
    };
    *event
}

#[gpui_kit::test]
fn native_quiescence_cannot_replace_the_parents_original_settlement(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("quiet-native-parent");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    push_event(
        &probe,
        pi_event(&id, live, native_liveness(&id, false, true)),
    );
    drain_all(&probe, cx);
    elapse_grace_without_stop(&probe, cx);
    assert!(
        probe.owner.runtime.lock().unwrap().stop_calls.is_empty(),
        "provider quiescence cannot manufacture a parent agent_settled event"
    );
    assert_eq!(
        resource_entity(&probe, &id).read_with(cx, |resource, _| resource.runtime_generation()),
        Some(live)
    );
}

#[gpui_kit::test]
fn native_notification_and_wake_ownership_survives_parent_settlement(cx: &mut TestAppContext) {
    let (probe, cx) = idle_probe(cx);
    let id = SessionId::new("native-parent");
    open(&probe, cx, &id.0);
    attach(&probe, cx, &id);
    let live = generation(&probe, &id);
    push_event(
        &probe,
        pi_event(&id, live, native_liveness(&id, true, true)),
    );
    push_event(&probe, pi_event(&id, live, PiEvent::AgentSettled));
    drain_all(&probe, cx);
    let resource = resource_entity(&probe, &id);
    assert!(resource.read_with(cx, |r, _| r.conversation().unwrap().activities.is_empty()));
    elapse_grace_without_stop(&probe, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_generation()),
        Some(live)
    );
    assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
    push_event(
        &probe,
        pi_event(&id, live - 1, native_liveness(&id, false, true)),
    );
    push_event(
        &probe,
        pi_event(
            &id,
            live,
            native_liveness(&SessionId::new("foreign"), false, true),
        ),
    );
    drain_all(&probe, cx);
    assert!(resource.read_with(cx, |r, _| {
        r.conversation().unwrap().session_liveness.unwrap().active
    }));
    elapse_grace_without_stop(&probe, cx);
    assert!(
        probe.owner.runtime.lock().unwrap().stop_calls.is_empty(),
        "the pending native notification still retains the parent runtime"
    );
    push_event(
        &probe,
        pi_event(&id, live, native_liveness(&id, false, true)),
    );
    drain_all(&probe, cx);
    schedule_idle_stop(&probe, cx);
    finish_idle_stop(&probe, cx, &id);
    assert_eq!(resource.read_with(cx, |r, _| r.runtime_generation()), None);
    assert_eq!(probe.owner.runtime.lock().unwrap().stop_calls, [(id, live)]);
}

#[gpui_kit::test]
fn async_snapshot_work_keeps_a_settled_ui_parent_runtime_alive(cx: &mut TestAppContext) {
    use minipi_domain::session::subagents::{SubagentEvent, SubagentSnapshot};

    for state in ["queued", "running"] {
        for nested in [false, true] {
            let (probe, cx) = idle_probe(cx);
            let id = SessionId::new("async-parent");
            open(&probe, cx, &id.0);
            attach(&probe, cx, &id);
            let live = generation(&probe, &id);
            let resource = resource_entity(&probe, &id);
            resource.update(cx, |r, _| r.drafts_mut().prompt = "later edit".into());
            probe
                .controller
                .borrow_mut()
                .route_event(pi_event(&id, live, PiEvent::AgentSettled), cx);
            let child = json!({"id":"child", "kind":"subagent", "label":"child",
                "state":state, "children":[]});
            let node = if nested {
                json!({"id":"workflow", "kind":"workflow", "label":"workflow",
                    "state":"complete", "children":[child]})
            } else {
                child
            };
            let observation: SubagentSnapshot = serde_json::from_value(json!({
                "kind":"pi-subagents.async-status-snapshot", "version":1, "generatedAt":1,
                "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,
                    "maxStringLength":160,"maxSerializedBytes":32768},
                "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},
                "runs":[node]
            }))
            .unwrap();
            probe.controller.borrow_mut().route_event(
                pi_event(
                    &id,
                    live,
                    PiEvent::Subagents(SubagentEvent::Snapshot(Some(Box::new(observation)))),
                ),
                cx,
            );
            assert!(resource.read_with(cx, |r, _| r.conversation().unwrap().activities.is_empty()));
            elapse_grace_without_stop(&probe, cx);
            assert_eq!(
                resource.read_with(cx, |r, _| r.runtime_generation()),
                Some(live)
            );
            assert!(probe.owner.runtime.lock().unwrap().stop_calls.is_empty());
            assert_eq!(
                resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
                "later edit"
            );
            assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
            assert_eq!(
                probe.controller.borrow_mut().prepare_native_close(
                    &id,
                    Instant::now(),
                    Instant::now() + Duration::from_secs(2),
                    cx
                ),
                Some(CloseRequest::ReleaseRuntime { generation: live })
            );
            assert!(probe.controller.borrow_mut().cancel_close(&id, cx));
            probe.controller.borrow_mut().route_event(
                pi_event(&id, live, PiEvent::Subagents(SubagentEvent::Snapshot(None))),
                cx,
            );
            probe
                .controller
                .borrow_mut()
                .route_event(pi_event(&id, live, PiEvent::AgentSettled), cx);
            schedule_idle_stop(&probe, cx);
            finish_idle_stop(&probe, cx, &id);
            assert_eq!(resource.read_with(cx, |r, _| r.runtime_generation()), None);
            assert_eq!(
                probe.owner.runtime.lock().unwrap().stop_calls,
                [(id.clone(), live)]
            );
            assert_eq!(probe.owner.runtime.lock().unwrap().start_calls, 1);
        }
    }
}
