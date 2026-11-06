use std::{
    cell::Cell,
    sync::mpsc,
    time::{Duration, Instant},
};

use super::{CloseFlushOutcome, finalize_close_writers, spawn_writer_retirement};
use crate::client::CloseFailureReason;

struct RetirementWindow;

impl gpui_kit::Render for RetirementWindow {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        gpui_kit::div()
    }
}

#[gpui_kit::test]
fn detached_cleanup_joins_both_real_threads_after_window_and_delivery_disappear(
    cx: &mut gpui_kit::TestAppContext,
) {
    for drop_delivery in [false, true] {
        let (root, visual) = cx.add_window_view(|_, _| RetirementWindow);
        let weak = root.downgrade();
        let executor = visual.background_executor.clone();
        let mut releases = Vec::new();
        let mut workers = Vec::new();
        for _ in 0..2 {
            let (release, held) = mpsc::channel();
            let (reply, acknowledgement) = mpsc::channel();
            workers.push(Some(std::thread::spawn(move || {
                reply.send(()).unwrap();
                held.recv().unwrap();
            })));
            acknowledgement
                .recv_timeout(Duration::from_secs(1))
                .unwrap();
            releases.push(release);
        }
        let (joined, proof) = mpsc::channel();
        let mut joined = Some(joined);
        let outcome = spawn_writer_retirement(executor.clone(), move || {
            for worker in &mut workers {
                if worker
                    .as_ref()
                    .is_some_and(std::thread::JoinHandle::is_finished)
                {
                    worker.take().unwrap().join().unwrap();
                }
            }
            let retired = workers.iter().all(Option::is_none);
            if retired && let Some(joined) = joined.take() {
                joined.send(()).unwrap();
            }
            (
                Some(CloseFlushOutcome::Failed {
                    failure_reason: CloseFailureReason::DeadlineExceeded,
                    reason: "original deadline expired".into(),
                }),
                retired,
            )
        });
        // Removal follows the same policy as a failed native close. Its
        // weak delivery target is gone while both actual threads remain held.
        visual.update(|window, _| window.remove_window());
        drop(root);
        visual.run_until_parked();
        assert!(weak.upgrade().is_none());
        if !drop_delivery {
            assert_eq!(
                outcome.try_recv().unwrap(),
                CloseFlushOutcome::Failed {
                    failure_reason: CloseFailureReason::DeadlineExceeded,
                    reason: "original deadline expired".into()
                }
            );
            assert!(
                matches!(outcome.try_recv(), Err(mpsc::TryRecvError::Disconnected)),
                "terminal delivery closes after exactly one outcome while cleanup remains owned"
            );
        }
        drop(outcome);
        assert!(matches!(proof.try_recv(), Err(mpsc::TryRecvError::Empty)));
        // The application's remaining executor owner runs cleanup. No
        // view task or returned Task handle owns either original thread.
        drop(executor);
        for release in releases {
            release.send(()).unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            visual
                .background_executor
                .advance_clock(Duration::from_millis(2));
            visual.run_until_parked();
            if proof.try_recv().is_ok() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "detached task did not physically join both originals"
            );
            std::thread::yield_now();
        }
    }
}

#[test]
fn two_blocked_writers_share_one_total_deadline_and_report_both_failures() {
    let (_sender, receiver) = mpsc::channel::<()>();
    let first_deadline = Cell::new(None);
    let started = Instant::now();
    let result = finalize_close_writers(
        Duration::from_millis(40),
        |deadline| {
            first_deadline.set(Some(deadline));
            assert!(
                receiver
                    .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    .is_err()
            );
            Err("client timed out".into())
        },
        |deadline| {
            assert_eq!(Some(deadline), first_deadline.get());
            assert_eq!(
                deadline.saturating_duration_since(Instant::now()),
                Duration::ZERO
            );
            assert!(
                receiver
                    .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    .is_err()
            );
            CloseFlushOutcome::Failed {
                failure_reason: CloseFailureReason::DeadlineExceeded,
                reason: "metadata timed out".into(),
            }
        },
    );
    assert_eq!(
        result,
        CloseFlushOutcome::Failed {
            failure_reason: CloseFailureReason::Unknown,
            reason: "client timed out; metadata timed out".into()
        }
    );
    assert!(started.elapsed() < Duration::from_millis(200));
}

#[test]
fn close_failure_labels_keep_known_owner_codes_and_opaque_adapters_unknown() {
    use crate::client::{CloseFailureReason as Reason, ClosePhase};
    for (code, reason) in [
        (
            octarium_api::ErrorCode::DeadlineExceeded,
            Reason::DeadlineExceeded,
        ),
        (octarium_api::ErrorCode::WorkerFailed, Reason::WorkerFailed),
        (octarium_api::ErrorCode::Busy, Reason::Busy),
        (octarium_api::ErrorCode::Closed, Reason::Closed),
        (
            octarium_api::ErrorCode::PartialTeardown,
            Reason::PartialTeardown,
        ),
        (octarium_api::ErrorCode::StaleRevision, Reason::Superseded),
        (octarium_api::ErrorCode::ReadFailed, Reason::ReadFailed),
        (octarium_api::ErrorCode::WriteFailed, Reason::WriteFailed),
        (octarium_api::ErrorCode::Rejected, Reason::Rejected),
        (octarium_api::ErrorCode::UnknownOutcome, Reason::Unknown),
    ] {
        assert_eq!(Reason::from_backend_code(code), reason);
    }
    for spec in [
        &crate::instrumentation::CLOSE_REFUSED,
        &crate::instrumentation::CLOSE_FAILED,
    ] {
        for phase in [
            ClosePhase::Preparation,
            ClosePhase::Admission,
            ClosePhase::Files,
            ClosePhase::Sessions,
            ClosePhase::Publication,
            ClosePhase::Terminals,
            ClosePhase::Owner,
            ClosePhase::Writers,
            ClosePhase::Retirement,
        ] {
            let _ = phase.label();
            assert!(spec.validate().is_ok());
        }
    }
}
