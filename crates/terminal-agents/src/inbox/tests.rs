use std::{io::Write, os::unix::net::UnixStream};

use super::*;

#[test]
fn incomplete_peer_never_blocks_other_frames_and_has_absolute_deadline() {
    let root = tempfile::tempdir().unwrap();
    let socket = root.path().join("events");
    let mut inbox = Inbox::bind(&socket, 8192).unwrap();
    let mut slow = UnixStream::connect(&socket).unwrap();
    slow.write_all(b"{").unwrap();
    assert!(inbox.drain(16).is_empty());
    assert_eq!(inbox.pending.len(), 1);
    let expiry = inbox.pending[0].expires;
    let mut fast = UnixStream::connect(&socket).unwrap();
    fast.write_all(b"{}").unwrap();
    fast.shutdown(std::net::Shutdown::Write).unwrap();
    let result = inbox.drain(16);
    assert_eq!(result.len(), 1);
    assert_eq!(result.into_iter().next().unwrap().unwrap().1, b"{}");
    slow.write_all(b" ").unwrap();
    assert!(inbox.drain(16).is_empty());
    assert_eq!(
        inbox.pending[0].expires, expiry,
        "new bytes must not renew a deadline"
    );
    inbox.pending[0].expires = Instant::now();
    assert!(inbox.drain(16)[0].is_err());
    assert!(inbox.pending.is_empty());
}

#[test]
fn oversized_frames_are_refused_without_waiting_for_eof() {
    let root = tempfile::tempdir().unwrap();
    let socket = root.path().join("events");
    let mut inbox = Inbox::bind(&socket, 4096).unwrap();
    let mut peer = UnixStream::connect(&socket).unwrap();
    for _ in 0..16 {
        peer.write_all(&[b'x'; 256]).unwrap();
        assert!(inbox.drain(1).is_empty());
    }
    peer.write_all(b"x").unwrap();
    let deadline = Instant::now() + Duration::from_secs(1);
    let result = loop {
        let result = inbox.drain(1);
        if !result.is_empty() {
            break result;
        }
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    };
    assert!(result[0].is_err());
    assert!(inbox.pending.is_empty());
}
