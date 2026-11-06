use super::*;

#[test]
fn actual_commit_busy_requires_one_matching_owner_proof_then_real_cancel_and_fresh_transaction() {
    let (mut f, step, runtime, trace, release) = stepped_fixture();
    drop(release);
    stepped_attach(&mut f, &step);
    let token = stepped_approved(&mut f, &step);
    step_to_commit_validation(&mut f, &step, &token);
    let lock = runtime.lock().unwrap();
    assert!(matches!(
        f.host.poll_rebind(&token).unwrap(),
        HostRebindPoll::Releasing { .. }
    ));
    let original = f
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
        matches!(original.try_poll().unwrap(), RequestPoll::Ready(Err(e)) if e.code == octarium_api::ErrorCode::Busy)
    );
    assert!(f.host.cancel_rebind(&token).is_err());
    let failed = format!("{:?}", f.host.poll_rebind(&token).unwrap());
    let proof = match &f.host.transition.as_ref().unwrap().cancellation_proof {
        CancellationProof::Pending(request) => request.clone(),
        _ => panic!("one owned pending proof required"),
    };
    let queries = f.host.transition.as_ref().unwrap().original_queries.len();
    for _ in 0..3 {
        assert_eq!(format!("{:?}", f.host.poll_rebind(&token).unwrap()), failed);
        assert!(matches!(proof.try_poll().unwrap(), RequestPoll::Pending));
        assert_eq!(
            f.host.transition.as_ref().unwrap().original_queries.len(),
            queries
        );
        assert!(f.host.cancel_rebind(&token).is_err());
    }
    drop(lock);
    step.run_jobs();
    step.poll(&mut f.host, &token);
    assert!(!f.host.transition.as_ref().unwrap().committed);
    assert!(matches!(
        proof.try_poll().unwrap(),
        RequestPoll::Ready(Ok(QueryResult::ReleaseValidated(_)))
    ));
    let actual = match proof.try_poll().unwrap() {
        RequestPoll::Ready(Ok(QueryResult::ReleaseValidated(value))) => value,
        _ => unreachable!(),
    };
    let state = f.host.transition.as_ref().unwrap();
    assert!(f.host.cancellation_proof_matches(state, &proof, &actual));
    let mut wrong_leases = actual.clone();
    wrong_leases.leases.clear();
    assert!(
        !f.host
            .cancellation_proof_matches(state, &proof, &wrong_leases)
    );
    let mut wrong_token = actual.clone();
    wrong_token.token.sequence += 1;
    assert!(
        !f.host
            .cancellation_proof_matches(state, &proof, &wrong_token)
    );
    let mut wrong_revision = actual.clone();
    wrong_revision.token.revision += 1;
    assert!(
        !f.host
            .cancellation_proof_matches(state, &proof, &wrong_revision)
    );
    let mut wrong_service = actual.clone();
    wrong_service.token.service.epoch += 1;
    assert!(
        !f.host
            .cancellation_proof_matches(state, &proof, &wrong_service)
    );
    f.host.cancel_rebind(&token).unwrap();
    f.host.poll_rebind(&token).unwrap();
    let cancellation = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .original_commands
        .last()
        .unwrap()
        .clone();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if matches!(step.poll(&mut f.host, &token), HostRebindPoll::Cancelled) {
            break;
        }
        assert!(Instant::now() < deadline);
    }
    assert!(matches!(
        cancellation.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    let fresh = stepped_approved(&mut f, &step);
    assert!(fresh.sequence() > token.sequence());
    assert!(f.host.poll_rebind(&token).is_err());
    assert!(
        matches!(original.try_poll().unwrap(), RequestPoll::Ready(Err(e)) if e.code == octarium_api::ErrorCode::Busy)
    );
    assert_eq!(trace.lock().unwrap().stops, 0);
    f.host
        .commit_rebind(&fresh, Duration::from_secs(2))
        .unwrap();
    loop {
        step.run_jobs();
        if !f.host.transition.as_ref().unwrap().released {
            step.pump();
        }
        let status = f.host.poll_rebind(&fresh).unwrap();
        if matches!(status, HostRebindPoll::Rebound(_)) {
            break;
        }
        assert!(
            !matches!(
                status,
                HostRebindPoll::Failed { .. } | HostRebindPoll::Cancelled
            ),
            "fresh transaction failed {status:?}"
        );
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(trace.lock().unwrap().stops, 1);
    assert!(matches!(
        f.host
            .transition
            .as_ref()
            .unwrap()
            .command
            .as_ref()
            .unwrap()
            .try_poll()
            .unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    eprintln!(
        "controlled refused {:?}, proof {:?}, cancellation {:?}, fresh transaction {}",
        original.id(),
        proof.id(),
        cancellation.id(),
        fresh.sequence()
    );
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn actual_committed_observer_capacity_busy_cannot_become_cancellable() {
    let (mut f, step, _runtime, trace, release) = stepped_fixture();
    stepped_attach(&mut f, &step);
    let token = stepped_approved(&mut f, &step);
    step_to_commit_validation(&mut f, &step, &token);
    let handle = f.host.handle().unwrap();
    let preparation = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .preparation
        .clone()
        .unwrap();
    let mut observers = Vec::new();
    for _ in 0..4 {
        for _ in 0..256 {
            observers.push(
                handle
                    .command(Command::CommitWorkspaceRelease {
                        token: preparation.token.clone(),
                    })
                    .unwrap(),
            );
        }
        step.pump();
    }
    assert!(
        observers
            .iter()
            .all(|request| matches!(request.try_poll().unwrap(), RequestPoll::Pending))
    );
    f.host.poll_rebind(&token).unwrap();
    let original = f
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
        matches!(original.try_poll().unwrap(), RequestPoll::Ready(Err(e)) if e.code == octarium_api::ErrorCode::Busy)
    );
    let failed = format!("{:?}", f.host.poll_rebind(&token).unwrap());
    let proof = match &f.host.transition.as_ref().unwrap().cancellation_proof {
        CancellationProof::Pending(request) => request.clone(),
        _ => panic!("owned proof must remain pending"),
    };
    step.pump();
    assert_eq!(format!("{:?}", f.host.poll_rebind(&token).unwrap()), failed);
    assert!(
        matches!(proof.try_poll().unwrap(), RequestPoll::Ready(Err(e)) if e.code == octarium_api::ErrorCode::Rejected)
    );
    let queries = f.host.transition.as_ref().unwrap().original_queries.len();
    for _ in 0..4 {
        assert_eq!(format!("{:?}", f.host.poll_rebind(&token).unwrap()), failed);
        assert!(f.host.transition.as_ref().unwrap().committed);
        assert!(f.host.cancel_rebind(&token).is_err());
        assert_eq!(
            f.host.transition.as_ref().unwrap().original_queries.len(),
            queries
        );
    }
    drop(release);
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        step.run_jobs();
        step.pump();
        if matches!(
            observers[0].try_poll().unwrap(),
            RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
        ) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "original committed work did not complete: {:?}",
            observers[0].try_poll().unwrap()
        );
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(trace.lock().unwrap().stops, 1);
    assert!(observers.iter().all(|request| matches!(
        request.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    )));
    assert!(
        matches!(original.try_poll().unwrap(), RequestPoll::Ready(Err(e)) if e.code == octarium_api::ErrorCode::Busy)
    );
    assert!(f.host.cancel_rebind(&token).is_err());
    eprintln!(
        "committed capacity refused {:?}, single rejected proof {:?}, successful original {:?}, 1024 observers, one actual stop",
        original.id(),
        proof.id(),
        observers[0].id()
    );
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn actual_failed_zero_effect_proof_is_cached_after_runtime_unlock() {
    let (mut f, step, runtime, trace, release) = stepped_fixture();
    drop(release);
    stepped_attach(&mut f, &step);
    let token = stepped_approved(&mut f, &step);
    step_to_commit_validation(&mut f, &step, &token);
    let lock = runtime.lock().unwrap();
    f.host.poll_rebind(&token).unwrap();
    stepped_failed_commit(&mut f, &step, &token);
    f.host.poll_rebind(&token).unwrap();
    let proof = match &f.host.transition.as_ref().unwrap().cancellation_proof {
        CancellationProof::Pending(request) => request.clone(),
        _ => panic!("owned proof required"),
    };
    step.pump();
    f.host.poll_rebind(&token).unwrap();
    assert!(
        matches!(proof.try_poll().unwrap(), RequestPoll::Ready(Err(e)) if e.code == octarium_api::ErrorCode::Busy)
    );
    let queries = f.host.transition.as_ref().unwrap().original_queries.len();
    drop(lock);
    step.run_jobs();
    for _ in 0..4 {
        f.host.poll_rebind(&token).unwrap();
        assert!(f.host.transition.as_ref().unwrap().committed);
        assert_eq!(
            f.host.transition.as_ref().unwrap().original_queries.len(),
            queries
        );
        assert!(f.host.cancel_rebind(&token).is_err());
    }
    assert_eq!(trace.lock().unwrap().stops, 0);
    // The real source can still cancel its uncommitted preparation. The host
    // retains uncertainty because its one validation did not prove that fact.
    let cancel = f
        .host
        .handle()
        .unwrap()
        .command(Command::CancelWorkspaceRelease {
            token: f
                .host
                .transition
                .as_ref()
                .unwrap()
                .preparation
                .as_ref()
                .unwrap()
                .token
                .clone(),
        })
        .unwrap();
    step.pump();
    assert!(matches!(
        cancel.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    step.run_jobs();
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn actual_full_proof_admission_is_not_retried_after_capacity_recovers() {
    let (mut f, step, runtime, trace, release) = stepped_fixture();
    drop(release);
    stepped_attach(&mut f, &step);
    let token = stepped_approved(&mut f, &step);
    step_to_commit_validation(&mut f, &step, &token);
    let lock = runtime.lock().unwrap();
    f.host.poll_rebind(&token).unwrap();
    stepped_failed_commit(&mut f, &step, &token);
    let handle = f.host.handle().unwrap();
    let queries = f.host.transition.as_ref().unwrap().original_queries.len();
    let blockers: Vec<_> = (0..256)
        .map(|_| handle.query(Query::Registry).unwrap())
        .collect();
    f.host.poll_rebind(&token).unwrap();
    assert!(
        matches!(&f.host.transition.as_ref().unwrap().cancellation_proof, CancellationProof::Finished(Err(detail)) if detail.contains("QueueFull"))
    );
    drop(lock);
    step.run_jobs();
    step.pump();
    assert!(blockers.iter().all(|request| matches!(
        request.try_poll().unwrap(),
        RequestPoll::Ready(Ok(QueryResult::Registry(_)))
    )));
    for _ in 0..4 {
        f.host.poll_rebind(&token).unwrap();
        assert_eq!(
            f.host.transition.as_ref().unwrap().original_queries.len(),
            queries
        );
        assert!(f.host.cancel_rebind(&token).is_err());
    }
    assert_eq!(trace.lock().unwrap().stops, 0);
    let cancellation = handle
        .command(Command::CancelWorkspaceRelease {
            token: f
                .host
                .transition
                .as_ref()
                .unwrap()
                .preparation
                .as_ref()
                .unwrap()
                .token
                .clone(),
        })
        .unwrap();
    step.pump();
    assert!(matches!(
        cancellation.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    step.run_jobs();
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn actual_competing_commit_after_positive_proof_refuses_cancellation_without_rollback() {
    let (mut f, step, runtime, trace, release) = stepped_fixture();
    drop(release);
    stepped_attach(&mut f, &step);
    let token = stepped_approved(&mut f, &step);
    step_to_commit_validation(&mut f, &step, &token);
    let lock = runtime.lock().unwrap();
    f.host.poll_rebind(&token).unwrap();
    stepped_failed_commit(&mut f, &step, &token);
    f.host.poll_rebind(&token).unwrap();
    drop(lock);
    step.run_jobs();
    step.poll(&mut f.host, &token);
    assert!(!f.host.transition.as_ref().unwrap().committed);
    let handle = f.host.handle().unwrap();
    let competing = handle
        .command(Command::CommitWorkspaceRelease {
            token: f
                .host
                .transition
                .as_ref()
                .unwrap()
                .preparation
                .as_ref()
                .unwrap()
                .token
                .clone(),
        })
        .unwrap();
    step.pump();
    assert!(matches!(
        competing.try_poll().unwrap(),
        RequestPoll::Pending
    ));
    f.host.cancel_rebind(&token).unwrap();
    f.host.poll_rebind(&token).unwrap();
    let cancellation = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .original_commands
        .last()
        .unwrap()
        .clone();
    let status = step.poll(&mut f.host, &token);
    assert!(matches!(
        status,
        HostRebindPoll::Failed {
            phase: HostRebindPhase::Cancelling,
            ..
        }
    ));
    assert!(
        matches!(cancellation.try_poll().unwrap(), RequestPoll::Ready(Err(e)) if e.code == octarium_api::ErrorCode::Rejected)
    );
    step.run_jobs();
    step.pump();
    assert!(matches!(
        competing.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    assert_eq!(trace.lock().unwrap().stops, 1);
    assert_eq!(f.host.binding(), *token.source());
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}
