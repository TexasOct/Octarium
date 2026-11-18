use std::{
    io::{self, Write},
    sync::mpsc,
    time::{Duration, Instant},
};

use super::*;

#[test]
fn actual_guard_timeout_returns_without_joining_a_blocked_writer() {
    struct Blocked {
        entered: Option<mpsc::Sender<()>>,
        release: mpsc::Receiver<()>,
    }
    impl Write for Blocked {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if let Some(entered) = self.entered.take() {
                entered.send(()).unwrap();
                self.release.recv().unwrap();
            }
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let guard = start_with_stderr(
        LoggingOptions::new().with_files(false),
        Blocked {
            entered: Some(entered_tx),
            release: release_rx,
        },
    )
    .unwrap();
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let logger = guard.logger();
    for _ in 0..10 {
        logger.emit(&STARTED, &LogContext::new(), |_| {});
    }
    let start = Instant::now();
    let report = guard.shutdown(Duration::from_millis(20));
    release_tx.send(()).unwrap();
    assert!(start.elapsed() < Duration::from_secs(1));
    assert!(!report.is_completed());
    assert_eq!(report.health().stderr().in_flight(), 1);
    assert!(report.health().stderr().abandoned() > 0);
    assert_eq!(
        logger.emit(&STARTED, &LogContext::new(), |_| panic!("closed")),
        EmitOutcome::Closed
    );
}

#[test]
fn final_manifest_does_not_hide_a_stderr_shutdown_timeout() {
    struct Blocked {
        entered: Option<mpsc::Sender<()>>,
        release: mpsc::Receiver<()>,
    }
    impl Write for Blocked {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if let Some(entered) = self.entered.take() {
                entered.send(()).unwrap();
                self.release.recv().unwrap();
            }
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let root = tempfile::tempdir().unwrap();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let guard = start_with_stderr(
        LoggingOptions::new().with_directory(root.path()).unwrap(),
        Blocked {
            entered: Some(entered_tx),
            release: release_rx,
        },
    )
    .unwrap();
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let shared = guard.logger.shared.clone();
    let path = guard.logger().directory().unwrap().join("run.json");
    let report = guard.shutdown(Duration::from_millis(40));
    release_tx.send(()).unwrap();
    assert!(!report.is_completed());
    let until = Instant::now() + Duration::from_secs(2);
    while !shared.files.done.load(Ordering::Acquire) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(1));
    }
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(manifest["shutdown_timed_out"], true);
    assert_eq!(manifest["all_outputs_complete"], false);
    assert_eq!(manifest["health"]["files_text"]["status"], "closed");
}

#[test]
fn no_output_admission_is_never_reported_as_submitted() {
    let guard = start(LoggingOptions::new().with_files(false).with_stderr(false)).unwrap();
    assert_eq!(
        guard.logger().emit(&STARTED, &LogContext::new(), |_| {}),
        EmitOutcome::NotAccepted
    );
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
}

#[test]
fn advisory_coalescing_is_bounded_and_flushes_a_safe_summary() {
    static ADVISORY: EventSpec = EventSpec::new(
        "octarium::runtime",
        Level::Warn,
        "runtime.input.malformed",
        "Malformed input ignored",
        &[],
    )
    .with_advisory_limit();
    struct BlockedMemory {
        entered: Option<mpsc::Sender<()>>,
        release: mpsc::Receiver<()>,
        output: Arc<Mutex<Vec<u8>>>,
    }
    impl Write for BlockedMemory {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if let Some(entered) = self.entered.take() {
                entered.send(()).unwrap();
                self.release.recv().unwrap();
            }
            self.output.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let output = Arc::new(Mutex::new(Vec::new()));
    let guard = start_with_stderr(
        LoggingOptions::new().with_files(false),
        BlockedMemory {
            entered: Some(entered_tx),
            release: release_rx,
            output: output.clone(),
        },
    )
    .unwrap();
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let logger = guard.logger();
    assert_eq!(
        logger.emit(&ADVISORY, &LogContext::new(), |_| {}),
        EmitOutcome::Submitted
    );
    for _ in 0..50 {
        assert_eq!(
            logger.emit(&ADVISORY, &LogContext::new(), |_| panic!(
                "suppressed constructor"
            )),
            EmitOutcome::Suppressed
        );
    }
    assert_eq!(logger.health().suppressed(), 50);
    // Queue the summary while the writer is deliberately blocked, then release
    // it. This tests real summary rendering without assuming lossless admission.
    logger.shared.report_advisories(true);
    release_tx.send(()).unwrap();
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
    let bytes = output.lock().unwrap().clone();
    let text = String::from_utf8(bytes).unwrap();
    let summary = text
        .lines()
        .find(|line| line.contains("event=logging.advisory.suppressed"))
        .unwrap();
    assert!(summary.contains("count=50"));
}

#[test]
fn stderr_color_never_changes_persistent_plain_renderings() {
    use std::sync::{Arc, Mutex};
    struct Memory(Arc<Mutex<Vec<u8>>>);
    impl Write for Memory {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    static EVENT: EventSpec = EventSpec::new(
        "octarium::app",
        Level::Info,
        "color.composed",
        "Safe color route",
        &[],
    );
    for color in [crate::ColorChoice::Always, crate::ColorChoice::Never] {
        let root = tempfile::tempdir().unwrap();
        let output = Arc::new(Mutex::new(Vec::new()));
        let guard = start_with_stderr(
            LoggingOptions::new()
                .with_directory(root.path())
                .unwrap()
                .with_color(color),
            Memory(output.clone()),
        )
        .unwrap();
        let logger = guard.logger();
        let directory = logger.directory().unwrap().to_path_buf();
        // Wait for initial admission rather than assume the lossy facade is a delivery receipt.
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if logger.emit(&EVENT, &LogContext::new(), |_| {}) == EmitOutcome::Submitted {
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        let enabled = logger.shared.stderr_color;
        assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
        let bytes = output.lock().unwrap().clone();
        assert_eq!(bytes.contains(&27), enabled);
        for entry in std::fs::read_dir(directory).unwrap().flatten() {
            if entry
                .path()
                .extension()
                .is_some_and(|e| e == "log" || e == "jsonl")
            {
                assert!(!std::fs::read(entry.path()).unwrap().contains(&27));
            }
        }
        if color == crate::ColorChoice::Never {
            assert!(!enabled);
        }
    }
}

#[test]
fn diagnostic_observation_is_consistent_and_generation_semantics_are_explicit() {
    let root = tempfile::tempdir().unwrap();
    let guard = start(
        LoggingOptions::new()
            .with_directory(root.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    assert!(logger.diagnostic_observation().active().is_none());
    let options = DiagnosticOptions::new(&[crate::DiagnosticScope::Sessions])
        .unwrap()
        .with_duration(Duration::from_secs(1))
        .unwrap();
    logger.start_diagnostic(options.clone()).unwrap();
    let first = logger.diagnostic_observation();
    assert!(
        first
            .active()
            .unwrap()
            .scopes()
            .contains(&crate::DiagnosticScope::Sessions)
    );
    logger.start_diagnostic(options).unwrap();
    assert_eq!(
        logger.diagnostic_observation().generation(),
        first.generation()
    );
    logger.renew_diagnostic(Duration::from_secs(1)).unwrap();
    assert_eq!(
        logger.diagnostic_observation().generation(),
        first.generation()
    );
    logger
        .start_diagnostic(DiagnosticOptions::new(&[crate::DiagnosticScope::Wire]).unwrap())
        .unwrap();
    let changed = logger.diagnostic_observation();
    assert_ne!(changed.generation(), first.generation());
    assert_ne!(
        serde_json::to_value(first.context()).unwrap(),
        serde_json::to_value(changed.context()).unwrap()
    );
    assert!(!logger.diagnostic_is_current(&first));
    logger.end_diagnostic();
    assert!(logger.diagnostic_observation().active().is_none());
    logger
        .start_diagnostic(
            DiagnosticOptions::new(&[crate::DiagnosticScope::Sessions])
                .unwrap()
                .with_duration(Duration::from_secs(1))
                .unwrap(),
        )
        .unwrap();
    let last = logger.diagnostic_observation();
    assert!(last.generation() > changed.generation());
    std::thread::sleep(Duration::from_millis(1010));
    assert!(!logger.diagnostic_is_current(&last));
    assert!(logger.diagnostic_observation().active().is_none());
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
}

#[test]
fn identical_diagnostic_restart_crossing_expiry_at_start_lock_advances_generation() {
    let root = tempfile::tempdir().unwrap();
    let guard = start(
        LoggingOptions::new()
            .with_directory(root.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let options = DiagnosticOptions::new(&[crate::DiagnosticScope::Sessions]).unwrap();
    logger.start_diagnostic(options.clone()).unwrap();
    let first = logger.diagnostic_observation();
    // Model expiry precheck seeing active, followed by lock acquisition after deadline.
    // No wall-clock scheduler race: the active object deliberately remains present.
    logger.shared.expire_diagnostic();
    {
        let mut control = logger.shared.control.lock().unwrap();
        control.diagnostic.as_mut().unwrap().deadline = Instant::now() - Duration::from_millis(1);
    }
    logger.start_diagnostic_locked(options).unwrap();
    let restarted = logger.diagnostic_observation();
    assert!(restarted.generation() > first.generation());
    assert_ne!(
        serde_json::to_value(restarted.context()).unwrap(),
        serde_json::to_value(first.context()).unwrap()
    );
    assert!(logger.diagnostic_is_current(&restarted));
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
}

#[test]
fn enablement_probe_is_nonblocking_side_effect_free_and_honors_diagnostics_and_close() {
    static BASE: EventSpec = EventSpec::new(
        "octarium::app",
        Level::Info,
        "fixture.probe.base",
        "Base probe",
        &[],
    );
    static DEBUG: EventSpec = EventSpec::new(
        "octarium::app",
        Level::Debug,
        "fixture.probe.debug",
        "Debug probe",
        &[],
    );
    let guard = start_with_stderr(
        LoggingOptions::new().with_files(false).with_stderr(false),
        io::sink(),
    )
    .unwrap();
    let logger = guard.logger().clone();
    let filtered = logger.health().filtered();
    let dropped = logger.health().control_dropped();
    assert!(logger.is_enabled(&BASE));
    assert!(!logger.is_enabled(&DEBUG));
    logger
        .start_diagnostic(DiagnosticOptions::new(&[crate::DiagnosticScope::Startup]).unwrap())
        .unwrap();
    assert!(logger.is_enabled(&DEBUG));
    let lock = logger.shared.control.lock().unwrap();
    assert!(
        logger.is_enabled(&BASE),
        "base policy requires no diagnostic lock"
    );
    assert!(
        !logger.is_enabled(&DEBUG),
        "contention must not block optional work"
    );
    drop(lock);
    logger.end_diagnostic();
    assert!(!logger.is_enabled(&DEBUG));
    assert_eq!(logger.health().filtered(), filtered);
    assert_eq!(logger.health().control_dropped(), dropped);
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
    assert!(!logger.is_enabled(&BASE));
}

#[test]
fn forced_diagnostic_control_contention_reports_loss_without_replaying_attempt() {
    static SNAPSHOT: EventSpec = EventSpec::new(
        "octarium::app",
        Level::Debug,
        "fixture.snapshot",
        "Fixture snapshot",
        &[],
    );
    let guard = start_with_stderr(
        LoggingOptions::new().with_files(false).with_stderr(false),
        io::sink(),
    )
    .unwrap();
    let logger = guard.logger();
    logger
        .start_diagnostic(DiagnosticOptions::new(&[crate::DiagnosticScope::Startup]).unwrap())
        .unwrap();
    let observation = logger.diagnostic_observation();
    let mut captured = None;
    let mut attempts = 0;
    let mut pump = |observation: &crate::DiagnosticObservation| {
        if captured == Some(observation.generation()) {
            return;
        }
        captured = Some(observation.generation());
        attempts += 1;
        let _ = logger.emit(&SNAPSHOT, &observation.context(), |_| {});
    };
    let before = logger.health().control_dropped();
    let lock = logger.shared.control.lock().unwrap();
    pump(&observation);
    drop(lock);
    pump(&observation);
    drop(pump);
    assert_eq!(attempts, 1);
    assert_eq!(logger.health().control_dropped(), before + 1);
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
}
