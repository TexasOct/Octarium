//! Client-owned logging lifecycle and bounded event vocabulary.
//!
//! Each client executable owns one [`LoggingGuard`] for its process lifetime.
//! After startup one cloneable [`Logger`] handle is installed in a process-wide
//! [`OnceLock`]; IPC and runtime workers read it through the helpers below and
//! emit only the static schemas in [`INVENTORY`]. Raw errors, paths,
//! credentials and protocol payloads stay out of the durable sinks.
#![cfg_attr(not(feature = "nsh"), allow(dead_code))]

use std::{process::ExitCode, sync::OnceLock, time::Duration};

use octarium_daemon_manager::FailureKind;
use octarium_logging::{
    BuildInfo, Compilation, EventSpec, FieldKind, FieldSpec, InitError, Level, LogContext, Logger,
    LoggingGuard, LoggingOptions, ProcessRole, start as start_logging,
};

const TARGET: &str = "octarium::client";
const SHUTDOWN_BUDGET: Duration = Duration::from_millis(500);

static LOGGER: OnceLock<Logger> = OnceLock::new();

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LaunchMode {
    Attach,
    Managed,
}

impl LaunchMode {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Attach => "attach",
            Self::Managed => "managed",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Host {
    AppKit,
    #[cfg(feature = "nsh-gpui")]
    Gpui,
}

impl Host {
    const fn as_str(self) -> &'static str {
        match self {
            Self::AppKit => "appkit",
            #[cfg(feature = "nsh-gpui")]
            Self::Gpui => "gpui",
        }
    }
}

static CLIENT_STARTED: EventSpec = EventSpec::new(
    TARGET,
    Level::Info,
    "client.start.completed",
    "Client started",
    &[
        FieldSpec::new("launch", FieldKind::Label(&["attach", "managed"])),
        FieldSpec::new("host", FieldKind::Label(&["appkit", "gpui"])),
    ],
);
static CLIENT_RUN_COMPLETED: EventSpec = EventSpec::new(
    TARGET,
    Level::Info,
    "client.run.completed",
    "Client run completed",
    &[
        FieldSpec::new("outcome", FieldKind::Label(&["success", "failure"])),
        FieldSpec::new("duration_ms", FieldKind::Unsigned),
    ],
);
static CLIENT_CONNECTED: EventSpec = EventSpec::new(
    TARGET,
    Level::Debug,
    "client.connect.completed",
    "Client connected to the daemon",
    &[],
);
static CLIENT_CONNECT_FAILED: EventSpec = EventSpec::new(
    TARGET,
    Level::Warn,
    "client.connect.failed",
    "Client could not connect to the daemon",
    &[FieldSpec::new(
        "kind",
        FieldKind::Label(&[
            "unavailable",
            "denied",
            "wrong_backend",
            "incompatible",
            "startup",
            "invalid_state",
            "unsupported",
            "io",
            "other",
        ]),
    )],
)
.with_advisory_limit();
static CLIENT_WORKER_READY: EventSpec = EventSpec::new(
    TARGET,
    Level::Debug,
    "client.worker.ready",
    "Client worker connected",
    &[],
);
static CLIENT_WORKER_FAILED: EventSpec = EventSpec::new(
    TARGET,
    Level::Warn,
    "client.worker.failed",
    "Client worker failed",
    &[FieldSpec::new(
        "stage",
        FieldKind::Label(&["connect", "select", "events"]),
    )],
)
.with_advisory_limit();

static UI_FEEDBACK: EventSpec = EventSpec::new(
    TARGET,
    Level::Info,
    "client.ui.feedback",
    "UI feedback published",
    &[
        FieldSpec::new("outcome", FieldKind::Label(&["toast", "queued"])),
        FieldSpec::new("severity", FieldKind::Label(&["error", "warning", "info"])),
    ],
);

static UI_WARNING: EventSpec = EventSpec::new(
    TARGET,
    Level::Warn,
    "client.ui.warning",
    "UI warning published",
    &[
        FieldSpec::new("outcome", FieldKind::Label(&["toast", "queued"])),
        FieldSpec::new("severity", FieldKind::Label(&["error", "warning", "info"])),
    ],
);
static UI_ERROR: EventSpec = EventSpec::new(
    TARGET,
    Level::Error,
    "client.ui.error",
    "UI error published",
    &[
        FieldSpec::new("outcome", FieldKind::Label(&["toast", "queued"])),
        FieldSpec::new("severity", FieldKind::Label(&["error", "warning", "info"])),
    ],
);

static INVENTORY: &[&EventSpec] = &[
    &UI_FEEDBACK,
    &UI_WARNING,
    &UI_ERROR,
    &CLIENT_STARTED,
    &CLIENT_RUN_COMPLETED,
    &CLIENT_CONNECTED,
    &CLIENT_CONNECT_FAILED,
    &CLIENT_WORKER_READY,
    &CLIENT_WORKER_FAILED,
];

/// Starts the client logger after CLI parsing and installs its process handle.
///
/// A logging startup failure is reported on stderr and never blocks the UI.
pub(crate) fn begin(launch: LaunchMode, host: Host) -> Option<LoggingGuard> {
    match start() {
        Ok(guard) => {
            install(guard.logger());
            started(launch, host);
            Some(guard)
        }
        Err(error) => {
            eprintln!("octarium-ui logging unavailable: {error}");
            None
        }
    }
}

/// Records the run outcome and shuts the logger down before returning the exit code.
pub(crate) fn finish(guard: Option<LoggingGuard>, duration: Duration, code: ExitCode) -> ExitCode {
    completed(duration, code == ExitCode::SUCCESS);
    if let Some(guard) = guard {
        shutdown(guard);
    }
    code
}

fn start() -> Result<LoggingGuard, InitError> {
    debug_assert!(octarium_logging::validate_inventory(INVENTORY).is_ok());
    start_logging(options())
}

fn options() -> LoggingOptions {
    let build = BuildInfo::new(env!("CARGO_PKG_VERSION"))
        .map(|build| {
            build.with_compilation(if cfg!(debug_assertions) {
                Compilation::Debug
            } else {
                Compilation::Release
            })
        })
        .unwrap_or_default();
    let mut options = LoggingOptions::from_environment()
        .with_process_role(ProcessRole::Client)
        .with_build(build);
    if std::env::var_os("OCTARIUM_LOG_DIR").is_none() {
        let directory = octarium_paths::UserPaths::discover().logs();
        if let Ok(selected) = options.clone().with_directory(directory) {
            options = selected;
        }
    }
    options
}

fn install(logger: Logger) {
    let _ = LOGGER.set(logger);
}

fn shutdown(guard: LoggingGuard) {
    let _ = guard.shutdown(SHUTDOWN_BUDGET);
}

fn started(launch: LaunchMode, host: Host) {
    emit(&CLIENT_STARTED, |fields| {
        fields
            .label("launch", launch.as_str())
            .label("host", host.as_str());
    });
}

fn completed(duration: Duration, success: bool) {
    emit(&CLIENT_RUN_COMPLETED, |fields| {
        fields
            .label("outcome", if success { "success" } else { "failure" })
            .unsigned(
                "duration_ms",
                duration.as_millis().min(u64::MAX as u128) as u64,
            );
    });
}

/// Record delivery metadata only. Authored text can contain user data and must
/// never enter durable logs, including when a burst waits for the next toast slot.
pub(crate) fn ui_feedback(level: octarium_ui_theme::design::FeedbackLevel, queued: bool) {
    use octarium_ui_theme::design::FeedbackLevel;
    let event = match level {
        FeedbackLevel::Info => &UI_FEEDBACK,
        FeedbackLevel::Warning => &UI_WARNING,
        FeedbackLevel::Error => &UI_ERROR,
    };
    emit(event, |fields| {
        fields.label("outcome", if queued { "queued" } else { "toast" });
        fields.label("severity", level.label());
    });
}

pub(crate) fn connected() {
    emit(&CLIENT_CONNECTED, |_| {});
}

pub(crate) fn connect_failed(kind: FailureKind) {
    emit(&CLIENT_CONNECT_FAILED, |fields| {
        fields.label("kind", failure_label(kind));
    });
}

pub(crate) fn worker_ready() {
    emit(&CLIENT_WORKER_READY, |_| {});
}

pub(crate) fn worker_failed(stage: &'static str) {
    emit(&CLIENT_WORKER_FAILED, |fields| {
        fields.label("stage", stage);
    });
}

fn emit(spec: &'static EventSpec, fields: impl FnOnce(&mut octarium_logging::EventFields)) {
    if let Some(logger) = LOGGER.get() {
        logger.emit(spec, &LogContext::new(), fields);
    }
}

fn failure_label(kind: FailureKind) -> &'static str {
    match kind {
        FailureKind::Unavailable => "unavailable",
        FailureKind::Denied => "denied",
        FailureKind::WrongBackend => "wrong_backend",
        FailureKind::Incompatible => "incompatible",
        FailureKind::Startup => "startup",
        FailureKind::InvalidState => "invalid_state",
        FailureKind::Unsupported => "unsupported",
        FailureKind::Io => "io",
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_is_valid() {
        octarium_logging::validate_inventory(INVENTORY).unwrap();
    }

    #[test]
    fn lifecycle_events_encode_without_invalid_fields() {
        let logger = test_logger();
        started(LaunchMode::Attach, Host::AppKit);
        connected();
        connect_failed(FailureKind::Unavailable);
        worker_ready();
        worker_failed("connect");
        ui_feedback(octarium_ui_theme::design::FeedbackLevel::Info, false);
        ui_feedback(octarium_ui_theme::design::FeedbackLevel::Warning, true);
        ui_feedback(octarium_ui_theme::design::FeedbackLevel::Error, false);
        completed(Duration::from_millis(1), false);
        assert_eq!(logger.health().invalid_fields(), 0);
    }

    fn test_logger() -> &'static Logger {
        static GUARD: OnceLock<LoggingGuard> = OnceLock::new();
        let guard = GUARD.get_or_init(|| {
            octarium_logging::start(LoggingOptions::new().with_files(false).with_stderr(false))
                .unwrap()
        });
        let _ = LOGGER.set(guard.logger());
        LOGGER.get().expect("test logger installed")
    }
}
