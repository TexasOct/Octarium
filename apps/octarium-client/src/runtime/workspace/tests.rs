//! Display metadata follows admitted controls, never workspace mutation authority.
use super::*;
use crate::ipc::fixtures::ScriptedControl;

#[test]
fn hostname_refresh_tracks_replaced_control_and_unknown_without_mutating_authority() {
    let mut worker = session::closing::tests::worker();
    let backend = octarium_api::BackendId::parse("settings-import").unwrap();
    let artifact = octarium_wire::registry::WireClientImport {
        schema: octarium_wire::WIRE_SCHEMA_VERSION,
        backend: octarium_wire::ids::WireBackendId::from_api(&backend),
        format: octarium_wire::registry::CLIENT_IMPORT_FORMAT.into(),
        bytes: vec![],
    };
    let original = ScriptedControl::with_hostname(artifact.clone(), Some("original-host".into()));
    let replacement =
        ScriptedControl::with_hostname(artifact.clone(), Some("replacement-host".into()));
    let unknown = ScriptedControl::with_hostname(artifact, None);
    worker
        .backend
        .install_test_control(original.control.clone());
    let service = original.control.daemon_service_id().unwrap();
    worker.model.registry_service = Some(service.clone());
    worker.model.status = Status::SelectWorkspace;
    assert!(worker.refresh_server_hostname());
    assert_eq!(
        worker.model.server_hostname.as_deref(),
        Some("original-host")
    );
    assert!(!worker.refresh_server_hostname());
    worker
        .backend
        .install_test_control(replacement.control.clone());
    assert!(worker.refresh_server_hostname());
    assert_eq!(
        worker.model.server_hostname.as_deref(),
        Some("replacement-host")
    );
    worker.backend.install_test_control(unknown.control.clone());
    assert!(worker.refresh_server_hostname());
    assert_eq!(worker.model.server_hostname, None);
    assert!(!worker.refresh_server_hostname());
    assert_eq!(worker.model.registry_service.as_ref(), Some(&service));
    assert_eq!(worker.model.status, Status::SelectWorkspace);
    worker.model.server_hostname = Some("retired-host".into());
    worker.backend.disconnect();
    assert!(worker.refresh_server_hostname());
    assert_eq!(worker.model.server_hostname, None);
}
