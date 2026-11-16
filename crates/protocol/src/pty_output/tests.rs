use super::*;
use crate::{FrameHeader, HEADER_BYTES, PROTOCOL_VERSION};

#[test]
fn every_message_roundtrips_without_json_output_encoding() {
    let messages = [
        OutputMessage::Bind {
            grant: OutputGrant([7; 32]),
            credential: b"private".to_vec(),
        },
        OutputMessage::Ready {
            stream: 1,
            generation: 1,
            first: 10,
            next: 20,
            cursor: 10,
            window: OUTPUT_WINDOW_BYTES,
            prelude: b"\x1b[?1006h".to_vec(),
        },
        OutputMessage::Data {
            generation: 1,
            offset: 10,
            bytes: vec![0, 255, 27, 13, 10],
        },
        OutputMessage::Consumed {
            generation: 1,
            next: 15,
        },
        OutputMessage::Gap {
            generation: 2,
            from: 15,
            next: 90,
            prelude: vec![],
        },
        OutputMessage::Metadata(b"{}".to_vec()),
        OutputMessage::End {
            generation: 2,
            next: 90,
        },
        OutputMessage::Error(OutputErrorCode::Revoked),
        OutputMessage::InputData {
            sequence: 1,
            bytes: vec![0, 255, 27],
        },
        OutputMessage::InputResult {
            sequence: 1,
            result: InputResult::Written,
        },
        OutputMessage::InputResult {
            sequence: 2,
            result: InputResult::NotAdmitted,
        },
        OutputMessage::InputResult {
            sequence: 3,
            result: InputResult::Failed,
        },
    ];
    for message in messages {
        let frame = message.encode().unwrap();
        assert_eq!(OutputMessage::decode(&frame).unwrap(), message);
        for length in 0..HEADER_BYTES {
            assert!(OutputMessage::decode(&frame[..length]).is_err());
        }
        let mut trailing = frame.clone();
        trailing.push(0);
        assert!(OutputMessage::decode(&trailing).is_err());
    }
    let raw = vec![0xff; OUTPUT_DATA_BYTES];
    let frame = OutputMessage::Data {
        generation: 1,
        offset: 0,
        bytes: raw.clone(),
    }
    .encode()
    .unwrap();
    assert_eq!(frame.len(), HEADER_BYTES + 16 + raw.len());
    assert_eq!(&frame[HEADER_BYTES + 16..], raw);
}

#[test]
fn malformed_fields_and_oversized_payloads_are_rejected() {
    for message in [
        OutputMessage::Data {
            generation: 0,
            offset: 0,
            bytes: vec![1],
        },
        OutputMessage::Data {
            generation: 1,
            offset: u64::MAX,
            bytes: vec![1],
        },
        OutputMessage::Data {
            generation: 1,
            offset: 0,
            bytes: vec![],
        },
        OutputMessage::Data {
            generation: 1,
            offset: 0,
            bytes: vec![0; OUTPUT_DATA_BYTES + 1],
        },
        OutputMessage::Bind {
            grant: OutputGrant([0; 32]),
            credential: vec![0; OUTPUT_CREDENTIAL_BYTES + 1],
        },
        OutputMessage::Gap {
            generation: 2,
            from: 12,
            next: 12,
            prelude: vec![],
        },
        OutputMessage::Metadata(vec![0; OUTPUT_METADATA_BYTES + 1]),
        OutputMessage::InputData {
            sequence: 0,
            bytes: vec![1],
        },
        OutputMessage::InputData {
            sequence: 1,
            bytes: vec![],
        },
        OutputMessage::InputData {
            sequence: 1,
            bytes: vec![0; INPUT_DATA_BYTES + 1],
        },
        OutputMessage::InputResult {
            sequence: 0,
            result: InputResult::Written,
        },
    ] {
        assert!(message.encode().is_err());
    }
    let mut frame = OutputMessage::Consumed {
        generation: 1,
        next: 2,
    }
    .encode()
    .unwrap();
    frame.extend_from_slice(&[0]);
    frame[8..12].copy_from_slice(&17_u32.to_be_bytes());
    assert!(OutputMessage::decode(&frame).is_err());
    let mut frame = OutputMessage::Error(OutputErrorCode::Revoked)
        .encode()
        .unwrap();
    frame[HEADER_BYTES..].copy_from_slice(&999_u16.to_be_bytes());
    assert!(OutputMessage::decode(&frame).is_err());
}

#[test]
fn output_messages_require_current_version_and_dedicated_control_channel() {
    let mut frame = OutputMessage::End {
        generation: 1,
        next: 0,
    }
    .encode()
    .unwrap();
    assert_eq!(
        FrameHeader::decode(&frame).unwrap().version,
        PROTOCOL_VERSION
    );
    frame[0..2].copy_from_slice(&3_u16.to_be_bytes());
    assert!(OutputMessage::decode(&frame).is_err());
    frame[0..2].copy_from_slice(&PROTOCOL_VERSION.to_be_bytes());
    frame[4..8].copy_from_slice(&1_u32.to_be_bytes());
    assert!(OutputMessage::decode(&frame).is_err());
}

#[test]
fn debug_redacts_secrets_and_terminal_content() {
    let bind = OutputMessage::Bind {
        grant: OutputGrant([42; 32]),
        credential: b"secret-credential".to_vec(),
    };
    let text = format!("{bind:?}");
    assert!(!text.contains("secret"));
    assert!(!text.contains("42"));
    assert_eq!(
        format!("{:?}", OutputGrant([42; 32])),
        "OutputGrant([REDACTED])"
    );
}
