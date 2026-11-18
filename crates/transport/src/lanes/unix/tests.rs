use std::{
    io::{Read, Write},
    net::Shutdown,
    os::unix::{fs::PermissionsExt, net::UnixStream},
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use octarium_protocol::{ChannelId, FrameKind, Limits, encode};

use crate::{
    DuplexTransport, Transport,
    lanes::unix::{UnixAcceptor, UnixTransport, connect},
};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn socket_path() -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("a system clock after the epoch")
        .as_nanos();
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "octarium-unix-{}-{stamp}-{unique}.sock",
        std::process::id()
    ))
}

fn ping() -> Vec<u8> {
    encode(FrameKind::Ping, ChannelId::CONTROL, &(), &Limits::default()).expect("a valid frame")
}

#[test]
fn a_paired_lane_moves_a_frame() {
    let (left, right) = UnixStream::pair().expect("a socket pair");
    let mut left = UnixTransport::from_stream(left);
    let mut right = UnixTransport::from_stream(right);

    let frame = ping();
    left.send(&frame).expect("the frame");
    assert_eq!(right.receive().expect("the frame"), frame);
}

#[test]
fn the_acceptor_binds_a_private_socket_and_serves_a_frame() {
    let path = socket_path();
    let acceptor = UnixAcceptor::bind(&path).expect("the socket");
    let mode = std::fs::metadata(&path)
        .expect("the socket file")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600, "the socket must stay user only");

    let mut client = connect(&path).expect("the connection");
    let mut server = acceptor.accept().expect("the accepted lane");

    let frame = ping();
    client.send(&frame).expect("the frame");
    assert_eq!(server.receive().expect("the frame"), frame);
}

#[test]
fn a_stale_socket_file_is_replaced_and_a_live_one_is_refused() {
    let path = socket_path();
    drop(std::os::unix::net::UnixListener::bind(&path).expect("a stale socket"));
    let acceptor = UnixAcceptor::bind(&path).expect("a stale socket is replaced");

    let refused = UnixAcceptor::bind(&path);
    assert!(matches!(refused, Err(error) if error.kind() == std::io::ErrorKind::AddrInUse));
    drop(acceptor);
    assert!(!path.exists(), "dropping the acceptor removes its socket");
}

#[test]
fn regular_files_and_symlinks_are_never_removed_to_bind_a_socket() {
    let path = socket_path();
    std::fs::write(&path, b"keep").unwrap();
    assert!(UnixAcceptor::bind(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"keep");
    let alias = socket_path();
    std::os::unix::fs::symlink(&path, &alias).unwrap();
    assert!(UnixAcceptor::bind(&alias).is_err());
    assert!(
        std::fs::symlink_metadata(&alias)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    std::fs::remove_file(alias).unwrap();
    std::fs::remove_file(path).unwrap();
}

#[test]
fn dropping_an_old_listener_does_not_remove_a_new_incarnation() {
    let path = socket_path();
    let old = UnixAcceptor::bind(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let replacement = UnixAcceptor::bind(&path).unwrap();
    drop(old);
    assert!(
        path.exists(),
        "old cleanup must not remove a different inode"
    );
    assert!(connect(&path).is_ok());
    drop(replacement);
}

#[test]
fn an_empty_lane_is_closed() {
    let (left, right) = UnixStream::pair().expect("a socket pair");
    let mut reader = UnixTransport::from_stream(right);
    left.shutdown(Shutdown::Write).expect("the half close");

    let closed = reader.receive();
    assert!(
        matches!(closed, Err(crate::TransportError::Closed)),
        "unexpected result: {closed:?}"
    );
}

#[test]
fn a_frame_truncated_mid_header_is_a_malformed_lane() {
    let (left, right) = UnixStream::pair().expect("a socket pair");
    let mut reader = UnixTransport::from_stream(right);
    let mut writer = left;
    writer.write_all(&[0_u8; 4]).expect("a partial header");
    writer.shutdown(Shutdown::Write).expect("the half close");

    let truncated = reader.receive();
    assert!(
        matches!(
            truncated,
            Err(crate::TransportError::Io(ref error))
                if error.kind() == std::io::ErrorKind::InvalidData
        ),
        "unexpected result: {truncated:?}"
    );
}

#[test]
fn splitting_keeps_partial_input_only_on_the_reader() {
    let (mut peer, stream) = UnixStream::pair().unwrap();
    let mut transport = UnixTransport::from_stream(stream);
    let frame = ping();
    peer.write_all(&frame[..4]).unwrap();
    assert!(matches!(
        transport.receive_timeout(std::time::Duration::from_millis(20)),
        Err(crate::TransportError::Timeout)
    ));
    let mut lane = transport
        .into_lane(std::time::Duration::from_secs(1))
        .unwrap();
    lane.writer.send(&frame).unwrap();
    let mut peer = UnixTransport::from_stream(peer);
    assert_eq!(peer.receive().unwrap(), frame);
    peer.stream.write_all(&frame[4..]).unwrap();
    assert_eq!(lane.reader.receive().unwrap(), frame);
    lane.cancel.shutdown().unwrap();
    assert!(matches!(
        lane.reader.receive(),
        Err(crate::TransportError::Closed)
    ));
}

#[test]
fn cancellation_wakes_a_blocked_unix_reader_without_the_writer() {
    let (_peer, stream) = UnixStream::pair().unwrap();
    let mut lane = UnixTransport::from_stream(stream)
        .into_lane(std::time::Duration::from_secs(1))
        .unwrap();
    let (done, result) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || done.send(lane.reader.receive()).unwrap());
    lane.cancel.shutdown().unwrap();
    assert!(matches!(
        result
            .recv_timeout(std::time::Duration::from_secs(1))
            .unwrap(),
        Err(crate::TransportError::Closed)
    ));
    reader.join().unwrap();
}

fn saturated_lane(timeout: std::time::Duration) -> (UnixStream, crate::FrameLane) {
    let (mut stream, peer) = UnixStream::pair().unwrap();
    stream.set_nonblocking(true).unwrap();
    let bytes = [0_u8; 8192];
    let mut filled = 0;
    loop {
        match stream.write(&bytes) {
            Ok(count) => {
                assert!(count > 0);
                filled += count;
                assert!(filled <= 32 << 20, "unexpectedly unbounded socket buffer");
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(error) => panic!("fill socket buffer: {error}"),
        }
    }
    stream.set_nonblocking(false).unwrap();
    let lane = UnixTransport::from_stream(stream)
        .into_lane(timeout)
        .unwrap();
    (peer, lane)
}

#[test]
fn native_splitting_installs_a_real_write_deadline() {
    let (_peer, mut lane) = saturated_lane(std::time::Duration::from_millis(50));
    let started = std::time::Instant::now();
    let result = lane.writer.send(&[0_u8; 64 << 10]);
    assert!(matches!(
        result,
        Err(crate::TransportError::WriteTimeout { written: 0, .. })
    ));
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
    lane.cancel.shutdown().unwrap();
}

#[test]
fn independent_cancellation_wakes_both_a_blocked_reader_and_writer() {
    let (_peer, mut lane) = saturated_lane(std::time::Duration::from_secs(5));
    let (done, results) = std::sync::mpsc::channel();
    let read_done = done.clone();
    let reader = std::thread::spawn(move || {
        read_done.send(lane.reader.receive().is_err()).unwrap();
    });
    let writer = std::thread::spawn(move || {
        done.send(lane.writer.send(&[0_u8; 64 << 10]).is_err())
            .unwrap();
    });
    assert!(matches!(
        results.recv_timeout(std::time::Duration::from_millis(20)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    ));
    lane.cancel.shutdown().unwrap();
    for _ in 0..2 {
        assert!(
            results
                .recv_timeout(std::time::Duration::from_secs(1))
                .unwrap()
        );
    }
    reader.join().unwrap();
    writer.join().unwrap();
}

#[test]
fn a_read_timeout_does_not_consume_a_partial_frame() {
    let (left, right) = UnixStream::pair().expect("a socket pair");
    let mut reader = UnixTransport::from_stream(right);
    let mut writer = left;
    writer.write_all(&[0_u8; 4]).expect("a partial header");

    let timed_out = reader.receive_timeout(std::time::Duration::from_millis(20));
    assert!(
        matches!(timed_out, Err(crate::TransportError::Timeout)),
        "unexpected result: {timed_out:?}"
    );

    writer.shutdown(Shutdown::Write).expect("the half close");
    let truncated = reader.receive();
    assert!(
        matches!(
            truncated,
            Err(crate::TransportError::Io(ref error))
                if error.kind() == std::io::ErrorKind::InvalidData
        ),
        "the partial header must still be there: {truncated:?}"
    );
}

#[test]
fn nonblocking_send_reports_backpressure_without_a_timeout_error() {
    let (_peer, mut lane) = saturated_lane(std::time::Duration::from_millis(50));
    let frame = [0_u8; 64 << 10];
    let started = std::time::Instant::now();
    assert!(matches!(
        lane.writer.send_from(&frame, 0),
        Err(crate::TransportError::Backpressure)
    ));
    assert!(started.elapsed() < std::time::Duration::from_millis(500));
    lane.cancel.shutdown().unwrap();
}

#[test]
fn send_frame_times_out_with_the_partial_write_offset() {
    use std::time::{Duration, Instant};

    let (stream, mut peer) = UnixStream::pair().unwrap();
    let mut lane = UnixTransport::from_stream(stream)
        .into_lane(Duration::from_secs(5))
        .unwrap();
    let frame = vec![7_u8; 8 << 20];
    let started = Instant::now();
    let result = crate::send_frame(lane.writer.as_mut(), &frame, Duration::from_millis(50));
    let Err(crate::TransportError::WriteTimeout { written, total }) = result else {
        panic!("expected a write timeout, got {result:?}");
    };
    assert_eq!(total, frame.len());
    assert!(written > 0 && written < total);
    assert!(started.elapsed() < Duration::from_secs(2));
    lane.cancel.shutdown().unwrap();
    let mut received = Vec::new();
    peer.read_to_end(&mut received).unwrap();
    assert_eq!(received, frame[..written]);
}

#[test]
fn interrupted_frame_stops_at_its_written_prefix() {
    use std::{
        sync::atomic::{AtomicBool, Ordering},
        time::{Duration, Instant},
    };

    let (stream, mut peer) = UnixStream::pair().unwrap();
    let mut lane = UnixTransport::from_stream(stream)
        .into_lane(Duration::from_secs(5))
        .unwrap();
    let frame = vec![7_u8; 8 << 20];
    let cancelled = AtomicBool::new(false);
    let started = Instant::now();
    std::thread::scope(|scope| {
        let reader = scope.spawn(|| {
            let mut first = [0_u8];
            peer.read_exact(&mut first).unwrap();
            cancelled.store(true, Ordering::Release);
            first[0]
        });
        let result = crate::send_frame_interruptible(
            lane.writer.as_mut(),
            &frame,
            Duration::from_secs(5),
            || cancelled.load(Ordering::Acquire),
        );
        lane.cancel.shutdown().unwrap();
        assert!(matches!(result, Err(crate::TransportError::Closed)));
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(reader.join().unwrap(), frame[0]);
    });
    let mut rest = Vec::new();
    peer.read_to_end(&mut rest).unwrap();
    assert!(rest.len() + 1 < frame.len());
    assert_eq!(rest, frame[1..=rest.len()]);
}

#[test]
fn send_frame_resumes_a_partially_written_frame() {
    let (mut peer, stream) = UnixStream::pair().unwrap();
    let mut lane = UnixTransport::from_stream(stream)
        .into_lane(std::time::Duration::from_secs(1))
        .unwrap();
    let frame = vec![7_u8; 256 << 10];
    let expected = frame.clone();
    let reader = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(30));
        let mut received = vec![0_u8; expected.len()];
        peer.read_exact(&mut received).unwrap();
        assert_eq!(received, expected);
    });
    crate::send_frame(
        lane.writer.as_mut(),
        &frame,
        std::time::Duration::from_secs(2),
    )
    .expect("the complete frame");
    reader.join().unwrap();
    let _ = lane.cancel.shutdown();
}
