use std::{
    io::Write,
    net::Shutdown,
    os::unix::{fs::PermissionsExt, net::UnixStream},
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use octarium_protocol::{ChannelId, FrameKind, Limits, encode};

use crate::{
    Transport,
    unix::{UnixAcceptor, UnixTransport, connect},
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
    std::fs::write(&path, b"stale").expect("the stale file");
    let acceptor = UnixAcceptor::bind(&path).expect("a stale path is replaced");

    let refused = UnixAcceptor::bind(&path);
    assert!(matches!(refused, Err(error) if error.kind() == std::io::ErrorKind::AddrInUse));
    drop(acceptor);
    assert!(!path.exists(), "dropping the acceptor removes its socket");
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
