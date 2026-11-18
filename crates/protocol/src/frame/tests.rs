use super::*;
use crate::CodecError;

#[test]
fn header_roundtrips_for_every_kind() {
    for code in 1..=FrameKind::HistoryData as u8 {
        let kind = FrameKind::from_code(code).expect("defined kind");
        let channel = if kind.is_control() {
            ChannelId::CONTROL
        } else {
            ChannelId::new(3)
        };
        let header = FrameHeader::new(kind, channel, 17);
        let bytes = header.encode();

        assert_eq!(FrameHeader::decode(&bytes).expect("decode"), header);
    }
}

#[test]
fn control_frames_require_the_control_lane() {
    let hello = FrameHeader::new(FrameKind::Hello, ChannelId::new(1), 0);
    assert!(matches!(
        FrameHeader::decode(&hello.encode()),
        Err(CodecError::MisplacedControlFrame {
            kind: FrameKind::Hello
        })
    ));

    let request = FrameHeader::new(FrameKind::Request, ChannelId::new(7), 0);
    assert_eq!(
        FrameHeader::decode(&request.encode()).expect("stream lane"),
        request
    );
}

#[test]
fn short_input_is_refused() {
    assert!(matches!(
        FrameHeader::decode(&[0u8; HEADER_BYTES - 1]),
        Err(CodecError::ShortHeader { received }) if received == HEADER_BYTES - 1
    ));
}

#[test]
fn unknown_version_is_refused() {
    let mut bytes = FrameHeader::new(FrameKind::Event, ChannelId::CONTROL, 0).encode();
    bytes[0..2].copy_from_slice(&(PROTOCOL_VERSION + 1).to_be_bytes());

    assert!(matches!(
        FrameHeader::decode(&bytes),
        Err(CodecError::UnsupportedVersion {
            received,
            ..
        }) if received == PROTOCOL_VERSION + 1
    ));
}

#[test]
fn reserved_flags_and_unknown_kinds_are_refused() {
    let mut flags = FrameHeader::new(FrameKind::Event, ChannelId::CONTROL, 0).encode();
    flags[3] = 0b1;
    assert!(matches!(
        FrameHeader::decode(&flags),
        Err(CodecError::ReservedFlags(1))
    ));

    let mut kind = FrameHeader::new(FrameKind::Event, ChannelId::CONTROL, 0).encode();
    kind[2] = 99;
    assert!(matches!(
        FrameHeader::decode(&kind),
        Err(CodecError::UnknownKind(99))
    ));
}

#[test]
fn payload_limit_is_chosen_by_lane() {
    let limits = Limits::default();
    let control = FrameHeader::new(
        FrameKind::Event,
        ChannelId::CONTROL,
        limits.max_control_frame,
    );
    let bulk = FrameHeader::new(
        FrameKind::Event,
        ChannelId::new(1),
        limits.max_control_frame,
    );

    assert_eq!(control.payload_limit(&limits), limits.max_control_frame);
    assert_eq!(bulk.payload_limit(&limits), limits.max_bulk_frame);
    assert!(control.check_length(&limits).is_ok());
    assert!(bulk.check_length(&limits).is_ok());

    let too_large = FrameHeader::new(
        FrameKind::Event,
        ChannelId::CONTROL,
        limits.max_control_frame + 1,
    );
    assert!(matches!(
        too_large.check_length(&limits),
        Err(CodecError::FrameTooLarge { .. })
    ));
}

#[test]
fn empty_payload_is_a_valid_frame() {
    let header = FrameHeader::new(FrameKind::Ping, ChannelId::CONTROL, 0);
    assert_eq!(
        FrameHeader::decode(&header.encode()).expect("decode"),
        header
    );
}
