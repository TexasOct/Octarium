use std::time::Duration;

use octarium_api::{Backend, BackendError, Command, CommandResult, ErrorCode};
use octarium_logging::{LogContext, LogScope, OperationOrigin};

use super::*;
use crate::controller::typed_client::tests::CommandBackend;

#[gpui_kit::test]
fn restore_batch_uses_original_receipts_keeps_retry_origin_and_excludes_manual_opens(
    cx: &mut gpui_kit::TestAppContext,
) {
    let logs = tempfile::tempdir().unwrap();
    let guard = octarium_logging::start(
        octarium_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    let backend = CommandBackend::new(1);
    let (probe, cx) = probe_with_backend(cx, backend.clone(), backend.workspace.clone());
    // Occupy real admission; no observer/receipt for this unrelated request.
    let blocker = backend
        .command(Command::OpenSession {
            session: backend.session("PRIVATE_blocker"),
        })
        .unwrap();
    let restore = |id: &str| {
        let mut seed = summary(id);
        seed.workspace_root = probe._session_root.path().to_path_buf();
        seed
    };
    probe.root.update_in(cx, |_, window, cx| {
        probe.controller.borrow_mut().restore_retained(
            restore("PRIVATE_success"),
            None,
            Some(LogScope::new(logger.clone(), LogContext::new())),
            window,
            cx,
        );
    });
    assert_eq!(
        backend.command_scopes.lock().unwrap().last(),
        Some(&Some(OperationOrigin::Restore))
    );
    let occupied = backend.next();
    assert_eq!(occupied.completion.id(), blocker.id());
    // No ambient scope remains; the deferred opening must retain its own.
    assert!(LogScope::capture().is_none());
    drain_all(&probe, cx);
    assert_eq!(
        backend.command_scopes.lock().unwrap().last(),
        Some(&Some(OperationOrigin::Restore))
    );
    let successful = backend.next();
    // A manual open during this unsealed restoration batch must stay interactive.
    open(&probe, cx, "PRIVATE_manual");
    assert_eq!(backend.command_scopes.lock().unwrap().last(), Some(&None));
    let manual = backend.next();
    manual
        .completion
        .complete(Ok(CommandResult::SessionOpened(
            backend.session("PRIVATE_manual"),
        )))
        .unwrap();
    drain_all(&probe, cx);
    for id in [
        "PRIVATE_failure",
        "PRIVATE_invalid_receipt",
        "PRIVATE_abandoned",
    ] {
        probe.root.update_in(cx, |_, window, cx| {
            probe.controller.borrow_mut().restore_retained(
                restore(id),
                None,
                Some(LogScope::new(logger.clone(), LogContext::new())),
                window,
                cx,
            );
        });
        let admitted = backend.next();
        if id == "PRIVATE_failure" {
            admitted
                .completion
                .complete(Err(BackendError::new(
                    ErrorCode::ReadFailed,
                    "PRIVATE_error",
                )))
                .unwrap();
            drain_all(&probe, cx);
        } else if id == "PRIVATE_invalid_receipt" {
            admitted
                .completion
                .complete(Ok(CommandResult::SessionOpened(
                    backend.session("PRIVATE_wrong_owner"),
                )))
                .unwrap();
            drain_all(&probe, cx);
        } else {
            probe
                .controller
                .borrow_mut()
                .remove_closed(&SessionId::new(id));
            // Reopen the same logical ID with a new token before the late old
            // receipt; neither the old success nor manual replacement enters the batch.
            open(&probe, cx, id);
            let replacement = backend.next();
            // Retired receipt must not count again, or get attributed to a replacement.
            admitted
                .completion
                .complete(Ok(CommandResult::SessionOpened(backend.session(id))))
                .unwrap();
            replacement
                .completion
                .complete(Ok(CommandResult::SessionOpened(backend.session(id))))
                .unwrap();
            drain_all(&probe, cx);
        }
    }
    probe.controller.borrow_mut().seal_restore_logging();
    assert!(
        probe.controller.borrow().restore_batch.is_some(),
        "panel creation and unrelated receipts cannot finish restore"
    );
    successful
        .completion
        .complete(Ok(CommandResult::SessionOpened(
            backend.session("PRIVATE_success"),
        )))
        .unwrap();
    drain_all(&probe, cx);
    assert!(probe.controller.borrow().restore_batch.is_none());
    assert!(
        !probe.controller.borrow().initial_sessions_ready(),
        "summary does not assert hydration"
    );
    probe.controller.borrow_mut().seal_restore_logging();
    drain_all(&probe, cx);
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
    let mut records = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        if entry.path().extension().is_some_and(|ext| ext == "jsonl") {
            let data = std::fs::read_to_string(entry.path()).unwrap();
            assert!(!data.contains("PRIVATE"));
            records.extend(
                data.lines()
                    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
            );
        }
    }
    let records: Vec<_> = records
        .iter()
        .filter(|r| r["event"] == "workspace.sessions.restore.summary")
        .collect();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["level"], "INFO");
    assert_eq!(records[0]["fields"]["total"], 4);
    assert_eq!(records[0]["fields"]["opened"], 1);
    assert_eq!(records[0]["fields"]["failed"], 1);
    assert_eq!(records[0]["fields"]["abandoned"], 2);
    assert_eq!(records[0]["fields"]["attempts_observed"], false);
    assert_eq!(records[0]["fields"]["boundary"], "backend_open_receipt");
}

#[test]
fn final_owner_drop_reports_unobserved_original_as_abandoned_not_success() {
    let logs = tempfile::tempdir().unwrap();
    let guard = octarium_logging::start(
        octarium_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let directory = guard.logger().directory().unwrap().to_path_buf();
    let backend = CommandBackend::new(1);
    let mut controller =
        SessionController::from_backend(backend.clone(), backend.workspace.clone(), None).unwrap();
    controller.begin_restore_logging(LogScope::new(guard.logger(), LogContext::new()));
    controller.register_restore_open(&SessionId::new("PRIVATE_pending"), 8);
    drop(controller);
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
    let records: Vec<serde_json::Value> = std::fs::read_dir(directory)
        .unwrap()
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
        .flat_map(|entry| {
            std::fs::read_to_string(entry.path())
                .unwrap()
                .lines()
                .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
                .collect::<Vec<_>>()
        })
        .collect();
    let summary = records
        .iter()
        .find(|r| r["event"] == "workspace.sessions.restore.summary")
        .unwrap();
    assert_eq!(summary["fields"]["opened"], 0);
    assert_eq!(summary["fields"]["abandoned"], 1);
}
