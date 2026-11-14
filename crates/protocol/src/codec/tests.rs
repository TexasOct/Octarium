mod direct;

use serde_json::json;

use super::*;
use crate::{
    ChannelId, FrameKind,
    handshake::{ClientIdentity, Hello},
};

fn hello() -> Hello {
    Hello {
        version: crate::PROTOCOL_VERSION,
        wire_schema_min: 8,
        wire_schema_max: 8,
        client: ClientIdentity {
            name: "octarium-desktop".to_owned(),
            version: "0.1.0".to_owned(),
        },
        limits: Limits::default(),
        credential: None,
    }
}

#[test]
fn typed_payload_roundtrips() {
    let limits = Limits::default();
    let frame = encode(FrameKind::Hello, ChannelId::CONTROL, &hello(), &limits).expect("encode");
    let (header, decoded): (_, Hello) = decode(&frame, &limits).expect("decode");

    assert_eq!(header.kind, FrameKind::Hello);
    assert_eq!(header.channel, ChannelId::CONTROL);
    assert_eq!(decoded, hello());
}

#[test]
fn pre_encoded_payload_is_wrapped_without_reserializing() {
    let limits = Limits::default();
    let frame = encode_payload(
        FrameKind::Event,
        ChannelId::CONTROL,
        br#"{"future":true}"#,
        &limits,
    )
    .expect("encode");
    let (header, value): (_, serde_json::Value) = decode(&frame, &limits).expect("decode");

    assert_eq!(header.kind, FrameKind::Event);
    assert_eq!(value, json!({ "future": true }));
}

#[test]
fn unknown_payload_fields_are_tolerated() {
    let limits = Limits::default();
    let payload = json!({
        "version": crate::PROTOCOL_VERSION,
        "wire_schema_min": 8,
        "wire_schema_max": 8,
        "client": { "name": "n", "version": "v", "channel": "future" },
        "limits": serde_json::to_value(limits).expect("limits"),
        "future_field": [1, 2, 3],
    });
    let frame = encode_payload(
        FrameKind::Hello,
        ChannelId::CONTROL,
        &serde_json::to_vec(&payload).expect("payload"),
        &limits,
    )
    .expect("encode");

    let (_, decoded): (_, Hello) = decode(&frame, &limits).expect("additive field");
    assert_eq!(decoded.client.name, "n");
}

#[test]
fn truncated_and_trailing_bytes_are_refused() {
    let limits = Limits::default();
    let frame = encode(FrameKind::Event, ChannelId::CONTROL, &hello(), &limits).expect("encode");

    let mut truncated = frame.clone();
    truncated.pop();
    assert!(matches!(
        decode_payload(&truncated, &limits),
        Err(CodecError::TruncatedPayload { .. })
    ));

    let mut trailing = frame.clone();
    trailing.push(0);
    assert!(matches!(
        decode_payload(&trailing, &limits),
        Err(CodecError::TrailingBytes { .. })
    ));
}

#[test]
fn oversize_payload_is_refused_on_encode_and_decode() {
    let limits = Limits::default();
    let oversize = vec![b' '; limits.max_control_frame as usize + 1];

    assert!(matches!(
        encode_payload(FrameKind::Event, ChannelId::CONTROL, &oversize, &limits),
        Err(CodecError::FrameTooLarge { .. })
    ));
    assert!(encode_payload(FrameKind::Event, ChannelId::new(1), &oversize, &limits).is_ok());

    let frame = encode_payload(FrameKind::Event, ChannelId::new(1), &oversize, &limits)
        .expect("bulk lane fits");
    let mut stricter = limits;
    stricter.max_bulk_frame = limits.max_control_frame;
    assert!(matches!(
        decode_payload(&frame, &stricter),
        Err(CodecError::FrameTooLarge { .. })
    ));
}

#[test]
fn invalid_json_is_a_decode_error() {
    let limits = Limits::default();
    let frame =
        encode_payload(FrameKind::Result, ChannelId::CONTROL, b"{", &limits).expect("frame");

    assert!(matches!(
        decode::<serde_json::Value>(&frame, &limits),
        Err(CodecError::Decode(_))
    ));
}

#[test]
fn handshake_frame_on_a_stream_lane_is_refused() {
    let limits = Limits::default();
    let frame = encode(FrameKind::Ready, ChannelId::new(2), &hello(), &limits).expect("encode");

    assert!(matches!(
        decode_payload(&frame, &limits),
        Err(CodecError::MisplacedControlFrame {
            kind: FrameKind::Ready
        })
    ));
}
