//! Toolkit and theme initialization at the executable boundary.
pub(crate) fn run() {
    use octarium_desktop::instrumentation as log;
    use octarium_logging::{BuildInfo, Compilation, LogContext, LoggingOptions};
    let options = LoggingOptions::from_environment().with_build(
        BuildInfo::new(env!("CARGO_PKG_VERSION"))
            .expect("package version")
            .with_compilation(if cfg!(debug_assertions) {
                Compilation::Debug
            } else {
                Compilation::Release
            }),
    );
    // No raw initialization errors or fallback writer. Business startup remains available.
    let guard = octarium_logging::init_client(options).ok();
    let logger = guard.as_ref().map(|guard| guard.logger());
    let lifetime = octarium_desktop::logging::LoggingLifetime::new(guard);
    let close_lifetime = lifetime.clone();
    let launch_scope = logger.as_ref().map(|logger| {
        octarium_logging::LogScope::new(logger.clone(), {
            let operation = logger
                .reference(
                    octarium_logging::IdentityKind::Operation,
                    None,
                    "application-startup",
                )
                .expect("bounded operation");
            LogContext::new().with_reference(octarium_logging::IdentityKind::Operation, operation)
        })
    });
    // Explicit capture across the GPUI launch callback; no scope guard spans the run loop.
    let callback_scope = launch_scope.as_ref().and_then(|scope| {
        scope.run(|| {
            octarium_logging::info!(&log::APP_STARTING);
            octarium_logging::LogScope::capture()
        })
    });
    let app = gpui_kit::application().with_assets(octarium_ui_theme::icons::Assets);
    app.run(move |cx| {
        let launch = || {
            octarium_i18n::diagnostics::install_logger(logger.clone());
            octarium_ui_text::instrumentation::install_logger(logger.clone(), cx);
            gpui_kit::init(cx);
            octarium_ui_app::init(cx);
            octarium_ui_theme::register_themes(cx);
            let opened = octarium_desktop::windows::open_with_logging_lifetime(
                cx,
                logger.clone(),
                Some(Box::new(move || match close_lifetime.shutdown() {
                    Some(report) if report.is_completed() => {
                        octarium_ui_app::LoggingShutdownStatus::Completed
                    }
                    Some(_) => octarium_ui_app::LoggingShutdownStatus::Incomplete,
                    None => octarium_ui_app::LoggingShutdownStatus::Completed,
                })),
            );
            octarium_logging::event!(
                if opened.is_ok() {
                    &log::WINDOW_OPENED
                } else {
                    &log::WINDOW_FAILED
                },
                |f: &mut octarium_logging::EventFields| {
                    if opened.is_err() {
                        f.label("reason", "unknown");
                    }
                }
            );
            if opened.is_err() {
                cx.quit();
            }
        };
        if let Some(scope) = callback_scope {
            scope.run(launch);
        } else {
            launch();
        }
    });
    // Native close resolves only after business cleanup; logging has one total budget.
    let _ = lifetime.shutdown();
}
