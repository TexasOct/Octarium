use super::*;

#[gpui_kit::test]
fn logging_final_close_waits_off_frame_after_business_cleanup_and_callback_runs_once(
    cx: &mut TestAppContext,
) {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    let backend = ClosingBackend::new(false);
    let (root, host, spy, mut visual) = mounted_native_app(cx, backend, None);
    let retained = root.update(&mut visual, |root, _| root.selected.take());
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
    let entered = Arc::new(AtomicBool::new(false));
    let calls = Arc::new(AtomicUsize::new(0));
    let (release, held) = std::sync::mpsc::channel();
    let (finished, done) = std::sync::mpsc::channel();
    let entered_worker = entered.clone();
    let calls_worker = calls.clone();
    let spy_worker = spy.clone();
    let foreground = std::thread::current().id();
    root.update(&mut visual, |root, _| {
        root.set_logger(Some(logger.clone()));
        root.set_logging_shutdown(Some(Box::new(move || {
            assert_ne!(std::thread::current().id(), foreground);
            assert_eq!(spy_worker.lock().unwrap().native_retired, 1);
            calls_worker.fetch_add(1, Ordering::SeqCst);
            entered_worker.store(true, Ordering::SeqCst);
            held.recv_timeout(std::time::Duration::from_secs(2))
                .unwrap();
            let report = guard.shutdown(std::time::Duration::from_millis(500));
            finished.send(()).unwrap();
            if report.is_completed() {
                crate::LoggingShutdownStatus::Completed
            } else {
                crate::LoggingShutdownStatus::Incomplete
            }
        })));
    });
    assert!(!visual.simulate_close());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while !entered.load(Ordering::SeqCst) {
        assert!(std::time::Instant::now() < deadline);
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..20 {
            cx.background_executor.tick();
        }
        if cx.update(|cx| cx.windows().contains(&host.window())) {
            poll_native_root(&root, &mut visual);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(host.is_closing());
    assert!(!logger.health().is_closed());
    root.update(&mut visual, |root, _| {
        assert!(root.logging_shutdown_status().is_none())
    });
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(spy.lock().unwrap().native_retired, 1);
    release.send(()).unwrap();
    done.recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    while cx.update(|cx| cx.windows().contains(&host.window())) {
        assert!(std::time::Instant::now() < deadline);
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..20 {
            cx.background_executor.tick();
        }
        if cx.update(|cx| cx.windows().contains(&host.window())) {
            poll_native_root(&root, &mut visual);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(
        root.read_with(cx, |root, _| root.logging_shutdown_status()),
        Some(crate::LoggingShutdownStatus::Completed)
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(spy.lock().unwrap().native_retired, 1);
    let mut events = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "jsonl") {
            events.extend(
                std::fs::read_to_string(path)
                    .unwrap()
                    .lines()
                    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
            );
        }
    }
    assert_eq!(
        events
            .iter()
            .filter(|r| r["event"] == "app.close.completed")
            .count(),
        1
    );
    drop(retained);
}

#[gpui_kit::test]
fn logging_stalled_callback_times_out_without_reversing_business_close(cx: &mut TestAppContext) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let backend = ClosingBackend::new(false);
    let (root, host, spy, mut visual) = mounted_native_app(cx, backend, None);
    let retained = root.update(&mut visual, |root, _| root.selected.take());
    let calls = Arc::new(AtomicUsize::new(0));
    let invoked = calls.clone();
    let (release, held) = std::sync::mpsc::channel();
    let (finished, done) = std::sync::mpsc::channel();
    root.update(&mut visual, |root, _| {
        root.set_logging_shutdown(Some(Box::new(move || {
            invoked.fetch_add(1, Ordering::SeqCst);
            held.recv_timeout(std::time::Duration::from_secs(2))
                .unwrap();
            finished.send(()).unwrap();
            crate::LoggingShutdownStatus::Completed
        })))
    });
    assert!(!visual.simulate_close());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while cx.update(|cx| cx.windows().contains(&host.window())) {
        assert!(std::time::Instant::now() < deadline);
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..20 {
            cx.background_executor.tick();
        }
        if cx.update(|cx| cx.windows().contains(&host.window())) {
            poll_native_root(&root, &mut visual);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(
        root.read_with(cx, |root, _| root.logging_shutdown_status()),
        Some(crate::LoggingShutdownStatus::TimedOut)
    );
    assert_eq!(spy.lock().unwrap().native_retired, 1);
    release.send(()).unwrap();
    done.recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    drop(retained);
}

#[gpui_kit::test]
fn logging_diagnostic_control_emits_safe_current_snapshot_with_unknown_measurements(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(false);
    let (root, _, _, mut visual) = mounted_native_app(cx, backend, None);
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
    root.update(&mut visual, |root, cx| {
        root.set_logger(Some(logger.clone()));
        root.start_logging_diagnostic_with_snapshot(
            octarium_logging::DiagnosticOptions::new(&[
                octarium_logging::DiagnosticScope::UiPerformance,
                octarium_logging::DiagnosticScope::Sessions,
                octarium_logging::DiagnosticScope::FilesAndTerminal,
            ])
            .unwrap(),
            cx,
        )
        .unwrap();
    });
    let diagnostic_operation =
        serde_json::to_value(logger.diagnostic_observation().context()).unwrap();
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(
        guard
            .shutdown(std::time::Duration::from_millis(500))
            .is_completed()
    );
    let mut events = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "jsonl") {
            events.extend(
                std::fs::read_to_string(path)
                    .unwrap()
                    .lines()
                    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
            );
        }
    }
    let ui = events
        .iter()
        .find(|r| r["event"] == "diagnostic.ui_performance.snapshot")
        .unwrap();
    assert_eq!(ui["context"], diagnostic_operation);
    assert_eq!(ui["fields"]["counts_known"], false);
    assert!(ui["fields"].get("session_count").is_none());
    let sessions = events
        .iter()
        .find(|r| r["event"] == "diagnostic.sessions.snapshot")
        .unwrap();
    assert_eq!(sessions["fields"]["counts_known"], true);
    assert_eq!(sessions["fields"]["resident_count"], 0);
    assert_eq!(
        ui["context"]["operation_id"],
        sessions["context"]["operation_id"]
    );
}

#[gpui_kit::test]
fn logging_close_cancel_and_precommit_refusal_never_call_shutdown(cx: &mut TestAppContext) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    for refused in [false, true] {
        let (root, host, spy, mut visual) =
            mounted_native_app(cx, ClosingBackend::new(!refused), None);
        let calls = Arc::new(AtomicUsize::new(0));
        let invoked = calls.clone();
        root.update(&mut visual, |root, _| {
            root.set_logging_shutdown(Some(Box::new(move || {
                invoked.fetch_add(1, Ordering::SeqCst);
                crate::LoggingShutdownStatus::Completed
            })))
        });
        spy.lock().unwrap().fail_native_admission = refused;
        assert!(!visual.simulate_close());
        if !refused {
            root.update(&mut visual, |root, _| root.decide_native_close(false));
        }
        poll_native_root(&root, &mut visual);
        assert!(!host.is_closing());
        assert!(cx.update(|cx| cx.windows().contains(&host.window())));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(spy.lock().unwrap().native_retired, 0);
        assert!(root.read_with(&visual, |root, _| root.selected.is_some()));
    }
}

#[gpui_kit::test]
fn logging_environment_startup_and_ordinary_control_capture_owner_ready_and_running_not_cleanup(
    cx: &mut TestAppContext,
) {
    for attempt in 0..3 {
        if environment_diagnosis_fresh_route(cx, attempt) {
            return;
        }
    }
    panic!(
        "three fresh real environment diagnosis routes failed admission; see per-attempt health evidence"
    );
}
fn environment_diagnosis_fresh_route(cx: &mut TestAppContext, attempt: usize) -> bool {
    let logs = tempfile::tempdir().unwrap();
    let options = octarium_logging::LoggingOptions::new()
        .with_directory(logs.path())
        .unwrap()
        .with_stderr(false)
        .with_diagnostic(
            octarium_logging::DiagnosticOptions::new(&[
                octarium_logging::DiagnosticScope::Startup,
                octarium_logging::DiagnosticScope::Sessions,
                octarium_logging::DiagnosticScope::FilesAndTerminal,
            ])
            .unwrap(),
        );
    let guard = octarium_logging::start(options).unwrap();
    let logger = guard.logger();
    let health_before = serde_json::to_value(logger.health()).unwrap();
    let directory = logger.directory().unwrap().to_path_buf();
    let operation = octarium_logging::LogContext::new().with_reference(
        octarium_logging::IdentityKind::Operation,
        logger
            .reference(
                octarium_logging::IdentityKind::Operation,
                None,
                "PRIVATE_STARTUP_ORIGINAL",
            )
            .unwrap(),
    );
    let initial_diagnostic = logger.diagnostic_observation();
    let runtime = terminal_runtime();
    let (root, _host, _spy, mut visual) =
        octarium_logging::LogScope::new(logger.clone(), operation.clone()).run(|| {
            mounted_native_app_logged(
                cx,
                ClosingBackend::new(false),
                Some(runtime.clone()),
                None,
                None,
                Some(logger.clone()),
            )
        });
    mount_test_terminal(
        &root,
        &octarium_domain::workspace::WorkspaceTerminalId::new(),
        &mut visual,
    );
    logger.end_diagnostic();
    root.update(&mut visual, |root, _| {
        root.start_logging_diagnostic(
            octarium_logging::DiagnosticOptions::new(&[
                octarium_logging::DiagnosticScope::FilesAndTerminal,
            ])
            .unwrap(),
        )
        .unwrap()
    });
    for _ in 0..5 {
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..20 {
            cx.background_executor.tick();
        }
    }
    let active = logger.diagnostic_observation();
    root.update(&mut visual, |root, _| {
        root.start_logging_diagnostic(
            octarium_logging::DiagnosticOptions::new(&[
                octarium_logging::DiagnosticScope::FilesAndTerminal,
            ])
            .unwrap(),
        )
        .unwrap()
    });
    logger
        .renew_diagnostic(std::time::Duration::from_secs(60))
        .unwrap();
    for _ in 0..5 {
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..20 {
            cx.background_executor.tick();
        }
    }
    let capture_attempts =
        root.read_with(&visual, |root, _| root.diagnostic_attempts.borrow().clone());
    let health = logger.health();
    eprintln!(
        "environment diagnosis admission evidence: {:?}; observation generation={}",
        health,
        active.generation()
    );
    assert_eq!(health.invalid_fields(), 0);
    let shutdown = guard.shutdown(std::time::Duration::from_millis(500));
    assert!(shutdown.is_completed());
    let final_health = serde_json::to_value(shutdown.health()).unwrap();
    super::super::capture_verifier::save_attempt(
        &directory,
        logger.run_id(),
        "environment",
        attempt,
        &health_before,
        &final_health,
        &serde_json::json!({"initialGeneration":initial_diagnostic.generation(),"activeGeneration":active.generation()}),
    );
    super::super::capture_verifier::final_health(&final_health);
    let mut records = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        if entry
            .path()
            .extension()
            .is_some_and(|e| e == "jsonl" || e == "log")
        {
            let text = std::fs::read_to_string(entry.path()).unwrap();
            assert!(!text.contains("PRIVATE_"));
            if entry.path().extension().unwrap() == "jsonl" {
                records.extend(
                    text.lines()
                        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
                );
            }
        }
    }
    super::super::capture_verifier::validate_records(&records, logger.run_id());
    super::super::capture_verifier::attempt_counts(&records, &capture_attempts);
    let mut missing = super::super::capture_verifier::required(
        &records,
        "app.startup.ready",
        &serde_json::to_value(&operation).unwrap(),
        |record| {
            super::super::capture_verifier::check_record(
                record,
                &serde_json::to_value(&operation).unwrap(),
                &serde_json::json!({"owner_present":true,"selection_present":true,"rejected_restore_count":0,"restore_admission_error_count":0}),
            );
            assert!(record["fields"]["duration_ms"].is_u64());
        },
    );
    let initial_context = serde_json::to_value(initial_diagnostic.context()).unwrap();
    assert!(
        records
            .iter()
            .filter(|r| r["event"] == "diagnostic.startup.snapshot"
                && r["fields"]["startup_phase"] == "resolving")
            .count()
            <= 1,
        "duplicate resolving capture"
    );
    let mut startup = Vec::new();
    for record in records
        .iter()
        .filter(|r| r["event"] == "diagnostic.startup.snapshot")
    {
        assert_eq!(record["context"], initial_context);
        match record["fields"]["startup_phase"].as_str() {
            Some("resolving") => {
                assert_eq!(record["fields"]["selected_present"], false);
                assert_eq!(record["fields"]["owner_resources_known"], false);
                assert_eq!(record["fields"]["counts_known"], false);
            }
            Some("ready") => startup.push(record),
            _ => panic!("invalid present startup phase"),
        }
    }
    assert!(startup.len() <= 1);
    missing |= startup.is_empty();
    let (workspace, service) = root.read_with(&visual, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .sessions
            .read()
            .typed_client_scope()
            .map(|(workspace, service)| (workspace.clone(), service.clone()))
            .unwrap()
    });
    let service_ref = logger
        .reference(
            octarium_logging::IdentityKind::Service,
            None,
            &format!(
                "{}:{}:{}",
                service.backend.as_str().len(),
                service.backend.as_str(),
                service.epoch
            ),
        )
        .unwrap();
    for record in startup {
        super::super::capture_verifier::check_record(
            record,
            &serde_json::to_value(initial_diagnostic.context()).unwrap(),
            &serde_json::json!({"startup_phase":"ready","selected_present":true,"owner_resources_known":true,"counts_known":true}),
        );
        assert_eq!(
            record["fields"]["selected_owner_ref"],
            logger
                .reference(
                    octarium_logging::IdentityKind::Workspace,
                    Some(&service_ref),
                    workspace.workspace.as_str()
                )
                .unwrap()
                .as_str()
        );
    }
    let expected = serde_json::to_value(active.context()).unwrap();
    for record in records
        .iter()
        .filter(|r| r["event"] == "diagnostic.features.snapshot")
    {
        assert!(
            record["context"] == initial_context || record["context"] == expected,
            "unknown present diagnostic operation"
        );
        super::super::capture_verifier::check_record(
            record,
            &record["context"],
            &serde_json::json!({"files_known":true,"terminals_known":true,"file_count":0,"admitted_io_known":true,"admitted_io_count":0,"terminal_count":if record["context"]==expected{1}else{0},"terminal_running_count":if record["context"]==expected{1}else{0},"terminal_closing_count":0,"terminal_cleanup_pending_count":0}),
        );
    }
    assert!(
        records
            .iter()
            .filter(
                |r| r["event"] == "diagnostic.features.snapshot" && r["context"] == initial_context
            )
            .count()
            <= 1,
        "duplicate initial feature capture"
    );
    let feature: Vec<_> = records
        .iter()
        .filter(|r| r["event"] == "diagnostic.features.snapshot" && r["context"] == expected)
        .collect();
    assert!(feature.len() <= 1);
    missing |= feature.is_empty();
    for record in feature {
        assert_eq!(record["fields"]["terminal_count"], 1);
        assert_eq!(record["fields"]["terminal_running_count"], 1);
        assert_eq!(record["fields"]["terminal_cleanup_pending_count"], 0);
        assert_eq!(record["fields"]["terminal_closing_count"], 0);
    }
    super::super::capture_verifier::finish(missing, &health_before, &final_health)
}

#[gpui_kit::test]
fn logging_selected_root_cleanup_and_final_record_precede_shutdown_callback(
    cx: &mut TestAppContext,
) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let backend = ClosingBackend::new(false);
    let runtime = terminal_runtime();
    let (root, host, spy, mut visual) =
        mounted_native_app(cx, backend.clone(), Some(runtime.clone()));
    mount_test_terminal(
        &root,
        &octarium_domain::workspace::WorkspaceTerminalId::new(),
        &mut visual,
    );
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
    let callback_directory = directory.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let invoked = calls.clone();
    let retired = spy.clone();
    let physical = runtime.clone();
    let (send, done) = std::sync::mpsc::channel();
    root.update(&mut visual, |root, _| {
        assert!(root.selected.is_some());
        root.set_logger(Some(logger.clone()));
        root.set_logging_shutdown(Some(Box::new(move || {
            assert_eq!(retired.lock().unwrap().native_retired, 1);
            assert!(physical.reaped.load(Ordering::SeqCst));
            invoked.fetch_add(1, Ordering::SeqCst);
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(400);
            let record = loop {
                let mut found = None;
                for entry in std::fs::read_dir(&callback_directory).unwrap().flatten() {
                    if entry.path().extension().is_some_and(|e| e == "jsonl") {
                        for line in std::fs::read_to_string(entry.path()).unwrap().lines() {
                            if let Ok(record) = serde_json::from_str::<serde_json::Value>(line)
                                && record["event"] == "app.close.completed"
                            {
                                found = Some(record);
                            }
                        }
                    }
                }
                if let Some(record) = found {
                    break record;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "finalbusinessrecord before callback shutdown"
                );
                std::thread::sleep(std::time::Duration::from_millis(2));
            };
            send.send(record).unwrap();
            let report = guard.shutdown(std::time::Duration::from_millis(500));
            if report.is_completed() {
                crate::LoggingShutdownStatus::Completed
            } else {
                crate::LoggingShutdownStatus::Incomplete
            }
        })));
    });
    assert!(!visual.simulate_close());
    poll_native_root(&root, &mut visual);
    let admission_deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while backend.pending.lock().unwrap().is_empty() {
        assert!(std::time::Instant::now() < admission_deadline);
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..10 {
            cx.background_executor.tick();
        }
        poll_native_root(&root, &mut visual);
    }
    let token = backend.prepare();
    poll_native_root(&root, &mut visual);
    while backend.pending.lock().unwrap().is_empty() {
        assert!(std::time::Instant::now() < admission_deadline);
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..10 {
            cx.background_executor.tick();
        }
        poll_native_root(&root, &mut visual);
    }
    let commit = backend.next();
    assert!(
        matches!(commit.payload,Command::CommitSessionClose{token:ref actual}if actual==&token)
    );
    commit
        .completion
        .complete(Ok(CommandResult::Applied { revision: 2 }))
        .unwrap();
    for _ in 0..10 {
        poll_native_root(&root, &mut visual);
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..10 {
            cx.background_executor.tick();
        }
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(spy.lock().unwrap().native_retired, 0);
    runtime.reaped.store(true, Ordering::SeqCst);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while cx.update(|cx| cx.windows().contains(&host.window())) {
        assert!(std::time::Instant::now() < deadline);
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(2));
        for _ in 0..10 {
            cx.background_executor.tick();
        }
        if cx.update(|cx| cx.windows().contains(&host.window())) {
            poll_native_root(&root, &mut visual);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let finalrecord = done
        .recv_timeout(std::time::Duration::from_secs(1))
        .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let mut records = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        if entry.path().extension().is_some_and(|e| e == "jsonl") {
            records.extend(
                std::fs::read_to_string(entry.path())
                    .unwrap()
                    .lines()
                    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
            );
        }
    }
    let requested = records
        .iter()
        .find(|r| r["event"] == "app.close.requested")
        .unwrap();
    assert_eq!(finalrecord["context"], requested["context"]);
    assert_eq!(requested["fields"]["session_count"], 1);
    assert_eq!(requested["fields"]["terminal_count"], 1);
}

#[gpui_kit::test]
fn logging_close_decline_refusal_and_postcommit_failure_metadata_preserve_original_operation(
    cx: &mut TestAppContext,
) {
    for mode in [
        "decline",
        "admission",
        "preparation",
        "retirement",
        "early_refusal",
    ] {
        let backend = ClosingBackend::new(mode == "decline");
        let (root, host, spy, mut visual) = mounted_native_app(cx, backend.clone(), None);
        let logs = tempfile::tempdir().unwrap();
        let guard = octarium_logging::start(
            octarium_logging::LoggingOptions::new()
                .with_directory(logs.path())
                .unwrap()
                .with_filter("octarium=debug")
                .unwrap()
                .with_stderr(false),
        )
        .unwrap();
        let logger = guard.logger();
        let directory = logger.directory().unwrap().to_path_buf();
        root.update(&mut visual, |root, _| root.set_logger(Some(logger.clone())));
        spy.lock().unwrap().fail_native_admission = mode == "admission";
        spy.lock().unwrap().classified_retirement_failure = mode == "retirement";
        if mode == "early_refusal" {
            root.update(&mut visual, |root, _| root.switching = true);
        }
        let original_started = std::time::Instant::now();
        assert!(!visual.simulate_close());
        std::thread::sleep(std::time::Duration::from_millis(12));
        if mode == "decline" {
            root.update(&mut visual, |root, _| root.decide_native_close(false));
        }
        poll_native_root(&root, &mut visual);
        if mode == "preparation" {
            let preparation = backend.next();
            assert!(matches!(
                preparation.payload,
                Command::PrepareSessionCloseAtBy { .. }
            ));
            preparation
                .completion
                .complete(Err(BackendError::new(
                    ErrorCode::DeadlineExceeded,
                    "PRIVATE_PREPARATION_SENTINEL",
                )))
                .unwrap();
            poll_native_root(&root, &mut visual);
        }
        if mode == "retirement" {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            while backend.pending.lock().unwrap().is_empty() {
                assert!(std::time::Instant::now() < deadline);
                cx.background_executor
                    .advance_clock(std::time::Duration::from_millis(2));
                for _ in 0..10 {
                    cx.background_executor.tick();
                }
                poll_native_root(&root, &mut visual);
            }
            let token = backend.prepare();
            poll_native_root(&root, &mut visual);
            while backend.pending.lock().unwrap().is_empty() {
                assert!(std::time::Instant::now() < deadline);
                cx.background_executor
                    .advance_clock(std::time::Duration::from_millis(2));
                for _ in 0..10 {
                    cx.background_executor.tick();
                }
                poll_native_root(&root, &mut visual);
            }
            let commit = backend.next();
            assert!(
                matches!(commit.payload,Command::CommitSessionClose{token:ref actual}if actual==&token)
            );
            commit
                .completion
                .complete(Ok(CommandResult::Applied { revision: 2 }))
                .unwrap();
            while spy.lock().unwrap().native_retired == 0 || host.is_closing() {
                assert!(std::time::Instant::now() < deadline);
                cx.background_executor
                    .advance_clock(std::time::Duration::from_millis(2));
                for _ in 0..10 {
                    cx.background_executor.tick();
                }
                poll_native_root(&root, &mut visual);
            }
        }
        {
            assert!(!host.is_closing());
            for _ in 0..3 {
                poll_native_root(&root, &mut visual);
            }
            assert_eq!(
                spy.lock().unwrap().native_retired,
                usize::from(mode == "retirement")
            );
            assert_eq!(logger.health().invalid_fields(), 0);
            assert!(
                guard
                    .shutdown(std::time::Duration::from_millis(500))
                    .is_completed()
            );
            let mut records = Vec::new();
            for entry in std::fs::read_dir(directory).unwrap().flatten() {
                if entry.path().extension().is_some_and(|e| e == "jsonl") {
                    let text = std::fs::read_to_string(entry.path()).unwrap();
                    assert!(!text.contains("PRIVATE_"));
                    records.extend(
                        text.lines()
                            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
                    );
                }
            }
            if mode == "early_refusal" {
                assert!(!records.iter().any(|r| r["event"] == "app.close.requested"));
                let refused: Vec<_> = records
                    .iter()
                    .filter(|r| r["event"] == "app.close.disposition")
                    .collect();
                assert_eq!(refused.len(), 1);
                assert_eq!(refused[0]["fields"]["phase"], "admission");
                assert_eq!(refused[0]["fields"]["reason"], "startup_pending");
                assert_eq!(refused[0]["fields"]["effect"], "none");
                continue;
            }
            let requested = records
                .iter()
                .find(|r| r["event"] == "app.close.requested")
                .unwrap();
            let terminal = records
                .iter()
                .find(|r| {
                    r["event"]
                        == if mode == "decline" {
                            "app.close.cancelled"
                        } else if mode != "retirement" {
                            "app.close.refused"
                        } else {
                            "app.close.failed"
                        }
                })
                .unwrap();
            assert_eq!(terminal["context"], requested["context"]);
            assert_eq!(
                records
                    .iter()
                    .filter(|r| r["event"] == terminal["event"])
                    .count(),
                1
            );
            let elapsed = terminal["fields"]["duration_ms"].as_u64().unwrap();
            assert!(elapsed >= 12 && elapsed <= original_started.elapsed().as_millis() as u64);
            assert_eq!(terminal["fields"]["committed"], mode == "retirement");
            assert_eq!(
                terminal["fields"]["effect"],
                if mode == "retirement" {
                    "uncertain"
                } else {
                    "none"
                }
            );
            assert_eq!(
                terminal["fields"]["phase"],
                if mode == "decline" {
                    "decision"
                } else if mode == "admission" {
                    "admission"
                } else if mode == "preparation" {
                    "sessions"
                } else {
                    "writers"
                }
            );
            assert_eq!(
                terminal["fields"]["reason"],
                if mode == "decline" {
                    "declined"
                } else if mode == "admission" {
                    "busy"
                } else if mode == "preparation" {
                    "deadline_exceeded"
                } else {
                    "finalization_failed"
                }
            );
            if mode == "decline" {
                assert_eq!(terminal["fields"]["origin"], "user");
            }
        }
    }
}
