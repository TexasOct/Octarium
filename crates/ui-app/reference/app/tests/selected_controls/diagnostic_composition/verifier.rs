//! Expected route facts come from fixture-owned resources before capture, never output.
use serde_json::Value;

use super::super::super::capture_verifier;

#[derive(Clone)]
pub(super) struct ExpectedRecord {
    pub event: &'static str,
    pub context: Value,
    pub fields: Value,
    pub target: &'static str,
}

pub(super) fn verify(
    records: &[Value],
    expected: &[ExpectedRecord],
    run_id: &str,
    receipts: &[(octarium_logging::LogContext, octarium_logging::EmitOutcome)],
    before: &Value,
    after: &Value,
) -> bool {
    for record in records {
        assert!(
            !serde_json::to_string(record).unwrap().contains("PRIVATE_"),
            "private fixture content in capture"
        );
    }
    capture_verifier::validate_records(records, run_id);
    capture_verifier::final_health(after);
    for record in records
        .iter()
        .filter(|record| expected.iter().any(|e| record["event"] == e.event))
    {
        let matches: Vec<_> = expected
            .iter()
            .filter(|e| record["event"] == e.event && record["context"] == e.context)
            .collect();
        assert_eq!(matches.len(), 1, "unexpected present route identity");
        let required = matches[0];
        assert_eq!(record["level"], "DEBUG");
        assert_eq!(record["target"], required.target);
        assert_eq!(
            record["fields"], required.fields,
            "{} fields",
            required.event
        );
    }
    let mut missing = false;
    for required in expected {
        let count = records
            .iter()
            .filter(|r| r["event"] == required.event && r["context"] == required.context)
            .count();
        assert!(count <= 1, "duplicate required record");
        missing |= count == 0;
    }
    missing |= capture_verifier::feature_outcomes(records, receipts);
    capture_verifier::finish(missing, before, after)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn health() -> Value {
        serde_json::json!({"closed":true,"filtered":0,"suppressed":0,"invalid_fields":0,"invalid_events":0,"oversized_records":0,"manifest_failed":false,"file_start_failed":false,"control_dropped":0,"files_text":{"status":"closed","failure":"none","accepted":0,"written":0,"write_failed":0,"write_indeterminate":0,"abandoned":0,"pending":0,"in_flight":0},"files_json":{"status":"closed","failure":"none","accepted":0,"written":0,"write_failed":0,"write_indeterminate":0,"abandoned":0,"pending":0,"in_flight":0,"contention_dropped":0,"queue_dropped":[0,0,0,0,0]}})
    }
    #[test]
    fn composition_specific_wrong_present_fields_cannot_hide_behind_missing_and_loss() {
        let cases = [
            (
                "diagnostic.session.snapshot",
                serde_json::json!({"operation_id":"op","service_ref":"service","workspace_ref":"workspace","session_ref":"session","generation":1}),
                serde_json::json!({"state":"idle","generation_known":true,"backend_pending_known":false}),
            ),
            (
                "diagnostic.runtime_queue.snapshot",
                serde_json::json!({"operation_id":"op","service_ref":"service"}),
                serde_json::json!({"session_ref":"session","generation":1,"pending_command_count":2,"queue_phase":"idle"}),
            ),
            (
                "diagnostic.writer.snapshot",
                serde_json::json!({"operation_id":"op"}),
                serde_json::json!({"admitted_revision":1,"persisted_revision":1,"pending":false,"retirement_phase":"active"}),
            ),
            (
                "diagnostic.workspace.snapshot",
                serde_json::json!({"operation_id":"op"}),
                serde_json::json!({"scope":"workspace","selected_present":true,"selected_owner_ref":"workspace","startup_phase":"ready","dependencies_known":false,"owner_resources_known":true,"closing":false,"switching":false,"counts_known":true,"resident_count":0,"session_count":1}),
            ),
        ];
        let before = health();
        let mut after = before.clone();
        after["control_dropped"] = 1.into();
        for (event, context, fields) in cases {
            let target = match event {
                "diagnostic.writer.snapshot" => "octarium::persistence",
                "diagnostic.workspace.snapshot" => "octarium::workspace",
                _ => "octarium::runtime",
            };
            let expected = [
                ExpectedRecord {
                    event,
                    context: context.clone(),
                    fields: fields.clone(),
                    target,
                },
                ExpectedRecord {
                    event: "required.B",
                    context: serde_json::json!({}),
                    fields: serde_json::json!({}),
                    target: "octarium::runtime",
                },
            ];
            let record = serde_json::json!({"schema_version":1,"run_id":"test","record_seq":1,"event":event,"level":"DEBUG","target":target,"context":context,"fields":fields});
            for section in ["context", "fields"] {
                for key in record[section].as_object().unwrap().keys() {
                    let mut bad = record.clone();
                    bad[section][key] = match &record[section][key] {
                        Value::Bool(b) => Value::Bool(!b),
                        Value::Number(_) => serde_json::json!(99),
                        _ => serde_json::json!("wrong"),
                    };
                    assert!(
                        std::panic::catch_unwind(|| verify(
                            &[bad],
                            &expected,
                            "test",
                            &[],
                            &before,
                            &after
                        ))
                        .is_err(),
                        "{event}/{section}/{key}"
                    );
                }
            }
            for key in ["schema_version", "level", "target", "run_id"] {
                let mut bad = record.clone();
                bad[key] = serde_json::json!("wrong");
                assert!(
                    std::panic::catch_unwind(|| verify(
                        &[bad],
                        &expected,
                        "test",
                        &[],
                        &before,
                        &after
                    ))
                    .is_err()
                );
            }
            assert!(!verify(&[record], &expected, "test", &[], &before, &after));
        }
        assert!(
            std::panic::catch_unwind(|| verify(
                &[],
                &[],
                "test",
                &[(
                    octarium_logging::LogContext::new(),
                    octarium_logging::EmitOutcome::Submitted
                )],
                &before,
                &after
            ))
            .is_err()
        );
        let mut bad = after;
        bad["files_json"]["write_indeterminate"] = 1.into();
        assert!(std::panic::catch_unwind(|| verify(&[], &[], "test", &[], &before, &bad)).is_err());
    }
}
