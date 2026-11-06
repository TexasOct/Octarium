use super::*;

#[test]
fn rework_full_prepare_refusal_retains_candidate_until_actual_successful_join() {
    let (mut f, _step, _runtime, trace, release) = stepped_fixture();
    drop(release);
    let source = f.host.binding();
    let handle = f.host.handle().unwrap();
    let requests: Vec<_> = (0..256)
        .map(|_| {
            handle
                .command(Command::OpenSession {
                    session: octarium_api::SessionKey {
                        workspace: f.b.clone(),
                        session: crate::domain::SessionId::new("full-join-foreign"),
                    },
                })
                .unwrap()
        })
        .collect();
    let before = handle.query(Query::Registry).unwrap();
    let held = hold_actual_candidates(&mut f);
    let refusal = f
        .host
        .prepare_rebind(&source, Some(f.b.clone()))
        .unwrap_err();
    assert!(refusal.to_string().contains("QueueFull"), "{refusal}");
    let after = handle.query(Query::Registry).unwrap();
    assert_eq!(after.id().sequence, before.id().sequence + 1);
    let candidate = f.host.candidate_cleanup.as_ref().unwrap();
    assert!(candidate.worker.is_some());
    assert!(!candidate.worker.as_ref().unwrap().is_finished());
    let deadline = candidate.retirement_deadline.unwrap();
    assert!(f.host.prepare_rebind(&source, Some(f.b.clone())).is_err());
    assert_eq!(
        f.host
            .candidate_cleanup
            .as_ref()
            .unwrap()
            .retirement_deadline,
        Some(deadline)
    );
    assert_eq!(held.calls.load(Ordering::SeqCst), 1);
    held.unblock();
    join_owned_candidate_cleanup(&mut f.host).unwrap();
    assert!(f.host.candidate_cleanup.is_none());
    assert_eq!(held.calls.load(Ordering::SeqCst), 1);
    assert_eq!(f.host.binding(), source);
    assert_eq!(trace.lock().unwrap().starts, 0);
    assert_eq!(trace.lock().unwrap().stops, 0);
    f.host.shutdown(Duration::from_secs(2)).unwrap();
    assert!(f.host.worker.is_none());
    assert!(
        requests
            .iter()
            .all(|request| matches!(request.try_poll(), Ok(RequestPoll::Ready(Err(_)))))
    );
}

#[test]
fn rework_busy_cleanup_allows_only_explicit_fresh_prepare_after_join() {
    let mut f = fixture(true);
    let (trace, release) = inject(&mut f);
    drop(release);
    let source = f.host.binding();
    let cancelled = f.host.prepare_rebind(&source, None).unwrap();
    observe(&mut f.host, &cancelled, |value| {
        matches!(value, HostRebindPoll::Prepared(_))
    });
    f.host.cancel_rebind(&cancelled).unwrap();
    observe(&mut f.host, &cancelled, |value| {
        matches!(value, HostRebindPoll::Cancelled)
    });
    let healthy_factory = f.host.factory.clone();
    let handle = f.host.handle().unwrap();
    let before = handle.query(Query::Registry).unwrap();
    let held = hold_actual_candidates(&mut f);
    actual_busy_candidate_refusal(&mut f);
    let after = handle.query(Query::Registry).unwrap();
    assert_eq!(after.id().sequence, before.id().sequence + 1);
    let candidate = f.host.candidate_cleanup.as_ref().unwrap();
    let old_service = candidate.service_id().unwrap();
    let cleanup_deadline = candidate.retirement_deadline.unwrap();
    assert!(!candidate.worker.as_ref().unwrap().is_finished());
    let sequence = f.host.next_transition;
    assert!(f.host.prepare_rebind(&source, Some(f.b.clone())).is_err());
    assert!(
        f.host
            .recover_rebind(&cancelled, None, Duration::from_secs(2))
            .is_err()
    );
    assert_eq!(f.host.next_transition, sequence);
    assert_eq!(held.calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        f.host
            .candidate_cleanup
            .as_ref()
            .unwrap()
            .retirement_deadline,
        Some(cleanup_deadline)
    );
    held.unblock();
    join_owned_candidate_cleanup(&mut f.host).unwrap();
    assert!(f.host.candidate_cleanup.is_none());
    assert_eq!(held.calls.load(Ordering::SeqCst), 1);
    f.host.factory = healthy_factory;
    let fresh = f.host.prepare_rebind(&source, Some(f.b.clone())).unwrap();
    assert_eq!(fresh.sequence(), sequence + 1);
    assert_ne!(
        f.host
            .transition
            .as_ref()
            .unwrap()
            .candidate
            .as_ref()
            .unwrap()
            .service_id()
            .as_ref(),
        Some(&old_service)
    );
    observe(&mut f.host, &fresh, |value| {
        matches!(value, HostRebindPoll::Prepared(_))
    });
    f.host.cancel_rebind(&fresh).unwrap();
    observe(&mut f.host, &fresh, |value| {
        matches!(value, HostRebindPoll::Cancelled)
    });
    assert_eq!(f.host.binding(), source);
    assert_eq!(trace.lock().unwrap().stops, 0);
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn rework_admission_cleanup_timeout_and_panic_stay_failed_after_owned_join() {
    for panic in [false, true] {
        let mut f = fixture(true);
        let (_trace, release) = inject(&mut f);
        drop(release);
        let source = f.host.binding();
        let held = hold_actual_candidates(&mut f);
        actual_busy_candidate_refusal(&mut f);
        let deadline = f
            .host
            .candidate_cleanup
            .as_ref()
            .unwrap()
            .retirement_deadline
            .unwrap();
        if panic {
            held.candidates.lock().unwrap()[0]
                .trace
                .lock()
                .unwrap()
                .panic_poll = true;
        } else {
            while Instant::now() < deadline {
                thread::sleep(Duration::from_millis(2));
            }
            let first = f
                .host
                .prepare_rebind(&source, Some(f.b.clone()))
                .unwrap_err()
                .to_string();
            assert!(
                first.contains("did not stop within the deadline"),
                "{first}"
            );
            assert!(f.host.candidate_cleanup.as_ref().unwrap().worker.is_some());
            assert_eq!(
                f.host
                    .prepare_rebind(&source, Some(f.b.clone()))
                    .unwrap_err()
                    .to_string(),
                first
            );
        }
        held.unblock();
        let error = join_owned_candidate_cleanup(&mut f.host)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(if panic {
                "worker panicked"
            } else {
                "did not stop within the deadline"
            }),
            "{error}"
        );
        let candidate = f.host.candidate_cleanup.as_ref().unwrap();
        assert!(candidate.worker.is_none());
        assert_eq!(candidate.retirement_deadline, Some(deadline));
        for _ in 0..3 {
            assert_eq!(
                f.host
                    .prepare_rebind(&source, Some(f.b.clone()))
                    .unwrap_err()
                    .to_string(),
                error
            );
            assert_eq!(f.host.binding(), source);
            assert_eq!(f.host.next_transition, 1);
            assert_eq!(held.calls.load(Ordering::SeqCst), 1);
        }
        assert!(f.host.shutdown(Duration::from_secs(2)).is_err());
        let join_deadline = Instant::now() + Duration::from_secs(1);
        while f.host.worker.is_some() {
            let _ = f.host.poll_retirement();
            assert!(Instant::now() < join_deadline);
            thread::sleep(Duration::from_millis(2));
        }
        assert!(f.host.shutdown(Duration::from_secs(2)).is_err());
    }
}

#[test]
fn rework_shutdown_retains_admission_cleanup_under_original_deadlines() {
    let mut f = fixture(true);
    let (_trace, release) = inject(&mut f);
    drop(release);
    let held = hold_actual_candidates(&mut f);
    actual_busy_candidate_refusal(&mut f);
    let candidate_deadline = f
        .host
        .candidate_cleanup
        .as_ref()
        .unwrap()
        .retirement_deadline
        .unwrap();
    let first = f
        .host
        .shutdown(Duration::from_millis(100))
        .unwrap_err()
        .to_string();
    assert!(
        first.contains("candidate cleanup did not retire within the shutdown deadline"),
        "{first}"
    );
    let shutdown_deadline = f.host.retirement_deadline.unwrap();
    assert!(shutdown_deadline < candidate_deadline);
    assert!(f.host.candidate_cleanup.as_ref().unwrap().worker.is_some());
    assert_eq!(
        f.host
            .candidate_cleanup
            .as_ref()
            .unwrap()
            .retirement_deadline,
        Some(candidate_deadline)
    );
    assert_eq!(
        f.host
            .shutdown(Duration::from_secs(5))
            .unwrap_err()
            .to_string(),
        first
    );
    assert_eq!(f.host.retirement_deadline, Some(shutdown_deadline));
    assert_eq!(held.calls.load(Ordering::SeqCst), 1);
    held.unblock();
    join_owned_candidate_cleanup(&mut f.host).unwrap();
    assert!(f.host.candidate_cleanup.is_none());
    assert_eq!(
        f.host
            .shutdown(Duration::from_secs(5))
            .unwrap_err()
            .to_string(),
        first
    );
    assert!(f.host.worker.is_none());
}

#[test]
fn rework_full_prepare_admission_cannot_create_a_second_unjoined_candidate() {
    let (mut f, _step, _runtime, _trace, release) = stepped_fixture();
    drop(release);
    let source = f.host.binding();
    let handle = f.host.handle().unwrap();
    let foreign = octarium_api::SessionKey {
        workspace: f.b.clone(),
        session: crate::domain::SessionId::new("wrong-workspace-full-admission"),
    };
    let requests: Vec<_> = (0..256)
        .map(|_| {
            handle
                .command(Command::OpenSession {
                    session: foreign.clone(),
                })
                .unwrap()
        })
        .collect();
    let held = hold_actual_candidates(&mut f);
    let refusal = f
        .host
        .prepare_rebind(&source, Some(f.b.clone()))
        .unwrap_err();
    assert!(refusal.to_string().contains("QueueFull"), "{refusal}");
    assert_eq!(f.host.binding(), source);
    assert!(f.host.transition.is_none());
    assert_eq!(held.calls.load(Ordering::SeqCst), 1);
    assert!(
        requests
            .iter()
            .all(|r| matches!(r.try_poll(), Ok(RequestPoll::Pending)))
    );
    assert!(f.host.prepare_rebind(&source, Some(f.b.clone())).is_err());
    assert_eq!(
        held.calls.load(Ordering::SeqCst),
        1,
        "a second real candidate escaped before cleanup"
    );
    assert_eq!(f.host.next_transition, 1);
}

#[test]
fn rework_busy_prepare_admission_cannot_create_a_second_unjoined_candidate() {
    let (mut f, _step, _runtime, _trace, release) = stepped_fixture();
    drop(release);
    let source = f.host.binding();
    let held = hold_actual_candidates(&mut f);
    let backend = f.host.backend.take().unwrap();
    let admitted = backend.test_with_admission_held(|same_owner| {
        f.host.backend = Some(same_owner);
        assert_eq!(f.host.binding(), source);
        let refusal = f
            .host
            .prepare_rebind(&source, Some(f.b.clone()))
            .unwrap_err();
        assert!(refusal.to_string().contains("Busy"), "{refusal}");
        assert_eq!(f.host.binding(), source);
        assert!(f.host.transition.is_none());
        assert_eq!(held.calls.load(Ordering::SeqCst), 1);
        assert!(f.host.prepare_rebind(&source, Some(f.b.clone())).is_err());
        assert_eq!(
            held.calls.load(Ordering::SeqCst),
            1,
            "a second real candidate escaped before cleanup"
        );
        assert_eq!(f.host.next_transition, 1);
    });
    if admitted.is_err() {
        f.host.backend = Some(backend);
    }
    admitted.unwrap();
}
