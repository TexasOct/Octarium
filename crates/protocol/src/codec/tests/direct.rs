use std::cell::Cell;

use serde::{Serialize, Serializer};

use super::*;
use crate::{CHUNK_BYTES, ChunkTarget, split_borrowed};

#[test]
fn direct_encoding_matches_reference_bytes_without_retaining_spare_capacity() {
    let limits = Limits::default();
    for length in [0, 1, 127, 128, 129, 255, 256, 257, CHUNK_BYTES * 4] {
        let value = json!({ "text": "x".repeat(length), "escaped": "\n\"\\中文🦀" });
        let payload = serialize(&value).expect("reference serialization");
        let expected = encode_payload(FrameKind::Event, ChannelId::CONTROL, &payload, &limits)
            .expect("reference frame");
        let actual =
            encode(FrameKind::Event, ChannelId::CONTROL, &value, &limits).expect("direct frame");
        assert_eq!(actual, expected);
        assert_eq!(actual.capacity(), actual.len(), "queue budgets use length");
    }
}

#[test]
fn direct_chunk_encoding_preserves_every_byte_value_and_header() {
    let limits = Limits::default();
    let source: Vec<u8> = (0..CHUNK_BYTES + 1).map(|index| index as u8).collect();
    let target = ChunkTarget::Event(9);
    for chunk in split_borrowed(&target, 3, &source).expect("chunks") {
        let payload = serialize(&chunk).expect("reference chunk JSON");
        let expected = encode_payload(FrameKind::Chunk, ChannelId::CONTROL, &payload, &limits)
            .expect("reference frame");
        let actual = encode(FrameKind::Chunk, ChannelId::CONTROL, &chunk, &limits)
            .expect("direct chunk frame");
        assert_eq!(actual, expected);
        assert_eq!(actual.capacity(), actual.len());
    }
}

#[test]
fn direct_encoding_checks_the_payload_limit_without_counting_the_header() {
    let value = "12345678";
    let limits = Limits {
        max_control_frame: 10,
        ..Limits::default()
    };
    let frame = encode(FrameKind::Event, ChannelId::CONTROL, &value, &limits)
        .expect("ten JSON payload bytes fit exactly");
    assert_eq!(frame.len(), HEADER_BYTES + 10);
    let stricter = Limits {
        max_control_frame: 9,
        ..limits
    };
    assert!(matches!(
        encode(FrameKind::Event, ChannelId::CONTROL, &value, &stricter),
        Err(CodecError::FrameTooLarge {
            length: 10,
            limit: 9
        })
    ));
}

struct Failing<'a>(&'a Cell<usize>);

impl Serialize for Failing<'_> {
    fn serialize<S: Serializer>(&self, _serializer: S) -> Result<S::Ok, S::Error> {
        self.0.set(self.0.get() + 1);
        Err(serde::ser::Error::custom(
            "deliberate serialization failure",
        ))
    }
}

#[test]
fn serialization_errors_still_precede_limit_errors_and_serialize_only_once() {
    let calls = Cell::new(0);
    let limits = Limits {
        max_control_frame: 0,
        ..Limits::default()
    };
    let error = encode(
        FrameKind::Event,
        ChannelId::CONTROL,
        &Failing(&calls),
        &limits,
    )
    .expect_err("serialization failure");
    let CodecError::Encode(error) = error else {
        panic!("serialization must finish before checking frame length")
    };
    assert!(
        error
            .to_string()
            .contains("deliberate serialization failure")
    );
    assert_eq!(calls.get(), 1);
}
