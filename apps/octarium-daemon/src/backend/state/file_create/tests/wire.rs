//! Exercise the real named dispatcher and strict typed DTOs over the real store.
use octarium_protocol::{OperationName, OperationRequest, Outcome, RequestId};
use octarium_wire::{WIRE_SCHEMA_VERSION, files::create::*};

use super::*;

fn scope(state: &DaemonState, workspace: &WorkspaceKey) -> WireFileCreateScope {
    WireFileCreateScope {
        backend: workspace.backend.as_str().into(),
        epoch: state.service.epoch,
        workspace: workspace.workspace.as_str().into(),
    }
}
fn answer(
    state: &DaemonState,
    origin: u64,
    action: WireFileCreateAction,
) -> Result<WireFileCreateReply, String> {
    answer_json(
        state,
        origin,
        serde_json::to_value(WireFileCreateRequest {
            schema: WIRE_SCHEMA_VERSION,
            action,
        })
        .unwrap(),
    )
}
fn answer_json(
    state: &DaemonState,
    origin: u64,
    arguments: serde_json::Value,
) -> Result<WireFileCreateReply, String> {
    let request = OperationRequest {
        id: RequestId::new(state.info().backend_id.clone(), state.info().epoch, 1),
        name: OperationName::new(OPERATION_FILE_CREATE).unwrap(),
        arguments,
    };
    match crate::ipc::dispatch::answer(state, origin, &request) {
        Outcome::Completed { body } => {
            let reply: WireFileCreateReply = serde_json::from_value(body).unwrap();
            reply.validate().unwrap();
            Ok(reply)
        }
        Outcome::Failed { error } => Err(error.code),
        other => panic!("unexpected wire outcome {other:?}"),
    }
}
fn capture(
    state: &DaemonState,
    workspace: &WorkspaceKey,
) -> (WireFileCreateScope, u64, WireFileOperationAuthority) {
    let scope = scope(state, workspace);
    let reply = answer(
        state,
        1,
        WireFileCreateAction::Capture {
            scope: scope.clone(),
            parent_relative: String::new(),
        },
    )
    .unwrap();
    let WireFileCreateValue::Captured {
        scope: returned,
        grant,
        authority,
    } = reply.value
    else {
        panic!("capture reply");
    };
    assert_eq!(returned, scope);
    (scope, grant, authority)
}
fn original(
    workspace: &WorkspaceKey,
    authority: WireFileOperationAuthority,
    name: &str,
) -> WireFileOperationIntent {
    WireFileOperationIntent {
        key: WireFileOperationKey {
            backend: workspace.backend.as_str().into(),
            workspace: workspace.workspace.as_str().into(),
            operation: FileOperationId::generate().unwrap().as_str().into(),
        },
        authority,
        kind: WireFileCreateKind::File,
        name: name.into(),
    }
}

#[test]
fn typed_dispatch_creates_once_and_inspects_without_current_workspace_or_root() {
    let (dir, state, workspace) = fixture();
    assert!(
        state
            .bootstrap()
            .capabilities
            .features
            .iter()
            .any(|f| f == FEATURE_FILE_CREATE)
    );
    acquire(&state, 1, &workspace);
    let (scope, grant, authority) = capture(&state, &workspace);
    let intent = original(&workspace, authority, "typed");
    let reply = answer(
        &state,
        1,
        WireFileCreateAction::Execute {
            scope: scope.clone(),
            grant,
            intent: intent.clone(),
        },
    )
    .unwrap();
    let WireFileCreateValue::Original {
        key,
        record: Some(record),
    } = reply.value
    else {
        panic!("original receipt");
    };
    assert_eq!(record.intent, intent);
    assert!(matches!(
        record.status,
        WireFileOperationStatus::Completed { .. }
    ));
    assert!(dir.path().join("project/typed").is_file());
    assert_eq!(
        answer(
            &state,
            1,
            WireFileCreateAction::Execute {
                scope,
                grant,
                intent
            }
        )
        .unwrap_err(),
        "denied"
    );
    state.release_origin(1);
    std::fs::rename(dir.path().join("project"), dir.path().join("moved")).unwrap();
    let observed = answer(
        &state,
        9,
        WireFileCreateAction::Inspect { key: key.clone() },
    )
    .unwrap();
    assert_eq!(
        observed.value,
        WireFileCreateValue::Original {
            key,
            record: Some(record)
        }
    );
    state.shutdown().unwrap();
}

#[test]
fn typed_dispatch_refuses_wrong_scope_and_damaged_payload_without_consuming_grant() {
    let (dir, state, workspace) = fixture();
    acquire(&state, 1, &workspace);
    let (scope, grant, authority) = capture(&state, &workspace);
    let intent = original(&workspace, authority, "safe");
    let mut stale_scope = scope.clone();
    stale_scope.epoch += 1;
    let mut stale_intent = intent.clone();
    stale_intent.authority.service_epoch = stale_scope.epoch;
    assert_eq!(
        answer(
            &state,
            1,
            WireFileCreateAction::Execute {
                scope: stale_scope,
                grant,
                intent: stale_intent
            }
        )
        .unwrap_err(),
        "stale_revision"
    );
    assert_eq!(
        answer(
            &state,
            2,
            WireFileCreateAction::Execute {
                scope: scope.clone(),
                grant,
                intent: intent.clone()
            }
        )
        .unwrap_err(),
        "denied"
    );
    let mut replaced = intent.clone();
    replaced.authority.parent = WireFileObjectIdentity::Unix {
        device: 9,
        inode: 9,
    };
    assert_eq!(
        answer(
            &state,
            1,
            WireFileCreateAction::Execute {
                scope: scope.clone(),
                grant,
                intent: replaced
            }
        )
        .unwrap_err(),
        "conflict"
    );
    let good = serde_json::to_value(WireFileCreateRequest {
        schema: WIRE_SCHEMA_VERSION,
        action: WireFileCreateAction::Execute {
            scope: scope.clone(),
            grant,
            intent: intent.clone(),
        },
    })
    .unwrap();
    for (path, value) in [
        ("/schema", serde_json::json!(WIRE_SCHEMA_VERSION + 1)),
        ("/action/intent/name", serde_json::json!("../escape")),
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(path).unwrap() = value;
        assert!(answer_json(&state, 1, bad).is_err());
    }
    assert!(!dir.path().join("project/safe").exists());
    answer(
        &state,
        1,
        WireFileCreateAction::Execute {
            scope,
            grant,
            intent,
        },
    )
    .unwrap();
    assert!(dir.path().join("project/safe").is_file());
    state.shutdown().unwrap();
}

#[test]
fn typed_directory_has_a_durable_result_and_missing_inspection_is_not_execution() {
    let (dir, state, workspace) = fixture();
    acquire(&state, 1, &workspace);
    let (scope, grant, authority) = capture(&state, &workspace);
    let mut intent = original(&workspace, authority, "folder");
    intent.kind = WireFileCreateKind::Directory;
    let reply = answer(
        &state,
        1,
        WireFileCreateAction::Execute {
            scope,
            grant,
            intent: intent.clone(),
        },
    )
    .unwrap();
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    assert!(matches!(
        reply.value,
        WireFileCreateValue::Original {
            record: Some(WireFileOperationRecord {
                status: WireFileOperationStatus::Refused {
                    reason: WireFileOperationRefusal::Unsupported,
                    ..
                },
                ..
            }),
            ..
        }
    ));
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    assert!(!dir.path().join("project/folder").exists());
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        assert!(matches!(
            reply.value,
            WireFileCreateValue::Original {
                record: Some(WireFileOperationRecord {
                    status: WireFileOperationStatus::Completed { .. },
                    ..
                }),
                ..
            }
        ));
        assert!(dir.path().join("project/folder").is_dir());
    }
    intent.key.operation = FileOperationId::generate().unwrap().as_str().into();
    let reply = answer(
        &state,
        1,
        WireFileCreateAction::Inspect {
            key: intent.key.clone(),
        },
    )
    .unwrap();
    assert_eq!(
        reply.value,
        WireFileCreateValue::Original {
            key: intent.key,
            record: None
        }
    );
    state.shutdown().unwrap();
}
