use serde_json::{Value, json};

use super::*;

fn intent() -> operations::FileOperationIntent {
    operations::FileOperationIntent {
        key: operations::FileOperationKey {
            backend: api::BackendId::parse("file-create").unwrap(),
            workspace: WorkspaceId::new(),
            operation: operations::FileOperationId::parse("12".repeat(24)).unwrap(),
        },
        authority: operations::FileOperationAuthority {
            service_epoch: u64::MAX as u128 + 42,
            root: operations::FileObjectIdentity::Unix {
                device: 1,
                inode: 2,
            },
            parent: operations::FileObjectIdentity::Unix {
                device: 1,
                inode: 3,
            },
            parent_relative: "src".into(),
        },
        kind: operations::FileCreateKind::File,
        name: "new.rs".into(),
    }
}
fn scope(intent: &operations::FileOperationIntent) -> WireFileCreateScope {
    WireFileCreateScope {
        backend: intent.key.backend.as_str().into(),
        epoch: intent.authority.service_epoch,
        workspace: intent.key.workspace.as_str().into(),
    }
}
fn execute() -> WireFileCreateRequest {
    let intent = intent();
    WireFileCreateRequest {
        schema: crate::WIRE_SCHEMA_VERSION,
        action: WireFileCreateAction::Execute {
            scope: scope(&intent),
            grant: 9,
            intent: (&intent).into(),
        },
    }
}

#[test]
fn strict_requests_round_trip_without_truncating_daemon_epochs() {
    let intent = intent();
    for action in [
        WireFileCreateAction::Capture {
            scope: scope(&intent),
            parent_relative: String::new(),
        },
        WireFileCreateAction::Execute {
            scope: scope(&intent),
            grant: 9,
            intent: (&intent).into(),
        },
        WireFileCreateAction::Inspect {
            key: (&intent.key).into(),
        },
    ] {
        let request = WireFileCreateRequest {
            schema: crate::WIRE_SCHEMA_VERSION,
            action,
        };
        request.validate().unwrap();
        let json = serde_json::to_value(&request).unwrap();
        if !matches!(request.action, WireFileCreateAction::Inspect { .. }) {
            assert_eq!(
                json["action"]["scope"]["epoch"],
                intent.authority.service_epoch.to_string()
            );
        }
        let decoded: WireFileCreateRequest = serde_json::from_value(json).unwrap();
        assert_eq!(decoded, request);
        decoded.validate().unwrap();
    }
    let wire = WireFileOperationIntent::from(&intent);
    assert_eq!(wire.to_api().unwrap(), intent);
}

#[test]
fn malformed_or_foreign_requests_fail_before_backend_admission() {
    let good = serde_json::to_value(execute()).unwrap();
    for (path, value) in [
        ("/schema", json!(crate::WIRE_SCHEMA_VERSION + 1)),
        ("/action/grant", json!(0)),
        ("/action/scope/epoch", json!("0")),
        ("/action/scope/backend", json!("other")),
        (
            "/action/intent/key/workspace",
            json!(WorkspaceId::new().as_str()),
        ),
        ("/action/intent/key/operation", json!("12")),
        ("/action/intent/authority/service_epoch", json!("1")),
        (
            "/action/intent/authority/parent_relative",
            json!("../escape"),
        ),
        ("/action/intent/name", json!("../../escape")),
        ("/action/intent/name", json!("a".repeat(256))),
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(path).unwrap() = value;
        let decoded: WireFileCreateRequest = serde_json::from_value(bad).unwrap();
        assert!(decoded.validate().is_err(), "accepted {path}");
    }
    for parent in ["/absolute", "a//b", "a/../b", "a\\b", "a\0b", "a/", "."] {
        let capture = WireFileCreateRequest {
            schema: crate::WIRE_SCHEMA_VERSION,
            action: WireFileCreateAction::Capture {
                scope: scope(&intent()),
                parent_relative: parent.into(),
            },
        };
        assert!(capture.validate().is_err(), "accepted {parent:?}");
    }
}

#[test]
fn unknown_nested_fields_tags_and_missing_epoch_are_not_defaulted() {
    let good = serde_json::to_value(execute()).unwrap();
    for path in [
        "",
        "/action",
        "/action/scope",
        "/action/intent",
        "/action/intent/key",
        "/action/intent/authority",
        "/action/intent/authority/root",
    ] {
        let mut bad = good.clone();
        bad.pointer_mut(path)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert("future_authority".into(), json!(true));
        assert!(
            serde_json::from_value::<WireFileCreateRequest>(bad).is_err(),
            "ignored {path}"
        );
    }
    for (path, value) in [
        ("/action/kind", json!("save")),
        ("/action/scope/epoch", Value::Null),
        ("/action/intent/authority/root/platform", json!("path")),
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(path).unwrap() = value;
        assert!(serde_json::from_value::<WireFileCreateRequest>(bad).is_err());
    }
}

#[test]
fn all_original_receipts_round_trip_and_validate_their_actual_phase_revision() {
    let intent = intent();
    let entry = operations::FileObjectIdentity::Unix {
        device: 1,
        inode: 4,
    };
    let mut statuses = vec![
        (1, operations::FileOperationStatus::Prepared),
        (2, operations::FileOperationStatus::InFlight),
        (3, operations::FileOperationStatus::Completed { entry }),
        (
            3,
            operations::FileOperationStatus::Unknown {
                detail: "original receipt unavailable".into(),
            },
        ),
    ];
    for reason in [
        operations::FileOperationRefusal::Collision,
        operations::FileOperationRefusal::StaleAuthority,
        operations::FileOperationRefusal::Unsupported,
        operations::FileOperationRefusal::Denied,
        operations::FileOperationRefusal::NoEffect,
    ] {
        statuses.push((
            2,
            operations::FileOperationStatus::Refused {
                reason,
                detail: "no effect".into(),
            },
        ));
    }
    for (revision, status) in statuses {
        let record = operations::FileOperationRecord {
            intent: intent.clone(),
            revision,
            status,
        };
        let reply = WireFileCreateReply {
            schema: crate::WIRE_SCHEMA_VERSION,
            value: WireFileCreateValue::Original {
                key: (&intent.key).into(),
                record: Some((&record).into()),
            },
        };
        reply.validate().unwrap();
        let decoded: WireFileCreateReply =
            serde_json::from_value(serde_json::to_value(&reply).unwrap()).unwrap();
        assert_eq!(reply, decoded);
        let WireFileCreateValue::Original {
            record: Some(wire), ..
        } = decoded.value
        else {
            panic!("missing original");
        };
        assert_eq!(wire.to_api().unwrap(), record);
        let mut bad = wire;
        bad.revision = 0;
        assert!(bad.to_api().is_err());
    }
}

#[test]
fn replies_preserve_missing_original_and_refuse_foreign_or_inconsistent_evidence() {
    let intent = intent();
    let missing = WireFileCreateReply {
        schema: crate::WIRE_SCHEMA_VERSION,
        value: WireFileCreateValue::Original {
            key: (&intent.key).into(),
            record: None,
        },
    };
    missing.validate().unwrap();
    let mut captured = WireFileCreateReply {
        schema: crate::WIRE_SCHEMA_VERSION,
        value: WireFileCreateValue::Captured {
            scope: scope(&intent),
            grant: 9,
            authority: (&intent.authority).into(),
        },
    };
    captured.validate().unwrap();
    if let WireFileCreateValue::Captured { authority, .. } = &mut captured.value {
        authority.service_epoch += 1;
    }
    assert!(captured.validate().is_err());
    let record = operations::FileOperationRecord {
        intent: intent.clone(),
        revision: 3,
        status: operations::FileOperationStatus::Completed {
            entry: intent.authority.parent,
        },
    };
    let foreign = operations::FileOperationKey {
        operation: operations::FileOperationId::generate().unwrap(),
        ..intent.key.clone()
    };
    let reply = WireFileCreateReply {
        schema: crate::WIRE_SCHEMA_VERSION,
        value: WireFileCreateValue::Original {
            key: (&foreign).into(),
            record: Some((&record).into()),
        },
    };
    assert!(reply.validate().is_err());
}
