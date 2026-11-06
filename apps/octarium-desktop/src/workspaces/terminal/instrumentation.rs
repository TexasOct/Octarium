//! Physical PTY facts. Terminal operation settlement lives in ui-terminal.
use octarium_logging::{EventSpec, FieldKind, FieldSpec, Level};
const FIELDS: &[FieldSpec] = &[
    FieldSpec::new("terminal_ref", FieldKind::Reference),
    FieldSpec::new(
        "stage",
        FieldKind::Label(&[
            "spawn", "read", "write", "resize", "wait", "poll", "join", "deadline",
        ]),
    ),
    FieldSpec::new(
        "reason",
        FieldKind::Label(&[
            "io",
            "denied",
            "missing",
            "worker_failed",
            "deadline_exceeded",
        ]),
    ),
    FieldSpec::new("expected_close", FieldKind::Boolean),
    FieldSpec::new("has_exit_status", FieldKind::Boolean),
    FieldSpec::new("exit_code", FieldKind::Unsigned),
    FieldSpec::new("duration_ms", FieldKind::Unsigned),
];
pub(super) static PROCESS_STARTED: EventSpec = EventSpec::new(
    "octarium::terminal",
    Level::Info,
    "terminal.process.started",
    "PTY child physically spawned",
    FIELDS,
);
pub(super) static PROCESS_EXITED: EventSpec = EventSpec::new(
    "octarium::terminal",
    Level::Info,
    "terminal.process.exited",
    "PTY child exit observed",
    FIELDS,
);
pub(super) static IO_FAILED: EventSpec = EventSpec::new(
    "octarium::terminal",
    Level::Error,
    "terminal.io.failed",
    "PTY I/O failed",
    FIELDS,
);
pub(super) static RESIZE_DEGRADED: EventSpec = EventSpec::new(
    "octarium::terminal",
    Level::Warn,
    "terminal.resize.degraded",
    "PTY resize degraded",
    FIELDS,
)
.with_advisory_limit();
pub(super) static CLEANUP_COMPLETED: EventSpec = EventSpec::new(
    "octarium::terminal",
    Level::Debug,
    "terminal.cleanup.completed",
    "PTY worker joined",
    FIELDS,
);
pub(super) static CLEANUP_FAILED: EventSpec = EventSpec::new(
    "octarium::terminal",
    Level::Error,
    "terminal.cleanup.failed",
    "PTY cleanup failed",
    FIELDS,
);
/// Emission sites name each spec directly; only the validation test reads the
/// aggregate.
#[cfg_attr(not(test), allow(dead_code, reason = "validation-only inventory"))]
pub static INVENTORY: &[&EventSpec] = &[
    &PROCESS_STARTED,
    &PROCESS_EXITED,
    &IO_FAILED,
    &RESIZE_DEGRADED,
    &CLEANUP_COMPLETED,
    &CLEANUP_FAILED,
];
#[cfg(test)]
mod tests {
    #[test]
    fn inventory_valid() {
        octarium_logging::validate_inventory(super::INVENTORY).unwrap();
    }
}
