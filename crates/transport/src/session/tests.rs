use octarium_protocol::RefusalReason;

use super::*;
use crate::duplex;

fn hello() -> Hello {
    Hello {
        version: PROTOCOL_VERSION,
        wire_schema_min: 9,
        wire_schema_max: 9,
        client: octarium_protocol::ClientIdentity {
            name: "octarium-desktop".to_owned(),
            version: "0.1.0".to_owned(),
        },
        limits: Limits::default(),
        credential: None,
    }
}

fn server() -> ServerIdentity {
    ServerIdentity {
        backend_id: "local".to_owned(),
        epoch: octarium_protocol::Epoch(1),
        hostname: None,
    }
}

#[test]
fn handshake_agrees_on_the_same_session_for_both_sides() {
    let (client_lane, server_lane) = duplex(8);
    let client_offer = Limits {
        max_in_flight: 8,
        ..Limits::default()
    };
    let server_offer = Limits {
        max_event_backlog: 16,
        ..Limits::default()
    };

    let acceptor = std::thread::spawn(move || {
        accept(
            server_lane,
            server(),
            server_offer,
            WireSchemaRange::new(9, 9),
            |_| Ok(()),
        )
    });
    let mut greeting = hello();
    greeting.limits = client_offer;
    let session = connect(client_lane, &greeting).expect("client handshake");
    let served = acceptor.join().expect("join").expect("server handshake");

    assert_eq!(session, served);
    assert_eq!(session.server, server());
    assert_eq!(session.limits.max_in_flight, 8);
    assert_eq!(session.limits.max_event_backlog, 16);
    assert_eq!(session.wire_schema, 9);
}

#[test]
fn handshake_retains_server_hostname_without_changing_authority() {
    let (client_lane, server_lane) = duplex(8);
    let mut identity = server();
    identity.hostname = Some("remote-machine".into());
    let offered = identity.clone();
    let acceptor = std::thread::spawn(move || {
        accept(
            server_lane,
            offered,
            Limits::default(),
            WireSchemaRange::new(9, 9),
            |_| Ok(()),
        )
    });
    let session = connect(client_lane, &hello()).expect("client handshake");
    let served = acceptor.join().expect("join").expect("server handshake");
    assert_eq!(session, served);
    assert_eq!(session.server, identity);
    assert_eq!(session.server.backend_id, server().backend_id);
    assert_eq!(session.server.epoch, server().epoch);
}

#[test]
fn client_refuses_a_version_it_cannot_speak() {
    let (client_lane, _server_lane) = duplex(4);
    let mut greeting = hello();
    greeting.version = PROTOCOL_VERSION + 1;

    assert!(matches!(
        connect(client_lane, &greeting),
        Err(HandshakeError::Refused(Refusal {
            reason: RefusalReason::VersionMismatch { received, .. },
            ..
        })) if received == PROTOCOL_VERSION + 1
    ));
}

#[test]
fn client_refuses_limits_it_cannot_honor() {
    let (client_lane, _server_lane) = duplex(4);
    let mut greeting = hello();
    greeting.limits.max_in_flight = 0;

    assert!(matches!(
        connect(client_lane, &greeting),
        Err(HandshakeError::Refused(Refusal {
            reason: RefusalReason::InvalidRequest,
            ..
        }))
    ));
}

#[test]
fn server_refusal_reaches_the_client() {
    let (client_lane, server_lane) = duplex(8);
    let acceptor = std::thread::spawn(move || {
        accept(
            server_lane,
            server(),
            Limits::default(),
            WireSchemaRange::new(9, 9),
            |_| Err(Refusal::busy()),
        )
    });

    assert!(matches!(
        connect(client_lane, &hello()),
        Err(HandshakeError::Refused(Refusal {
            reason: RefusalReason::Busy,
            ..
        }))
    ));
    assert!(matches!(
        acceptor.join().expect("join"),
        Err(HandshakeError::Refused(_))
    ));
}

#[test]
fn the_first_frame_must_be_a_hello() {
    let (mut client_lane, server_lane) = duplex(4);
    let frame = encode(
        FrameKind::Event,
        ChannelId::CONTROL,
        &hello(),
        &Limits::default(),
    )
    .expect("encode");
    client_lane.send(&frame).expect("send");

    assert!(matches!(
        accept(
            server_lane,
            server(),
            Limits::default(),
            WireSchemaRange::new(9, 9),
            |_| Ok(()),
        ),
        Err(HandshakeError::UnexpectedFrame {
            expected: FrameKind::Hello,
            received: FrameKind::Event
        })
    ));
}

#[test]
fn an_oversized_declared_frame_is_refused_before_its_payload() {
    let (mut client_lane, server_lane) = duplex(4);
    let header = octarium_protocol::FrameHeader::new(
        FrameKind::Hello,
        ChannelId::CONTROL,
        Limits::default().max_control_frame + 1,
    );
    client_lane.send(&header.encode()).expect("send");

    assert!(matches!(
        accept(
            server_lane,
            server(),
            Limits::default(),
            WireSchemaRange::new(9, 9),
            |_| Ok(()),
        ),
        Err(HandshakeError::Protocol(CodecError::FrameTooLarge { .. }))
    ));
}

#[test]
fn handshake_negotiates_the_highest_common_wire_schema() {
    let (client_lane, server_lane) = duplex(8);
    let acceptor = std::thread::spawn(move || {
        accept(
            server_lane,
            server(),
            Limits::default(),
            WireSchemaRange::new(9, 10),
            |_| Ok(()),
        )
    });

    let session = connect(client_lane, &hello()).expect("client handshake");
    assert_eq!(session.wire_schema, 9);

    let served = acceptor.join().expect("join").expect("server handshake");
    assert_eq!(served.wire_schema, 9);
}

#[test]
fn wire_schema_ranges_must_overlap() {
    let (client_lane, server_lane) = duplex(8);
    let acceptor = std::thread::spawn(move || {
        accept(
            server_lane,
            server(),
            Limits::default(),
            WireSchemaRange::new(10, 10),
            |_| Ok(()),
        )
    });

    match connect(client_lane, &hello()).expect_err("disjoint schema") {
        HandshakeError::Refused(Refusal {
            wire_schema: Some(detail),
            ..
        }) => {
            assert_eq!(detail.supported_min, 10);
            assert_eq!(detail.supported_max, 10);
            assert_eq!(detail.received_min, 9);
            assert_eq!(detail.received_max, 9);
        }
        other => panic!("expected a wire-schema refusal, got {other:?}"),
    }
    assert!(matches!(
        acceptor.join().expect("join"),
        Err(HandshakeError::Refused(_))
    ));
}
