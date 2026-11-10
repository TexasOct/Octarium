//! In-pass controls observe actual emission attempts independently of sink admission.
use super::*;

#[gpui_kit::test]
fn diagnostic_capture_boundary_keeps_one_owned_generation_and_aborts_invalid_pass(
    cx: &mut TestAppContext,
) {
    for boundary in ["acquired", "owner_returned", "features_read"] {
        for action in ["reconfigure", "end", "expire"] {
            let (root, _, _, mut visual) = mounted_native_app(cx, ClosingBackend::new(false), None);
            let directory = tempfile::tempdir().unwrap();
            let guard = octarium_logging::start(
                octarium_logging::LoggingOptions::new()
                    .with_directory(directory.path())
                    .unwrap()
                    .with_filter("octarium=debug")
                    .unwrap()
                    .with_stderr(false),
            )
            .unwrap();
            let logger = guard.logger();
            logger
                .start_diagnostic(
                    octarium_logging::DiagnosticOptions::new(&[
                        octarium_logging::DiagnosticScope::Workspace,
                        octarium_logging::DiagnosticScope::FilesAndTerminal,
                        octarium_logging::DiagnosticScope::Sessions,
                    ])
                    .unwrap()
                    .with_duration(std::time::Duration::from_millis(if action == "expire" {
                        100
                    } else {
                        60000
                    }))
                    .unwrap(),
                )
                .unwrap();
            let original = logger.diagnostic_observation();
            let fired = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let once = fired.clone();
            root.update(&mut visual, |root, _| {
                root.set_logger(Some(logger.clone()));
                root.diagnostic_attempts.borrow_mut().clear();
                root.diagnostic_capture = None;
                root.diagnostic_boundary = Some(Box::new(move |point, logger, _| {
                    if point == boundary && !once.swap(true, std::sync::atomic::Ordering::AcqRel) {
                        match action {
                            "reconfigure" => logger
                                .start_diagnostic(
                                    octarium_logging::DiagnosticOptions::new(&[
                                        octarium_logging::DiagnosticScope::FilesAndTerminal,
                                    ])
                                    .unwrap(),
                                )
                                .unwrap(),
                            "end" => logger.end_diagnostic(),
                            _ => std::thread::sleep(std::time::Duration::from_millis(110)),
                        }
                    }
                }));
            });
            root.update(&mut visual, |root, cx| root.poll_diagnostic_capture(cx));
            assert!(fired.load(std::sync::atomic::Ordering::Acquire));
            root.read_with(&visual, |root, _| {
                assert_eq!(
                    root.diagnostic_capture.as_ref().unwrap().generation,
                    original.generation()
                )
            });
            root.read_with(&visual, |root, _| {
                let attempts = root.diagnostic_attempts.borrow();
                assert!(
                    !attempts
                        .iter()
                        .any(|(name, _)| *name == "diagnostic.features.snapshot"),
                    "invalid pass emitted features at {boundary}/{action}"
                );
                for (_, context) in attempts.iter() {
                    assert_eq!(
                        serde_json::to_value(context).unwrap(),
                        serde_json::to_value(original.context()).unwrap()
                    );
                }
                if boundary == "acquired" {
                    assert!(attempts.is_empty());
                }
            });
            if action == "reconfigure" {
                let next = logger.diagnostic_observation();
                assert_ne!(next.generation(), original.generation());
                root.update(&mut visual, |root, cx| {
                    root.diagnostic_attempts.borrow_mut().clear();
                    root.poll_diagnostic_capture(cx);
                    root.poll_diagnostic_capture(cx);
                });
                root.read_with(&visual, |root, _| {
                    let attempts = root.diagnostic_attempts.borrow();
                    assert_eq!(
                        attempts
                            .iter()
                            .filter(|(name, _)| *name == "diagnostic.features.snapshot")
                            .count(),
                        1
                    );
                    for (_, context) in attempts.iter() {
                        assert_eq!(
                            serde_json::to_value(context).unwrap(),
                            serde_json::to_value(next.context()).unwrap()
                        );
                    }
                });
            }
            assert!(
                guard
                    .shutdown(std::time::Duration::from_millis(500))
                    .is_completed()
            );
        }
    }
}
