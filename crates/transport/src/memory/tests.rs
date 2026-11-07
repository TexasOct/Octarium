use super::*;
use crate::Transport;

#[test]
fn frames_cross_in_both_directions() {
    let (mut client, mut server) = duplex(2);

    client.send(b"one").expect("client sends");
    server.send(b"two").expect("server sends");

    assert_eq!(server.receive().expect("server receives"), b"one");
    assert_eq!(client.receive().expect("client receives"), b"two");
}

#[test]
fn a_full_lane_reports_backpressure_instead_of_blocking() {
    let (mut client, mut server) = duplex(1);

    client.send(b"1").expect("first frame fits");
    assert!(matches!(
        client.send(b"2"),
        Err(TransportError::Backpressure)
    ));

    server.receive().expect("drain");
    client.send(b"2").expect("room again");
}

#[test]
fn a_dropped_peer_reports_closed() {
    let (mut client, server) = duplex(1);
    drop(server);

    assert!(matches!(client.send(b"x"), Err(TransportError::Closed)));
    assert!(matches!(client.receive(), Err(TransportError::Closed)));
}

#[test]
#[should_panic(expected = "needs capacity")]
fn zero_capacity_is_refused() {
    let _ = duplex(0);
}

#[test]
fn a_memory_lane_reports_a_read_timeout() {
    let (mut client, _server) = duplex(1);
    let timed_out = client.receive_timeout(std::time::Duration::from_millis(10));
    assert!(matches!(timed_out, Err(TransportError::Timeout)));
}
