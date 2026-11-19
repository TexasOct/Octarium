//! Final dispatch competes atomically with runtime revocation, without UI locks.
use super::*;

#[test]
fn stop_and_navigation_first_refuse_final_admission_and_exhaustion_never_wraps() {
    for stop in [false, true] {
        let fence = AdmissionFence::default();
        let admission = fence.admission().unwrap();
        // Force the vulnerable interleaving: the per-request token CAS won,
        // but the final shared fence CAS has not occurred yet.
        admission
            .state
            .compare_exchange(WAITING, ADMITTED, Ordering::AcqRel, Ordering::Acquire)
            .unwrap();
        if stop {
            fence.close();
        } else {
            fence.invalidate().unwrap();
        }
        let (original, generation) = admission.fence.as_ref().unwrap();
        assert!(
            original
                .0
                .compare_exchange(
                    *generation,
                    *generation,
                    Ordering::AcqRel,
                    Ordering::Acquire
                )
                .is_err()
        );
        let old = Admission {
            state: Arc::new(AtomicU8::new(WAITING)),
            fence: admission.fence.clone(),
        };
        assert_eq!(old.admit().unwrap_err().code, ErrorCode::StaleRevision);
        assert_eq!(old.state.load(Ordering::Acquire), WITHDRAWN);
        if stop {
            assert_eq!(
                fence.admission().err().unwrap().code,
                ErrorCode::StaleRevision
            );
        } else {
            fence.admission().unwrap().admit().unwrap();
        }
    }
    let fence = AdmissionFence::default();
    fence.0.store(u64::MAX - 1, Ordering::Release);
    let last = fence.admission().unwrap();
    fence.invalidate().unwrap();
    assert!(last.admit().is_err());
    assert!(fence.invalidate().is_err());
    assert!(fence.admission().is_err());
    assert_eq!(fence.0.load(Ordering::Acquire), u64::MAX);
}

#[test]
fn preparation_refusal_panic_and_reservation_refusal_withdraw_unused_admission() {
    let coordinator = Coordinator::new();
    for panic in [false, true] {
        let admission = Admission::default();
        let ticket = coordinator
            .create_with(backend(), admission.clone(), move || {
                if panic {
                    panic!("scripted preparation panic");
                }
                Err(error(
                    ErrorCode::InvalidInput,
                    "scripted preparation refusal",
                ))
            })
            .unwrap();
        let progress = finish(&ticket);
        assert_eq!(
            progress.error.unwrap().code,
            if panic {
                ErrorCode::UnknownOutcome
            } else {
                ErrorCode::InvalidInput
            }
        );
        assert!(!admission.is_waiting());
    }
    let permit = coordinator.reserve(backend()).unwrap();
    let admission = Admission::default();
    let error = coordinator
        .create_with(backend(), admission.clone(), || {
            panic!("busy reservation must not prepare")
        })
        .err()
        .unwrap();
    assert_eq!(error.code, ErrorCode::Busy);
    assert!(!admission.is_waiting());
    drop(permit);
}

#[test]
fn revocation_after_preparation_never_executes_and_admission_first_keeps_original_custody() {
    for stop in [false, true] {
        let executes = Arc::new(AtomicUsize::new(0));
        let calls = executes.clone();
        let peer = peer(move |request| {
            if request.name.as_str() != OPERATION_FILE_CREATE {
                return None;
            }
            let request: WireFileCreateRequest =
                serde_json::from_value(request.arguments.clone()).unwrap();
            Some(match request.action {
                WireFileCreateAction::Capture { scope, .. } => capture_reply(scope),
                WireFileCreateAction::Execute { intent, .. } => {
                    calls.fetch_add(1, Ordering::SeqCst);
                    original_reply(&receipt(intent.to_api().unwrap()))
                }
                _ => panic!("no implicit inspection"),
            })
        });
        let prepared = prepared(&peer);
        let fence = AdmissionFence::default();
        let admission = fence.admission().unwrap();
        if stop {
            fence.close();
        } else {
            fence.invalidate().unwrap();
        }
        assert_eq!(
            admission.admit().unwrap_err().code,
            ErrorCode::StaleRevision
        );
        drop(prepared);
    }

    let (entered, waiting) = mpsc::channel();
    let (release, released) = mpsc::channel();
    let released = Mutex::new(released);
    let executes = Arc::new(AtomicUsize::new(0));
    let calls = executes.clone();
    let peer = peer(move |request| {
        if request.name.as_str() != OPERATION_FILE_CREATE {
            return None;
        }
        let request: WireFileCreateRequest =
            serde_json::from_value(request.arguments.clone()).unwrap();
        Some(match request.action {
            WireFileCreateAction::Capture { scope, .. } => capture_reply(scope),
            WireFileCreateAction::Execute { intent, .. } => {
                calls.fetch_add(1, Ordering::SeqCst);
                entered.send(()).unwrap();
                released.lock().unwrap().recv().unwrap();
                original_reply(&receipt(intent.to_api().unwrap()))
            }
            _ => panic!("no replay"),
        })
    });
    let prepared = prepared(&peer);
    let coordinator = Coordinator::new();
    let fence = AdmissionFence::default();
    let admission = fence.admission().unwrap();
    let ticket = coordinator
        .create_with(backend(), admission.clone(), move || Ok((prepared, None)))
        .unwrap();
    waiting.recv_timeout(Duration::from_secs(2)).unwrap();
    fence.invalidate().unwrap();
    fence.close();
    assert!(!admission.withdraw());
    release.send(()).unwrap();
    let progress = finish(&ticket);
    assert!(progress.error.is_none());
    assert!(matches!(
        progress.observation,
        Some(FileCreateObservation::Record { record }) if matches!(record.status, FileOperationStatus::Completed { .. })
    ));
    assert_eq!(executes.load(Ordering::SeqCst), 1);
    drop((coordinator, ticket));
}
