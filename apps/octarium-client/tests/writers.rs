use std::time::{Duration, Instant};

use octarium_client::persistence::LocalClientWriter;
use octarium_store::persistence::{PersistenceCoordinator, UiMetadataStore, UiStateV3};
use octarium_ui_app::persistence::{
    CloseFlushOutcome, CloseWriter, WriterFinalization, WriterOutcome,
};

#[test]
fn real_store_failure_and_expired_deadline_remain_terminal_until_physical_join() {
    for expired in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, "not a directory").unwrap();
        let mut writer =
            PersistenceCoordinator::new(UiMetadataStore::new(blocked.join("metadata.json")));
        writer.schedule(UiStateV3::default()).unwrap();
        let deadline = if expired {
            Instant::now() - Duration::from_millis(1)
        } else {
            Instant::now() + Duration::from_secs(2)
        };
        let mut finalizer = LocalClientWriter(writer).begin_finalization(deadline);
        let limit = Instant::now() + Duration::from_secs(3);
        let mut terminal = None;
        while !finalizer.retirement_complete() {
            if let Some(outcome) = finalizer.poll() {
                if let Some(previous) = &terminal {
                    assert_eq!(previous, &outcome);
                }
                terminal = Some(outcome);
            }
            assert!(Instant::now() < limit);
            std::thread::sleep(Duration::from_millis(2));
        }
        let outcome = finalizer.poll().unwrap();
        if expired {
            assert_eq!(outcome, WriterOutcome::TimedOut);
        } else {
            assert!(matches!(outcome, WriterOutcome::Failed { .. }));
        }
        assert_eq!(finalizer.poll(), Some(outcome));
    }
}

#[gpui_kit::test]
fn app_delivery_reports_actual_store_failure_and_expiry(cx: &mut gpui_kit::TestAppContext) {
    for expired in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, "not a directory").unwrap();
        let mut writer =
            PersistenceCoordinator::new(UiMetadataStore::new(blocked.join("metadata.json")));
        writer.schedule(UiStateV3::default()).unwrap();
        let deadline = if expired {
            Instant::now() - Duration::from_millis(1)
        } else {
            Instant::now() + Duration::from_secs(2)
        };
        let result = octarium_ui_app::persistence::retire_close_writers(
            cx.background_executor.clone(),
            None::<octarium_client::persistence::LocalPreferenceWriter>,
            LocalClientWriter(writer),
            deadline,
        );
        let limit = Instant::now() + Duration::from_secs(3);
        let outcome = loop {
            cx.background_executor
                .advance_clock(Duration::from_millis(2));
            cx.run_until_parked();
            if let Ok(outcome) = result.try_recv() {
                break outcome;
            }
            assert!(Instant::now() < limit);
            std::thread::yield_now();
        };
        let CloseFlushOutcome::Failed {
            reason,
            failure_reason,
        } = outcome
        else {
            panic!("failed native writer reported success");
        };
        assert_eq!(
            failure_reason,
            if expired {
                octarium_ui_app::client::CloseFailureReason::DeadlineExceeded
            } else {
                octarium_ui_app::client::CloseFailureReason::FinalizationFailed
            }
        );
        if expired {
            assert_eq!(
                reason,
                "timed out after 2 seconds waiting for GUI metadata shutdown"
            );
        } else {
            assert!(!reason.is_empty());
            assert!(!reason.contains("timed out"));
        }
        assert!(result.try_recv().is_err());
    }
}
