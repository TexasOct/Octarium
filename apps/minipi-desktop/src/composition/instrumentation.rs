//! Executable composition evidence; a window is not a ready workspace.
use minipi_logging::{FieldKind, FieldSpec};

minipi_logging::events! {
    pub static INVENTORY = {
        pub OWNER_SNAPSHOT: Debug, "minipi::workspace", "diagnostic.desktop_owner.snapshot", "Current concrete startup owner", { "owner_present" => Boolean, "dependencies_known" => Boolean, "selected_owner_ref" => Reference };
        pub APP_STARTING: Info, "minipi::app", "app.starting", "Application entry reached", {};
        pub WINDOW_OPENED: Info, "minipi::app", "app.window.opened", "Application window opened", {};
        pub WINDOW_FAILED: Error, "minipi::app", "app.window.failed", "Application window creation failed", {"reason" => Label(&["unknown"])};
        pub STARTUP_RESOLVED: Debug, "minipi::app", "app.startup.resolved", "Startup resources resolved", {"owner_present" => Boolean,
        "selection_present" => Boolean,
        "error_present" => Boolean,
        "project_count" => Unsigned,
        "workspace_count" => Unsigned,
        "metadata_changed" => Boolean};
        pub ACQUIRE_RESULT: Debug, "minipi::workspace", "workspace.acquire.result", "Workspace acquisition resolved", { "reason" => Label(&["ready", "failed", "deadline_exceeded"]), "phase" => Label(&["acquire"]) };
        pub RESTORE_COMPLETED: Info, "minipi::workspace", "workspace.restore.completed", "Saved layout restoration attempted", [RESTORE_FIELDS];
        pub RESTORE_PARTIAL: Warn, "minipi::workspace", "workspace.restore.partial", "Saved layout restoration partially admitted", [RESTORE_FIELDS];
        pub REMOVAL_COMPLETED: Info, "minipi::workspace", "workspace.removal.completed", "Workspace removal receipts adopted", [REMOVAL_FIELDS];
        pub REMOVAL_FAILED: Error, "minipi::workspace", "workspace.removal.failed", "Workspace removal failed", [REMOVAL_FIELDS];
        pub SAVE_REQUESTED: Debug, "minipi::files", "files.save.requested", "Explicit save intent observed", { "origin" => Label(&["explicit", "close_save", "conflict_overwrite", "recreate"]), "file_ref" => Reference };
        pub DRAFT_PERSISTED: Debug, "minipi::files", "files.draft.persisted", "Editor draft persisted", [DRAFT_FIELDS];
        pub DRAFT_FAILED: Error, "minipi::files", "files.draft.failed", "Editor draft persistence failed", [DRAFT_FIELDS];
        pub RECOVERY_RESULT: Info, "minipi::app", "app.recovery.result", "Explicit startup recovery resolved", {"owner_before" => Boolean,
        "owner_after" => Boolean,
        "skipped" => Boolean};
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
    logger: &minipi_logging::Logger,
    key: &minipi_api::WorkspaceKey,
) -> minipi_logging::LogContext {
    let backend = logger.reference(
        minipi_logging::IdentityKind::Service,
        None,
        key.backend.as_str(),
    );
    let mut context = minipi_logging::LogContext::new();
    if let Some(reference) = logger.reference(
        minipi_logging::IdentityKind::Workspace,
        backend.as_ref(),
        key.workspace.as_str(),
    ) {
        context = context.with_reference(minipi_logging::IdentityKind::Workspace, reference);
    }
    context
}
#[cfg(test)]
mod tests {
    #[test]
    fn inventory_valid() {
        minipi_logging::validate_inventory(super::INVENTORY).unwrap();
    }
}
