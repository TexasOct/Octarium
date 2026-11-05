use super::*;

#[test]
fn rework_initial_and_recovery_validation_keep_timeout_proof_after_late_join() {
    for recovery in [false, true] {
        let (mut f, step, _runtime, trace, release) = controlled_host_fixture();
        drop(release);
        controlled_attach(&mut f, &step, "held-validation-owned-source");
        let token = if recovery {
            let (failed, root) = controlled_publication_failure(&mut f, &step);
            std::fs::create_dir(&root).unwrap();
            let cleanup_deadline = f.host.transition.as_ref().unwrap().deadline.unwrap();
            while f
                .host
                .transition
                .as_ref()
                .unwrap()
                .candidate
                .as_ref()
                .unwrap()
                .worker
                .is_some()
            {
                let value = f.host.poll_rebind(&failed).unwrap();
                assert!(
                    matches!(
                        value,
                        HostRebindPoll::Failed {
                            phase: HostRebindPhase::Publishing,
                            ..
                        }
                    ),
                    "{value:?}"
                );
                actual_recovery_guard(&f.host, &failed, None).unwrap();
                assert!(Instant::now() < cleanup_deadline);
                thread::sleep(Duration::from_millis(2));
            }
            f.host
                .recover_rebind(&failed, None, Duration::from_millis(300))
                .unwrap()
        } else {
            controlled_retirement_phase(&mut f, &step, Duration::from_millis(300))
        };
        let mut held = hold_actual_validation(&mut f);
        enter_actual_validation(&mut f, &token, &held.entered);
        verify_sticky_validation_and_late_join(&mut f, &token, || drop(held.release.take()));
        assert_eq!(trace.lock().unwrap().stops, 1);
    }
}

#[test]
fn rework_healthy_validation_publishes_only_after_actual_join() {
    // Order admission against real backend turns; validation still owns its
    // genuine held thread and must observe the original physical join.
    let (mut f, step, _runtime, trace, release) = controlled_host_fixture();
    drop(release);
    controlled_attach(&mut f, &step, "healthy-held-validation");
    let source = f.host.binding();
    let token = controlled_retirement_phase(&mut f, &step, Duration::from_secs(2));
    let mut held = hold_actual_validation(&mut f);
    enter_actual_validation(&mut f, &token, &held.entered);
    assert!(matches!(
        f.host.poll_rebind(&token).unwrap(),
        HostRebindPoll::Retiring
    ));
    assert_eq!(f.host.binding(), source);
    drop(held.release.take());
    observe(&mut f.host, &token, |value| {
        matches!(value, HostRebindPoll::Rebound(_))
    });
    assert!(f.host.transition.as_ref().unwrap().validation.is_none());
    assert!(f.host.workspace().is_none());
    assert!(f.host.service_id().is_none());
    assert_eq!(trace.lock().unwrap().stops, 1);
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn rework_actual_validation_thread_panic_stays_failed_and_refuses_recovery() {
    for _ in 0..3 {
        if validation_panic_attempt() {
            return;
        }
    }
    panic!("validation panic scenario stayed contended");
}

#[test]
fn rework_validation_result_sent_before_thread_completion_cannot_publish_or_erase_timeout() {
    let (mut f, step, _runtime, trace, release) = controlled_host_fixture();
    drop(release);
    controlled_attach(&mut f, &step, "sent-result-unfinished-validation");
    let token = controlled_retirement_phase(&mut f, &step, Duration::from_millis(300));
    let (unblock, receive) = mpsc::channel::<()>();
    let (entered, observed) = mpsc::channel();
    let (called, call_observed) = mpsc::channel();
    let (continue_validation, before_read) = mpsc::channel::<()>();
    let before_read = std::sync::Mutex::new(Some(before_read));
    let owned_gate = ValidationResultSentGate {
        entered,
        receive: std::sync::Mutex::new(receive),
    };
    f.host.validation_hook = Some(Arc::new(move || {
        let _ = &owned_gate;
        called.send(()).unwrap();
        let _ = before_read.lock().unwrap().take().unwrap().recv();
    }));
    enter_actual_validation(&mut f, &token, &call_observed);
    // Leave the actual worker as the last hook owner. Its capture is dropped
    // after the real result send and before the real completion timestamp.
    drop(f.host.validation_hook.take());
    drop(continue_validation);
    observed.recv_timeout(Duration::from_secs(1)).unwrap();
    let validation = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .validation
        .as_ref()
        .unwrap();
    assert!(!validation.worker.is_finished());
    assert!(validation.finished_at.lock().unwrap().is_none());
    assert!(matches!(
        f.host.poll_rebind(&token).unwrap(),
        HostRebindPoll::Retiring
    ));
    verify_sticky_validation_and_late_join(&mut f, &token, || drop(unblock));
    assert_eq!(trace.lock().unwrap().stops, 1);
}

#[test]
fn rework_cancellation_validation_deadline_is_sticky_through_late_join() {
    // This control tests a held filesystem-validation worker and its original
    // cancellation deadline, not incidental runtime-mutex capture contention.
    // Step the genuine Backend so the earlier validation query is deterministic.
    let (mut f, step, _runtime, trace, release) = controlled_host_fixture();
    drop(release);
    controlled_attach(&mut f, &step, "cancel-held-validation");
    let source = f.host.binding();
    let token = controlled_approved(&mut f, &step, None);
    let mut held = hold_actual_validation(&mut f);
    f.host
        .commit_rebind(&token, Duration::from_secs(2))
        .unwrap();
    let fixture_deadline = Instant::now() + Duration::from_secs(1);
    while held.entered.try_recv().is_err() {
        let value = step.poll(&mut f.host, &token);
        assert!(matches!(value, HostRebindPoll::Validating), "{value:?}");
        assert!(Instant::now() < fixture_deadline);
        thread::sleep(Duration::from_millis(2));
    }
    f.host.cancel_rebind(&token).unwrap();
    let deadline = loop {
        let value = step.poll(&mut f.host, &token);
        assert!(matches!(value, HostRebindPoll::Retiring), "{value:?}");
        if let Some(deadline) = f.host.transition.as_ref().unwrap().deadline {
            break deadline;
        }
        assert!(Instant::now() < fixture_deadline);
        thread::sleep(Duration::from_millis(2));
    };
    let cancellation = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .original_commands
        .last()
        .unwrap()
        .clone();
    assert!(matches!(
        cancellation.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    while Instant::now() < deadline {
        thread::sleep(Duration::from_millis(2));
    }
    let first = f.host.poll_rebind(&token).unwrap();
    assert!(
        matches!(
            first,
            HostRebindPoll::Failed {
                phase: HostRebindPhase::Cancelling,
                ..
            }
        ),
        "{first:?}"
    );
    assert!(f.host.transition.as_ref().unwrap().validation.is_some());
    assert!(!f.host.transition.as_ref().unwrap().released);
    assert_eq!(trace.lock().unwrap().stops, 0);
    assert_eq!(
        format!("{:?}", f.host.poll_rebind(&token).unwrap()),
        format!("{first:?}")
    );
    drop(held.release.take());
    let join_deadline = Instant::now() + Duration::from_secs(1);
    while f.host.transition.as_ref().unwrap().validation.is_some() {
        step.run_jobs();
        step.pump();
        assert_eq!(
            format!("{:?}", f.host.poll_rebind(&token).unwrap()),
            format!("{first:?}")
        );
        assert!(Instant::now() < join_deadline);
        thread::sleep(Duration::from_millis(2));
    }
    assert!(f.host.cancel_rebind(&token).is_err());
    assert!(
        f.host
            .recover_rebind(&token, None, Duration::from_secs(2))
            .is_err()
    );
    assert_eq!(f.host.binding(), source);
    assert!(f.host.shutdown(Duration::from_secs(2)).is_err());
    while f.host.worker.is_some() {
        step.run_jobs();
        let _ = f.host.poll_retirement();
        assert!(Instant::now() < join_deadline);
        thread::sleep(Duration::from_millis(2));
    }
    assert!(f.host.shutdown(Duration::from_secs(2)).is_err());
}

#[test]
fn rework_unfinished_publication_validation_fails_at_original_deadline() {
    for _ in 0..3 {
        if publication_deadline_attempt() {
            return;
        }
    }
    panic!("publication deadline scenario stayed contended");
}
