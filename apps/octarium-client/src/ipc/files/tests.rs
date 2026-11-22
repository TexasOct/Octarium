//! Persisted file identity adaptation over an authenticated production lane.

use octarium_domain::workspace::WorkspaceFileId;
use octarium_wire::{ids::WirePath, registry::WireClientImport};

use super::*;
use crate::ipc::fixtures::ScriptedControl;

fn peer(workspace: WorkspaceKey, path: WorkspaceFileId, reply: WireFileReply) -> ScriptedControl {
    let artifact = WireClientImport {
        schema: WIRE_SCHEMA_VERSION,
        backend: octarium_wire::ids::WireBackendId::from_api(&workspace.backend),
        format: octarium_wire::registry::CLIENT_IMPORT_FORMAT.into(),
        bytes: vec![],
    };
    ScriptedControl::with_files(
        artifact,
        serde_json::json!({"projects": [], "workspaces": [], "workspace_naming": {}}),
        move |request| {
            assert_eq!(request.schema, WIRE_SCHEMA_VERSION);
            assert_eq!(request.workspace.to_api().unwrap(), workspace);
            let WireFileOperation::Resolve { path: requested } = request.operation else {
                panic!("expected persisted file resolution");
            };
            assert_eq!(requested.to_path_buf(), path.as_path());
            reply.clone()
        },
    )
}

fn workspace() -> WorkspaceKey {
    WorkspaceKey {
        backend: octarium_api::BackendId::parse("settings-import").unwrap(),
        workspace: octarium_domain::workspace::WorkspaceId::new(),
    }
}

#[cfg(feature = "nsh")]
#[test]
fn files_tree_refuses_missing_capabilities_before_opening_a_stream() {
    use octarium_wire::files::{FEATURE_FILES_TREE_DELTA, FEATURE_FILES_TREE_STREAM};

    let workspace = workspace();
    let artifact = WireClientImport {
        schema: WIRE_SCHEMA_VERSION,
        backend: octarium_wire::ids::WireBackendId::from_api(&workspace.backend),
        format: octarium_wire::registry::CLIENT_IMPORT_FORMAT.into(),
        bytes: vec![],
    };
    let peer = ScriptedControl::new(
        artifact,
        serde_json::json!({"projects": [], "workspaces": [], "workspace_naming": {}}),
    );
    for features in [
        vec![],
        vec![FEATURE_FILES_TREE_STREAM],
        vec![FEATURE_FILES_TREE_DELTA],
    ] {
        let mut bootstrap = peer.control.bootstrap().clone();
        bootstrap.capabilities.features = features.into_iter().map(str::to_owned).collect();
        let files = RemoteFiles::new(peer.control.client().clone(), workspace.clone(), &bootstrap);
        assert!(
            matches!(files.directory_replica(), Err(detail) if detail.contains("does not support Files directory patches"))
        );
    }
}

#[test]
fn persisted_file_identity_decodes_relative_and_absolute_paths() {
    let directory = tempfile::tempdir().unwrap();
    for resolved in [
        std::path::PathBuf::from("src/main.rs"),
        directory.path().join("main.rs"),
    ] {
        let workspace = workspace();
        let file = WorkspaceFileId::new("main.rs").unwrap();
        let peer = peer(
            workspace.clone(),
            file.clone(),
            WireFileReply {
                schema: WIRE_SCHEMA_VERSION,
                workspace: (&workspace).into(),
                outcome: Ok(WireFileValue::Resolved {
                    path: WirePath::from_path(&resolved).unwrap(),
                }),
            },
        );
        let files = RemoteFiles::new(
            peer.control.client().clone(),
            workspace,
            peer.control.bootstrap(),
        );
        assert_eq!(files.resolve_file(&file).unwrap().as_path(), resolved);
    }
}

#[test]
fn persisted_file_identity_preserves_failures_and_rejects_foreign_replies() {
    let workspace = workspace();
    let file = WorkspaceFileId::new("main.rs").unwrap();
    let good = WireFileReply {
        schema: WIRE_SCHEMA_VERSION,
        workspace: (&workspace).into(),
        outcome: Ok(WireFileValue::Closed),
    };
    let mut denied = good.clone();
    denied.outcome = Err(WireFileFailure::Denied);
    let mut schema = good.clone();
    schema.schema += 1;
    let mut foreign = good.clone();
    foreign.workspace = (&WorkspaceKey {
        backend: workspace.backend.clone(),
        workspace: octarium_domain::workspace::WorkspaceId::new(),
    })
        .into();
    for (reply, expected) in [
        (denied, "daemon file identity: Denied"),
        (good, "unexpected daemon file identity response"),
        (schema, "file response names another workspace or schema"),
        (foreign, "file response names another workspace or schema"),
    ] {
        let peer = peer(workspace.clone(), file.clone(), reply);
        let files = RemoteFiles::new(
            peer.control.client().clone(),
            workspace.clone(),
            peer.control.bootstrap(),
        );
        assert_eq!(files.resolve_file(&file).unwrap_err(), expected);
    }
}
