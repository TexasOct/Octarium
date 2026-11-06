use super::*;

#[test]
fn actual_host_commit_waits_for_original_exact_stop_and_retains_lease_progress_without_replay() {
    let (mut f, step, _runtime, trace, release) = controlled_host_fixture();
    controlled_attach(&mut f, &step, "held-stop");
    let key = octarium_api::SessionKey {
        workspace: f.a.clone(),
        session: crate::domain::SessionId::new("held-stop"),
    };
    let source = f.host.binding();
    let outgoing = f.host.handle().unwrap();
    let target = f.b.clone();
    let token = controlled_approved(&mut f, &step, Some(target));
    let p = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .preparation
        .as_ref()
        .unwrap()
        .clone();
    assert_eq!(p.leases.len(), 1);
    assert_eq!(p.leases[0].session, key);
    controlled_commit_admission(&mut f, &step, &token, Duration::from_secs(2));
    observe(&mut f.host, &token, |p| {
        matches!(p, HostRebindPoll::Releasing { .. })
    });
    let commit = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .command
        .as_ref()
        .unwrap()
        .clone();
    let jobs = std::mem::take(&mut *step.jobs.lock().unwrap());
    assert!(!jobs.is_empty(), "registered exact-stop work required");
    let stop = thread::spawn(move || {
        for job in jobs {
            job();
        }
    });
    let held = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let deadline = Instant::now() + Duration::from_secs(2);
        while trace.lock().unwrap().stops == 0 {
            assert!(Instant::now() < deadline, "actual exact stop did not enter");
            thread::yield_now();
        }
        assert_eq!(trace.lock().unwrap().stops, 1);
        assert!(matches!(commit.try_poll().unwrap(), RequestPoll::Pending));
        for _ in 0..5 {
            let result = f.host.poll_rebind(&token).unwrap();
            assert!(matches!(result, HostRebindPoll::Releasing { .. }));
        }
        assert_eq!(f.host.binding(), source);
        assert!(f.host.cancel_rebind(&token).is_err());
    }));
    drop(release);
    stop.join().expect("registered exact-stop worker panicked");
    if let Err(panic) = held {
        std::panic::resume_unwind(panic);
    }
    assert!(matches!(
        controlled_release_result(&mut f, &step, &token),
        HostRebindPoll::Retiring
    ));
    observe(&mut f.host, &token, |p| {
        matches!(p, HostRebindPoll::Rebound(_))
    });
    assert!(matches!(
        commit.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    let progress = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .progress
        .as_ref()
        .unwrap();
    assert_eq!(progress.released, p.leases);
    assert!(progress.pending.is_empty());
    assert!(progress.failures.is_empty());
    assert_eq!(trace.lock().unwrap().stops, 1);
    assert_eq!(trace.lock().unwrap().starts, 1);
    for _ in 0..3 {
        let query = outgoing
            .query(Query::RequestOutcome {
                request: commit.id().clone(),
            })
            .unwrap();
        assert!(matches!(
            query.try_poll().unwrap(),
            RequestPoll::Ready(Ok(QueryResult::RequestOutcome(
                octarium_api::requests::RetainedOutcome::Command(Ok(_))
            )))
        ));
        assert!(matches!(
            f.host.poll_rebind(&token).unwrap(),
            HostRebindPoll::Rebound(_)
        ));
    }
    assert_eq!(trace.lock().unwrap().stops, 1);
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn actual_host_partial_release_failure_keeps_outgoing_owner_and_original_progress() {
    let (mut f, step, _runtime, trace, release) = controlled_host_fixture();
    trace.lock().unwrap().fail_stop = true;
    drop(release);
    controlled_attach(&mut f, &step, "failed-stop");
    let source = f.host.binding();
    let token = controlled_approved(&mut f, &step, None);
    controlled_commit_admission(&mut f, &step, &token, Duration::from_secs(2));
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let HostRebindPoll::Failed {
            phase,
            detail,
            progress,
        } = controlled_release_result(&mut f, &step, &token)
        {
            assert_eq!(phase, HostRebindPhase::Releasing);
            assert!(detail.contains("PartialTeardown"));
            eprintln!(
                "actual exact-stop failure: {:?}",
                progress.as_ref().unwrap().failures
            );
            assert_eq!(
                progress.as_ref().unwrap().failures[0].code,
                octarium_api::ErrorCode::DeadlineExceeded
            );
            assert_eq!(progress.unwrap().failures.len(), 1);
            break;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(f.host.binding(), source);
    assert_eq!(trace.lock().unwrap().stops, 1);
    assert!(
        f.host
            .commit_rebind(&token, Duration::from_secs(2))
            .is_err()
    );
    assert!(f.host.cancel_rebind(&token).is_err());
    assert!(matches!(
        f.host.poll_rebind(&token).unwrap(),
        HostRebindPoll::Failed { .. }
    ));
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn actual_release_publication_failure_recovers_with_original_proof_and_cached_predecessor() {
    let mut f = fixture(true);
    let (trace, release) = inject(&mut f);
    drop(release);
    let key = attach(&mut f.host, &f.a, "recover-stop");
    let source = f.host.binding();
    let drafts = f.host.session_drafts();
    let text = crate::domain::ConversationDrafts {
        prompt: "recover this unsubmitted 🦀".into(),
        ..Default::default()
    };
    drafts.store_session(&key, text.clone()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let failed = commit_until_retiring(&mut f.host, Some(f.b.clone()), deadline);
    let candidate_drafts = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .candidate
        .as_ref()
        .unwrap()
        .session_drafts();
    assert!(Arc::ptr_eq(&drafts, &candidate_drafts));
    assert_eq!(
        candidate_drafts.load_session(&key).unwrap(),
        Some(text.clone())
    );
    let root = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .facts
        .root
        .clone()
        .unwrap();
    let original = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .command
        .as_ref()
        .unwrap()
        .clone();
    let original_id = original.id().clone();
    assert!(matches!(
        original.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    std::fs::remove_dir_all(&root).unwrap();
    loop {
        let status = f.host.poll_rebind(&failed).unwrap();
        if matches!(
            status,
            HostRebindPoll::Failed {
                phase: HostRebindPhase::Publishing,
                ..
            }
        ) {
            break;
        }
        assert!(
            !matches!(
                status,
                HostRebindPoll::Failed { .. } | HostRebindPoll::Cancelled
            ),
            "unexpected publication outcome {status:?}"
        );
        assert!(
            Instant::now() < deadline,
            "publication did not settle {status:?}"
        );
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(f.host.binding(), source);
    assert_eq!(trace.lock().unwrap().stops, 1);
    std::fs::create_dir(&root).unwrap();
    let successor = loop {
        f.host.poll_rebind(&failed).unwrap();
        match f
            .host
            .recover_rebind(&failed, Some(f.b.clone()), Duration::from_secs(2))
        {
            Ok(token) => break token,
            Err(error) => {
                let state = f.host.transition.as_ref().unwrap();
                assert!(f.host.retirement_error.is_none());
                assert!(state.validation_retirement_error.is_none());
                assert!(
                    state
                        .candidate
                        .as_ref()
                        .is_none_or(|candidate| candidate.retirement_error.is_none())
                );
                assert!(
                    f.host.worker.is_some()
                        || state.validation.is_some()
                        || state
                            .candidate
                            .as_ref()
                            .is_some_and(|candidate| candidate.worker.is_some()),
                    "recovery refusal has no pending owned cleanup: {error}"
                );
                assert!(Instant::now() < deadline, "cleanup did not settle: {error}");
                thread::sleep(Duration::from_millis(2));
            }
        }
    };
    assert!(successor.sequence() > failed.sequence());
    let candidate_drafts = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .candidate
        .as_ref()
        .unwrap()
        .session_drafts();
    assert!(Arc::ptr_eq(&drafts, &candidate_drafts));
    assert_eq!(
        candidate_drafts.load_session(&key).unwrap(),
        Some(text.clone())
    );
    assert!(f.host.approve_rebind(&failed).is_err());
    assert!(
        f.host
            .recover_rebind(&failed, None, Duration::from_secs(2))
            .is_err()
    );
    assert!(matches!(
        f.host.poll_rebind(&failed).unwrap(),
        HostRebindPoll::Failed {
            phase: HostRebindPhase::Publishing,
            ..
        }
    ));
    observe_until(&mut f.host, &successor, deadline, |p| {
        matches!(p, HostRebindPoll::Rebound(_))
    });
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
    assert_eq!(trace.lock().unwrap().stops, 1);
    assert_eq!(trace.lock().unwrap().starts, 1);
    assert!(Arc::ptr_eq(&drafts, &f.host.session_drafts()));
    assert_eq!(
        f.host.session_drafts().load_session(&key).unwrap(),
        Some(text)
    );
    assert!(matches!(
        f.host.poll_rebind(&failed).unwrap(),
        HostRebindPoll::Failed {
            phase: HostRebindPhase::Publishing,
            ..
        }
    ));
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn actual_outgoing_registry_mutation_cannot_publish_a_stale_candidate_registry() {
    let mut f = fixture(true);
    let source = f.host.binding();
    let token = f.host.prepare_rebind(&source, Some(f.b)).unwrap();
    observe(&mut f.host, &token, |p| {
        matches!(p, HostRebindPoll::Prepared(_))
    });
    f.host.approve_rebind(&token).unwrap();
    observe(&mut f.host, &token, |p| {
        matches!(p, HostRebindPoll::Approved(_))
    });
    let adopted = read_pair(&f.host.paths, &f.host.generation, &f.host.backend_id).unwrap();
    let mut project = adopted
        .published
        .backend_state
        .projects
        .values()
        .next()
        .unwrap()
        .clone();
    project.display_name = "Accepted outgoing change".into();
    let command = f
        .host
        .handle()
        .unwrap()
        .command(Command::UpdateProject {
            project: project.clone(),
        })
        .unwrap();
    assert!(matches!(
        command.wait_timeout(Duration::from_secs(2)).unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    f.host
        .commit_rebind(&token, Duration::from_secs(2))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if matches!(
            f.host.poll_rebind(&token).unwrap(),
            HostRebindPoll::Failed {
                phase: HostRebindPhase::Validating,
                ..
            }
        ) {
            break;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(f.host.binding(), source);
    assert!(!f.host.transition.as_ref().unwrap().committed);
    f.host.cancel_rebind(&token).unwrap();
    observe(&mut f.host, &token, |p| {
        matches!(p, HostRebindPoll::Cancelled)
    });
    let current = read_pair(&f.host.paths, &f.host.generation, &f.host.backend_id).unwrap();
    assert_eq!(
        current.published.backend_state.projects.get(&project.id),
        Some(&project)
    );
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn actual_host_rejects_foreign_none_bindings_and_exhausted_transition_issuance() {
    let mut f = fixture(false);
    let mut other = fixture(false);
    let source = f.host.binding();
    let foreign = other
        .host
        .prepare_rebind(&other.host.binding(), Some(other.a))
        .unwrap();
    assert!(f.host.poll_rebind(&foreign).is_err());
    assert!(f.host.approve_rebind(&foreign).is_err());
    assert!(
        f.host
            .prepare_rebind(&other.host.binding(), Some(f.a.clone()))
            .is_err()
    );
    assert_eq!(f.host.binding(), source);
    f.host.next_transition = u64::MAX;
    assert!(f.host.prepare_rebind(&source, Some(f.a.clone())).is_err());
    assert_eq!(f.host.next_transition, u64::MAX);
    assert!(f.host.transition.is_none());
    assert_eq!(f.host.binding(), source);
    other.host.cancel_rebind(&foreign).unwrap();
    observe(&mut other.host, &foreign, |p| {
        matches!(p, HostRebindPoll::Cancelled)
    });
    f.host.shutdown(Duration::from_secs(2)).unwrap();
    other.host.shutdown(Duration::from_secs(2)).unwrap();
    assert!(f.host.prepare_rebind(&source, Some(f.a)).is_err());
}

#[test]
fn actual_runtime_replacement_invalidates_approval_and_preserves_cancellable_source() {
    let mut f = fixture(true);
    let (trace, release) = inject(&mut f);
    drop(release);
    let key = attach(&mut f.host, &f.a, "replace-before-approval");
    let source = f.host.binding();
    let token = f.host.prepare_rebind(&source, Some(f.b)).unwrap();
    observe(&mut f.host, &token, |p| {
        matches!(p, HostRebindPoll::Prepared(_))
    });
    trace.lock().unwrap().generations.insert(key.session, 99);
    f.host.approve_rebind(&token).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let HostRebindPoll::Failed { phase, detail, .. } = f.host.poll_rebind(&token).unwrap() {
            assert_eq!(phase, HostRebindPhase::Approving);
            assert!(detail.contains("StaleGeneration"));
            break;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(f.host.binding(), source);
    assert_eq!(trace.lock().unwrap().stops, 0);
    f.host.cancel_rebind(&token).unwrap();
    observe(&mut f.host, &token, |p| {
        matches!(p, HostRebindPoll::Cancelled)
    });
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn actual_backend_retirement_error_and_panicked_runtime_poll_cannot_be_join_success() {
    let mut f = fixture(true);
    let (trace, release) = inject(&mut f);
    drop(release);
    trace.lock().unwrap().panic_poll = true;
    let deadline = Instant::now() + Duration::from_secs(2);
    while !trace.lock().unwrap().panicked_poll {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(2));
    }
    assert!(
        f.host
            .shutdown(Duration::from_secs(2))
            .unwrap_err()
            .to_string()
            .contains("panicked")
    );
    assert!(
        f.host
            .shutdown(Duration::from_secs(2))
            .unwrap_err()
            .to_string()
            .contains("panicked")
    );
    assert!(f.host.retirement_error.is_some());
}

#[test]
fn actual_host_revision_exhaustion_refuses_before_backend_request_or_candidate_mutation() {
    let mut f = fixture(true);
    f.host.revision = u64::MAX;
    let source = f.host.binding();
    let handle = f.host.handle().unwrap();
    let before = handle.query(Query::Registry).unwrap();
    assert!(f.host.prepare_rebind(&source, Some(f.b)).is_err());
    let after = handle.query(Query::Registry).unwrap();
    assert_eq!(after.id().sequence, before.id().sequence + 1);
    assert_eq!(f.host.binding(), source);
    assert!(f.host.transition.is_none());
    assert_eq!(f.host.next_transition, 0);
    assert!(matches!(
        after.wait_timeout(Duration::from_secs(2)).unwrap(),
        RequestPoll::Ready(Ok(QueryResult::Registry(_)))
    ));
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}
