use super::*;
fn artifact() -> (BackendId, octarium_wire::WireClientImport) {
    let backend = BackendId::parse("settings-import").unwrap();
    let state = ClientStateV4::new("migration-input".into(), backend.clone());
    let artifact = octarium_wire::WireClientImport {
        schema: octarium_wire::WIRE_SCHEMA_VERSION,
        backend: octarium_wire::WireBackendId::from_api(&backend),
        format: octarium_wire::CLIENT_IMPORT_FORMAT.into(),
        bytes: serde_json::to_vec(&state).unwrap(),
    };
    (backend, artifact)
}
#[test]
fn shared_import_rejects_schema_backend_format_size_and_invalid_document() {
    let (backend, good) = artifact();
    assert!(validate_import(good.clone(), &backend).is_ok());
    let mut invalid = good.clone();
    invalid.schema += 1;
    assert!(validate_import(invalid, &backend).is_err());
    let mut invalid = good.clone();
    invalid.backend.value = "foreign".into();
    assert!(validate_import(invalid, &backend).is_err());
    let mut invalid = good.clone();
    invalid.format = "wrong".into();
    assert!(validate_import(invalid, &backend).is_err());
    let mut invalid = good.clone();
    invalid.bytes = vec![0; octarium_wire::MAX_CLIENT_IMPORT_BYTES + 1];
    assert!(validate_import(invalid, &backend).is_err());
    let mut invalid = good;
    invalid.bytes = b"{}".to_vec();
    assert!(validate_import(invalid, &backend).is_err());
}
#[test]
fn detached_store_rejects_corrupt_generation_and_registry_without_partial_write() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client-state-v4.json");
    let (backend, good) = artifact();
    let seed = validate_import(good, &backend).unwrap();
    let registry = || {
        Ok(octarium_api::snapshots::RegistrySnapshot {
            projects: vec![],
            workspaces: vec![],
        })
    };
    let store =
        ClientPreferenceStore::remote(&path, backend.clone(), Some(seed), registry).unwrap();
    let mut document = store.load_document().unwrap();
    document.generation = "wrong-generation".into();
    let wrong = serde_json::to_vec(&document).unwrap();
    std::fs::write(&path, &wrong).unwrap();
    assert!(ClientPreferenceStore::remote(&path, backend.clone(), None, registry).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), wrong);
    std::fs::write(&path, b"corrupt").unwrap();
    assert!(ClientPreferenceStore::remote(&path, backend, None, registry).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"corrupt");
}

use std::{
    os::unix::{fs::PermissionsExt, net::UnixListener},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use octarium_protocol::{
    ChannelId, ChunkTarget, Epoch, FrameKind, Limits, OperationRequest, OperationResult, Outcome,
    ServerIdentity, WireSchemaRange, decode_payload, deserialize, encode, serialize, split,
};
use octarium_transport::{Transport, UnixTransport, accept_with};
use octarium_wire::{WireBootstrap, WireCapabilities, WireServiceId};

// Real owner-only socket/token and production connect_socket; no daemon process.
struct ScriptedControl {
    control: ClientControl,
    imports: Arc<AtomicUsize>,
    server: Option<thread::JoinHandle<()>>,
    _socket_directory: tempfile::TempDir,
}
impl ScriptedControl {
    fn new(artifact: octarium_wire::WireClientImport, registry: serde_json::Value) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("daemon.sock");
        let token = octarium_bootstrap::token_path(&socket);
        std::fs::write(&token, "ab01cd23ef45").unwrap();
        std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o600)).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        let imports = Arc::new(AtomicUsize::new(0));
        let count = imports.clone();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let (session, mut lane) = accept_with(
                UnixTransport::from_stream(stream),
                ServerIdentity {
                    backend_id: "settings-import".into(),
                    epoch: Epoch(7),
                },
                Limits::default(),
                WireSchemaRange::new(8, 8),
                |hello| {
                    hello.check()?;
                    assert_eq!(hello.credential.as_deref(), Some("ab01cd23ef45"));
                    Ok(())
                },
            )
            .unwrap();
            while let Ok(frame) = lane.receive() {
                let (header, bytes) = decode_payload(&frame, &session.limits).unwrap();
                assert_eq!(header.kind, FrameKind::Request);
                let request: OperationRequest = deserialize(bytes).unwrap();
                let value = match request.name.as_str() {
                    octarium_wire::OPERATION_BOOTSTRAP => serde_json::to_value(WireBootstrap {
                        schema: octarium_wire::WIRE_SCHEMA_VERSION,
                        service: WireServiceId {
                            backend: octarium_wire::WireBackendId {
                                value: "settings-import".into(),
                            },
                            epoch: 7,
                        },
                        capabilities: WireCapabilities::catalog(),
                    })
                    .unwrap(),
                    octarium_wire::OPERATION_CLIENT_IMPORT => {
                        count.fetch_add(1, Ordering::SeqCst);
                        serde_json::to_value(&artifact).unwrap()
                    }
                    octarium_wire::OPERATION_REGISTRY_SNAPSHOT => registry.clone(),
                    other => panic!("unexpected operation {other}"),
                };
                let result = OperationResult {
                    id: request.id.clone(),
                    outcome: Outcome::Completed { body: value },
                };
                let bytes = serialize(&result).unwrap();
                // Exercise normal transport reassembly for the oversized artifact.
                if bytes.len() > 128 * 1024 {
                    for chunk in split(ChunkTarget::Result(request.id), 1, &bytes).unwrap() {
                        lane.send(
                            &encode(
                                FrameKind::Chunk,
                                ChannelId::CONTROL,
                                &chunk,
                                &session.limits,
                            )
                            .unwrap(),
                        )
                        .unwrap();
                    }
                } else {
                    lane.send(
                        &encode(
                            FrameKind::Result,
                            ChannelId::CONTROL,
                            &result,
                            &session.limits,
                        )
                        .unwrap(),
                    )
                    .unwrap();
                }
            }
        });
        let control = ClientControl::connect_socket(socket, "settings-tests", "0").unwrap();
        Self {
            control,
            imports,
            server: Some(server),
            _socket_directory: dir,
        }
    }
    fn empty(artifact: octarium_wire::WireClientImport) -> Self {
        Self::new(
            artifact,
            serde_json::json!({"projects": [], "workspaces": []}),
        )
    }
    fn count(&self) -> usize {
        self.imports.load(Ordering::SeqCst)
    }
}
impl Drop for ScriptedControl {
    fn drop(&mut self) {
        self.control.client().disconnect("owned fixture complete");
        self.server.take().unwrap().join().unwrap();
    }
}

#[test]
fn public_bootstrap_imports_once_only_when_missing_and_preserves_existing_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("client-state-v4.json");
    let (backend, artifact) = artifact();
    let peer = ScriptedControl::empty(artifact);
    let store = open_remote_preferences(&peer.control, directory.path(), backend.clone()).unwrap();
    assert_eq!(peer.count(), 1);
    let before = std::fs::read(&path).unwrap();
    let reopened =
        open_remote_preferences(&peer.control, directory.path(), backend.clone()).unwrap();
    assert_eq!(
        reopened.load_document().unwrap(),
        store.load_document().unwrap()
    );
    assert_eq!(
        peer.count(),
        1,
        "valid existing file must not request import"
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
    std::fs::write(&path, b"corrupt existing bytes").unwrap();
    assert!(open_remote_preferences(&peer.control, directory.path(), backend).is_err());
    assert_eq!(peer.count(), 1, "corruption never authorizes import");
    assert_eq!(std::fs::read(&path).unwrap(), b"corrupt existing bytes");
}

#[test]
fn public_bootstrap_refuses_each_invalid_import_without_creating_a_document() {
    let (backend, good) = artifact();
    let mut invalid = Vec::new();
    let mut schema = good.clone();
    schema.schema += 1;
    invalid.push(schema);
    let mut identity = good.clone();
    identity.backend.value = "foreign".into();
    invalid.push(identity);
    let mut format = good.clone();
    format.format = "wrong".into();
    invalid.push(format);
    let mut size = good.clone();
    size.bytes = vec![0; octarium_wire::MAX_CLIENT_IMPORT_BYTES + 1];
    invalid.push(size);
    let mut semantically_invalid = good.clone();
    let mut state: ClientStateV4 = serde_json::from_slice(&semantically_invalid.bytes).unwrap();
    state.version += 1;
    semantically_invalid.bytes = serde_json::to_vec(&state).unwrap();
    invalid.push(semantically_invalid);
    let mut document = good;
    document.bytes = b"{}".to_vec();
    invalid.push(document);
    for (ix, artifact) in invalid.into_iter().enumerate() {
        let directory = tempfile::tempdir().unwrap();
        let peer = ScriptedControl::empty(artifact);
        let error =
            open_remote_preferences(&peer.control, directory.path(), backend.clone()).unwrap_err();
        if ix < 4 {
            assert!(
                error.contains("incompatible client migration artifact"),
                "{error}"
            );
        } else if ix == 4 {
            assert!(error.contains("UnsupportedVersion"), "{error}");
        } else {
            assert!(
                error.contains("Invalid client migration artifact"),
                "{error}"
            );
        }
        assert_eq!(peer.count(), 1);
        assert!(!directory.path().join("client-state-v4.json").exists());
    }
}

#[test]
fn captured_registry_callback_refuses_foreign_replacement_backend_without_overwrite() {
    let directory = tempfile::tempdir().unwrap();
    let (backend, artifact) = artifact();
    let peer = ScriptedControl::empty(artifact);
    let store = open_remote_preferences(&peer.control, directory.path(), backend).unwrap();
    let path = directory.path().join("client-state-v4.json");
    let before = std::fs::read(&path).unwrap();
    // Replace only the fixture's endpoint: the store's cloned callback still
    // carries the original ClientControl and must reject a foreign handshake.
    peer.control
        .client()
        .disconnect("force captured callback reconnect");
    let socket = peer.control.socket().to_path_buf();
    std::fs::remove_file(&socket).unwrap();
    let listener = UnixListener::bind(&socket).unwrap();
    let replacement = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let (session, mut lane) = accept_with(
            UnixTransport::from_stream(stream),
            ServerIdentity {
                backend_id: "foreign".into(),
                epoch: Epoch(9),
            },
            Limits::default(),
            WireSchemaRange::new(8, 8),
            |hello| hello.check(),
        )
        .unwrap();
        let frame = lane.receive().unwrap();
        let (_, bytes) = decode_payload(&frame, &session.limits).unwrap();
        let request: OperationRequest = deserialize(bytes).unwrap();
        assert_eq!(request.name.as_str(), octarium_wire::OPERATION_BOOTSTRAP);
        let result = OperationResult {
            id: request.id,
            outcome: Outcome::Completed {
                body: serde_json::to_value(WireBootstrap {
                    schema: octarium_wire::WIRE_SCHEMA_VERSION,
                    service: WireServiceId {
                        backend: octarium_wire::WireBackendId {
                            value: "foreign".into(),
                        },
                        epoch: 9,
                    },
                    capabilities: WireCapabilities::catalog(),
                })
                .unwrap(),
            },
        };
        lane.send(
            &encode(
                FrameKind::Result,
                ChannelId::CONTROL,
                &result,
                &session.limits,
            )
            .unwrap(),
        )
        .unwrap();
        // No registry request is allowed onto the foreign backend.
        assert!(lane.receive_timeout(Duration::from_millis(100)).is_err());
    });
    assert!(
        store
            .apply(&octarium_store::persistence::ClientPreferences::new(
                octarium_domain::settings::appearance::AppearancePreference::Dark,
                octarium_domain::settings::appearance::ThemePreset::Amber,
                None
            ))
            .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
    replacement.join().unwrap();
    assert_eq!(peer.count(), 1);
}

#[test]
fn public_bootstrap_invalid_captured_registry_preserves_valid_existing_document() {
    let directory = tempfile::tempdir().unwrap();
    let (backend, artifact) = artifact();
    let path = directory.path().join("client-state-v4.json");
    let mut document: ClientStateV4 = serde_json::from_slice(&artifact.bytes).unwrap();
    document.generation = "remote-client-v1".into();
    let before = serde_json::to_vec(&document).unwrap();
    std::fs::write(&path, &before).unwrap();
    let peer = ScriptedControl::new(
        artifact,
        serde_json::json!({"projects": [{"id": "relative-forged-project", "display_name": "Invalid", "description": null}], "workspaces": []}),
    );
    assert!(open_remote_preferences(&peer.control, directory.path(), backend).is_err());
    assert_eq!(peer.count(), 0);
    assert_eq!(std::fs::read(&path).unwrap(), before);
}
