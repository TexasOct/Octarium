use super::*;

#[test]
fn controlled_attachment_settings_initialization_requires_runtime_availability() {
    for hold_runtime in [true, false] {
        let (mut f, step, runtime, trace, release) = stepped_fixture();
        drop(release);
        let key = octarium_api::SessionKey {
            workspace: f.a.clone(),
            session: crate::domain::SessionId::new("attachment-coordination"),
        };
        let handle = f.host.handle().unwrap();
        let open = handle
            .command(Command::OpenSession {
                session: key.clone(),
            })
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let before = loop {
            step.run_jobs();
            let request = handle
                .query(Query::Session {
                    session: key.clone(),
                })
                .unwrap();
            step.pump();
            if let RequestPoll::Ready(Ok(QueryResult::Session(snapshot))) =
                request.try_poll().unwrap()
                && snapshot.settings.catalog_loaded
                && !snapshot.settings.pending
            {
                break snapshot;
            }
            assert!(Instant::now() < deadline, "opening did not settle");
            thread::yield_now();
        };
        assert!(matches!(
            open.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        assert!(before.generation.is_none());
        assert!(before.settings.failure.is_none());
        let ensure = handle
            .command(Command::EnsureSessionRuntime {
                session: key.clone(),
            })
            .unwrap();
        step.pump();
        assert!(matches!(ensure.try_poll().unwrap(), RequestPoll::Pending));
        // Physically finish the original start before its completion is adopted.
        step.run_jobs();
        let guard = hold_runtime.then(|| runtime.lock().unwrap());
        step.pump();
        let first = handle
            .query(Query::Session {
                session: key.clone(),
            })
            .unwrap();
        step.pump();
        let first = match first.try_poll().unwrap() {
            RequestPoll::Ready(Ok(QueryResult::Session(snapshot))) => snapshot,
            other => panic!("attachment observation missing: {other:?}"),
        };
        let commands_while_held = trace.lock().unwrap().commands.clone();
        drop(guard);
        let settled = {
            loop {
                step.run_jobs();
                let request = handle
                    .query(Query::Session {
                        session: key.clone(),
                    })
                    .unwrap();
                step.pump();
                if let RequestPoll::Ready(Ok(QueryResult::Session(snapshot))) =
                    request.try_poll().unwrap()
                    && !snapshot.settings.pending
                {
                    break snapshot;
                }
                assert!(Instant::now() < deadline, "attachment reads did not settle");
            }
        };
        assert!(matches!(
            ensure.try_poll().unwrap(),
            RequestPoll::Ready(Ok(CommandResult::RuntimeAttached { .. }))
        ));
        let commands = trace.lock().unwrap().commands.clone();
        // Keep the actual queued runtime owner alive through bounded retirement
        // and physically return every scheduled producer before reporting red.
        let jobs = Arc::clone(&step.jobs);
        let finished = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let driver_finished = Arc::clone(&finished);
        let driver = thread::spawn(move || {
            while !driver_finished.load(Ordering::Acquire) {
                let batch = std::mem::take(&mut *jobs.lock().unwrap());
                for job in batch {
                    job();
                }
                thread::yield_now();
            }
        });
        let shutdown = f.host.shutdown(Duration::from_secs(2));
        finished.store(true, Ordering::Release);
        driver.join().unwrap();
        shutdown.unwrap();
        assert_eq!(first.generation, Some(1));
        assert!(!first.transition_prepared);
        assert!(before.settings.context < first.settings.context);
        if hold_runtime {
            assert!(matches!(
                first.runtime,
                crate::domain::RuntimeState::Starting
            ));
            assert!(
                first.settings.pending,
                "lock contention retains the original unsent read owner"
            );
            assert!(
                first.settings.failure.is_none(),
                "internal contention is not an agent refusal"
            );
            assert!(first.settings.confirmed.is_none());
            assert!(first.settings.confirmed_lease.is_none());
            assert!(
                commands_while_held.is_empty(),
                "no transport admission while the runtime mutex is held"
            );
        }
        {
            assert!(
                settled.settings.failure.is_none(),
                "hold_runtime={hold_runtime}; before={before:?}; first={first:?}; settled={settled:?}; commands={commands:?}"
            );
            assert!(settled.settings.confirmed.is_some());
            assert_eq!(
                settled
                    .settings
                    .confirmed_lease
                    .as_ref()
                    .map(|lease| lease.generation),
                Some(1)
            );
            assert_eq!(
                commands
                    .iter()
                    .map(|(_, _, command)| command["type"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                ["get_state", "get_available_thinking_levels", "get_entries"]
            );
        }
    }
}

#[test]
fn controlled_approval_busy_requires_exact_cancellation_before_a_fresh_transaction() {
    let (mut f, step, runtime, trace, release) = controlled_host_fixture();
    controlled_attach(&mut f, &step, "held-real-poll-approval");
    let source = f.host.binding();
    let token = f.host.prepare_rebind(&source, None).unwrap();
    assert!(matches!(
        step.poll(&mut f.host, &token),
        HostRebindPoll::Prepared(_)
    ));
    // Preparation pauses normal polls; hold the actual runtime mutex rather
    // than inventing a queued poll while that gate is closed.
    let guard = runtime.lock().unwrap();
    f.host.approve_rebind(&token).unwrap();
    let approval = f.host.transition.as_ref().unwrap().command.clone().unwrap();
    let refused = step.poll(&mut f.host, &token);
    drop(guard);
    drop(release);
    assert!(
        matches!(
            &refused,
            HostRebindPoll::Failed {
                phase: HostRebindPhase::Approving,
                detail,
                progress: None,
            } if detail.contains("Busy: runtime ownership is contended")
        ),
        "{refused:?}"
    );
    assert!(matches!(
        approval.try_poll().unwrap(),
        RequestPoll::Ready(Err(error)) if error.code == octarium_api::ErrorCode::Busy
    ));
    assert_eq!(f.host.binding(), source);
    assert_eq!(trace.lock().unwrap().stops, 0);
    assert!(!f.host.transition.as_ref().unwrap().committed);
    assert!(!f.host.transition.as_ref().unwrap().released);
    assert!(f.host.approve_rebind(&token).is_err());
    assert!(
        f.host
            .commit_rebind(&token, Duration::from_secs(2))
            .is_err()
    );

    step.run_jobs();
    f.host.cancel_rebind(&token).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        step.run_jobs();
        let value = step.poll(&mut f.host, &token);
        if matches!(value, HostRebindPoll::Cancelled) {
            break;
        }
        assert!(!matches!(value, HostRebindPoll::Failed { .. }), "{value:?}");
        assert!(Instant::now() < deadline, "cancellation stalled: {value:?}");
    }
    let cancellation = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .original_commands
        .last()
        .unwrap();
    assert!(matches!(
        cancellation.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    assert_ne!(cancellation.id(), approval.id());
    assert_eq!(f.host.binding(), source);
    assert_eq!(trace.lock().unwrap().stops, 0);

    let fresh = controlled_approved(&mut f, &step, None);
    assert_ne!(fresh.sequence(), token.sequence());
    assert_eq!(f.host.binding(), source);
    assert_eq!(trace.lock().unwrap().starts, 1);
    assert!(matches!(
        approval.try_poll().unwrap(),
        RequestPoll::Ready(Err(error)) if error.code == octarium_api::ErrorCode::Busy
    ));
    f.host.cancel_rebind(&fresh).unwrap();
    loop {
        step.run_jobs();
        let value = step.poll(&mut f.host, &fresh);
        if matches!(value, HostRebindPoll::Cancelled) {
            break;
        }
        assert!(!matches!(value, HostRebindPoll::Failed { .. }), "{value:?}");
        assert!(
            Instant::now() < deadline,
            "fresh cancellation stalled: {value:?}"
        );
    }
    step.run_jobs();
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn controlled_real_poll_exposes_unsequenced_validation_assumption() {
    let (mut f, step, _runtime, trace, release) = controlled_host_fixture();
    controlled_attach(&mut f, &step, "held-real-poll-validate");
    let token = controlled_approved(&mut f, &step, None);
    let poll = controlled_held_poll(&step, &trace);
    f.host
        .commit_rebind(&token, Duration::from_secs(2))
        .unwrap();
    let value = step.poll(&mut f.host, &token);
    drop(release);
    poll.join().unwrap();
    assert!(
        matches!(&value, HostRebindPoll::Failed {
        phase: HostRebindPhase::Validating, detail, progress: None,
    } if detail.contains("Busy: runtime ownership is contended")),
        "{value:?}"
    );
    let failure = format!("{value:?}");
    let validation = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .original_queries
        .last()
        .unwrap()
        .clone();
    assert!(
        matches!(validation.try_poll().unwrap(), RequestPoll::Ready(Err(error))
        if error.code == octarium_api::ErrorCode::Busy)
    );
    assert_eq!(trace.lock().unwrap().stops, 0);
    assert!(!f.host.transition.as_ref().unwrap().committed);
    assert!(f.host.transition.as_ref().unwrap().validation.is_none());
    step.run_jobs();
    assert_eq!(
        format!("{:?}", f.host.poll_rebind(&token).unwrap()),
        failure
    );
    assert!(
        f.host
            .commit_rebind(&token, Duration::from_secs(2))
            .is_err()
    );
    assert!(
        f.host
            .recover_rebind(&token, None, Duration::from_secs(2))
            .is_err()
    );
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn controlled_real_poll_commit_refusal_keeps_original_failure_and_zero_effects() {
    let (mut f, step, _runtime, trace, release) = controlled_host_fixture();
    controlled_attach(&mut f, &step, "held-real-poll-commit");
    let source = f.host.binding();
    let token = controlled_approved(&mut f, &step, None);
    f.host
        .commit_rebind(&token, Duration::from_secs(2))
        .unwrap();
    assert!(matches!(
        step.poll(&mut f.host, &token),
        HostRebindPoll::Validating
    ));
    let deadline = Instant::now() + Duration::from_secs(2);
    while !f
        .host
        .transition
        .as_ref()
        .unwrap()
        .validation
        .as_ref()
        .unwrap()
        .worker
        .is_finished()
    {
        assert!(Instant::now() < deadline);
        thread::yield_now();
    }
    let poll = controlled_held_poll(&step, &trace);
    assert!(matches!(
        f.host.poll_rebind(&token).unwrap(),
        HostRebindPoll::Releasing { .. }
    ));
    let commit = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .command
        .as_ref()
        .unwrap()
        .clone();
    stepped_failed_commit(&mut f, &step, &token);
    assert!(
        matches!(commit.try_poll().unwrap(), RequestPoll::Ready(Err(error))
        if error.code == octarium_api::ErrorCode::Busy)
    );
    let failure = format!("{:?}", f.host.poll_rebind(&token).unwrap());
    let proof = match &f.host.transition.as_ref().unwrap().cancellation_proof {
        CancellationProof::Pending(request) => request.clone(),
        _ => panic!("actual failed Commit owns one proof request"),
    };
    // Run the retained proof under the same genuine poll mutex ownership.
    step.pump();
    f.host.poll_rebind(&token).unwrap();
    assert!(
        matches!(proof.try_poll().unwrap(), RequestPoll::Ready(Err(error))
        if error.code == octarium_api::ErrorCode::Busy)
    );
    drop(release);
    poll.join().unwrap();
    step.run_jobs();
    let queries = f.host.transition.as_ref().unwrap().original_queries.len();
    for _ in 0..3 {
        assert_eq!(
            format!("{:?}", f.host.poll_rebind(&token).unwrap()),
            failure
        );
        assert_eq!(f.host.binding(), source);
        assert_eq!(
            f.host.transition.as_ref().unwrap().original_queries.len(),
            queries
        );
        assert!(f.host.cancel_rebind(&token).is_err());
        assert!(
            f.host
                .commit_rebind(&token, Duration::from_secs(2))
                .is_err()
        );
        assert!(
            f.host
                .recover_rebind(&token, None, Duration::from_secs(2))
                .is_err()
        );
    }
    assert_eq!(trace.lock().unwrap().stops, 0);
    assert_eq!(trace.lock().unwrap().starts, 1);
    assert!(
        matches!(commit.try_poll().unwrap(), RequestPoll::Ready(Err(error))
        if error.code == octarium_api::ErrorCode::Busy)
    );
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn controlled_exact_stop_timed_out_once_and_queued_expiry_never_dispatches_or_revives() {
    for queued_expiry in [false, true] {
        let (mut f, step, _runtime, trace, release) = controlled_host_fixture();
        drop(release);
        trace.lock().unwrap().fail_stop = true;
        controlled_attach(&mut f, &step, "controlled-stop-deadline");
        let source = f.host.binding();
        let token = controlled_approved(&mut f, &step, None);
        let preparation = f
            .host
            .transition
            .as_ref()
            .unwrap()
            .preparation
            .clone()
            .unwrap();
        controlled_commit_admission(&mut f, &step, &token, Duration::from_secs(2));
        let commit = f
            .host
            .transition
            .as_ref()
            .unwrap()
            .command
            .as_ref()
            .unwrap()
            .clone();
        let value = if queued_expiry {
            // The real committed deadline began before its acknowledgement.
            // Keep its registered exact worker queued for the unchanged750ms.
            let elapsed_deadline = Instant::now() + crate::sessions::service::STOP_TIMEOUT;
            while Instant::now() < elapsed_deadline {
                thread::yield_now();
            }
            assert_eq!(trace.lock().unwrap().stops, 0);
            let observation_deadline = Instant::now() + Duration::from_secs(1);
            loop {
                let value = step.poll(&mut f.host, &token);
                if matches!(value, HostRebindPoll::Failed { .. }) {
                    break value;
                }
                assert!(
                    matches!(value, HostRebindPoll::Releasing { .. }),
                    "{value:?}"
                );
                assert!(Instant::now() < observation_deadline);
            }
        } else {
            controlled_release_result(&mut f, &step, &token)
        };
        let HostRebindPoll::Failed {
            phase,
            detail,
            progress: Some(progress),
        } = &value
        else {
            panic!("exact release must retain its real failure: {value:?}");
        };
        assert_eq!(*phase, HostRebindPhase::Releasing);
        assert!(detail.contains("PartialTeardown"));
        assert!(progress.pending.is_empty());
        assert!(progress.released.is_empty());
        assert_eq!(progress.failures.len(), 1);
        assert_eq!(
            progress.failures[0].code,
            octarium_api::ErrorCode::DeadlineExceeded
        );
        assert_eq!(
            progress.failures[0].resource.as_deref(),
            Some(&octarium_api::identity::ResourceKey::Session(
                preparation.leases[0].session.clone()
            ))
        );
        assert_eq!(trace.lock().unwrap().stops, usize::from(!queued_expiry));
        assert!(
            matches!(commit.try_poll().unwrap(), RequestPoll::Ready(Err(error))
            if error.code == octarium_api::ErrorCode::PartialTeardown)
        );
        eprintln!(
            "queued_expiry={queued_expiry}, original={:?}, progress={progress:?}",
            commit.id()
        );
        let failure = format!("{value:?}");
        // Execute the original registered job late; its actual deadline check
        // must prevent dispatch and cannot replace the retained failure.
        step.run_jobs();
        step.pump();
        step.run_jobs();
        for _ in 0..3 {
            assert_eq!(
                format!("{:?}", f.host.poll_rebind(&token).unwrap()),
                failure
            );
            assert_eq!(f.host.binding(), source);
            assert_eq!(trace.lock().unwrap().stops, usize::from(!queued_expiry));
            assert!(
                f.host
                    .commit_rebind(&token, Duration::from_secs(2))
                    .is_err()
            );
            assert!(f.host.cancel_rebind(&token).is_err());
            assert!(
                f.host
                    .recover_rebind(&token, None, Duration::from_secs(2))
                    .is_err()
            );
        }
        assert_eq!(
            f.host
                .transition
                .as_ref()
                .unwrap()
                .command
                .as_ref()
                .unwrap()
                .id(),
            commit.id()
        );
        f.host.shutdown(Duration::from_secs(2)).unwrap();
    }
}
