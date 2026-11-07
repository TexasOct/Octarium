//! Executable composition evidence; a window is not a ready workspace.
use octarium_logging::{FieldKind, FieldSpec};

octarium_logging::events! {
    pub static INVENTORY = {
        pub OWNER_SNAPSHOT: Debug, "octarium::workspace", "diagnostic.desktop_owner.snapshot", "Current concrete startup owner", { "owner_present" => Boolean, "dependencies_known" => Boolean, "selected_owner_ref" => Reference };
        pub APP_STARTING: Info, "octarium::app", "app.starting", "Application entry reached", {};
        pub WINDOW_OPENED: Info, "octarium::app", "app.window.opened", "Application window opened", {};
        pub WINDOW_FAILED: Error, "octarium::app", "app.window.failed", "Application window creation failed", {"reason" => Label(&["unknown"])};
        pub STARTUP_RESOLVED: Debug, "octarium::app", "app.startup.resolved", "Startup resources resolved", {"owner_present" => Boolean,
        "selection_present" => Boolean,
        "error_present" => Boolean,
        "project_count" => Unsigned,
        "workspace_count" => Unsigned,
        "metadata_changed" => Boolean};
        pub ACQUIRE_RESULT: Debug, "octarium::workspace", "workspace.acquire.result", "Workspace acquisition resolved", { "reason" => Label(&["ready", "failed", "deadline_exceeded"]), "phase" => Label(&["acquire"]) };
        pub RESTORE_COMPLETED: Info, "octarium::workspace", "workspace.restore.completed", "Saved layout restoration attempted", [RESTORE_FIELDS];
        pub RESTORE_PARTIAL: Warn, "octarium::workspace", "workspace.restore.partial", "Saved layout restoration partially admitted", [RESTORE_FIELDS];
        pub REMOVAL_COMPLETED: Info, "octarium::workspace", "workspace.removal.completed", "Workspace removal receipts adopted", [REMOVAL_FIELDS];
        pub REMOVAL_FAILED: Error, "octarium::workspace", "workspace.removal.failed", "Workspace removal failed", [REMOVAL_FIELDS];
        pub SAVE_REQUESTED: Debug, "octarium::files", "files.save.requested", "Explicit save intent observed", { "origin" => Label(&["explicit", "close_save", "conflict_overwrite", "recreate"]), "file_ref" => Reference };
        pub DRAFT_PERSISTED: Debug, "octarium::files", "files.draft.persisted", "Editor draft persisted", [DRAFT_FIELDS];
        pub DRAFT_FAILED: Error, "octarium::files", "files.draft.failed", "Editor draft persistence failed", [DRAFT_FIELDS];
        pub RECOVERY_RESULT: Info, "octarium::app", "app.recovery.result", "Explicit startup recovery resolved", {"owner_before" => Boolean,
        "owner_after" => Boolean,
        "skipped" => Boolean};
        pub TERMINAL_REPLAY_RESET: Warn, "octarium::terminal", "terminal.replay.reset", "Terminal display reset to daemon-retained output", {"first" => Unsigned};
    }
}

const DRAFT_FIELDS: &[FieldSpec] = &[
    FieldSpec::new("count", FieldKind::Unsigned),
    FieldSpec::new("revision", FieldKind::Unsigned),
    FieldSpec::new("file_ref", FieldKind::Reference),
    FieldSpec::new("reason", FieldKind::Label(&["unknown"])),
];
const RESTORE_FIELDS: &[FieldSpec] = &[
    FieldSpec::new("saved_present", FieldKind::Boolean),
    FieldSpec::new("rejected_count", FieldKind::Unsigned),
    FieldSpec::new("admission_error_count", FieldKind::Unsigned),
];

const REMOVAL_FIELDS: &[FieldSpec] = &[
    FieldSpec::new("workspace_ref", FieldKind::Reference),
    FieldSpec::new("workspace_count", FieldKind::Unsigned),
    FieldSpec::new("selected", FieldKind::Boolean),
    FieldSpec::new(
        "phase",
        FieldKind::Label(&[
            "validate",
            "release",
            "persistence",
            "adoption",
            "completed",
        ]),
    ),
    FieldSpec::new("project_present", FieldKind::Boolean),
    FieldSpec::new(
        "effect",
        FieldKind::Label(&["confirmed", "uncertain", "none"]),
    ),
    FieldSpec::new("duration_ms", FieldKind::Unsigned),
];

/// Exact Backend/workspace scope is pseudonymized; never print either canonical identity.
pub(crate) fn workspace_context(
    logger: &octarium_logging::Logger,
    key: &octarium_api::WorkspaceKey,
) -> octarium_logging::LogContext {
    let backend = logger.reference(
        octarium_logging::IdentityKind::Service,
        None,
        key.backend.as_str(),
    );
    let mut context = octarium_logging::LogContext::new();
    if let Some(reference) = logger.reference(
        octarium_logging::IdentityKind::Workspace,
        backend.as_ref(),
        key.workspace.as_str(),
    ) {
        context = context.with_reference(octarium_logging::IdentityKind::Workspace, reference);
    }
    context
}
#[cfg(test)]
mod tests {
    #[test]
    fn inventory_valid() {
        octarium_logging::validate_inventory(super::INVENTORY).unwrap();
    }
}
