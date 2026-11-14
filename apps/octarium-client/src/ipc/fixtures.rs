//! Authenticated socket fixture shared by IPC and App bootstrap tests.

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

use crate::ClientControl;

// Real owner-only socket/token and production connect_socket; no daemon process.
pub(crate) struct ScriptedControl {
    pub(crate) control: ClientControl,
    #[cfg(feature = "nsh")]
    imports: Arc<AtomicUsize>,
    server: Option<thread::JoinHandle<()>>,
    _socket_directory: tempfile::TempDir,
}
impl ScriptedControl {
    pub(crate) fn new(
        artifact: octarium_wire::WireClientImport,
        registry: serde_json::Value,
    ) -> Self {
        Self::with_files(artifact, registry, |_| panic!("unexpected files operation"))
    }

    pub(crate) fn with_files(
        artifact: octarium_wire::WireClientImport,
        registry: serde_json::Value,
        files: impl Fn(octarium_wire::WireFileAccess) -> octarium_wire::WireFileReply + Send + 'static,
    ) -> Self {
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
                WireSchemaRange::new(
                    octarium_wire::MIN_WIRE_SCHEMA_VERSION,
                    octarium_wire::WIRE_SCHEMA_VERSION,
                ),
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
                    octarium_wire::OPERATION_REGISTRY_REGISTER_PROJECT => {
                        let request: octarium_wire::WireRegisterProjectRequest =
                            serde_json::from_value(request.arguments.clone()).unwrap();
                        serde_json::json!({"project": {
                            "id": request.root,
                            "display_name": request.display_name,
                            "description": request.description,
                        }})
                    }
                    octarium_wire::OPERATION_REGISTRY_REGISTER_WORKSPACE => {
                        let request: octarium_wire::WireRegisterWorkspaceRequest =
                            serde_json::from_value(request.arguments.clone()).unwrap();
                        serde_json::json!({"workspace": {
                            "backend": "settings-import",
                            "workspace": request.definition.id,
                        }})
                    }
                    octarium_wire::OPERATION_FILE_ACCESS => {
                        let request = serde_json::from_value(request.arguments.clone()).unwrap();
                        serde_json::to_value(files(request)).unwrap()
                    }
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
            #[cfg(feature = "nsh")]
            imports,
            server: Some(server),
            _socket_directory: dir,
        }
    }
    pub(crate) fn empty(artifact: octarium_wire::WireClientImport) -> Self {
        Self::new(
            artifact,
            serde_json::json!({"projects": [], "workspaces": []}),
        )
    }
    #[cfg(feature = "nsh")]
    pub(crate) fn count(&self) -> usize {
        self.imports.load(Ordering::SeqCst)
    }
}
impl Drop for ScriptedControl {
    fn drop(&mut self) {
        self.control.client().disconnect("owned fixture complete");
        self.server.take().unwrap().join().unwrap();
    }
}
