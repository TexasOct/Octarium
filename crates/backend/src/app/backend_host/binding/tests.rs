use tempfile::TempDir;

use super::*;
use crate::{
    domain::workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId},
    persistence::{DraftStore, UiMetadataStore, UiStateV3},
};

mod runtime_dependencies;

#[test]
fn controlled_attachment_settings_initialization_requires_runtime_availability() {
    for hold_runtime in [true, false] {
        let (mut f, step, runtime, trace, release) = stepped_fixture();
        drop(release);
        let key = minipi_api::SessionKey {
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
        let rename = handle
            .command(Command::RenameSession {
                session: key.clone(),
                name: "controlled".into(),
            })
            .unwrap();
        step.pump();
        assert!(
            matches!(rename.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::Starting)
        );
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
        drop(guard);
        let settled = if hold_runtime {
            first.clone()
        } else {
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
            assert!(!first.settings.pending);
            assert!(
                matches!(&first.settings.failure, Some(error) if error.code == minipi_api::ErrorCode::Busy && error.detail == "Could not read agent settings: Busy")
            );
            assert!(first.settings.confirmed.is_none());
            assert!(first.settings.confirmed_lease.is_none());
            assert!(commands.is_empty());
        } else {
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

fn actual_busy_candidate_refusal(f: &mut Fixture) -> HostError {
    let source = f.host.binding();
    let backend = f.host.backend.take().unwrap();
    let mut refusal = None;
    let admission = backend.test_with_admission_held(|same_owner| {
        f.host.backend = Some(same_owner);
        assert_eq!(f.host.binding(), source);
        refusal = Some(
            f.host
                .prepare_rebind(&source, Some(f.b.clone()))
                .unwrap_err(),
        );
    });
    if admission.is_err() {
        f.host.backend = Some(backend);
    }
    admission.unwrap();
    let refusal = refusal.unwrap();
    assert!(refusal.to_string().contains("Busy"), "{refusal}");
    refusal
}
fn join_owned_candidate_cleanup(host: &mut LocalBackendHost) -> Result<(), HostError> {
    let observation_deadline = Instant::now() + Duration::from_secs(1);
    loop {
        let result = host.poll_candidate_cleanup();
        if host
            .candidate_cleanup
            .as_ref()
            .is_none_or(|candidate| candidate.worker.is_none())
        {
            return result.map(|_| ());
        }
        assert!(
            Instant::now() < observation_deadline,
            "owned candidate did not physically finish: {result:?}"
        );
        thread::sleep(Duration::from_millis(2));
    }
}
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
                    session: minipi_api::SessionKey {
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

fn actual_retirement_phase(f: &mut Fixture, timeout: Duration) -> HostTransition {
    let token = prepare_approved(&mut f.host, None);
    retry_host_busy(|| f.host.commit_rebind(&token, timeout));
    observe(&mut f.host, &token, |value| {
        matches!(value, HostRebindPoll::Retiring)
    });
    assert_eq!(
        f.host.transition.as_ref().unwrap().phase,
        HostRebindPhase::Retiring
    );
    assert!(f.host.transition.as_ref().unwrap().released);
    token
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
struct HeldValidation {
    release: Option<mpsc::Sender<()>>,
    entered: mpsc::Receiver<()>,
}
fn hold_actual_validation(f: &mut Fixture) -> HeldValidation {
    let (release, receive) = mpsc::channel::<()>();
    let receive = std::sync::Mutex::new(Some(receive));
    let (entered, observed) = mpsc::channel();
    f.host.validation_hook = Some(Arc::new(move || {
        entered.send(()).unwrap();
        let _ = receive.lock().unwrap().take().unwrap().recv();
    }));
    HeldValidation {
        release: Some(release),
        entered: observed,
    }
}
fn enter_actual_validation(f: &mut Fixture, token: &HostTransition, entered: &mpsc::Receiver<()>) {
    let deadline = Instant::now() + Duration::from_secs(1);
    while entered.try_recv().is_err() {
        let value = f.host.poll_rebind(token).unwrap();
        assert!(
            matches!(value, HostRebindPoll::Retiring),
            "unexpected publication observation {value:?}"
        );
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(2));
    }
    assert!(f.host.worker.is_none());
    assert_eq!(
        f.host.transition.as_ref().unwrap().phase,
        HostRebindPhase::Publishing
    );
}
fn verify_sticky_validation_and_late_join(
    f: &mut Fixture,
    token: &HostTransition,
    unblock: impl FnOnce(),
) {
    let source = f.host.binding();
    let state = f.host.transition.as_ref().unwrap();
    let deadline = state.deadline.unwrap();
    let commit = state.command.as_ref().unwrap().clone();
    let progress = format!("{:?}", state.progress);
    let queries: Vec<_> = state
        .original_queries
        .iter()
        .map(|request| request.id().clone())
        .collect();
    assert!(matches!(
        commit.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    while Instant::now() < deadline {
        thread::sleep(Duration::from_millis(2));
    }
    let first = f.host.poll_rebind(token).unwrap();
    assert!(
        matches!(
            first,
            HostRebindPoll::Failed {
                phase: HostRebindPhase::Publishing,
                ..
            }
        ),
        "{first:?}"
    );
    let failure = format!("{first:?}");
    let sequence = f.host.next_transition;
    for _ in 0..3 {
        assert_eq!(format!("{:?}", f.host.poll_rebind(token).unwrap()), failure);
        assert_eq!(f.host.binding(), source);
        let state = f.host.transition.as_ref().unwrap();
        assert_eq!(state.deadline, Some(deadline));
        assert!(!state.validation.as_ref().unwrap().worker.is_finished());
        assert_eq!(format!("{:?}", state.progress), progress);
        assert!(
            f.host
                .recover_rebind(token, None, Duration::from_secs(2))
                .is_err()
        );
        assert_eq!(f.host.next_transition, sequence);
    }
    let sticky = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .validation_retirement_error
        .clone()
        .unwrap();
    assert!(
        f.host
            .transition
            .as_mut()
            .unwrap()
            .join_validation(deadline)
            .unwrap_err()
            .to_string()
            .contains(&sticky)
    );
    assert!(f.host.transition.as_ref().unwrap().validation.is_some());
    unblock();
    let join_deadline = Instant::now() + Duration::from_secs(1);
    while f.host.transition.as_ref().unwrap().validation.is_some() {
        assert_eq!(format!("{:?}", f.host.poll_rebind(token).unwrap()), failure);
        assert!(Instant::now() < join_deadline);
        thread::sleep(Duration::from_millis(2));
    }
    let state = f.host.transition.as_ref().unwrap();
    assert_eq!(state.validation_retirement_error.as_ref(), Some(&sticky));
    assert_eq!(state.deadline, Some(deadline));
    assert_eq!(state.command.as_ref().unwrap().id(), commit.id());
    assert_eq!(
        state
            .original_queries
            .iter()
            .map(|request| request.id().clone())
            .collect::<Vec<_>>(),
        queries
    );
    assert_eq!(format!("{:?}", state.progress), progress);
    assert_eq!(f.host.binding(), source);
    assert!(
        f.host
            .recover_rebind(token, None, Duration::from_secs(2))
            .is_err()
    );
    assert_eq!(f.host.next_transition, sequence);
    assert!(f.host.shutdown(Duration::from_secs(2)).is_err());
    assert!(f.host.worker.is_none());
}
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

/// One panicking-validation scenario. `false` means the rebind lost its runtime
/// ownership to transient contention before validation started; a fresh host is
/// retried instead of treating admission loss as a semantic result.
fn validation_panic_attempt() -> bool {
    let mut f = fixture(true);
    let (trace, release) = inject(&mut f);
    drop(release);
    attach(&mut f.host, &f.a, "panicking-validation");
    f.host.install_manual_clock();
    let source = f.host.binding();
    let token = actual_retirement_phase(&mut f, Duration::from_secs(2));
    f.host.validation_hook = Some(Arc::new(|| panic!("actual owned validation panic")));
    let first = observe(&mut f.host, &token, |value| {
        matches!(
            value,
            HostRebindPoll::Failed {
                phase: HostRebindPhase::Publishing,
                ..
            }
        ) || matches!(
            value,
            HostRebindPoll::Failed {
                phase: HostRebindPhase::Validating,
                detail,
                ..
            } if detail.contains("Busy: runtime ownership is contended")
        )
    });
    if !matches!(
        first,
        HostRebindPoll::Failed {
            phase: HostRebindPhase::Publishing,
            ..
        }
    ) {
        return false;
    }
    assert!(f.host.transition.as_ref().unwrap().validation.is_none());
    assert!(
        f.host
            .transition
            .as_ref()
            .unwrap()
            .validation_retirement_error
            .as_ref()
            .unwrap()
            .contains("worker panicked")
    );
    for _ in 0..3 {
        assert_eq!(
            format!("{:?}", f.host.poll_rebind(&token).unwrap()),
            format!("{first:?}")
        );
        assert!(
            f.host
                .recover_rebind(&token, None, Duration::from_secs(2))
                .is_err()
        );
        assert_eq!(f.host.binding(), source);
    }
    assert_eq!(trace.lock().unwrap().stops, 1);
    assert!(f.host.shutdown(Duration::from_secs(2)).is_err());
    true
}
struct ValidationResultSentGate {
    entered: mpsc::Sender<()>,
    receive: std::sync::Mutex<mpsc::Receiver<()>>,
}
impl Drop for ValidationResultSentGate {
    fn drop(&mut self) {
        let _ = self.entered.send(());
        let _ = self.receive.lock().unwrap().recv();
    }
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

struct HeldCandidate {
    trace: Arc<std::sync::Mutex<RuntimeTrace>>,
    finished_at: Arc<std::sync::Mutex<Option<Instant>>>,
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
struct HeldCandidates {
    calls: Arc<AtomicU64>,
    candidates: Arc<std::sync::Mutex<Vec<HeldCandidate>>>,
    release: Arc<std::sync::Mutex<Vec<mpsc::Sender<()>>>>,
}
impl HeldCandidates {
    fn unblock(&self) {
        self.release.lock().unwrap().clear();
    }
}
impl Drop for HeldCandidates {
    fn drop(&mut self) {
        self.unblock();
        let deadline = Instant::now() + Duration::from_millis(500);
        while Instant::now() < deadline
            && self.candidates.lock().unwrap().iter().any(|candidate| {
                candidate.finished_at.lock().unwrap().is_none()
                    && !candidate.trace.lock().unwrap().panicked_poll
            })
        {
            thread::sleep(Duration::from_millis(2));
        }
    }
}
fn hold_actual_candidates(f: &mut Fixture) -> HeldCandidates {
    let controls = HeldCandidates {
        calls: Arc::new(AtomicU64::new(0)),
        candidates: Arc::new(std::sync::Mutex::new(Vec::new())),
        release: Arc::new(std::sync::Mutex::new(Vec::new())),
    };
    let calls = Arc::clone(&controls.calls);
    let candidates = Arc::clone(&controls.candidates);
    let release = Arc::clone(&controls.release);
    f.host.factory = Some(Arc::new(move |paths, adopted, workspace| {
        calls.fetch_add(1, Ordering::SeqCst);
        let trace = Arc::new(std::sync::Mutex::new(RuntimeTrace {
            hold_poll: true,
            ..Default::default()
        }));
        let (send, receive) = mpsc::channel();
        release.lock().unwrap().push(send);
        let candidate = LocalBackendHost::compose_with(
            paths,
            adopted,
            workspace,
            |service, root| {
                RuntimeService::with_runtime(
                    service,
                    ControlledRuntime {
                        trace: Arc::clone(&trace),
                        stop_gate: Arc::new(std::sync::Mutex::new(Some(receive))),
                    },
                    crate::sessions::service::WorkerSpawner::threaded(),
                    root.join("held-candidate-sessions"),
                )
            },
            Arc::new(|_| {
                Ok(minipi_agent_protocol::ModelCatalog {
                    models: vec![],
                    capabilities: vec![],
                    default: minipi_agent_protocol::ModelDefaults {
                        model: None,
                        thinking: None,
                    },
                })
            }),
        )?;
        let deadline = Instant::now() + Duration::from_secs(2);
        while !trace.lock().unwrap().poll_started {
            assert!(
                Instant::now() < deadline,
                "actual candidate poll did not start"
            );
            thread::sleep(Duration::from_millis(2));
        }
        candidates.lock().unwrap().push(HeldCandidate {
            trace,
            finished_at: Arc::clone(&candidate.finished_at),
        });
        Ok(candidate)
    }));
    controls
}

#[test]
fn rework_full_prepare_admission_cannot_create_a_second_unjoined_candidate() {
    let (mut f, _step, _runtime, _trace, release) = stepped_fixture();
    drop(release);
    let source = f.host.binding();
    let handle = f.host.handle().unwrap();
    let foreign = minipi_api::SessionKey {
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

#[test]
fn rework_unfinished_publication_validation_fails_at_original_deadline() {
    for _ in 0..3 {
        if publication_deadline_attempt() {
            return;
        }
    }
    panic!("publication deadline scenario stayed contended");
}

/// One publication-deadline scenario. `false` means the rebind lost its runtime
/// ownership to transient contention before validation started; a fresh host is
/// retried instead of treating admission loss as a semantic result.
fn publication_deadline_attempt() -> bool {
    let mut f = fixture(true);
    let (trace, release) = inject(&mut f);
    drop(release);
    attach(&mut f.host, &f.a, "validation-deadline-source");
    let source = f.host.binding();
    let token = prepare_approved(&mut f.host, None);
    let (unblock, blocked) = mpsc::channel::<()>();
    let blocked = Arc::new(std::sync::Mutex::new(Some(blocked)));
    let (entered, observed) = mpsc::channel();
    let calls = Arc::new(AtomicU64::new(0));
    f.host.validation_hook = Some(Arc::new(move || {
        if calls.fetch_add(1, Ordering::SeqCst) == 1 {
            entered.send(()).unwrap();
            let _ = blocked.lock().unwrap().take().unwrap().recv();
        }
    }));
    f.host.install_manual_clock();
    retry_host_busy(|| f.host.commit_rebind(&token, Duration::from_millis(150)));
    let mut polls = 0;
    while observed.try_recv().is_err() {
        let value = f.host.poll_rebind(&token).unwrap();
        if matches!(
            &value,
            HostRebindPoll::Failed {
                phase: HostRebindPhase::Validating,
                detail,
                ..
            } if detail.contains("Busy: runtime ownership is contended")
        ) {
            return false;
        }
        assert!(
            !matches!(
                value,
                HostRebindPoll::Failed { .. }
                    | HostRebindPoll::Cancelled
                    | HostRebindPoll::Rebound(_)
            ),
            "{value:?}"
        );
        polls += 1;
        assert!(polls < 20_000, "publication validation did not enter");
        thread::sleep(Duration::from_millis(1));
    }
    let deadline = {
        let state = f.host.transition.as_ref().unwrap();
        assert_eq!(state.phase, HostRebindPhase::Publishing);
        assert!(state.released);
        assert!(f.host.worker.is_none());
        assert!(matches!(
            state.command.as_ref().unwrap().try_poll().unwrap(),
            RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
        ));
        state.deadline.expect("retirement deadline")
    };
    assert_eq!(trace.lock().unwrap().stops, 1);
    let remaining = deadline.saturating_duration_since(f.host.clock_now());
    f.host.advance_clock(remaining + Duration::from_millis(1));
    let first = f.host.poll_rebind(&token).unwrap();
    assert!(
        matches!(
            first,
            HostRebindPoll::Failed {
                phase: HostRebindPhase::Publishing,
                ..
            }
        ),
        "unfinished validation stayed pending after original deadline: {first:?}"
    );
    assert_eq!(f.host.binding(), source);
    drop(unblock);
    true
}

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

struct Fixture {
    _dir: TempDir,
    metadata: UiMetadataStore,
    host: LocalBackendHost,
    a: WorkspaceKey,
    b: WorkspaceKey,
}
fn fixture(selected: bool) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let project = ProjectId::from_persisted_path(&root).unwrap();
    let mut state = UiStateV3::default();
    state.projects.insert(
        project.clone(),
        ProjectMetadata {
            id: project.clone(),
            display_name: "Project".into(),
            description: None,
        },
    );
    state.project_order.push(project.clone());
    for name in ["a", "b"] {
        let id = WorkspaceId::parse(name).unwrap();
        state.workspaces.insert(
            id.clone(),
            WorkspaceDefinition {
                id: id.clone(),
                project_id: project.clone(),
                name: name.into(),
                session_ids: vec![],
            },
        );
        state.snapshots.insert(
            id.clone(),
            crate::workspaces::dock::WorkspaceSnapshot::for_workspace(id.clone(), &root),
        );
        state.workspace_order.push(id);
    }
    let metadata = UiMetadataStore::new(dir.path().join("ui-metadata.json"));
    metadata.save(&state).unwrap();
    let drafts = DraftStore::for_metadata_path(metadata.path());
    let paths = paths_for_metadata_store(&metadata);
    let adopted = activate(&paths, &metadata, &drafts).unwrap();
    let a = WorkspaceKey {
        backend: adopted.backend_id.clone(),
        workspace: WorkspaceId::parse("a").unwrap(),
    };
    let b = WorkspaceKey {
        backend: adopted.backend_id.clone(),
        workspace: WorkspaceId::parse("b").unwrap(),
    };
    let host = LocalBackendHost::open(
        &metadata,
        &drafts,
        selected.then(|| a.clone()),
        crate::app::RuntimeDependencies::default(),
    )
    .unwrap();
    Fixture {
        _dir: dir,
        metadata,
        host,
        a,
        b,
    }
}
fn observe(
    host: &mut LocalBackendHost,
    token: &HostTransition,
    until: impl Fn(&HostRebindPoll) -> bool,
) -> HostRebindPoll {
    let deadline = host.clock_now() + Duration::from_secs(3);
    observe_until(host, token, deadline, until)
}
fn observe_until(
    host: &mut LocalBackendHost,
    token: &HostTransition,
    deadline: Instant,
    until: impl Fn(&HostRebindPoll) -> bool,
) -> HostRebindPoll {
    for _ in 0..20_000 {
        let value = host.poll_rebind(token).unwrap();
        if until(&value) {
            return value;
        }
        assert!(
            !matches!(value, HostRebindPoll::Failed { .. }),
            "unexpected failure {value:?}"
        );
        assert!(
            host.clock_now() < deadline,
            "transition timed out {value:?}"
        );
        thread::sleep(Duration::from_millis(2));
    }
    panic!("transition did not settle before the poll budget");
}
fn switch(host: &mut LocalBackendHost, target: Option<WorkspaceKey>) -> HostTransition {
    let token = prepare_approved(host, target);
    host.commit_rebind(&token, Duration::from_secs(2)).unwrap();
    observe(host, &token, |p| matches!(p, HostRebindPoll::Rebound(_)));
    token
}

fn host_busy(error: &HostError) -> bool {
    matches!(error, HostError::Backend(detail) if detail.contains("Busy: backend admission is busy"))
}

/// Host control-plane commands surface admission contention as `Busy`. Fixtures
/// retry like a real client so CPU contention does not fail a valid transition.
fn retry_host_busy<T>(mut operation: impl FnMut() -> Result<T, HostError>) -> T {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match operation() {
            Ok(value) => return value,
            Err(error) if host_busy(&error) => {
                assert!(
                    Instant::now() < deadline,
                    "host admission stayed busy: {error:?}"
                );
                thread::yield_now();
            }
            Err(error) => panic!("host operation failed: {error:?}"),
        }
    }
}

fn prepare_approved(host: &mut LocalBackendHost, target: Option<WorkspaceKey>) -> HostTransition {
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut attempts = 0;
    prepare_approved_until(host, target, deadline, &mut attempts)
}

fn prepare_approved_until(
    host: &mut LocalBackendHost,
    target: Option<WorkspaceKey>,
    deadline: Instant,
    attempts: &mut usize,
) -> HostTransition {
    loop {
        assert!(*attempts < 3, "three distinct transactions exhausted");
        assert!(Instant::now() < deadline);
        *attempts += 1;
        let source = host.binding();
        let token = retry_host_busy(|| host.prepare_rebind(&source, target.clone()));
        loop {
            let status = host.poll_rebind(&token).unwrap();
            match status {
                HostRebindPoll::Prepared(_) => {
                    let port = host
                        .transition
                        .as_ref()
                        .unwrap()
                        .candidate
                        .as_ref()
                        .unwrap()
                        .session_drafts();
                    assert!(Arc::ptr_eq(&host.session_drafts(), &port));
                    host.approve_rebind(&token).unwrap();
                }
                HostRebindPoll::Approved(_) => return token,
                HostRebindPoll::Failed {
                    phase: HostRebindPhase::Preparing | HostRebindPhase::Approving,
                    ..
                } => {
                    let state = host.transition.as_ref().unwrap();
                    assert!(!state.committed && !state.released);
                    assert!(
                        matches!(state.command.as_ref().unwrap().try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::Busy)
                    );
                    assert_eq!(host.binding(), source);
                    cancel_busy(host, &token, deadline);
                    assert!(Instant::now() < deadline);
                    break;
                }
                HostRebindPoll::Failed { .. } => panic!("unexpected preflight failure {status:?}"),
                _ => {}
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
    }
}

fn cancel_busy(host: &mut LocalBackendHost, token: &HostTransition, deadline: Instant) {
    let state = host.transition.as_ref().unwrap();
    assert!(!state.released);
    assert_eq!(host.binding(), *token.source());
    let phase = state.failure.as_ref().unwrap().0;
    let commands = state.original_commands.clone();
    let queries = state.original_queries.clone();
    let preparation = state.preparation.clone();
    let original = match phase {
        HostRebindPhase::Validating => {
            let query = state
                .validate
                .as_ref()
                .expect("original refused validation");
            assert!(
                matches!(query.try_poll().unwrap(), RequestPoll::Ready(Err(e)) if e.code == minipi_api::ErrorCode::Busy)
            );
            format!("validation {:?}", query.id())
        }
        HostRebindPhase::Preparing | HostRebindPhase::Approving | HostRebindPhase::Releasing => {
            let command = state.command.as_ref().expect("original refused command");
            assert!(
                matches!(command.try_poll().unwrap(), RequestPoll::Ready(Err(e)) if e.code == minipi_api::ErrorCode::Busy)
            );
            format!("command {:?}", command.id())
        }
        _ => panic!("ineligible Busy fixture phase {phase:?}"),
    };
    while host.transition.as_ref().unwrap().committed {
        let status = host.poll_rebind(token).unwrap();
        let state = host.transition.as_ref().unwrap();
        if let CancellationProof::Finished(Err(detail)) = &state.cancellation_proof {
            panic!("failed zero-effect proof {status:?}: {detail}");
        }
        assert!(!state.released);
        assert_eq!(host.binding(), *token.source());
        assert!(
            Instant::now() < deadline,
            "zero-effect proof did not settle {status:?}"
        );
        thread::sleep(Duration::from_millis(2));
    }
    host.cancel_rebind(token).unwrap();
    loop {
        let status = host.poll_rebind(token).unwrap();
        if matches!(status, HostRebindPoll::Cancelled) {
            break;
        }
        assert!(
            !matches!(status, HostRebindPoll::Failed { .. }),
            "actual cancellation failed {status:?}"
        );
        assert!(
            Instant::now() < deadline,
            "actual cancellation did not settle {status:?}"
        );
        thread::sleep(Duration::from_millis(2));
    }
    let state = host.transition.as_ref().unwrap();
    assert!(state.candidate.is_none() && state.validation.is_none());
    assert_eq!(host.binding(), *token.source());
    let cancellation = preparation.as_ref().map(|_| {
        let request = state.original_commands.last().unwrap();
        assert!(matches!(
            request.try_poll().unwrap(),
            RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
        ));
        request.id().clone()
    });
    for command in commands {
        assert!(matches!(command.try_poll().unwrap(), RequestPoll::Ready(_)));
    }
    for query in queries {
        assert!(matches!(query.try_poll().unwrap(), RequestPoll::Ready(_)));
    }
    eprintln!(
        "refused transaction {}: {phase:?}, {original}, preparation {preparation:?}, actual cancellation {cancellation:?}",
        token.sequence()
    );
}

fn commit_until_retiring(
    host: &mut LocalBackendHost,
    target: Option<WorkspaceKey>,
    deadline: Instant,
) -> HostTransition {
    let mut attempts = 0;
    loop {
        let token = prepare_approved_until(host, target.clone(), deadline, &mut attempts);
        host.commit_rebind(&token, Duration::from_secs(2)).unwrap();
        loop {
            let status = host.poll_rebind(&token).unwrap();
            if host.transition.as_ref().unwrap().phase == HostRebindPhase::Retiring {
                eprintln!(
                    "successful Commit transaction {}, total distinct transactions {attempts}",
                    token.sequence()
                );
                return token;
            }
            match status {
                HostRebindPoll::Failed {
                    phase: HostRebindPhase::Validating | HostRebindPhase::Releasing,
                    ..
                } => {
                    cancel_busy(host, &token, deadline);
                    break;
                }
                HostRebindPoll::Failed { .. } | HostRebindPoll::Cancelled => {
                    panic!("unexpected commit result {status:?}")
                }
                _ => {}
            }
            assert!(
                Instant::now() < deadline,
                "commit did not reach retirement {status:?}"
            );
            thread::sleep(Duration::from_millis(2));
        }
    }
}

#[test]
fn actual_host_two_workspaces_and_none_keep_split_and_drafts_and_retire_admission() {
    let mut f = fixture(false);
    let original = std::fs::read(f.metadata.path()).unwrap();
    let activation = std::fs::read(f.host.paths.activation_path()).unwrap();
    let client = std::fs::read(f.host.paths.client_state_path(f.host.generation())).unwrap();
    let backend = std::fs::read(f.host.paths.backend_state_path(f.host.generation())).unwrap();
    let generation = f.host.generation.clone();
    let paths = f.host.paths.root().to_path_buf();
    let drafts = f.host.session_drafts.clone();
    let rollback_draft = f._dir.path().join("drafts-v1/preserved-draft");
    std::fs::create_dir_all(rollback_draft.parent().unwrap()).unwrap();
    std::fs::write(&rollback_draft, b"unsubmitted rollback bytes").unwrap();
    let client_draft = f
        .host
        .paths
        .client_drafts_dir(&generation)
        .join("preserved-client-draft");
    std::fs::create_dir_all(client_draft.parent().unwrap()).unwrap();
    std::fs::write(&client_draft, b"independent client draft bytes").unwrap();
    let session = minipi_api::SessionKey {
        workspace: f.a.clone(),
        session: crate::domain::SessionId::new("client-only-draft"),
    };
    let text = crate::domain::ConversationDrafts {
        prompt: "later unsubmitted 🦀".into(),
        ..Default::default()
    };
    f.host
        .session_drafts()
        .store_session(&session, text.clone())
        .unwrap();
    let preference_store =
        crate::persistence::ClientPreferenceStore::new(f.host.paths.clone(), generation.clone());
    let preferences = preference_store.load().unwrap();
    let first = switch(&mut f.host, Some(f.a.clone()));
    let handle = f.host.handle().unwrap();
    let service = handle.identity();
    let registry = handle.query(Query::Registry).unwrap();
    assert!(matches!(
        registry.wait_timeout(Duration::from_secs(2)).unwrap(),
        RequestPoll::Ready(Ok(QueryResult::Registry(_)))
    ));
    let subscription = handle
        .snapshot_subscribe(vec![], None)
        .unwrap()
        .subscription;
    let second = switch(&mut f.host, Some(f.b.clone()));
    assert_ne!(f.host.service_id().unwrap(), service);
    assert!(f.host.approve_rebind(&first).is_err());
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
            request: registry.id().clone(),
        })
        .unwrap();
    assert_eq!(outcome.id().service, service);
    assert!(outcome.id().sequence > registry.id().sequence);
    assert!(matches!(
        outcome.try_poll().unwrap(),
        RequestPoll::Ready(Ok(QueryResult::RequestOutcome(
            minipi_api::requests::RetainedOutcome::Query(Ok(_))
        )))
    ));
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        if matches!(
            subscription.try_poll().unwrap(),
            minipi_api::SubscriptionPoll::Closed
        ) {
            break;
        }
        assert!(Instant::now() < deadline);
    }
    assert!(matches!(
        f.host.poll_rebind(&second).unwrap(),
        HostRebindPoll::Rebound(_)
    ));
    switch(&mut f.host, None);
    assert!(f.host.handle().is_none());
    assert!(f.host.file_drafts().is_none());
    switch(&mut f.host, Some(f.a));
    assert_eq!(f.host.generation(), generation);
    assert_eq!(f.host.paths.root(), paths);
    assert!(Arc::ptr_eq(&f.host.session_drafts, &drafts));
    assert_eq!(
        std::fs::read(&rollback_draft).unwrap(),
        b"unsubmitted rollback bytes"
    );
    assert_eq!(
        std::fs::read(&client_draft).unwrap(),
        b"independent client draft bytes"
    );
    assert_eq!(
        f.host.session_drafts().load_session(&session).unwrap(),
        Some(text)
    );
    assert_eq!(preference_store.load().unwrap(), preferences);
    assert_eq!(std::fs::read(f.metadata.path()).unwrap(), original);
    assert_eq!(
        std::fs::read(f.host.paths.activation_path()).unwrap(),
        activation
    );
    assert_eq!(
        std::fs::read(f.host.paths.client_state_path(&generation)).unwrap(),
        client
    );
    assert_eq!(
        std::fs::read(f.host.paths.backend_state_path(&generation)).unwrap(),
        backend
    );
    let mut preferences = preferences;
    preferences.appearance = crate::domain::settings::appearance::AppearancePreference::Dark;
    preference_store.apply(&preferences).unwrap();
    assert_eq!(preference_store.load().unwrap(), preferences);
    let current = read_pair(&f.host.paths, &generation, &f.host.backend_id).unwrap();
    assert_eq!(
        current.published.client_state.appearance,
        preferences.appearance
    );
    assert_eq!(
        std::fs::read(f.host.paths.backend_state_path(&generation)).unwrap(),
        backend
    );
    assert_eq!(std::fs::read(f.metadata.path()).unwrap(), original);
    assert_eq!(
        std::fs::read(f.host.paths.activation_path()).unwrap(),
        activation
    );
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn actual_prepare_cancel_requires_explicit_approval_and_preserves_binding() {
    let mut f = fixture(true);
    let source = f.host.binding();
    let token = f.host.prepare_rebind(&source, Some(f.b.clone())).unwrap();
    let result = observe(&mut f.host, &token, |p| {
        matches!(p, HostRebindPoll::Prepared(_))
    });
    let HostRebindPoll::Prepared(Some(p)) = result else {
        panic!("actual capture");
    };
    assert_eq!(p.token.service, source.service.clone().unwrap());
    assert!(
        f.host
            .commit_rebind(&token, Duration::from_secs(1))
            .is_err()
    );
    f.host.cancel_rebind(&token).unwrap();
    observe(&mut f.host, &token, |p| {
        matches!(p, HostRebindPoll::Cancelled)
    });
    assert_eq!(f.host.binding(), source);
    assert!(f.host.cancel_rebind(&token).is_err());
    assert!(f.host.approve_rebind(&token).is_err());
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn invalid_target_and_pair_changes_preserve_source_without_release_replay() {
    let mut f = fixture(true);
    let source = f.host.binding();
    let foreign = WorkspaceKey {
        backend: BackendId::parse("foreign").unwrap(),
        workspace: f.b.workspace.clone(),
    };
    assert!(f.host.prepare_rebind(&source, Some(foreign)).is_err());
    let missing = WorkspaceKey {
        backend: f.b.backend.clone(),
        workspace: WorkspaceId::parse("missing").unwrap(),
    };
    assert!(f.host.prepare_rebind(&source, Some(missing)).is_err());
    assert_eq!(f.host.binding(), source);
    let token = f.host.prepare_rebind(&source, Some(f.b)).unwrap();
    observe(&mut f.host, &token, |p| {
        matches!(p, HostRebindPoll::Prepared(_))
    });
    f.host.approve_rebind(&token).unwrap();
    observe(&mut f.host, &token, |p| {
        matches!(p, HostRebindPoll::Approved(_))
    });
    let path = f.host.paths.activation_path();
    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, b"corrupt fixture").unwrap();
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
    assert!(
        f.host
            .commit_rebind(&token, Duration::from_secs(2))
            .is_err()
    );
    std::fs::write(&path, bytes).unwrap();
    f.host.cancel_rebind(&token).unwrap();
    observe(&mut f.host, &token, |p| {
        matches!(p, HostRebindPoll::Cancelled)
    });
    f.host.shutdown(Duration::from_secs(2)).unwrap();
}

#[derive(Default)]
struct RuntimeTrace {
    panic_catalog: bool,
    panicked_catalog: bool,
    hold_poll: bool,
    poll_started: bool,
    panic_poll: bool,
    panicked_poll: bool,
    generations: std::collections::HashMap<crate::domain::SessionId, u64>,
    starts: usize,
    stops: usize,
    sends: usize,
    commands: Vec<(crate::domain::SessionId, String, serde_json::Value)>,
    responses: Vec<crate::pi::process::RuntimeEvent>,
    fail_stop: bool,
}
struct ControlledRuntime {
    trace: Arc<std::sync::Mutex<RuntimeTrace>>,
    stop_gate: Arc<std::sync::Mutex<Option<mpsc::Receiver<()>>>>,
}
impl minipi_agent_protocol::QueueCustody for ControlledRuntime {
    fn reserve(&mut self, id: &crate::domain::SessionId, generation: u64) -> bool {
        // responses remains owned across removal from generations; poll takes
        // its original frames. No native join/drain proof is simulated here.
        self.trace.lock().unwrap().generations.get(id) == Some(&generation)
    }
    fn drained(&mut self, _: &crate::domain::SessionId, _: u64) -> bool {
        false // This fixture supplies no physical producer join/drain proof.
    }
    fn release(&mut self, _: &crate::domain::SessionId, _: u64) {}
}

impl crate::sessions::service::RuntimeAdapter for ControlledRuntime {
    fn queue_custody(&mut self) -> Option<&mut dyn minipi_agent_protocol::QueueCustody> {
        Some(self)
    }
    fn status(&self, id: &crate::domain::SessionId) -> crate::runtime::RuntimeStatus {
        self.trace.lock().unwrap().generations.get(id).map_or(
            crate::runtime::RuntimeStatus::NotRunning,
            |generation| crate::runtime::RuntimeStatus::Running {
                generation: *generation,
            },
        )
    }
    fn start(
        &mut self,
        request: minipi_agent_protocol::AgentLaunchRequest,
    ) -> Result<minipi_agent_protocol::AgentStartResult, minipi_agent_protocol::AgentStartError>
    {
        let native = crate::test_support::native_identity(&request);
        let id = request.session;
        let mut trace = self.trace.lock().unwrap();
        trace.starts += 1;
        let generation = trace.starts as u64;
        trace.generations.insert(id, generation);
        Ok(minipi_agent_protocol::AgentStartResult::new(
            generation, native,
        ))
    }
    fn send(
        &mut self,
        session: &crate::domain::SessionId,
        command: minipi_agent_protocol::SessionIntent,
    ) -> Result<minipi_agent_protocol::Receipt, crate::runtime::RuntimeCommandError> {
        let command = crate::pi::agent::commands::encode_intent(command)?;

        let mut trace = self.trace.lock().unwrap();
        trace.sends += 1;
        let request = format!("controlled-{}", trace.sends);
        // Automatic attachment reads are actual observations, retained in the
        // same trace and answered through ordinary correlated runtime polling.
        let data = match command["type"].as_str() {
            Some("get_state") => Some(serde_json::json!({
                "sessionId":session.0,
                "model":{"provider":"controlled","id":"plain","name":"Controlled","reasoning":false},
                "thinkingLevel":"off"
            })),
            Some("get_available_thinking_levels") => Some(serde_json::json!({"levels":["off"]})),
            Some("get_entries") => Some(serde_json::json!({"entries":[],"leafId":null})),
            _ => None,
        };
        if let Some(data) = data {
            let generation = trace.generations[session];
            trace.responses.push(crate::pi::process::RuntimeEvent {
                observation: minipi_agent_protocol::AgentObservation::synthetic(),
session_id: session.clone(),
                generation,
                kind: crate::pi::process::RuntimeEventKind::Record(crate::pi::protocol::decode_record(
                    serde_json::json!({"type":"response","id":request,"command":command["type"],"success":true,"data":data}),
                )),
            });
        }
        trace
            .commands
            .push((session.clone(), request.clone(), command));
        Ok(minipi_agent_protocol::Receipt::new(request))
    }
    fn extension_response_typed(
        &mut self,
        _: &crate::domain::SessionId,
        _: minipi_agent_protocol::ExtensionReply,
    ) -> Result<(), crate::runtime::RuntimeCommandError> {
        unreachable!("no extension injection");
    }
    fn stop(
        &mut self,
        id: &crate::domain::SessionId,
        _: Duration,
    ) -> crate::runtime::RuntimeStopOutcome {
        {
            self.trace.lock().unwrap().stops += 1;
        }
        if let Some(gate) = self.stop_gate.lock().unwrap().take() {
            let _ = gate.recv();
        }
        let mut trace = self.trace.lock().unwrap();
        let generation = *trace
            .generations
            .get(id)
            .expect("actual controlled runtime generation");
        if trace.fail_stop {
            crate::runtime::RuntimeStopOutcome::TimedOut {
                session_id: id.clone(),
                generation,
            }
        } else {
            trace.generations.remove(id);
            crate::runtime::RuntimeStopOutcome::Stopped {
                session_id: id.clone(),
                generation,
                code: Some(0),
            }
        }
    }
    fn poll(&mut self) -> Vec<crate::runtime::RuntimeEvent> {
        let events: Vec<crate::pi::process::RuntimeEvent> = {
            let hold = self.trace.lock().unwrap().hold_poll;
            if hold && let Some(gate) = self.stop_gate.lock().unwrap().take() {
                self.trace.lock().unwrap().poll_started = true;
                let _ = gate.recv();
            }
            let panic = {
                let mut trace = self.trace.lock().unwrap();
                if trace.panic_poll {
                    trace.panicked_poll = true;
                }
                trace.panic_poll
            };
            assert!(!panic, "actual owned runtime poll panic");
            std::mem::take(&mut self.trace.lock().unwrap().responses)
        };
        events.into_iter().map(Into::into).collect()
    }
}
fn inject(f: &mut Fixture) -> (Arc<std::sync::Mutex<RuntimeTrace>>, mpsc::Sender<()>) {
    inject_with_executor(f, crate::sessions::service::WorkerSpawner::threaded())
}

fn inject_with_executor(
    f: &mut Fixture,
    executor: crate::sessions::service::WorkerSpawner,
) -> (Arc<std::sync::Mutex<RuntimeTrace>>, mpsc::Sender<()>) {
    f.host.shutdown(Duration::from_secs(2)).unwrap();
    let trace = Arc::new(std::sync::Mutex::new(RuntimeTrace::default()));
    let (send, receive) = mpsc::channel();
    let gate = Arc::new(std::sync::Mutex::new(Some(receive)));
    let factory: TestFactory = Arc::new({
        let trace = Arc::clone(&trace);
        let gate = Arc::clone(&gate);
        move |paths, adopted, workspace| {
            let reader_trace = Arc::clone(&trace);
            LocalBackendHost::compose_with(
                paths,
                adopted,
                workspace,
                |service, root| {
                    RuntimeService::with_runtime(
                        service,
                        ControlledRuntime {
                            trace: Arc::clone(&trace),
                            stop_gate: Arc::clone(&gate),
                        },
                        executor.clone(),
                        root.join("isolated-sessions"),
                    )
                },
                Arc::new(move |_| {
                    let panic = {
                        let mut trace = reader_trace.lock().unwrap();
                        if trace.panic_catalog {
                            trace.panicked_catalog = true;
                        }
                        trace.panic_catalog
                    };
                    assert!(!panic, "actual owned catalog producer panic");
                    Ok(minipi_agent_protocol::ModelCatalog {
                        models: vec![],
                        capabilities: vec![],
                        default: minipi_agent_protocol::ModelDefaults {
                            model: None,
                            thinking: None,
                        },
                    })
                }),
            )
        }
    });
    let adopted = read_pair(&f.host.paths, &f.host.generation, &f.host.backend_id).unwrap();
    f.host = factory(f.host.paths.clone(), adopted, Some(f.a.clone())).unwrap();
    f.host.factory = Some(factory);
    (trace, send)
}
/// Admission is non-blocking by design: a concurrent owner observes `Busy`
/// instead of waiting. Fixtures retry like a real client so CPU contention does
/// not read as an admission failure.
fn issue_admitted<T>(mut issue: impl FnMut() -> Result<T, minipi_api::BackendError>) -> T {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match issue() {
            Ok(value) => return value,
            Err(error) if error.code == minipi_api::ErrorCode::Busy => {
                assert!(Instant::now() < deadline, "command admission stayed busy");
                thread::yield_now();
            }
            Err(error) => panic!("command admission failed: {error:?}"),
        }
    }
}
fn attach(
    host: &mut LocalBackendHost,
    workspace: &WorkspaceKey,
    name: &str,
) -> minipi_api::SessionKey {
    let key = minipi_api::SessionKey {
        workspace: workspace.clone(),
        session: crate::domain::SessionId::new(name),
    };
    let handle = host.handle().unwrap();
    let open = issue_admitted(|| {
        handle.command(Command::OpenSession {
            session: key.clone(),
        })
    });
    assert!(matches!(
        open.wait_timeout(Duration::from_secs(2)).unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    let rename = issue_admitted(|| {
        handle.command(Command::RenameSession {
            session: key.clone(),
            name: "controlled".into(),
        })
    });
    assert!(matches!(
        rename.wait_timeout(Duration::from_secs(2)).unwrap(),
        RequestPoll::Ready(Err(_))
    ));
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let query = match handle.query(Query::Session {
            session: key.clone(),
        }) {
            Ok(query) => query,
            Err(error) if error.code == minipi_api::ErrorCode::Busy => {
                assert!(
                    Instant::now() < deadline,
                    "session query admission stayed busy"
                );
                thread::yield_now();
                continue;
            }
            Err(error) => panic!("session query admission failed: {error:?}"),
        };
        if let RequestPoll::Ready(Ok(QueryResult::Session(snapshot))) =
            query.wait_timeout(Duration::from_secs(1)).unwrap()
            && snapshot.generation.is_some()
            && !snapshot.settings.pending
        {
            if snapshot.settings.failure.as_ref().is_some_and(|error| {
                error.code == minipi_api::ErrorCode::Busy
                    && error.detail == "Could not read agent settings: Busy"
            }) {
                // A real threaded poll may hold the adapter during attachment.
                // Recover through the same public read-only protocol before
                // entering the cancellation/retirement control under test.
                let retry = handle
                    .command(Command::Settings {
                        session: key.clone(),
                        intent: minipi_api::commands::SettingsIntent::Retry,
                    })
                    .unwrap();
                match retry.wait_timeout(Duration::from_secs(2)).unwrap() {
                    RequestPoll::Ready(Ok(_)) => {}
                    RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::Busy => {
                    }
                    outcome => panic!("actual startup read-only recovery: {outcome:?}"),
                }
                assert!(Instant::now() < deadline);
                continue;
            }
            assert!(
                snapshot.settings.failure.is_none(),
                "actual startup failure before cancellation control: key={:?} generation={:?} revision={} settings={:?} opening={:?} runtime={:?}",
                snapshot.key,
                snapshot.generation,
                snapshot.revision,
                snapshot.settings,
                snapshot.opening,
                snapshot.runtime
            );
            break;
        }
        assert!(Instant::now() < deadline);
    }
    key
}

struct Stepper {
    send: mpsc::Sender<()>,
    receive: mpsc::Receiver<()>,
    jobs: Arc<std::sync::Mutex<std::collections::VecDeque<crate::sessions::service::WorkerJob>>>,
}
impl Stepper {
    fn run_jobs(&self) {
        let jobs = std::mem::take(&mut *self.jobs.lock().unwrap());
        for job in jobs {
            job();
        }
    }
    fn pump(&self) {
        self.send.send(()).unwrap();
        self.receive.recv_timeout(Duration::from_secs(2)).unwrap();
    }
    fn poll(&self, host: &mut LocalBackendHost, token: &HostTransition) -> HostRebindPoll {
        self.pump();
        host.poll_rebind(token).unwrap()
    }
}

type SteppedFixture = (
    Fixture,
    Stepper,
    Arc<std::sync::Mutex<ControlledRuntime>>,
    Arc<std::sync::Mutex<RuntimeTrace>>,
    mpsc::Sender<()>,
);

fn stepped_fixture() -> SteppedFixture {
    let mut f = fixture(true);
    f.host.shutdown(Duration::from_secs(2)).unwrap();
    let adopted = read_pair(&f.host.paths, &f.host.generation, &f.host.backend_id).unwrap();
    let root = adopted
        .published
        .backend_state
        .projects
        .values()
        .next()
        .unwrap()
        .id
        .as_path()
        .to_path_buf();
    let service = try_allocate_service_id(f.host.backend_id.clone()).unwrap();
    let trace = Arc::new(std::sync::Mutex::new(RuntimeTrace::default()));
    let (release, gate) = mpsc::channel();
    let jobs = Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new()));
    let runtime = RuntimeService::with_runtime(
        service,
        ControlledRuntime {
            trace: Arc::clone(&trace),
            stop_gate: Arc::new(std::sync::Mutex::new(Some(gate))),
        },
        crate::sessions::service::WorkerSpawner::queued(Arc::clone(&jobs)),
        root.join("isolated-sessions"),
    );
    let runtime_owner = runtime.test_runtime();
    let registry = WorkspaceRegistryAdapter::open_published(
        f.host.paths.clone(),
        f.host.generation.clone(),
        f.host.backend_id.clone(),
    )
    .unwrap();
    let files = FileServiceAdapter::new(
        WorkspaceService::for_workspace(&root, f.a.workspace.clone()).unwrap(),
        f.a.clone(),
    );
    let (backend, mut worker) = LocalBackend::new(
        LocalBackendConfig {
            backend_id: f.host.backend_id.clone(),
            workspace: f.a.clone(),
            capabilities: desktop_capabilities(),
            offline_reader: Arc::new(|_| {
                Ok(minipi_agent_protocol::ModelCatalog {
                    models: vec![],
                    capabilities: vec![],
                    default: minipi_agent_protocol::ModelDefaults {
                        model: None,
                        thinking: None,
                    },
                })
            }),
        },
        runtime,
        files,
        registry,
    );
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let worker_stop = Arc::clone(&stop);
    let finished_at = Arc::new(std::sync::Mutex::new(None));
    let worker_finished_at = Arc::clone(&finished_at);
    let (send, requests) = mpsc::channel();
    let (acknowledge, receive) = mpsc::channel();
    let thread = thread::spawn(move || {
        loop {
            if worker_stop.load(Ordering::Acquire) {
                worker.begin_retirement();
                worker.pump();
                match worker.finish_retirement() {
                    Ok(true) => break,
                    Ok(false) => {}
                    Err(error) if error.code == minipi_api::ErrorCode::Busy => {}
                    Err(error) => panic!("actual stepped worker retirement failed: {error}"),
                }
            }
            if requests.recv_timeout(Duration::from_millis(2)).is_ok() {
                worker.pump();
                let _ = acknowledge.send(());
            }
        }
        drop(worker);
        *worker_finished_at.lock().unwrap() = Some(Instant::now());
    });
    f.host = LocalBackendHost {
        backend: Some(backend),
        worker: Some(thread),
        stop,
        paths: f.host.paths.clone(),
        generation: f.host.generation.clone(),
        backend_id: f.host.backend_id.clone(),
        session_drafts: Arc::clone(&f.host.session_drafts),
        file_drafts: Some(GenerationDraftStore::new(
            f.host.paths.clone(),
            f.host.generation.clone(),
            DraftScope::new(f.host.backend_id.clone(), f.a.workspace.clone()),
        )),
        workspace: Some(f.a.clone()),
        session_root_override: f.host.session_root_override.clone(),
        runtime_dependencies: crate::app::RuntimeDependencies::default(),
        shared_registry: None,
        owner: allocate_owner().unwrap(),
        revision: 1,
        next_transition: 0,
        transition: None,
        candidate_cleanup: None,
        predecessor: None,
        retirement_deadline: None,
        retirement_error: None,
        closed: false,
        finished_at,
        clock: Default::default(),
        factory: None,
        validation_hook: None,
    };
    (
        f,
        Stepper {
            send,
            receive,
            jobs,
        },
        runtime_owner,
        trace,
        release,
    )
}

fn stepped_approved(f: &mut Fixture, step: &Stepper) -> HostTransition {
    let token = f.host.prepare_rebind(&f.host.binding(), None).unwrap();
    assert!(matches!(
        step.poll(&mut f.host, &token),
        HostRebindPoll::Prepared(_)
    ));
    f.host.approve_rebind(&token).unwrap();
    assert!(matches!(
        step.poll(&mut f.host, &token),
        HostRebindPoll::Approved(_)
    ));
    token
}

fn stepped_attach(f: &mut Fixture, step: &Stepper) {
    let key = minipi_api::SessionKey {
        workspace: f.a.clone(),
        session: crate::domain::SessionId::new("stepped"),
    };
    let handle = f.host.handle().unwrap();
    let open = handle
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        step.run_jobs();
        step.pump();
        match open.try_poll().unwrap() {
            RequestPoll::Ready(Ok(_)) => break,
            RequestPoll::Ready(Err(error)) => panic!("actual opening failed: {error}"),
            RequestPoll::Pending => {}
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(1));
    }
    let rename = handle
        .command(Command::RenameSession {
            session: key.clone(),
            name: "controlled".into(),
        })
        .unwrap();
    step.pump();
    assert!(
        matches!(rename.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::Starting),
        "queued start must remain the original Starting refusal: {:?}",
        rename.try_poll().unwrap()
    );
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        step.run_jobs();
        let query = handle
            .query(Query::Session {
                session: key.clone(),
            })
            .unwrap();
        step.pump();
        if matches!(query.try_poll().unwrap(), RequestPoll::Ready(Ok(QueryResult::Session(s))) if s.generation.is_some() && !s.settings.pending && s.settings.failure.is_none())
        {
            break;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(1));
    }
}

fn step_to_commit_validation(f: &mut Fixture, step: &Stepper, token: &HostTransition) {
    f.host.commit_rebind(token, Duration::from_secs(2)).unwrap();
    assert!(matches!(
        step.poll(&mut f.host, token),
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
        thread::sleep(Duration::from_millis(1));
    }
}

fn stepped_failed_commit(f: &mut Fixture, step: &Stepper, token: &HostTransition) {
    for _ in 0..3 {
        let status = step.poll(&mut f.host, token);
        if matches!(
            status,
            HostRebindPoll::Failed {
                phase: HostRebindPhase::Releasing,
                ..
            }
        ) {
            return;
        }
        assert!(
            matches!(status, HostRebindPoll::Releasing { .. }),
            "unexpected original commitment result {status:?}"
        );
    }
    panic!("original terminal refusal did not become Failed after actual progress receipt");
}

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
        matches!(original.try_poll().unwrap(), RequestPoll::Ready(Err(e)) if e.code == minipi_api::ErrorCode::Busy)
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
        matches!(original.try_poll().unwrap(), RequestPoll::Ready(Err(e)) if e.code == minipi_api::ErrorCode::Busy)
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
        matches!(original.try_poll().unwrap(), RequestPoll::Ready(Err(e)) if e.code == minipi_api::ErrorCode::Busy)
    );
    let failed = format!("{:?}", f.host.poll_rebind(&token).unwrap());
    let proof = match &f.host.transition.as_ref().unwrap().cancellation_proof {
        CancellationProof::Pending(request) => request.clone(),
        _ => panic!("owned proof must remain pending"),
    };
    step.pump();
    assert_eq!(format!("{:?}", f.host.poll_rebind(&token).unwrap()), failed);
    assert!(
        matches!(proof.try_poll().unwrap(), RequestPoll::Ready(Err(e)) if e.code == minipi_api::ErrorCode::Rejected)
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
        matches!(original.try_poll().unwrap(), RequestPoll::Ready(Err(e)) if e.code == minipi_api::ErrorCode::Busy)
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
        matches!(proof.try_poll().unwrap(), RequestPoll::Ready(Err(e)) if e.code == minipi_api::ErrorCode::Busy)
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
        matches!(cancellation.try_poll().unwrap(), RequestPoll::Ready(Err(e)) if e.code == minipi_api::ErrorCode::Rejected)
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

#[test]
fn actual_host_commit_waits_for_original_exact_stop_and_retains_lease_progress_without_replay() {
    let (mut f, step, _runtime, trace, release) = controlled_host_fixture();
    controlled_attach(&mut f, &step, "held-stop");
    let key = minipi_api::SessionKey {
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
                minipi_api::requests::RetainedOutcome::Command(Ok(_))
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
                minipi_api::ErrorCode::DeadlineExceeded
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

fn actual_publication_failure(f: &mut Fixture) -> (HostTransition, PathBuf) {
    let token = prepare_approved(&mut f.host, Some(f.b.clone()));
    retry_host_busy(|| f.host.commit_rebind(&token, Duration::from_secs(2)));
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let value = f.host.poll_rebind(&token).unwrap_or_else(|error| {
            panic!("publication fixture lost its original transition: {error}")
        });
        match value {
            HostRebindPoll::Retiring => {
                assert_eq!(
                    f.host.transition.as_ref().unwrap().phase,
                    HostRebindPhase::Retiring,
                    "unexpected retirement observation {value:?}"
                );
                break;
            }
            HostRebindPoll::Validating | HostRebindPoll::Releasing { .. } => {}
            _ => panic!("publication fixture failed before outgoing retirement: {value:?}"),
        }
        assert!(
            Instant::now() < deadline,
            "outgoing retirement timed out: {value:?}"
        );
        thread::sleep(Duration::from_millis(2));
    }
    assert!(f.host.transition.as_ref().unwrap().released);
    let root = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .facts
        .root
        .clone()
        .unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    loop {
        let value = f.host.poll_rebind(&token).unwrap_or_else(|error| {
            panic!("publication fixture lost its retained transition: {error}")
        });
        match value {
            HostRebindPoll::Failed {
                phase: HostRebindPhase::Publishing,
                ..
            } => break,
            HostRebindPoll::Retiring => {
                assert!(
                    matches!(
                        f.host.transition.as_ref().unwrap().phase,
                        HostRebindPhase::Retiring | HostRebindPhase::Publishing
                    ),
                    "unexpected cleanup phase {value:?}"
                );
            }
            _ => panic!(
                "publication fixture did not reach its intended filesystem failure: {value:?}"
            ),
        }
        assert!(
            Instant::now() < deadline,
            "publication failure timed out: {value:?}"
        );
        thread::sleep(Duration::from_millis(2));
    }
    (token, root)
}
fn actual_recovery(
    f: &mut Fixture,
    failed: &HostTransition,
    target: Option<WorkspaceKey>,
) -> HostTransition {
    recover_after_actual_cleanup(f, failed, target)
        .unwrap_or_else(|error| panic!("actual recovery fixture refused: {error}"))
}
fn actual_recovery_guard(
    host: &LocalBackendHost,
    failed: &HostTransition,
    target: Option<&WorkspaceKey>,
) -> Result<(Instant, TargetFacts), String> {
    host.check_transition(failed)
        .map_err(|error| error.to_string())?;
    let state = host.transition.as_ref().expect("checked original failure");
    if state.phase != HostRebindPhase::Failed
        || state
            .failure
            .as_ref()
            .is_none_or(|(phase, _)| *phase != HostRebindPhase::Publishing)
        || !state.released
        || !state.committed
        || state.cancel_requested
        || host.worker.is_some()
        || host.retirement_error.is_some()
        || host.candidate_cleanup.is_some()
        || state.validation_retirement_error.is_some()
        || state
            .candidate
            .as_ref()
            .is_none_or(|candidate| candidate.retirement_error.is_some())
    {
        return Err(format!(
            "ineligible original failure/cleanup: phase={:?}, failure={:?}, released={}, outgoing_owned={}, outgoing_error={:?}, validation_error={:?}",
            state.phase,
            state.failure,
            state.released,
            host.worker.is_some(),
            host.retirement_error,
            state.validation_retirement_error
        ));
    }
    match (&failed.source.workspace, &state.preparation, &state.command) {
        (Some(_), Some(preparation), Some(commit)) => {
            if Some(&preparation.token.service) != failed.source.service.as_ref()
                || commit.id().service != preparation.token.service
                || !state
                    .original_commands
                    .iter()
                    .any(|original| original.id() == commit.id())
                || !matches!(
                    commit.try_poll().map_err(|error| error.to_string())?,
                    RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
                )
                || state.progress.as_ref().is_none_or(|progress| {
                    !progress.pending.is_empty()
                        || !progress.failures.is_empty()
                        || progress.released.len() != preparation.leases.len()
                        || preparation
                            .leases
                            .iter()
                            .any(|lease| !progress.released.contains(lease))
                })
            {
                return Err("original successful release provenance is incomplete".into());
            }
        }
        (None, None, None) if failed.source.service.is_none() && host.backend.is_none() => {}
        _ => return Err("original release/source provenance changed".into()),
    }
    let deadline = state
        .deadline
        .ok_or("missing original retirement deadline")?;
    let adopted = read_pair(&host.paths, &host.generation, &host.backend_id)
        .map_err(|error| error.to_string())?;
    let facts = target_facts(&adopted, target).map_err(|error| error.to_string())?;
    Ok((deadline, facts))
}
fn recover_after_actual_cleanup(
    f: &mut Fixture,
    failed: &HostTransition,
    target: Option<WorkspaceKey>,
) -> Result<HostTransition, String> {
    let (deadline, facts) = actual_recovery_guard(&f.host, failed, target.as_ref())?;
    let state = f
        .host
        .transition
        .as_ref()
        .expect("eligible failed transition");
    let original_failure = format!("{:?}", state.failure);
    let original_progress = format!("{:?}", state.progress);
    let candidate = state
        .candidate
        .as_ref()
        .expect("owned failed candidate")
        .binding();
    let commands: Vec<_> = state
        .original_commands
        .iter()
        .map(|request| request.id().clone())
        .collect();
    let queries: Vec<_> = state
        .original_queries
        .iter()
        .map(|request| request.id().clone())
        .collect();
    loop {
        let (current_deadline, current_facts) =
            actual_recovery_guard(&f.host, failed, target.as_ref())?;
        let state = f
            .host
            .transition
            .as_ref()
            .expect("rechecked original failure");
        let current_candidate = state.candidate.as_ref().expect("rechecked candidate");
        if current_deadline != deadline
            || current_facts != facts
            || current_candidate.binding() != candidate
            || format!("{:?}", state.failure) != original_failure
            || format!("{:?}", state.progress) != original_progress
            || state
                .original_commands
                .iter()
                .map(|request| request.id().clone())
                .collect::<Vec<_>>()
                != commands
            || state
                .original_queries
                .iter()
                .map(|request| request.id().clone())
                .collect::<Vec<_>>()
                != queries
        {
            return Err(
                "original target, deadline, candidate or release evidence changed during cleanup"
                    .into(),
            );
        }
        if state.validation.is_none() && current_candidate.worker.is_none() {
            break;
        }
        if Instant::now() >= deadline {
            return Err("proven candidate/validation cleanup missed the original deadline".into());
        }
        let value = f
            .host
            .poll_rebind(failed)
            .map_err(|error| error.to_string())?;
        if !matches!(
            value,
            HostRebindPoll::Failed {
                phase: HostRebindPhase::Publishing,
                ..
            }
        ) {
            return Err(format!(
                "original publication failure changed while joining cleanup: {value:?}"
            ));
        }
        thread::sleep(Duration::from_millis(2));
    }
    f.host
        .recover_rebind(failed, target, Duration::from_secs(2))
        .map_err(|error| {
            format!("one-shot recovery admission failed after proven cleanup: {error}")
        })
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
            minipi_api::requests::RetainedOutcome::Command(Ok(_))
        )))
    ));
    let stale = f
        .host
        .handle()
        .unwrap()
        .command(Command::ReleaseSession { lease })
        .unwrap();
    assert!(
        matches!(stale.wait_timeout(Duration::from_secs(2)).unwrap(), RequestPoll::Ready(Err(error)) if error.code == minipi_api::ErrorCode::StaleService)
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
                Ok(minipi_agent_protocol::ModelCatalog {
                    models: vec![],
                    capabilities: vec![],
                    default: minipi_agent_protocol::ModelDefaults {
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
    let key = minipi_api::SessionKey {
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

mod configured_root_policy {
    use super::{
        Duration, HostRebindPoll, LocalBackendHost, Query, QueryResult, RequestPoll,
        actual_publication_failure, actual_recovery, fixture, observe, switch,
    };
    use crate::persistence::DraftStore;

    #[test]
    fn configured_none_candidates_cancel_publish_and_recover_keep_raw_policy() {
        let mut f = fixture(false);
        let sessions = f._dir.path().join("exact-session-directory");
        std::fs::create_dir(&sessions).unwrap();
        f.host = LocalBackendHost::open_published_with_session_root_override(
            &f.metadata,
            None,
            Some(sessions.clone()),
            crate::app::RuntimeDependencies::default(),
        )
        .unwrap();
        assert!(f.host.handle().is_none());
        assert!(f.host.worker.is_none());
        let source = f.host.binding();
        let cancelled = f.host.prepare_rebind(&source, Some(f.a.clone())).unwrap();
        assert_eq!(
            f.host
                .transition
                .as_ref()
                .unwrap()
                .candidate
                .as_ref()
                .unwrap()
                .session_root_override
                .as_ref(),
            Some(&sessions)
        );
        f.host.cancel_rebind(&cancelled).unwrap();
        observe(&mut f.host, &cancelled, |p| {
            matches!(p, HostRebindPoll::Cancelled)
        });
        assert_eq!(f.host.binding(), source);
        for target in [
            Some(f.a.clone()),
            Some(f.b.clone()),
            None,
            Some(f.a.clone()),
        ] {
            switch(&mut f.host, target.clone());
            assert_eq!(f.host.session_root_override.as_ref(), Some(&sessions));
            if let Some(workspace) = target {
                let root = f
                    .host
                    .transition
                    .as_ref()
                    .unwrap()
                    .facts
                    .root
                    .as_ref()
                    .unwrap();
                let bytes = format!(
                    "{{\"type\":\"session\",\"version\":3,\"id\":\"policy-header\",\"cwd\":{}}}\n",
                    serde_json::to_string(root).unwrap()
                );
                let path = sessions.join("policy.jsonl");
                std::fs::write(&path, &bytes).unwrap();
                let request = f
                    .host
                    .handle()
                    .unwrap()
                    .query(Query::DiscoverSessions {
                        workspace: workspace.clone(),
                    })
                    .unwrap();
                let RequestPoll::Ready(Ok(QueryResult::Sessions(records))) =
                    request.wait_timeout(Duration::from_secs(2)).unwrap()
                else {
                    panic!("isolated discovery failed");
                };
                assert_eq!(records.len(), 1);
                assert_eq!(records[0].key.workspace, workspace);
                assert_eq!(records[0].summary.session_file.as_ref(), Some(&path));
                assert_eq!(std::fs::read(path).unwrap(), bytes.as_bytes());
            } else {
                assert!(f.host.handle().is_none() && f.host.worker.is_none());
            }
        }
        let (failed, root) = actual_publication_failure(&mut f);
        std::fs::create_dir(&root).unwrap();
        let recovery_target = Some(f.b.clone());
        let recovery = actual_recovery(&mut f, &failed, recovery_target);
        observe(&mut f.host, &recovery, |p| {
            matches!(p, HostRebindPoll::Rebound(_))
        });
        assert_eq!(f.host.session_root_override.as_ref(), Some(&sessions));
        assert_eq!(f.host.workspace(), Some(&f.b));
        f.host.shutdown(Duration::from_secs(2)).unwrap();
        let mut default = LocalBackendHost::open(
            &f.metadata,
            &DraftStore::for_metadata_path(f.metadata.path()),
            None,
            crate::app::RuntimeDependencies::default(),
        )
        .unwrap();
        assert!(default.session_root_override.is_none());
        assert!(default.handle().is_none() && default.worker.is_none());
        for target in [Some(f.a.clone()), Some(f.b.clone()), None] {
            switch(&mut default, target.clone());
            assert!(default.session_root_override.is_none());
            assert_eq!(default.workspace(), target.as_ref());
        }
        default.shutdown(Duration::from_secs(2)).unwrap();
    }
}

fn controlled_host_fixture() -> SteppedFixture {
    let (mut f, step, runtime, trace, release) = stepped_fixture();
    f.host.factory = Some(Arc::new(|paths, adopted, target| {
        LocalBackendHost::compose_with(
            paths,
            adopted,
            target,
            |service, root| {
                RuntimeService::with_runtime(
                    service,
                    ControlledRuntime {
                        trace: Arc::new(std::sync::Mutex::new(RuntimeTrace::default())),
                        stop_gate: Arc::new(std::sync::Mutex::new(None)),
                    },
                    crate::sessions::service::WorkerSpawner::threaded(),
                    root.join("isolated-sessions"),
                )
            },
            Arc::new(|_| {
                Ok(minipi_agent_protocol::ModelCatalog {
                    models: vec![],
                    capabilities: vec![],
                    default: minipi_agent_protocol::ModelDefaults {
                        model: None,
                        thinking: None,
                    },
                })
            }),
        )
    }));
    (f, step, runtime, trace, release)
}

fn controlled_attach(f: &mut Fixture, step: &Stepper, name: &str) {
    let key = minipi_api::SessionKey {
        workspace: f.a.clone(),
        session: crate::domain::SessionId::new(name),
    };
    let handle = f.host.handle().unwrap();
    let open = handle
        .command(Command::OpenSession {
            session: key.clone(),
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        step.run_jobs();
        step.pump();
        match open.try_poll().unwrap() {
            RequestPoll::Ready(Ok(CommandResult::SessionOpened(_))) => break,
            RequestPoll::Ready(Err(error)) => panic!("controlled opening failed: {error}"),
            RequestPoll::Pending => {}
            other => panic!("unexpected original opening result {other:?}"),
        }
        assert!(Instant::now() < deadline);
        thread::yield_now();
    }
    let rename = handle
        .command(Command::RenameSession {
            session: key.clone(),
            name: "controlled".into(),
        })
        .unwrap();
    step.pump();
    assert!(
        matches!(rename.try_poll().unwrap(), RequestPoll::Ready(Err(error))
        if error.code == minipi_api::ErrorCode::Starting)
    );
    loop {
        step.run_jobs();
        let query = handle
            .query(Query::Session {
                session: key.clone(),
            })
            .unwrap();
        step.pump();
        if matches!(query.try_poll().unwrap(), RequestPoll::Ready(Ok(QueryResult::Session(s)))
            if s.generation.is_some() && !s.settings.pending && s.settings.failure.is_none())
        {
            break;
        }
        assert!(Instant::now() < deadline);
        thread::yield_now();
    }
    // Physically return queued poll/start jobs before any release capture.
    step.run_jobs();
}

fn controlled_approved(
    f: &mut Fixture,
    step: &Stepper,
    target: Option<WorkspaceKey>,
) -> HostTransition {
    step.run_jobs();
    let token = f.host.prepare_rebind(&f.host.binding(), target).unwrap();
    assert!(matches!(
        step.poll(&mut f.host, &token),
        HostRebindPoll::Prepared(_)
    ));
    f.host.approve_rebind(&token).unwrap();
    assert!(matches!(
        step.poll(&mut f.host, &token),
        HostRebindPoll::Approved(_)
    ));
    token
}

fn controlled_commit_admission(
    f: &mut Fixture,
    step: &Stepper,
    token: &HostTransition,
    timeout: Duration,
) {
    f.host.commit_rebind(token, timeout).unwrap();
    assert!(matches!(
        step.poll(&mut f.host, token),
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
        assert!(
            Instant::now() < deadline,
            "actual source validation did not finish"
        );
        thread::yield_now();
    }
    assert!(matches!(
        f.host.poll_rebind(token).unwrap(),
        HostRebindPoll::Releasing { .. }
    ));
    step.pump();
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
        RequestPoll::Pending
    ));
}

fn controlled_release_result(
    f: &mut Fixture,
    step: &Stepper,
    token: &HostTransition,
) -> HostRebindPoll {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        step.run_jobs();
        step.pump();
        let value = f.host.poll_rebind(token).unwrap();
        match value {
            HostRebindPoll::Retiring | HostRebindPoll::Failed { .. } => {
                // Drain the last registered poll physically. Retirement's real
                // receiver must still claim its result; queue emptiness is no proof.
                step.run_jobs();
                return value;
            }
            HostRebindPoll::Releasing { .. } => {}
            _ => panic!("unexpected original release observation {value:?}"),
        }
        assert!(
            Instant::now() < deadline,
            "original release did not settle {value:?}"
        );
        thread::yield_now();
    }
}

fn controlled_retirement_phase(
    f: &mut Fixture,
    step: &Stepper,
    timeout: Duration,
) -> HostTransition {
    let token = controlled_approved(f, step, None);
    controlled_commit_admission(f, step, &token, timeout);
    let value = controlled_release_result(f, step, &token);
    assert!(matches!(value, HostRebindPoll::Retiring), "{value:?}");
    assert_eq!(
        f.host.transition.as_ref().unwrap().phase,
        HostRebindPhase::Retiring
    );
    assert!(f.host.transition.as_ref().unwrap().released);
    token
}

fn controlled_publication_failure(f: &mut Fixture, step: &Stepper) -> (HostTransition, PathBuf) {
    let token = controlled_approved(f, step, Some(f.b.clone()));
    controlled_commit_admission(f, step, &token, Duration::from_secs(2));
    let value = controlled_release_result(f, step, &token);
    assert!(matches!(value, HostRebindPoll::Retiring), "{value:?}");
    assert!(f.host.transition.as_ref().unwrap().released);
    let root = f
        .host
        .transition
        .as_ref()
        .unwrap()
        .facts
        .root
        .clone()
        .unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    observe(&mut f.host, &token, |value| {
        matches!(
            value,
            HostRebindPoll::Failed {
                phase: HostRebindPhase::Publishing,
                ..
            }
        )
    });
    assert!(f.host.worker.is_none());
    (token, root)
}

fn controlled_held_poll(
    step: &Stepper,
    trace: &Arc<std::sync::Mutex<RuntimeTrace>>,
) -> JoinHandle<()> {
    trace.lock().unwrap().hold_poll = true;
    let job = step
        .jobs
        .lock()
        .unwrap()
        .pop_front()
        .expect("actual queued poll");
    let worker = thread::spawn(job);
    let deadline = Instant::now() + Duration::from_secs(1);
    while !trace.lock().unwrap().poll_started {
        assert!(Instant::now() < deadline, "real poll did not enter");
        thread::yield_now();
    }
    worker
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
        if error.code == minipi_api::ErrorCode::Busy)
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
        if error.code == minipi_api::ErrorCode::Busy)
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
        if error.code == minipi_api::ErrorCode::Busy)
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
        if error.code == minipi_api::ErrorCode::Busy)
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
            minipi_api::ErrorCode::DeadlineExceeded
        );
        assert_eq!(
            progress.failures[0].resource.as_deref(),
            Some(&minipi_api::identity::ResourceKey::Session(
                preparation.leases[0].session.clone()
            ))
        );
        assert_eq!(trace.lock().unwrap().stops, usize::from(!queued_expiry));
        assert!(
            matches!(commit.try_poll().unwrap(), RequestPoll::Ready(Err(error))
            if error.code == minipi_api::ErrorCode::PartialTeardown)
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
