//! A clean post-End EOF must not discard a parser's queued tail.
use std::{os::unix::net::UnixStream, sync::Mutex};

use octarium_transport::{OutputConnector, OutputLane, TransportError, UnixTransport};

use super::*;

struct Connector(Mutex<Option<UnixStream>>);
impl OutputConnector for Connector {
    fn connect(&self, _: OutputGrant) -> Result<OutputLane, TransportError> {
        let lane = UnixTransport::from_stream(self.0.lock().unwrap().take().unwrap());
        Ok(OutputLane {
            writer: lane.try_clone().unwrap(),
            cancel: lane.try_clone().unwrap(),
            reader: Box::new(lane),
        })
    }
}
#[test]
fn clean_eof_after_end_preserves_queued_bytes_and_final_parser_credit() {
    let fixture = Fixture::new();
    let remote = fixture.terminal();
    let target = remote.target.clone();
    drop(remote);
    let socket = fixture._directory.path().join("d.sock");
    let hello = crate::ipc::hello_for_socket(&socket, "output-eof-test", "test").unwrap();
    let transport = octarium_transport::connect_unix(&socket).unwrap();
    let (receiver, sender) = UnixStream::pair().unwrap();
    let connector = Arc::new(Connector(Mutex::new(Some(receiver))));
    let (client, _) =
        RemoteClient::connect_with_output(transport, &hello, Some(connector)).unwrap();
    let service = client.acquire_workspace(&target.workspace).unwrap();
    let scope = client
        .output_scopes
        .scope(&target.workspace.to_api().unwrap());
    let stream = target.terminal;
    let peer = thread::spawn(move || {
        let mut peer = UnixTransport::from_stream(sender);
        for message in [
            OutputMessage::Ready {
                stream,
                generation: 1,
                first: 0,
                next: 4,
                cursor: 0,
                window: OUTPUT_WINDOW_BYTES,
                prelude: Vec::new(),
            },
            OutputMessage::Metadata(
                serde_json::to_vec(&WirePtyOutputMetadata {
                    schema: WIRE_SCHEMA_VERSION,
                    status: WirePtyStatus::Exited { code: 0 },
                    agent: None,
                })
                .unwrap(),
            ),
            OutputMessage::Data {
                generation: 1,
                offset: 0,
                bytes: b"tail".to_vec(),
            },
            OutputMessage::End {
                generation: 1,
                next: 4,
            },
        ] {
            peer.send(&message.encode().unwrap()).unwrap();
        }
        // Drop, rather than shutdown/reset, so the receiver sees clean EOF.
    });
    let output = OutputStream::open(
        &client,
        &scope,
        WirePtyOutputAttach {
            target,
            service: (&service).into(),
            cursor: 0,
            attach_seq: 0,
        },
    )
    .unwrap();
    peer.join().unwrap();
    wait(|| output.shared.inbox.lock().unwrap().clean_eof);
    let mut bytes = Vec::new();
    let mut ended = false;
    while let Some(event) = output.try_pull().unwrap() {
        bytes.extend_from_slice(&event.bytes);
        output.parsed(event.next).unwrap();
        ended |= matches!(event.status, WirePtyStatus::Exited { code: 0 });
    }
    assert_eq!(bytes, b"tail");
    assert!(ended);
    assert_eq!(output.shared.inbox.lock().unwrap().outstanding, 0);
}
