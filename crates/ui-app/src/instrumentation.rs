//! Foreground authority, separate from resolver and window facts.
use octarium_logging::{EventSpec, FieldKind, FieldSpec, IdentityKind, Level, LogContext, Logger};
static NEXT_OWNER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
pub(crate) struct Evidence {
    pub logger: Option<Logger>,
    owner: u64,
    next: u64,
}
impl Default for Evidence {
    fn default() -> Self {
        Self {
            logger: None,
            owner: NEXT_OWNER.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            next: 0,
        }
    }
}
impl Evidence {
    pub fn operation(&mut self) -> LogContext {
        self.next += 1;
        let Some(logger) = &self.logger else {
            return LogContext::new();
        };
        let owner = logger
            .reference(
                IdentityKind::Operation,
                None,
                &format!("{}:{}", self.owner, self.next),
            )
            .expect("bounded operation");
        LogContext::new().with_reference(IdentityKind::Operation, owner)
    }
    pub fn emit(
        &self,
        spec: &'static EventSpec,
        context: &LogContext,
        duration: Option<std::time::Duration>,
        committed: bool,
    ) {
        if let Some(logger) = &self.logger {
            logger.emit(spec, context, |f| {
                f.boolean("committed", committed);
                match spec.name() {
                    "workspace.removal.cancelled" | "app.close.cancelled" => {
                        f.label("origin", "user");
                        f.label("effect", "none");
                        f.label("reason", "declined");
                        f.label("phase", "decision");
                    }
                    "app.close.completed" => {
                        f.label("effect", "confirmed");
                        f.label("phase", "completed");
                    }
                    _ => {}
                }
                if let Some(duration) = duration {
                    f.unsigned(
                        "duration_ms",
                        duration.as_millis().min(u64::MAX as u128) as u64,
                    );
                }
            });
        }
    }
}
const FIELDS: &[FieldSpec] = &[
    FieldSpec::new("duration_ms", FieldKind::Unsigned),
    FieldSpec::new("committed", FieldKind::Boolean),
    FieldSpec::new("origin", FieldKind::Label(&["user", "native"])),
    FieldSpec::new(
        "effect",
        FieldKind::Label(&["none", "confirmed", "uncertain"]),
    ),
    FieldSpec::new(
        "phase",
        FieldKind::Label(&[
            "admission",
            "decision",
            "preparation",
            "retirement",
            "completed",
            "publication",
            "drafts",
            "sessions",
            "files",
            "persistence",
            "terminals",
            "owner",
            "writers",
        ]),
    ),
    FieldSpec::new(
        "reason",
        FieldKind::Label(&[
            "superseded",
            "view_retired",
            "busy",
            "startup_pending",
            "unknown",
            "declined",
            "none",
            "deadline_exceeded",
            "worker_failed",
            "disconnected",
            "rejected",
            "closed",
            "write_failed",
            "read_failed",
            "validation",
            "finalization_failed",
            "unavailable",
            "partial_teardown",
        ]),
    ),
    FieldSpec::new("session_count", FieldKind::Unsigned),
    FieldSpec::new("file_count", FieldKind::Unsigned),
    FieldSpec::new("terminal_count", FieldKind::Unsigned),
];
const STARTUP_FIELDS: &[FieldSpec] = &[
    FieldSpec::new("duration_ms", FieldKind::Unsigned),
    FieldSpec::new("owner_present", FieldKind::Boolean),
    FieldSpec::new("selection_present", FieldKind::Boolean),
    FieldSpec::new("rejected_restore_count", FieldKind::Unsigned),
    FieldSpec::new("restore_admission_error_count", FieldKind::Unsigned),
];
pub(crate) static STARTUP_READY: EventSpec = EventSpec::new(
    "octarium::app",
    Level::Info,
    "app.startup.ready",
    "Foreground startup mounted",
    STARTUP_FIELDS,
);
pub(crate) static STARTUP_DEGRADED: EventSpec = EventSpec::new(
    "octarium::app",
    Level::Warn,
    "app.startup.degraded",
    "Foreground startup degraded",
    STARTUP_FIELDS,
);
pub(crate) static STARTUP_DISCARDED: EventSpec = EventSpec::new(
    "octarium::app",
    Level::Debug,
    "app.startup.discarded",
    "Startup publication discarded",
    FIELDS,
);
pub(crate) static SWITCH_DISPOSITION: EventSpec = EventSpec::new(
    "octarium::workspace",
    Level::Debug,
    "workspace.switch.disposition",
    "Workspace selection not admitted",
    &[FieldSpec::new(
        "disposition",
        FieldKind::Label(&["no_op", "busy", "picker_cancelled"]),
    )],
);
const SWITCH_FIELDS: &[FieldSpec] = &[
    FieldSpec::new("duration_ms", FieldKind::Unsigned),
    FieldSpec::new(
        "kind",
        FieldKind::Label(&["select", "add_project", "new_workspace", "rename"]),
    ),
    FieldSpec::new(
        "phase",
        FieldKind::Label(&["admitted", "acquire", "mount", "published"]),
    ),
    FieldSpec::new("resident_hit", FieldKind::Boolean),
    FieldSpec::new("from_workspace_ref", FieldKind::Reference),
    FieldSpec::new("to_workspace_ref", FieldKind::Reference),
];
pub(crate) static SWITCH_REQUESTED: EventSpec = EventSpec::new(
    "octarium::workspace",
    Level::Debug,
    "workspace.switch.requested",
    "Workspace selection operation admitted",
    SWITCH_FIELDS,
);
pub(crate) static SWITCH_COMPLETED: EventSpec = EventSpec::new(
    "octarium::workspace",
    Level::Info,
    "workspace.switch.completed",
    "Changed workspace selection mounted",
    SWITCH_FIELDS,
);
pub(crate) static SWITCH_FAILED: EventSpec = EventSpec::new(
    "octarium::workspace",
    Level::Error,
    "workspace.switch.failed",
    "Workspace selection failed",
    SWITCH_FIELDS,
);
pub(crate) static REMOVAL_CANCELLED: EventSpec = EventSpec::new(
    "octarium::workspace",
    Level::Info,
    "workspace.removal.cancelled",
    "User declined workspace removal",
    FIELDS,
);
pub(crate) static CLOSE_REQUESTED: EventSpec = EventSpec::new(
    "octarium::workspace",
    Level::Info,
    "app.close.requested",
    "Original native close admitted",
    FIELDS,
);
pub(crate) static CLOSE_CANCELLED: EventSpec = EventSpec::new(
    "octarium::workspace",
    Level::Info,
    "app.close.cancelled",
    "User cancelled native close",
    FIELDS,
);
pub(crate) static CLOSE_REFUSED: EventSpec = EventSpec::new(
    "octarium::workspace",
    Level::Warn,
    "app.close.refused",
    "Native close refused before commit",
    FIELDS,
);
pub(crate) static CLOSE_COMPLETED: EventSpec = EventSpec::new(
    "octarium::workspace",
    Level::Info,
    "app.close.completed",
    "Native close cleanup resolved",
    FIELDS,
);
pub(crate) static CLOSE_FAILED: EventSpec = EventSpec::new(
    "octarium::workspace",
    Level::Error,
    "app.close.failed",
    "Native close failed after commit",
    FIELDS,
);
pub(crate) static CLOSE_DISPOSITION: EventSpec = EventSpec::new(
    "octarium::workspace",
    Level::Debug,
    "app.close.disposition",
    "Native close not admitted",
    FIELDS,
);
pub static INVENTORY: &[&EventSpec] = &[
    &CLOSE_DISPOSITION,
    &SNAPSHOT_FEATURES,
    &SNAPSHOT_SESSION,
    &STARTUP_READY,
    &STARTUP_DEGRADED,
    &STARTUP_DISCARDED,
    &SWITCH_DISPOSITION,
    &SWITCH_REQUESTED,
    &SWITCH_COMPLETED,
    &SWITCH_FAILED,
    &REMOVAL_CANCELLED,
    &CLOSE_REQUESTED,
    &CLOSE_CANCELLED,
    &CLOSE_REFUSED,
    &CLOSE_COMPLETED,
    &CLOSE_FAILED,
    &SNAPSHOT_STARTUP,
    &SNAPSHOT_SESSIONS,
    &SNAPSHOT_WIRE,
    &SNAPSHOT_WORKSPACE,
    &SNAPSHOT_FILES_TERMINAL,
    &SNAPSHOT_UI,
];
const SNAPSHOT_FIELDS: &[FieldSpec] = &[
    FieldSpec::new("owner_resources_known", FieldKind::Boolean),
    FieldSpec::new("selected_owner_ref", FieldKind::Reference),
    FieldSpec::new(
        "startup_phase",
        FieldKind::Label(&["not_started", "resolving", "ready", "degraded"]),
    ),
    FieldSpec::new("dependencies_known", FieldKind::Boolean),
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
    FieldSpec::new("selected_present", FieldKind::Boolean),
    FieldSpec::new("resident_count", FieldKind::Unsigned),
    FieldSpec::new("session_count", FieldKind::Unsigned),
    FieldSpec::new("terminal_count", FieldKind::Unsigned),
    FieldSpec::new("counts_known", FieldKind::Boolean),
    FieldSpec::new("closing", FieldKind::Boolean),
    FieldSpec::new("switching", FieldKind::Boolean),
];
pub(crate) static SNAPSHOT_STARTUP: EventSpec = EventSpec::new(
    "octarium::app",
    Level::Debug,
    "diagnostic.startup.snapshot",
    "Current foreground startup state",
    SNAPSHOT_FIELDS,
);
pub(crate) static SNAPSHOT_SESSIONS: EventSpec = EventSpec::new(
    "octarium::runtime",
    Level::Debug,
    "diagnostic.sessions.snapshot",
    "Current retained session counts",
    SNAPSHOT_FIELDS,
);
pub(crate) static SNAPSHOT_WIRE: EventSpec = EventSpec::new(
    "octarium::runtime::wire",
    Level::Debug,
    "diagnostic.wire.snapshot",
    "Detailed capture begins now",
    SNAPSHOT_FIELDS,
);
pub(crate) static SNAPSHOT_WORKSPACE: EventSpec = EventSpec::new(
    "octarium::workspace",
    Level::Debug,
    "diagnostic.workspace.snapshot",
    "Current workspace transition state",
    SNAPSHOT_FIELDS,
);
pub(crate) static SNAPSHOT_FILES_TERMINAL: EventSpec = EventSpec::new(
    "octarium::files",
    Level::Debug,
    "diagnostic.files_terminal.snapshot",
    "Current retained terminal count",
    SNAPSHOT_FIELDS,
);
pub(crate) static SNAPSHOT_UI: EventSpec = EventSpec::new(
    "octarium::ui::performance",
    Level::Debug,
    "diagnostic.ui_performance.snapshot",
    "UI measurement availability",
    SNAPSHOT_FIELDS,
);

pub(crate) fn state_label(state: &octarium_domain::RuntimeState) -> &'static str {
    use octarium_domain::RuntimeState::*;
    match state {
        Dormant => "dormant",
        Starting => "starting",
        Idle => "idle",
        Running => "running",
        Retrying => "retrying",
        Compacting => "compacting",
        WaitingForInput => "waiting_for_input",
        Stopping => "stopping",
        Crashed { .. } => "crashed",
    }
}
pub(crate) static SNAPSHOT_FEATURES: EventSpec = EventSpec::new(
    "octarium::files",
    Level::Debug,
    "diagnostic.features.snapshot",
    "Current retained file and terminal resources",
    &[
        FieldSpec::new("file_count", FieldKind::Unsigned),
        FieldSpec::new("admitted_io_count", FieldKind::Unsigned),
        FieldSpec::new("admitted_io_known", FieldKind::Boolean),
        FieldSpec::new("files_known", FieldKind::Boolean),
        FieldSpec::new("terminals_known", FieldKind::Boolean),
        FieldSpec::new("terminal_running_count", FieldKind::Unsigned),
        FieldSpec::new("terminal_closing_count", FieldKind::Unsigned),
        FieldSpec::new("terminal_count", FieldKind::Unsigned),
        FieldSpec::new("terminal_cleanup_pending_count", FieldKind::Unsigned),
    ],
);
pub(crate) static SNAPSHOT_SESSION: EventSpec = EventSpec::new(
    "octarium::runtime",
    Level::Debug,
    "diagnostic.session.snapshot",
    "Current retained runtime observation",
    &[
        FieldSpec::new(
            "state",
            FieldKind::Label(&[
                "dormant",
                "starting",
                "idle",
                "running",
                "retrying",
                "compacting",
                "waiting_for_input",
                "stopping",
                "crashed",
            ]),
        ),
        FieldSpec::new("generation_known", FieldKind::Boolean),
        FieldSpec::new("backend_pending_known", FieldKind::Boolean),
    ],
);

#[cfg(test)]
mod tests {
    #[test]
    fn inventory_valid() {
        octarium_logging::validate_inventory(super::INVENTORY).unwrap();
    }
}
