use std::{os::unix::net::UnixStream, time::Duration};

use octarium_protocol::{ChannelId, FrameKind, Limits, encode_payload};
use octarium_transport::{DuplexTransport, TransportError, UnixTransport};

use super::UnixHalf;

fn ping(payload: &[u8]) -> Vec<u8> {
    encode_payload(
        FrameKind::Ping,
        ChannelId::CONTROL,
        payload,
        &Limits::default(),
    )
    .unwrap()
}

#[tokio::test]
async fn cancelled_read_preserves_partial_bytes_and_pipelined_frames() {
    use std::io::Write as _;

    let (server, mut peer) = UnixStream::pair().unwrap();
    let lane = UnixTransport::from_stream(server)
        .into_lane(Duration::from_secs(1))
        .unwrap();
    let mut read = UnixHalf::new(lane.reader).unwrap();
    let (first, second) = (ping(b"hello"), ping(b"next"));
    peer.write_all(&first[..first.len() - 1]).unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(20), read.receive())
            .await
            .is_err()
    );
    peer.write_all(&[&first[first.len() - 1..], &second].concat())
        .unwrap();
    assert_eq!(read.receive().await.unwrap(), first);
    assert_eq!(read.receive().await.unwrap(), second);
    peer.write_all(&first[..first.len() - 1]).unwrap();
    drop(peer);
    assert!(
        matches!(read.receive().await, Err(TransportError::Io(error)) if error.kind() == std::io::ErrorKind::InvalidData)
    );
}

#[tokio::test]
async fn stalled_socket_write_times_out_after_partial_progress_without_stalling_another_lane() {
    use std::{io::Write as _, os::fd::AsRawFd};

    let (server, _stalled) = UnixStream::pair().unwrap();
    let size: libc::c_int = 4096;
    // SAFETY: live socket; the option value and size describe a c_int.
    assert_eq!(
        unsafe {
            libc::setsockopt(
                server.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_SNDBUF,
                (&raw const size).cast(),
                std::mem::size_of_val(&size) as libc::socklen_t,
            )
        },
        0
    );
    let lane = UnixTransport::from_stream(server)
        .into_lane(Duration::from_secs(1))
        .unwrap();
    let mut write = UnixHalf::new(lane.writer).unwrap();
    let stalled_frame = encode_payload(
        FrameKind::Result,
        ChannelId::CONTROL,
        &vec![b'x'; 512 * 1024],
        &Limits::default(),
    )
    .unwrap();
    let blocked = tokio::spawn(async move {
        let result = write.send(&stalled_frame, Duration::from_millis(500)).await;
        (result, stalled_frame.len())
    });

    let (server, mut peer) = UnixStream::pair().unwrap();
    let lane = UnixTransport::from_stream(server)
        .into_lane(Duration::from_secs(1))
        .unwrap();
    let mut read = UnixHalf::new(lane.reader).unwrap();
    let frame = ping(b"other lane");
    tokio::task::yield_now().await;
    peer.write_all(&frame).unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(1), read.receive())
            .await
            .unwrap()
            .unwrap(),
        frame
    );
    assert!(
        !blocked.is_finished(),
        "independent lane progressed before stalled write expired"
    );
    let (result, expected) = blocked.await.unwrap();
    assert!(
        matches!(result, Err(TransportError::WriteTimeout { written, total }) if total == expected && written > 0 && written < total)
    );
}
