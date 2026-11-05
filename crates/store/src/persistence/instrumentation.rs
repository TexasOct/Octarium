//! Actual writer publication and first retirement outcome only.
use minipi_logging::{FieldKind, FieldSpec};

minipi_logging::events! {
    pub static INVENTORY = {
        pub(super) WRITER_SNAPSHOT: Debug, "minipi::persistence", "diagnostic.writer.snapshot", "Current admitted preference writer state", { "admitted_revision" => Unsigned, "persisted_revision" => Unsigned, "pending" => Boolean, "retirement_phase" => Label(&["active", "retiring", "terminal"]) };
        pub(super) PREFERENCES_FLUSHED: Debug, "minipi::persistence", "persistence.preferences.flushed", "Client preference write completed", [FIELDS];
        pub(super) PREFERENCES_FAILED: Error, "minipi::persistence", "persistence.preferences.failed", "Client preference write failed", [FIELDS];
        pub(super) WRITER_FINALIZED: Info, "minipi::persistence", "persistence.writer.finalized", "Original writer physically retired", [FIELDS];
        pub(super) WRITER_FAILED: Error, "minipi::persistence", "persistence.writer.failed", "Original writer finalization failed", [FIELDS];
    }
}
const FIELDS: &[FieldSpec] = &[
    FieldSpec::new("revision", FieldKind::Unsigned),
    FieldSpec::new("preferences_present", FieldKind::Boolean),
    FieldSpec::new("navigation_present", FieldKind::Boolean),
    FieldSpec::new("fonts_present", FieldKind::Boolean),
    FieldSpec::new("syntax_present", FieldKind::Boolean),
    FieldSpec::new("snapshot_count", FieldKind::Unsigned),
    FieldSpec::new("file_language_count", FieldKind::Unsigned),
    FieldSpec::new("removal_count", FieldKind::Unsigned),
    FieldSpec::new("duration_ms", FieldKind::Unsigned),
    FieldSpec::new("retirement_complete", FieldKind::Boolean),
    FieldSpec::new(
        "outcome",
        FieldKind::Label(&["persisted", "failed", "timed_out"]),
    ),
    FieldSpec::new(
        "reason",
        FieldKind::Label(&[
            "unknown",
            "deadline_exceeded",
            "not_activated",
            "validation",
            "io",
            "encoding",
        ]),
    ),
    FieldSpec::new("effect", FieldKind::Label(&["uncertain", "confirmed"])),
];

#[cfg(test)]
mod tests {
    #[test]
    fn inventory_valid() {
        minipi_logging::validate_inventory(super::INVENTORY).unwrap();
    }
}
