//! Consumer-local admission verification; retry is decided only after all validators run.
use serde_json::Value;

pub(super) fn final_health(health: &Value) {
    for key in ["invalid_fields", "invalid_events", "oversized_records"] {
        assert_eq!(health[key], 0, "{key}");
    }
    assert_eq!(health["closed"], true, "final shutdown health");
    for key in ["manifest_failed", "file_start_failed"] {
        assert_eq!(health[key], false, "{key}");
    }
    for sink in ["files_text", "files_json"] {
        let state = &health[sink];
        assert!(
            matches!(state["status"].as_str(), Some("healthy" | "closed")),
            "{sink}: {state}"
        );
        assert_eq!(state["failure"], "none");
        for key in [
            "write_failed",
            "write_indeterminate",
            "abandoned",
            "pending",
            "in_flight",
        ] {
            assert_eq!(state[key], 0, "{sink}/{key}");
        }
        assert_eq!(state["accepted"], state["written"], "{sink}");
    }
}
pub(super) fn finish(missing: bool, before: &Value, after: &Value) -> bool {
    final_health(after);
    if missing {
        // `filtered` and `suppressed` are global pipeline counters without
        // per-record attribution: unrelated records can move them inside this
        // attempt window, so they cannot prove (or disprove) that this record
        // was admission loss. Only the drop counters are attributable here.
        assert!(
            after["control_dropped"].as_u64().unwrap()
                > before["control_dropped"].as_u64().unwrap()
                || after["files_json"]["contention_dropped"].as_u64().unwrap()
                    > before["files_json"]["contention_dropped"].as_u64().unwrap()
                || after["files_json"]["queue_dropped"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .zip(before["files_json"]["queue_dropped"].as_array().unwrap())
                    .any(|(a, b)| a.as_u64().unwrap() > b.as_u64().unwrap()),
            "missing without admission loss"
        );
        false
    } else {
        true
    }
}
pub(super) fn save_attempt(
    directory: &std::path::Path,
    run_id: &str,
    kind: &str,
    attempt: usize,
    before: &Value,
    after: &Value,
    config: &Value,
) {
    let output = std::path::Path::new(
        "/tmp/octarium-logging-instrumentation-dispatch/rework-r6-D12/attempts",
    )
    .join(run_id);
    std::fs::create_dir_all(&output).unwrap();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        if entry.file_type().unwrap().is_file() {
            std::fs::copy(entry.path(), output.join(entry.file_name())).unwrap();
        }
    }
    std::fs::write(output.join("evidence.json"),serde_json::to_vec_pretty(&serde_json::json!({"kind":kind,"attempt":attempt,"healthBefore":before,"finalHealth":after,"config":config})).unwrap()).unwrap();
}
pub(super) fn validate_records(records: &[Value], run_id: &str) {
    for record in records {
        assert_eq!(record["schema_version"], 1);
        assert_eq!(record["run_id"], run_id);
        assert!(record["record_seq"].as_u64().is_some());
        assert!(record["fields"].is_object());
        if let Some(spec) = crate::instrumentation::INVENTORY
            .iter()
            .find(|spec| record["event"] == spec.name())
        {
            assert_eq!(
                record["level"],
                format!("{:?}", spec.level()).to_uppercase()
            );
            assert_eq!(record["target"], spec.target());
            for field in record["fields"].as_object().unwrap().keys() {
                assert!(
                    spec.fields().iter().any(|allowed| allowed.name() == field),
                    "unexpected field {field}"
                );
            }
        }
        assert!(record["context"].is_object());
        assert!(serde_json::to_vec(record).unwrap().len() <= 4096);
    }
}
pub(super) fn feature_outcomes(
    records: &[Value],
    receipts: &[(octarium_logging::LogContext, octarium_logging::EmitOutcome)],
) -> bool {
    let mut missing = false;
    for (context, outcome) in receipts {
        let own: Vec<_> = records
            .iter()
            .filter(|r| {
                r["event"] == "diagnostic.features.snapshot"
                    && r["context"] == serde_json::to_value(context).unwrap()
            })
            .collect();
        assert!(own.len() <= 1);
        match outcome {
            octarium_logging::EmitOutcome::Submitted => {
                assert_eq!(own.len(), 1, "Submitted feature missing")
            }
            octarium_logging::EmitOutcome::NotAccepted
            | octarium_logging::EmitOutcome::Contended => {
                assert!(own.is_empty());
                missing = true;
            }
            other => panic!("feature not retryable {other:?}"),
        }
    }
    missing
}
pub(super) fn attempt_counts(
    records: &[Value],
    attempts: &[(&'static str, octarium_logging::LogContext)],
) {
    for record in records.iter().filter(|r| {
        r["event"]
            .as_str()
            .is_some_and(|event| event.starts_with("diagnostic."))
    }) {
        if !attempts.iter().any(|(name, _)| record["event"] == *name) {
            continue;
        }
        let expected = attempts
            .iter()
            .filter(|(name, context)| {
                record["event"] == *name
                    && record["context"] == serde_json::to_value(context).unwrap()
            })
            .count();
        assert!(expected > 0, "unexpected present diagnostic identity");
        assert!(
            records
                .iter()
                .filter(|other| other["event"] == record["event"]
                    && other["context"] == record["context"])
                .count()
                <= expected,
            "duplicate diagnostic record"
        );
    }
}
pub(super) fn required(
    records: &[Value],
    event: &str,
    context: &Value,
    validate: impl Fn(&Value),
) -> bool {
    let present: Vec<_> = records.iter().filter(|r| r["event"] == event).collect();
    assert!(present.len() <= 1, "duplicate {event}");
    for record in &present {
        check_record(record, context, &serde_json::json!({}));
        validate(record);
    }
    present.is_empty()
}
pub(super) fn check_record(record: &Value, context: &Value, fields: &Value) {
    assert_eq!(&record["context"], context);
    for (name, value) in fields.as_object().unwrap() {
        assert_eq!(&record["fields"][name], value, "{name}");
    }
}
#[test]
fn capture_verifier_rejects_present_errors_before_allowed_missing_and_terminal_health() {
    let healthy = serde_json::json!({"filtered":0,"suppressed":0,"closed":true,"invalid_fields":0,"invalid_events":0,"oversized_records":0,"manifest_failed":false,"file_start_failed":false,"control_dropped":0,"files_text":{"status":"closed","failure":"none","accepted":1,"written":1,"write_failed":0,"write_indeterminate":0,"abandoned":0,"pending":0,"in_flight":0},"files_json":{"status":"closed","failure":"none","accepted":1,"written":1,"write_failed":0,"write_indeterminate":0,"abandoned":0,"pending":0,"in_flight":0,"contention_dropped":0,"queue_dropped":[0,0,0,0,0]}});
    let mut loss = healthy.clone();
    loss["control_dropped"] = 1.into();
    assert!(!finish(true, &healthy, &loss));
    assert!(finish(false, &healthy, &healthy));
    for field in ["count", "phase", "context"] {
        let result = std::panic::catch_unwind(|| {
            let context = serde_json::json!({"operation_id":"expected"});
            let expected = serde_json::json!({"count":1,"phase":"ready"});
            let mut record =
                serde_json::json!({"event":"required.A","context":context,"fields":expected});
            match field {
                "count" => record["fields"]["count"] = 2.into(),
                "phase" => record["fields"]["phase"] = "wrong".into(),
                _ => record["context"]["operation_id"] = "wrong".into(),
            };
            let records = [record];
            let mut missing = required(&records, "required.A", &context, |record| {
                check_record(record, &context, &expected)
            });
            missing |= required(&records, "required.B", &context, |_| {});
            finish(missing, &healthy, &loss)
        });
        assert!(result.is_err());
    }
    // Filtering and suppression are global pipeline counters without
    // per-record attribution: moving them alone is not admission loss and must
    // not panic while a real drop counter explains the missing record.
    for key in ["filtered", "suppressed"] {
        let mut moved = loss.clone();
        moved[key] = 1.into();
        assert!(!finish(true, &healthy, &moved));
    }
    for key in ["invalid_fields", "invalid_events", "oversized_records"] {
        let mut bad = loss.clone();
        bad[key] = 1.into();
        assert!(std::panic::catch_unwind(|| finish(true, &healthy, &bad)).is_err());
    }
    for key in ["write_failed", "write_indeterminate", "abandoned"] {
        let mut bad = loss.clone();
        bad["files_text"][key] = 1.into();
        assert!(std::panic::catch_unwind(|| finish(true, &healthy, &bad)).is_err());
    }
    let mut bad = loss.clone();
    bad["files_json"]["status"] = "failed".into();
    assert!(std::panic::catch_unwind(|| finish(true, &healthy, &bad)).is_err());
    assert!(std::panic::catch_unwind(|| finish(true, &healthy, &healthy)).is_err());
}

#[test]
fn record_envelope_duplicates_filter_and_size_are_hard_failures() {
    let context = serde_json::json!({});
    let record = serde_json::json!({"schema_version":1,"run_id":"test","record_seq":1,"event":"required.A","fields":{},"context":{}});
    assert!(
        std::panic::catch_unwind(|| required(
            &[record.clone(), record.clone()],
            "required.A",
            &context,
            |_| {}
        ))
        .is_err()
    );
    let mut bad = record.clone();
    bad["schema_version"] = 2.into();
    assert!(std::panic::catch_unwind(|| validate_records(&[bad], "test")).is_err());
    let mut bad = record;
    bad["fields"]["oversize"] = serde_json::json!("x".repeat(4096));
    assert!(std::panic::catch_unwind(|| validate_records(&[bad], "test")).is_err());
}

#[test]
fn feature_receipt_cannot_mask_submitted_missing() {
    let context = octarium_logging::LogContext::new();
    assert!(
        std::panic::catch_unwind(|| feature_outcomes(
            &[],
            &[(context.clone(), octarium_logging::EmitOutcome::Submitted)]
        ))
        .is_err()
    );
    assert!(feature_outcomes(
        &[],
        &[(context, octarium_logging::EmitOutcome::Contended)]
    ));
}
