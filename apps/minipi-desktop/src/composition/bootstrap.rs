//! Toolkit and theme initialization at the executable boundary.
pub(crate) fn run() {
    use minipi_desktop::instrumentation as log;
    use minipi_logging::{BuildInfo, Compilation, LogContext, LoggingOptions};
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
    let guard = minipi_logging::init_client(options).ok();
    let logger = guard.as_ref().map(|guard| guard.logger());
    let lifetime = minipi_desktop::logging_lifetime::LoggingLifetime::new(guard);
    let close_lifetime = lifetime.clone();
    let launch_scope = logger.as_ref().map(|logger| {
        minipi_logging::LogScope::new(logger.clone(), {
            let operation = logger
                .reference(
                    minipi_logging::IdentityKind::Operation,
                    None,
                    "application-startup",
                )
                .expect("bounded operation");
            LogContext::new().with_reference(minipi_logging::IdentityKind::Operation, operation)
        })
    });
    // Explicit capture across the GPUI launch callback; no scope guard spans the run loop.
    let callback_scope = launch_scope.as_ref().and_then(|scope| {
        scope.run(|| {
            minipi_logging::info!(&log::APP_STARTING);
            minipi_logging::LogScope::capture()
        })
    });
    let app = gpui_kit::application().with_assets(minipi_ui_theme::icons::Assets);
    app.run(move |cx| {
        let launch = || {
            minipi_i18n::diagnostics::install_logger(logger.clone());
            minipi_ui_text::instrumentation::install_logger(logger.clone(), cx);
            gpui_kit::init(cx);
            minipi_ui_app::init(cx);
            minipi_ui_theme::register_themes(cx);
            let opened = minipi_desktop::native::open_with_logging_lifetime(
                cx,
                logger.clone(),
                Some(Box::new(move || match close_lifetime.shutdown() {
                    Some(report) if report.is_completed() => {
                        minipi_ui_app::LoggingShutdownStatus::Completed
                    }
                    Some(_) => minipi_ui_app::LoggingShutdownStatus::Incomplete,
                    None => minipi_ui_app::LoggingShutdownStatus::Completed,
                })),
            );
            minipi_logging::event!(
                if opened.is_ok() {
                    &log::WINDOW_OPENED
                } else {
                    &log::WINDOW_FAILED
                },
                |f: &mut minipi_logging::EventFields| {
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
