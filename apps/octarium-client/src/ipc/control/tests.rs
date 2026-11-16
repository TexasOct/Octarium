//! Typed control adapters exercised over the authenticated production connector.

use crate::ipc::fixtures::ScriptedControl;

fn artifact() -> (
    octarium_api::BackendId,
    octarium_wire::registry::WireClientImport,
) {
    let backend = octarium_api::BackendId::parse("settings-import").unwrap();
    let artifact = octarium_wire::registry::WireClientImport {
        schema: octarium_wire::WIRE_SCHEMA_VERSION,
        backend: octarium_wire::ids::WireBackendId::from_api(&backend),
        format: octarium_wire::registry::CLIENT_IMPORT_FORMAT.into(),
        bytes: vec![],
    };
    (backend, artifact)
}

#[test]
fn typed_control_decodes_registry_identity_and_registration() {
    let (backend, artifact) = artifact();
    let peer = ScriptedControl::empty(artifact);
    let service = peer.control.daemon_service_id().unwrap();
    assert_eq!(service.backend, backend);
    assert_eq!(service.epoch, 7);
    let registry = peer.control.registry_snapshot().unwrap();
    assert!(registry.projects.is_empty());
    assert!(registry.workspaces.is_empty());
    let root = tempfile::tempdir().unwrap();
    let project = peer
        .control
        .register_project_metadata(root.path(), "Registered", Some("Description".into()))
        .unwrap();
    assert_eq!(project.display_name, "Registered");
    assert_eq!(project.description.as_deref(), Some("Description"));
    assert_eq!(project.id.as_path(), root.path());
    let definition = octarium_domain::workspace::WorkspaceDefinition {
        id: octarium_domain::workspace::WorkspaceId::new(),
        project_id: project.id,
        name: "First workspace".into(),
        session_ids: vec![],
    };
    let key = peer
        .control
        .register_workspace_definition(&definition)
        .unwrap();
    assert_eq!(key.backend, backend);
    assert_eq!(key.workspace, definition.id);
}

#[test]
fn typed_control_fetches_opaque_client_import() {
    let (backend, mut artifact) = artifact();
    artifact.bytes = b"not a JSON document".to_vec();
    let peer = ScriptedControl::empty(artifact);
    assert_eq!(
        peer.control.client_import(&backend).unwrap(),
        b"not a JSON document"
    );
    let foreign = octarium_api::BackendId::parse("foreign").unwrap();
    assert!(peer.control.client_import(&foreign).is_err());
}

#[test]
fn typed_control_refuses_invalid_domain_registry_values() {
    let (_, artifact) = artifact();
    let peer = ScriptedControl::new(
        artifact,
        serde_json::json!({
            "projects": [{"id": "relative-forged-project", "display_name": "Invalid"}],
            "workspaces": [],
        }),
    );
    let registry_error = peer
        .control
        .registry()
        .unwrap()
        .to_api()
        .unwrap_err()
        .to_string();
    assert_eq!(
        peer.control.registry_snapshot().unwrap_err().to_string(),
        registry_error
    );
    let project_error = peer
        .control
        .register_project("relative-project", "Invalid", None)
        .unwrap()
        .project
        .to_api()
        .unwrap_err()
        .to_string();
    assert_eq!(
        peer.control
            .register_project_metadata("relative-project", "Invalid", None)
            .unwrap_err()
            .to_string(),
        project_error,
    );
}
