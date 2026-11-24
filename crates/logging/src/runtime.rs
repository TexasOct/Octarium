use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use serde::Serialize;
use tracing_subscriber::{Layer, layer::Context};

use crate::{
    advisory::Advisories,
    delivery::{Delivery, SinkFailure, SinkHealth, SinkState},
    diagnostic::{ActiveDiagnostic, DiagnosticError, DiagnosticOptions, DiagnosticStatus},
    event::{EventFields, EventSpec, FieldKind, FieldSpec, Level},
    identity::{Identities, IdentityKind, LogContext, OpaqueRef},
    options::{BuildInfo, Filter, LoggingOptions, ProcessRole, Profile},
    record::render,
    storage::Storage,
};

static STARTED: EventSpec = EventSpec::new(
    "octarium::logging",
    Level::Info,
    "logging.started",
    "Logging started",
    &[],
);
static DIAGNOSTIC: EventSpec = EventSpec::new(
    "octarium::logging",
    Level::Info,
    "logging.diagnostic.changed",
    "Diagnostic collection changed",
    &[
        FieldSpec::new(
            "change",
            FieldKind::Label(&["started", "reconfigured", "renewed", "ended", "expired"]),
        ),
        FieldSpec::new(
            "scope",
            FieldKind::Label(&[
                "startup",
                "sessions",
                "wire",
                "workspace",
                "files_terminal",
                "ui_performance",
            ]),
        ),
        FieldSpec::new("level", FieldKind::Label(&["debug", "trace"])),
        FieldSpec::new("remaining_ms", FieldKind::Unsigned),
    ],
);
static INVALID_OPTIONS: EventSpec = EventSpec::new(
    "octarium::logging",
    Level::Warn,
    "logging.config.invalid",
    "Invalid logging options replaced by defaults",
    &[FieldSpec::new("count", FieldKind::Unsigned)],
);
static DROPPED: EventSpec = EventSpec::new(
    "octarium::logging",
    Level::Warn,
    "logging.records.dropped",
    "Log records were not retained",
    &[FieldSpec::new("count", FieldKind::Unsigned)],
);
static SUPPRESSED: EventSpec = EventSpec::new(
    "octarium::logging",
    Level::Warn,
    "logging.advisory.suppressed",
    "Repeated advisory observations coalesced",
    &[
        FieldSpec::new("count", FieldKind::Unsigned),
        FieldSpec::new("first_uptime_ms", FieldKind::Unsigned),
        FieldSpec::new("last_uptime_ms", FieldKind::Unsigned),
        FieldSpec::new("advisory_event", FieldKind::Event),
    ],
);
static DEPENDENCY: EventSpec = EventSpec::new(
    "octarium::logging",
    Level::Warn,
    "logging.dependency.notice",
    "Dependency reported a diagnostic",
    &[FieldSpec::new(
        "dependency",
        FieldKind::Label(&["gpui", "terminal"]),
    )],
);

#[derive(Clone, Debug, Serialize)]
pub struct Health {
    files_text: SinkHealth,
    files_json: SinkHealth,
    stderr: SinkHealth,
    invalid_fields: u64,
    invalid_events: u64,
    oversized_records: u64,
    filtered: u64,
    control_dropped: u64,
    suppressed: u64,
    advisory_overflow: u64,
    raw_tracing_ignored: u64,
    manifest_failed: bool,
    file_start_failed: bool,
    closed: bool,
}

impl Health {
    pub fn text(&self) -> &SinkHealth {
        &self.files_text
    }
    pub fn json(&self) -> &SinkHealth {
        &self.files_json
    }
    pub fn stderr(&self) -> &SinkHealth {
        &self.stderr
    }
    pub fn invalid_fields(&self) -> u64 {
        self.invalid_fields
    }
    pub fn oversized_records(&self) -> u64 {
        self.oversized_records
    }
    pub fn suppressed(&self) -> u64 {
        self.suppressed
    }
    pub fn advisory_overflow(&self) -> u64 {
        self.advisory_overflow
    }
    pub fn invalid_events(&self) -> u64 {
        self.invalid_events
    }
    pub fn filtered(&self) -> u64 {
        self.filtered
    }
    pub fn control_dropped(&self) -> u64 {
        self.control_dropped
    }
    pub fn raw_tracing_ignored(&self) -> u64 {
        self.raw_tracing_ignored
    }
    pub fn is_closed(&self) -> bool {
        self.closed
    }
    pub fn is_manifest_failed(&self) -> bool {
        self.manifest_failed
    }
    pub fn is_file_start_failed(&self) -> bool {
        self.file_start_failed
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ShutdownReport {
    completed: bool,
    health: Health,
}

impl ShutdownReport {
    pub fn is_completed(&self) -> bool {
        self.completed
    }
    pub fn health(&self) -> &Health {
        &self.health
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitError {
    RandomnessUnavailable,
    WorkerUnavailable,
    SubscriberAlreadySet,
}

impl std::fmt::Display for InitError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}
impl std::error::Error for InitError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmitOutcome {
    /// At least one output queue accepted the record, not a durability promise.
    Submitted,
    /// No output accepted: disabled, degraded, full or contended.
    NotAccepted,
    Filtered,
    Closed,
    InvalidSchema,
    Oversized,
    Contended,
    Suppressed,
    /// No explicitly bound operation scope. No fields were evaluated.
    MissingScope,
    /// A level convenience macro did not match the fixed schema level.
    LevelMismatch,
}

struct Control {
    diagnostic_generation: u64,
    diagnostic: Option<ActiveDiagnostic>,
}

pub(crate) struct Shared {
    pub(crate) run_id: String,
    started: String,
    start: Instant,
    profile: Profile,
    process_role: ProcessRole,
    filter: Filter,
    filter_text: String,
    build: BuildInfo,
    identities: Identities,
    control: Mutex<Control>,
    advisories: Mutex<Advisories>,
    suppressed: AtomicU64,
    advisory_overflow: AtomicU64,
    closed: AtomicBool,
    sequence: AtomicU64,
    invalid_fields: AtomicU64,
    invalid_events: AtomicU64,
    oversized: AtomicU64,
    filtered: AtomicU64,
    control_dropped: AtomicU64,
    raw_ignored: AtomicU64,
    last_reported_drops: AtomicU64,
    next_drop_report_ms: AtomicU64,
    dependency_notice: AtomicU64,
    pub(crate) shutdown_timed_out: AtomicBool,
    pub(crate) shutdown_deadline: Mutex<Option<Instant>>,
    pub(crate) manifest_failed: AtomicBool,
    file_start_failed: AtomicBool,
    pub(crate) files: Arc<Delivery>,
    pub(crate) stderr: Arc<Delivery>,
    stderr_color: bool,
    directory: Option<PathBuf>,
}

#[derive(Serialize)]
pub(crate) struct Manifest<'a> {
    schema_version: u32,
    run_id: &'a str,
    started: &'a str,
    pid: u32,
    build: &'a BuildInfo,
    profile: Profile,
    base_filter: Vec<(String, Option<Level>)>,
    custom_filter: bool,
    diagnostic: Option<DiagnosticStatus>,
    finalized: bool,
    // Finalized means the file worker ended; whole-process shutdown is not inferred.
    closed: bool,
    shutdown_timed_out: bool,
    all_outputs_complete: bool,
    segment: u64,
    rotated_segments: u64,
    cleanup_failures: u64,
    health: Health,
}

impl Shared {
    fn health(&self) -> Health {
        let get = |value: &AtomicU64| value.load(Ordering::Relaxed);
        Health {
            files_text: self.files.states[0].snapshot(),
            files_json: self.files.states[1].snapshot(),
            stderr: self.stderr.states[0].snapshot(),
            invalid_fields: get(&self.invalid_fields),
            invalid_events: get(&self.invalid_events),
            oversized_records: get(&self.oversized),
            filtered: get(&self.filtered),
            control_dropped: get(&self.control_dropped),
            suppressed: get(&self.suppressed),
            advisory_overflow: get(&self.advisory_overflow),
            raw_tracing_ignored: get(&self.raw_ignored),
            manifest_failed: self.manifest_failed.load(Ordering::Acquire),
            file_start_failed: self.file_start_failed.load(Ordering::Acquire),
            closed: self.closed.load(Ordering::Acquire),
        }
    }

    pub(crate) fn manifest(
        &self,
        finalized: bool,
        segment: u64,
        rotated_segments: u64,
        cleanup_failures: u64,
    ) -> Manifest<'_> {
        let diagnostic = self
            .control
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .diagnostic
            .as_ref()
            .map(|active| active.status(Instant::now()));
        Manifest {
            schema_version: 1,
            run_id: &self.run_id,
            started: &self.started,
            pid: std::process::id(),
            build: &self.build,
            profile: self.profile,
            base_filter: self.filter.summary(),
            custom_filter: !matches!(
                self.filter_text.as_str(),
                "warn,octarium=info" | "warn,octarium=debug"
            ),
            diagnostic,
            finalized,
            closed: self.closed.load(Ordering::Acquire),
            shutdown_timed_out: self.shutdown_timed_out.load(Ordering::Acquire),
            all_outputs_complete: finalized
                && self.closed.load(Ordering::Acquire)
                && self.stderr.done.load(Ordering::Acquire)
                && !self.shutdown_timed_out.load(Ordering::Acquire),
            segment,
            rotated_segments,
            cleanup_failures,
            health: self.health(),
        }
    }

    pub(crate) fn expire_diagnostic(&self) {
        let expired = {
            let mut control = self.control.lock().unwrap_or_else(|e| e.into_inner());
            if control
                .diagnostic
                .as_ref()
                .is_some_and(|active| active.deadline <= Instant::now())
            {
                control
                    .diagnostic
                    .take()
                    .map(|active| active.status(Instant::now()))
            } else {
                None
            }
        };
        if let Some(status) = expired {
            self.change("expired", &status);
        }
    }

    fn change(&self, change: &'static str, status: &DiagnosticStatus) {
        for scope in status.scopes() {
            self.emit(&DIAGNOSTIC, &LogContext::new(), |fields| {
                fields
                    .label("change", change)
                    .label("scope", scope.name())
                    .label(
                        "level",
                        if status.level() == Level::Trace {
                            "trace"
                        } else {
                            "debug"
                        },
                    )
                    .unsigned("remaining_ms", status.remaining().as_millis() as u64);
            });
        }
    }

    fn enabled(&self, spec: &EventSpec) -> Option<bool> {
        if self.filter.enabled(spec.target, spec.level) {
            return Some(true);
        }
        let Ok(control) = self.control.try_lock() else {
            return None;
        };
        Some(control.diagnostic.as_ref().is_some_and(|active| {
            active.deadline > Instant::now()
                && spec.level <= active.level
                && active.scopes.iter().any(|scope| scope.matches(spec.target))
        }))
    }

    fn emit(
        &self,
        spec: &'static EventSpec,
        context: &LogContext,
        fields: impl FnOnce(&mut EventFields),
    ) -> EmitOutcome {
        if self.closed.load(Ordering::Acquire) {
            return EmitOutcome::Closed;
        }
        match self.enabled(spec) {
            Some(true) => {}
            Some(false) => {
                self.filtered.fetch_add(1, Ordering::Relaxed);
                return EmitOutcome::Filtered;
            }
            None => {
                self.control_dropped.fetch_add(1, Ordering::Relaxed);
                return EmitOutcome::Contended;
            }
        }
        if spec.validate().is_err() {
            self.invalid_events.fetch_add(1, Ordering::Relaxed);
            return EmitOutcome::InvalidSchema;
        }
        if spec.advisory {
            let Ok(mut advisories) = self.advisories.try_lock() else {
                self.control_dropped.fetch_add(1, Ordering::Relaxed);
                return EmitOutcome::Contended;
            };
            let before = advisories.overflow;
            if !advisories.admit(spec, context, Instant::now()) {
                self.suppressed.fetch_add(1, Ordering::Relaxed);
                self.advisory_overflow
                    .fetch_add(advisories.overflow - before, Ordering::Relaxed);
                return EmitOutcome::Suppressed;
            }
        }
        let mut values = EventFields::new(spec);
        fields(&mut values);
        self.invalid_fields
            .fetch_add(values.invalid, Ordering::Relaxed);
        let sequence = self.sequence.fetch_add(1, Ordering::Relaxed) + 1;
        let Some(mut record) = render(
            spec,
            &values,
            context,
            sequence,
            &self.run_id,
            self.start.elapsed().as_millis().min(u64::MAX as u128) as u64,
            self.process_role,
        ) else {
            self.oversized.fetch_add(1, Ordering::Relaxed);
            return EmitOutcome::Oversized;
        };
        if self.stderr_color {
            crate::record::color_stderr(&mut record, spec, &values, context);
        }
        let record = Arc::new(record);
        let file_accepted = self.files.send(record.clone());
        let stderr_accepted = self.stderr.send(record);
        if file_accepted || stderr_accepted {
            EmitOutcome::Submitted
        } else {
            EmitOutcome::NotAccepted
        }
    }

    pub(crate) fn report_advisories(&self, all: bool) {
        let summaries = self
            .advisories
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(Instant::now(), all);
        for summary in summaries {
            self.emit(&SUPPRESSED, &summary.context, |fields| {
                fields
                    .unsigned("count", summary.suppressed)
                    .unsigned(
                        "first_uptime_ms",
                        summary
                            .first
                            .saturating_duration_since(self.start)
                            .as_millis() as u64,
                    )
                    .unsigned(
                        "last_uptime_ms",
                        summary
                            .last
                            .saturating_duration_since(self.start)
                            .as_millis() as u64,
                    )
                    .event("advisory_event", summary.spec);
            });
        }
    }

    pub(crate) fn report_drops(&self) {
        let health = self.health();
        let count = health.text().dropped() + health.json().dropped() + health.stderr().dropped();
        let previous = self.last_reported_drops.load(Ordering::Relaxed);
        let elapsed = self.start.elapsed().as_millis().min(u64::MAX as u128) as u64;
        if count > previous
            && elapsed >= self.next_drop_report_ms.load(Ordering::Relaxed)
            && (self.files.has_headroom() || self.stderr.has_headroom())
        {
            self.next_drop_report_ms
                .store(elapsed.saturating_add(10_000), Ordering::Relaxed);
            if self.emit(&DROPPED, &LogContext::new(), |fields| {
                fields.unsigned("count", count - previous);
            }) == EmitOutcome::Submitted
            {
                self.last_reported_drops.store(count, Ordering::Relaxed);
            }
        }
    }
}

/// Cheap explicit handle; dropping it never closes the logger.
#[derive(Clone)]
pub struct Logger {
    pub(crate) shared: Arc<Shared>,
}

impl std::fmt::Debug for Logger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Logger").finish_non_exhaustive()
    }
}

impl Logger {
    /// Nonblocking, point-in-time filter hint for optional observation work.
    /// False also means closed or diagnostic-control contention. This does not
    /// validate the schema, change health counters or guarantee sink admission;
    /// callers must never gate business effects on it. Emission rechecks policy.
    pub fn is_enabled(&self, spec: &EventSpec) -> bool {
        !self.shared.closed.load(Ordering::Acquire) && self.shared.enabled(spec) == Some(true)
    }

    pub fn emit(
        &self,
        spec: &'static EventSpec,
        context: &LogContext,
        fields: impl FnOnce(&mut EventFields),
    ) -> EmitOutcome {
        self.shared.emit(spec, context, fields)
    }
    pub fn reference(
        &self,
        kind: IdentityKind,
        scope: Option<&OpaqueRef>,
        canonical: &str,
    ) -> Option<OpaqueRef> {
        self.shared.identities.reference(kind, scope, canonical)
    }
    pub fn health(&self) -> Health {
        self.shared.health()
    }
    pub fn run_id(&self) -> &str {
        &self.shared.run_id
    }
    pub fn directory(&self) -> Option<&std::path::Path> {
        self.shared.directory.as_deref()
    }
    pub fn profile(&self) -> Profile {
        self.shared.profile
    }

    pub fn diagnostic_status(&self) -> Option<DiagnosticStatus> {
        self.shared.expire_diagnostic();
        self.shared
            .control
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .diagnostic
            .as_ref()
            .map(|active| active.status(Instant::now()))
    }

    /// Observe generation/status under one control lock. Same active configuration and
    /// renewal retain generation; successful new start/reconfiguration advances it.
    /// End/expiry remove active status without requesting another owner snapshot.
    pub fn diagnostic_observation(&self) -> crate::DiagnosticObservation {
        self.shared.expire_diagnostic();
        let control = self
            .shared
            .control
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let active = control
            .diagnostic
            .as_ref()
            .filter(|active| active.deadline > Instant::now())
            .map(|active| active.status(Instant::now()));
        let operation = active.as_ref().and_then(|_| {
            self.reference(
                IdentityKind::Operation,
                None,
                &format!("diagnostic:{}", control.diagnostic_generation),
            )
        });
        crate::DiagnosticObservation {
            generation: control.diagnostic_generation,
            active,
            operation,
        }
    }
    pub fn diagnostic_is_current(&self, observation: &crate::DiagnosticObservation) -> bool {
        let current = self.diagnostic_observation();
        current.active().is_some()
            && current.generation() == observation.generation()
            && current.operation == observation.operation
    }
    /// Reconfiguration does not extend an already active deadline.
    pub fn start_diagnostic(&self, options: DiagnosticOptions) -> Result<(), DiagnosticError> {
        if self.shared.closed.load(Ordering::Acquire) {
            return Err(DiagnosticError::Closed);
        }
        self.start_diagnostic_locked(options)
    }
    fn start_diagnostic_locked(&self, options: DiagnosticOptions) -> Result<(), DiagnosticError> {
        let changed = {
            let mut control = self
                .shared
                .control
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            // Expiry, deadline retention and generation selection are one decision.
            let expired = control
                .diagnostic
                .as_ref()
                .filter(|active| active.deadline <= now)
                .map(|active| active.status(now));
            if control
                .diagnostic
                .as_ref()
                .is_some_and(|active| active.deadline <= now)
            {
                control.diagnostic = None;
            }
            let existed = control
                .diagnostic
                .as_ref()
                .is_some_and(|active| active.deadline > now);
            let deadline = control
                .diagnostic
                .as_ref()
                .filter(|active| active.deadline > now)
                .map_or(now + options.duration, |active| active.deadline);
            let same_configuration = control.diagnostic.as_ref().is_some_and(|active| {
                active.scopes == options.scopes && active.level == options.level
            });
            if !same_configuration {
                control.diagnostic_generation = control
                    .diagnostic_generation
                    .checked_add(1)
                    .ok_or(DiagnosticError::Closed)?;
            }
            control.diagnostic = Some(ActiveDiagnostic {
                scopes: options.scopes,
                level: options.level,
                deadline,
            });
            (
                existed,
                control
                    .diagnostic
                    .as_ref()
                    .expect("just installed")
                    .status(now),
                expired,
            )
        };
        if let Some(expired) = &changed.2 {
            self.shared.change("expired", expired);
        }
        self.shared.change(
            if changed.0 { "reconfigured" } else { "started" },
            &changed.1,
        );
        Ok(())
    }

    pub fn renew_diagnostic(&self, duration: Duration) -> Result<(), DiagnosticError> {
        if duration.is_zero() || duration > Duration::from_secs(3600) {
            return Err(DiagnosticError::InvalidDuration);
        }
        if self.shared.closed.load(Ordering::Acquire) {
            return Err(DiagnosticError::Closed);
        }
        self.shared.expire_diagnostic();
        let status = {
            let mut control = self
                .shared
                .control
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            let active = control
                .diagnostic
                .as_mut()
                .filter(|active| active.deadline > now)
                .ok_or(DiagnosticError::EmptyScope)?;
            active.deadline = now + duration;
            active.status(now)
        };
        self.shared.change("renewed", &status);
        Ok(())
    }

    pub fn end_diagnostic(&self) {
        let status = self
            .shared
            .control
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .diagnostic
            .take()
            .map(|active| active.status(Instant::now()));
        if let Some(status) = status {
            self.shared.change("ended", &status);
        }
    }

    pub fn tracing_layer(&self) -> SafeTracingLayer {
        SafeTracingLayer {
            logger: self.clone(),
        }
    }
}

/// Ambient events and span fields are never treated as safe facade records.
/// Only reviewed dependency target families get a fixed metadata-only notice.
pub struct SafeTracingLayer {
    logger: Logger,
}

impl<S: tracing::Subscriber> Layer<S> for SafeTracingLayer {
    fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
        let shared = &self.logger.shared;
        shared.raw_ignored.fetch_add(1, Ordering::Relaxed);
        if *event.metadata().level() > tracing::Level::WARN {
            return;
        }
        let target = event.metadata().target();
        let dependency = if target == "gpui" || target.starts_with("gpui::") {
            "gpui"
        } else if target == "alacritty_terminal" || target.starts_with("alacritty_terminal::") {
            "terminal"
        } else {
            return;
        };
        let bit = if dependency == "gpui" { 1 } else { 2 };
        if shared.dependency_notice.fetch_or(bit, Ordering::AcqRel) & bit == 0 {
            shared.emit(&DEPENDENCY, &LogContext::new(), |fields| {
                fields.label("dependency", dependency);
            });
        }
    }
}

/// Own at executable scope. Drop closes admission without waiting for I/O.
pub struct LoggingGuard {
    logger: Logger,
}

impl LoggingGuard {
    pub fn logger(&self) -> Logger {
        self.logger.clone()
    }
    pub fn health(&self) -> Health {
        self.logger.health()
    }

    pub fn shutdown(&self, budget: Duration) -> ShutdownReport {
        let shared = &self.logger.shared;
        let deadline = Instant::now() + budget.min(Duration::from_millis(500));
        *shared
            .shutdown_deadline
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(deadline);
        shared.report_advisories(true);
        shared.closed.store(true, Ordering::Release);
        shared.files.close();
        shared.stderr.close();
        while !(shared.files.done.load(Ordering::Acquire)
            && shared.stderr.done.load(Ordering::Acquire))
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(1));
        }
        let completed =
            shared.files.done.load(Ordering::Acquire) && shared.stderr.done.load(Ordering::Acquire);
        if !completed {
            shared.shutdown_timed_out.store(true, Ordering::Release);
            shared.files.abandon();
            shared.stderr.abandon();
        }
        ShutdownReport {
            completed,
            health: shared.health(),
        }
    }
}

impl Drop for LoggingGuard {
    fn drop(&mut self) {
        let shared = &self.logger.shared;
        shared.closed.store(true, Ordering::Release);
        shared.files.close();
        shared.stderr.close();
    }
}

/// Start an independent instance without touching global tracing state.
pub fn start(options: LoggingOptions) -> Result<LoggingGuard, InitError> {
    start_with_stderr(options, std::io::stderr())
}

fn start_with_stderr(
    options: LoggingOptions,
    writer: impl std::io::Write + Send + 'static,
) -> Result<LoggingGuard, InitError> {
    let stderr_color = options.stderr && options.color.capture();
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret).map_err(|_| InitError::RandomnessUnavailable)?;
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|_| InitError::RandomnessUnavailable)?;
    let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let run_id = format!(
        "run-{}-{}-{suffix}",
        jiff::Timestamp::now().as_millisecond(),
        std::process::id()
    );
    let retention = options
        .retention
        .clone()
        .unwrap_or_else(|| crate::Retention::for_profile(options.profile));
    let root = options
        .directory
        .clone()
        .or_else(crate::storage::default_root)
        .map(|path| path.join(options.profile.directory()));
    let (storage, file_error) = if options.files {
        match root.as_ref().map_or_else(
            || Err(std::io::Error::from(std::io::ErrorKind::NotFound)),
            |root| Storage::open(root, &run_id, retention),
        ) {
            Ok(storage) => (Some(storage), SinkFailure::None),
            Err(error) => (None, SinkFailure::from_io(&error)),
        }
    } else {
        (None, SinkFailure::None)
    };
    let text = SinkState::new(options.files);
    let json = SinkState::new(options.files);
    if options.files && storage.is_none() {
        text.mark_failed(file_error);
        json.mark_failed(file_error);
    }
    let files = Delivery::new(vec![text, json]);
    let stderr = Delivery::new(vec![SinkState::new(options.stderr)]);
    let shared = Arc::new(Shared {
        run_id,
        started: format!("{:.3}", jiff::Timestamp::now()),
        start: Instant::now(),
        profile: options.profile,
        process_role: options.process_role,
        filter: options.effective_filter(),
        filter_text: options.effective_filter_text().into(),
        build: options.build,
        identities: Identities::new(secret),
        control: Mutex::new(Control {
            diagnostic: None,
            diagnostic_generation: 0,
        }),
        advisories: Mutex::new(Advisories::default()),
        suppressed: AtomicU64::new(0),
        advisory_overflow: AtomicU64::new(0),
        closed: AtomicBool::new(false),
        sequence: AtomicU64::new(0),
        invalid_fields: AtomicU64::new(0),
        invalid_events: AtomicU64::new(0),
        oversized: AtomicU64::new(0),
        filtered: AtomicU64::new(0),
        control_dropped: AtomicU64::new(0),
        raw_ignored: AtomicU64::new(0),
        last_reported_drops: AtomicU64::new(0),
        next_drop_report_ms: AtomicU64::new(0),
        dependency_notice: AtomicU64::new(0),
        shutdown_timed_out: AtomicBool::new(false),
        shutdown_deadline: Mutex::new(None),
        manifest_failed: AtomicBool::new(false),
        file_start_failed: AtomicBool::new(options.files && storage.is_none()),
        directory: storage.as_ref().map(|storage| storage.directory.clone()),
        files: files.clone(),
        stderr: stderr.clone(),
        stderr_color,
    });
    let logger = Logger {
        shared: shared.clone(),
    };
    let guard = LoggingGuard { logger };
    // Queue startup metadata before workers can contend on admission.
    shared.emit(&STARTED, &LogContext::new(), |_| {});
    let mut files_worker_started = false;
    if let Some(storage) = storage {
        let worker_shared = shared.clone();
        let delivery = files.clone();
        if std::thread::Builder::new()
            .name("octarium-log-files".into())
            .spawn(move || crate::storage::file_worker(delivery, storage, worker_shared))
            .is_ok()
        {
            files_worker_started = true;
        } else {
            files
                .states
                .iter()
                .for_each(|state| state.mark_failed(SinkFailure::WorkerUnavailable));
            files.finish();
            shared.file_start_failed.store(true, Ordering::Release);
        }
    } else {
        files.finish();
    }
    if options.stderr {
        let delivery = stderr.clone();
        if std::thread::Builder::new()
            .name("octarium-log-stderr".into())
            .spawn(move || crate::delivery::stderr_worker(delivery, writer))
            .is_err()
        {
            stderr.states[0].mark_failed(SinkFailure::WorkerUnavailable);
            stderr.finish();
        }
    } else {
        stderr.finish();
    }
    // The file worker already wakes every 100 ms to flush and clean up, so it
    // owns the periodic control work instead of a third thread with its own
    // timer. A sink without files still needs that timer.
    if !files_worker_started {
        let weak = Arc::downgrade(&shared);
        std::thread::Builder::new()
            .name("octarium-log-control".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_millis(100));
                    let Some(shared) = weak.upgrade() else {
                        break;
                    };
                    if shared.closed.load(Ordering::Acquire) {
                        break;
                    }
                    shared.expire_diagnostic();
                    shared.report_advisories(false);
                    shared.report_drops();
                }
            })
            .map_err(|_| InitError::WorkerUnavailable)?;
    }
    if let Some(diagnostic) = options.diagnostic {
        let _ = guard.logger.start_diagnostic(diagnostic);
    }
    if options.invalid_options > 0 {
        shared.emit(&INVALID_OPTIONS, &LogContext::new(), |fields| {
            fields.unsigned("count", options.invalid_options);
        });
    }
    Ok(guard)
}

#[cfg(test)]
mod tests;

/// Explicit executable-only global installation. No implicit `log` bridge.
pub fn init_client(options: LoggingOptions) -> Result<LoggingGuard, InitError> {
    use tracing_subscriber::prelude::*;
    let guard = start(options)?;
    let subscriber = tracing_subscriber::registry().with(guard.logger.tracing_layer());
    if tracing::subscriber::set_global_default(subscriber).is_err() {
        return Err(InitError::SubscriberAlreadySet);
    }
    Ok(guard)
}
