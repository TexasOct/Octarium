use super::*;

#[test]
fn rework_recovery_helper_rejects_ineligible_target_without_repeated_successor_issuance() {
    let mut f = fixture(true);
    // Establish the publication failure before testing recovery eligibility.
    // Held-poll Busy behavior has its own explicitly controlled tests.
    let (trace, release) = inject_with_executor(
        &mut f,
        crate::sessions::service::WorkerSpawner::new(|job| job()),
    );
    drop(release);
    attach(&mut f.host, &f.a, "ineligible-helper-recovery");
    let (failed, root) = actual_publication_failure(&mut f);
    std::fs::create_dir(&root).unwrap();
    let source = f.host.binding();
    let state = f.host.transition.as_ref().unwrap();
    let sequence = f.host.next_transition;
    let commands: Vec<_> = state
        .original_commands
        .iter()
        .map(|r| r.id().clone())
        .collect();
    let queries: Vec<_> = state
        .original_queries
        .iter()
        .map(|r| r.id().clone())
        .collect();
    let target = WorkspaceKey {
        backend: BackendId::parse("foreign-recovery-helper").unwrap(),
        workspace: f.b.workspace.clone(),
    };
    let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        actual_recovery(&mut f, &failed, Some(target))
    }));
    assert!(refused.is_err());
    assert_eq!(
        f.host.next_transition, sequence,
        "the fixture retried a real ineligible recovery error"
    );
    assert_eq!(f.host.binding(), source);
    let state = f.host.transition.as_ref().unwrap();
    assert_eq!(state.token, failed);
    assert_eq!(
        state
            .original_commands
            .iter()
            .map(|r| r.id().clone())
            .collect::<Vec<_>>(),
        commands
    );
    assert_eq!(
        state
            .original_queries
            .iter()
            .map(|r| r.id().clone())
            .collect::<Vec<_>>(),
        queries
    );
    assert_eq!(trace.lock().unwrap().stops, 1);
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn actual_recovery_to_former_source_uses_a_fresh_service_without_reviving_lease_or_replaying_release()
 {
    let mut f = fixture(true);
    // This control targets publication failure and service/lease replacement,
    // not adversarial producer contention. Execute its fake adapter jobs in
    // order; the actual host Backend worker and its retirement still run.
    let (trace, release) = inject_with_executor(
        &mut f,
        crate::sessions::service::WorkerSpawner::new(|job| job()),
    );
    drop(release);
    attach(&mut f.host, &f.a, "recover-former-source");
    let source = f.host.binding();
    let handle = f.host.handle().unwrap();
    assert!(f.host.prepare_rebind(&source, Some(f.a.clone())).is_err());
    let (failed, root) = actual_publication_failure(&mut f);
    let original = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .command
        .as_ref()
        .unwrap()
        .clone();
    let lease = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .preparation
        .as_ref()
        .unwrap()
        .leases[0]
        .clone();
    let predecessor = f.host.poll_rebind(&failed).unwrap();
    std::fs::create_dir(&root).unwrap();
    let target = Some(f.a.clone());
    let successor = actual_recovery(&mut f, &failed, target);
    observe(&mut f.host, &successor, |p| {
        matches!(p, HostRebindPoll::Rebound(_))
    });
    assert_ne!(f.host.service_id().as_ref(), source.service());
    assert!(f.host.binding().revision() > source.revision());
    assert_eq!(f.host.workspace(), Some(&f.a));
    assert_eq!(
        f.host
            .transition
            .as_ref()
            .unwrap()
            .command
            .as_ref()
            .unwrap()
            .id(),
        original.id()
    );
    assert!(matches!(
        original.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    assert_eq!(
        format!("{:?}", f.host.poll_rebind(&failed).unwrap()),
        format!("{predecessor:?}")
    );
    assert!(f.host.approve_rebind(&failed).is_err());
    assert!(
        handle
            .command(Command::PrepareWorkspaceRelease {
                workspace: f.a.clone()
            })
            .is_err()
    );
    assert!(handle.snapshot_subscribe(vec![], None).is_err());
    let outcome = handle
        .query(Query::RequestOutcome {
            request: original.id().clone(),
        })
        .unwrap();
    assert!(matches!(
        outcome.try_poll().unwrap(),
        RequestPoll::Ready(Ok(QueryResult::RequestOutcome(
            octarium_api::requests::RetainedOutcome::Command(Ok(_))
        )))
    ));
    let stale = f
        .host
        .handle()
        .unwrap()
        .command(Command::ReleaseSession { lease })
        .unwrap();
    assert!(
        matches!(stale.wait_timeout(Duration::from_secs(2)).unwrap(), RequestPoll::Ready(Err(error)) if error.code == octarium_api::ErrorCode::StaleService)
    );
    assert_eq!(trace.lock().unwrap().starts, 1);
    assert_eq!(trace.lock().unwrap().stops, 1);
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn actual_none_source_recovers_to_none_without_service_worker_runtime_or_invented_release_proof() {
    let mut f = fixture(false);
    let source = f.host.binding();
    let drafts = f.host.session_drafts();
    assert!(f.host.prepare_rebind(&source, None).is_err());
    let constructions = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = Arc::clone(&constructions);
    let trace = Arc::new(std::sync::Mutex::new(RuntimeTrace::default()));
    let factory_trace = Arc::clone(&trace);
    f.host.factory = Some(Arc::new(move |paths, adopted, target| {
        let trace = Arc::clone(&factory_trace);
        let constructions = Arc::clone(&observed);
        LocalBackendHost::compose_with(
            paths,
            adopted,
            target,
            move |service, root| {
                constructions.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                RuntimeService::with_runtime(
                    service,
                    ControlledRuntime {
                        trace,
                        stop_gate: Arc::new(std::sync::Mutex::new(None)),
                    },
                    crate::sessions::service::WorkerSpawner::threaded(),
                    root.join("isolated-sessions"),
                )
            },
            Arc::new(|_| {
                Ok(octarium_agent_protocol::ModelCatalog {
                    models: vec![],
                    capabilities: vec![],
                    default: octarium_agent_protocol::ModelDefaults {
                        model: None,
                        thinking: None,
                    },
                })
            }),
        )
    }));
    let (failed, _root) = actual_publication_failure(&mut f);
    let state = f.host.transition.as_ref().unwrap();
    assert!(state.command.is_none() && state.preparation.is_none() && state.progress.is_none());
    assert!(state.original_commands.is_empty() && state.original_queries.is_empty());
    assert!(failed.source.service.is_none());
    assert!(f.host.worker.is_none());
    let before = constructions.load(std::sync::atomic::Ordering::SeqCst);
    let predecessor = f.host.poll_rebind(&failed).unwrap();
    let successor = actual_recovery(&mut f, &failed, None);
    assert!(successor.sequence() > failed.sequence());
    observe(&mut f.host, &successor, |p| {
        matches!(p, HostRebindPoll::Rebound(_))
    });
    assert!(f.host.handle().is_none() && f.host.worker.is_none() && f.host.workspace().is_none());
    assert!(f.host.binding().revision() > source.revision());
    assert!(f.host.file_drafts().is_none());
    assert_eq!(
        constructions.load(std::sync::atomic::Ordering::SeqCst),
        before
    );
    assert_eq!(trace.lock().unwrap().starts, 0);
    assert_eq!(trace.lock().unwrap().stops, 0);
    assert!(Arc::ptr_eq(&drafts, &f.host.session_drafts()));
    assert_eq!(
        format!("{:?}", f.host.poll_rebind(&failed).unwrap()),
        format!("{predecessor:?}")
    );
    assert!(
        f.host
            .recover_rebind(&failed, None, Duration::from_secs(2))
            .is_err()
    );
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn actual_host_retirement_timeout_with_a_real_owned_poll_stays_failed_after_physical_completion() {
    let mut f = fixture(true);
    let (trace, release) = inject(&mut f);
    trace.lock().unwrap().hold_poll = true;
    let deadline = Instant::now() + Duration::from_secs(2);
    while !trace.lock().unwrap().poll_started {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(2));
    }
    assert!(f.host.shutdown(Duration::from_millis(10)).is_err());
    assert!(f.host.worker.is_some());
    assert!(f.host.retirement_error.is_some());
    release.send(()).unwrap();
    while !f.host.worker.as_ref().unwrap().is_finished() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(2));
    }
    assert!(f.host.shutdown(Duration::from_secs(2)).is_err());
    assert!(f.host.worker.is_none());
    assert!(f.host.retirement_error.is_some());
    assert_eq!(trace.lock().unwrap().starts, 0);
    assert_eq!(trace.lock().unwrap().stops, 0);
}

#[test]
fn actual_host_missing_catalog_submission_fails_real_join_and_refuses_recovery_without_release_replay()
 {
    let mut f = fixture(true);
    let (trace, release) = inject(&mut f);
    drop(release);
    trace.lock().unwrap().panic_catalog = true;
    let key = octarium_api::SessionKey {
        workspace: f.a.clone(),
        session: crate::domain::SessionId::new("actual-catalog-fault"),
    };
    let opened = f
        .host
        .handle()
        .unwrap()
        .command(Command::OpenSession { session: key })
        .unwrap();
    assert!(matches!(
        opened.wait_timeout(Duration::from_secs(2)).unwrap(),
        RequestPoll::Ready(Ok(CommandResult::SessionOpened(_)))
    ));
    let deadline = Instant::now() + Duration::from_secs(3);
    while !trace.lock().unwrap().panicked_catalog {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(2));
    }
    let source = f.host.binding();
    let token = f.host.prepare_rebind(&source, Some(f.b)).unwrap();
    observe(&mut f.host, &token, |p| {
        matches!(p, HostRebindPoll::Prepared(_))
    });
    f.host.approve_rebind(&token).unwrap();
    observe(&mut f.host, &token, |p| {
        matches!(p, HostRebindPoll::Approved(_))
    });
    f.host
        .commit_rebind(&token, Duration::from_secs(2))
        .unwrap();
    loop {
        if let HostRebindPoll::Failed { phase, detail, .. } = f.host.poll_rebind(&token).unwrap() {
            assert_eq!(phase, HostRebindPhase::Retiring);
            assert!(detail.contains("panicked"));
            break;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(2));
    }
    assert!(f.host.worker.is_none());
    assert!(f.host.retirement_error.is_some());
    assert_eq!(f.host.binding(), source);
    let state = f.host.transition.as_ref().unwrap();
    let original = state.command.as_ref().unwrap().clone();
    let original_id = original.id().clone();
    assert!(matches!(
        original.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    assert!(state.progress.as_ref().unwrap().pending.is_empty());
    assert!(
        f.host
            .recover_rebind(&token, None, Duration::from_secs(2))
            .is_err()
    );
    assert!(
        f.host
            .commit_rebind(&token, Duration::from_secs(2))
            .is_err()
    );
    assert!(matches!(
        f.host.poll_rebind(&token).unwrap(),
        HostRebindPoll::Failed { .. }
    ));
    assert_eq!(
        f.host
            .transition
            .as_ref()
            .unwrap()
            .command
            .as_ref()
            .unwrap()
            .id(),
        &original_id
    );
    assert_eq!(trace.lock().unwrap().starts, 0);
    assert_eq!(trace.lock().unwrap().stops, 0);
    assert!(f.host.shutdown(Duration::from_secs(2)).is_err());
}
