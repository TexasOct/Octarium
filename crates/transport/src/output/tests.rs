use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use octarium_protocol::OUTPUT_WINDOW_BYTES;

use super::*;
use crate::{FrameLane, UnixAcceptor};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn socket_path() -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "octarium-output-{}-{stamp}-{count}.sock",
        std::process::id()
    ))
}

#[test]
fn unix_output_authenticates_and_exchanges_frames_on_the_shared_lane() {
    let path = socket_path();
    let listener = UnixAcceptor::bind(&path).unwrap();
    let connector = UnixOutputConnector::new(path, "test-credential".into());
    let grant = OutputGrant([7; 32]);
    // OutputLane is the same ownership contract, not a wrapper with its own I/O.
    let mut lane: FrameLane = connector.connect(grant.clone()).unwrap();
    let mut peer = listener.accept().unwrap();
    let bind = peer.receive_timeout(Duration::from_secs(1)).unwrap();
    assert_eq!(
        OutputMessage::decode(&bind).unwrap(),
        OutputMessage::Bind {
            grant,
            credential: b"test-credential".to_vec(),
        }
    );
    let ready = OutputMessage::Ready {
        stream: 9,
        generation: 1,
        first: 4,
        next: 8,
        cursor: 4,
        window: OUTPUT_WINDOW_BYTES,
        prelude: Vec::new(),
    };
    peer.send(&ready.encode().unwrap()).unwrap();
    assert_eq!(
        OutputMessage::decode(&lane.reader.receive_timeout(Duration::from_secs(1)).unwrap())
            .unwrap(),
        ready
    );
    let credit = OutputMessage::Consumed {
        generation: 1,
        next: 8,
    };
    lane.writer.send(&credit.encode().unwrap()).unwrap();
    assert_eq!(
        OutputMessage::decode(&peer.receive_timeout(Duration::from_secs(1)).unwrap()).unwrap(),
        credit
    );
    // Cancellation belongs to the same native endpoint as the other handles.
    lane.cancel.shutdown().unwrap();
    assert!(matches!(
        peer.receive_timeout(Duration::from_secs(1)),
        Err(TransportError::Closed)
    ));
}

struct FailingWrite;
impl Transport for FailingWrite {
    fn send(&mut self, _: &[u8]) -> Result<(), TransportError> {
        Err(TransportError::Io(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            "injected Bind write failure",
        )))
    }
    fn receive(&mut self) -> Result<Vec<u8>, TransportError> {
        panic!("Bind must not read or retry")
    }
}
struct Cancel(Arc<AtomicU32>);
impl Transport for Cancel {
    fn send(&mut self, _: &[u8]) -> Result<(), TransportError> {
        panic!("cancellation must not use the writer")
    }
    fn receive(&mut self) -> Result<Vec<u8>, TransportError> {
        panic!("cancellation must not use the reader")
    }
    fn shutdown(&mut self) -> Result<(), TransportError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        // Cleanup failure must not replace the original write error.
        Err(TransportError::Closed)
    }
}

#[test]
fn a_failed_bind_cancels_the_original_lane_and_preserves_the_write_error() {
    let cancellations = Arc::new(AtomicU32::new(0));
    let lane = OutputLane {
        reader: Box::new(FailingWrite),
        writer: Box::new(FailingWrite),
        cancel: Box::new(Cancel(cancellations.clone())),
    };
    assert!(matches!(
        send_bind(lane, b"a partial Bind"),
        Err(TransportError::Io(error)) if error.kind() == std::io::ErrorKind::BrokenPipe
    ));
    assert_eq!(cancellations.load(Ordering::Relaxed), 1);
}
