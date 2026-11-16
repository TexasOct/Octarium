use super::*;
use crate::decode_payload;

fn frame(target: &ChunkTarget) -> ChunkFrameRef<'_> {
    ChunkFrameRef {
        target,
        transfer: u64::MAX,
        index: 0,
        total: 1,
        total_bytes: 4,
        data: &[0, 127, 128, 255],
    }
}

#[test]
fn binary_chunks_roundtrip_all_targets_without_numeric_byte_arrays() {
    let limits = Limits::default();
    let id = RequestId::new("后端", Epoch(u128::MAX), u64::MAX);
    for target in [
        ChunkTarget::Request(id.clone()),
        ChunkTarget::Result(id),
        ChunkTarget::Event(u64::MAX),
    ] {
        let original = frame(&target);
        let encoded = encode_chunk(&original, &limits).unwrap();
        let (header, payload) = decode_payload(&encoded, &limits).unwrap();
        assert_eq!(header.kind, FrameKind::Chunk);
        assert_eq!(header.channel, ChannelId::CONTROL);
        let decoded = decode_chunk(payload, &limits).unwrap();
        assert_eq!(decoded.target, target);
        assert_eq!(decoded.transfer, u64::MAX);
        assert_eq!(decoded.data, original.data);
        assert_eq!(&encoded[encoded.len() - 4..], original.data);
        assert_eq!(encoded.len(), encoded.capacity());
        for length in 0..payload.len() {
            assert!(
                decode_chunk(&payload[..length], &limits).is_err(),
                "truncated at {length}"
            );
        }
        let mut trailing = payload.to_vec();
        trailing.push(0);
        assert!(decode_chunk(&trailing, &limits).is_err());
    }
}

#[test]
fn binary_chunk_layout_is_fixed_big_endian() {
    let target = ChunkTarget::Event(9);
    let chunk = ChunkFrameRef {
        target: &target,
        transfer: 2,
        index: 0,
        total: 1,
        total_bytes: 1,
        data: &[255],
    };
    let encoded = encode_chunk(&chunk, &Limits::default()).unwrap();
    let mut expected = vec![3];
    expected.extend_from_slice(&2u64.to_be_bytes());
    expected.extend_from_slice(&0u32.to_be_bytes());
    expected.extend_from_slice(&1u32.to_be_bytes());
    expected.extend_from_slice(&1u64.to_be_bytes());
    expected.extend_from_slice(&1u32.to_be_bytes());
    expected.extend_from_slice(&9u64.to_be_bytes());
    expected.push(255);
    assert_eq!(&encoded[HEADER_BYTES..], expected);
}

#[test]
fn binary_chunk_rejects_malformed_lengths_targets_and_negotiated_limits() {
    let limits = Limits::default();
    let target = ChunkTarget::Request(RequestId::new("b", Epoch(1), 1));
    let encoded = encode_chunk(&frame(&target), &limits).unwrap();
    let payload = &encoded[HEADER_BYTES..];
    for (offset, bytes) in [
        (0, vec![0]),
        (9, 1u32.to_be_bytes().to_vec()), // index == total
        (13, 0u32.to_be_bytes().to_vec()),
        (13, (MAX_CHUNKS + 1).to_be_bytes().to_vec()),
        (25, ((CHUNK_BYTES + 1) as u32).to_be_bytes().to_vec()),
        (
            29,
            ((CHUNK_BACKEND_BYTES + 1) as u16).to_be_bytes().to_vec(),
        ),
        (31, vec![255]), // invalid backend UTF-8
    ] {
        let mut bad = payload.to_vec();
        bad[offset..offset + bytes.len()].copy_from_slice(&bytes);
        assert!(decode_chunk(&bad, &limits).is_err(), "field at {offset}");
    }
    let small = Limits {
        max_chunked_bytes: 3,
        ..limits
    };
    let decoded = decode_chunk(payload, &small).unwrap();
    let mut assembler = super::super::ChunkAssembler::for_connection(
        1,
        super::super::CHUNK_REASSEMBLY_TIMEOUT,
        &small,
    );
    assert!(matches!(
        assembler.push(decoded, std::time::Instant::now()),
        Err(super::super::ChunkError::Oversized {
            total_bytes: 4,
            limit: 3
        })
    ));
    assert!(encode_chunk(&frame(&target), &small).is_err());
    let small = Limits {
        max_control_frame: 8,
        ..limits
    };
    assert!(decode_chunk(payload, &small).is_err());
    assert!(encode_chunk(&frame(&target), &small).is_err());
    // A legacy JSON Chunk is not accepted under version 5.
    assert!(decode_chunk(br#"{"data":[1,2,3]}"#, &limits).is_err());
    let mut old = encoded.clone();
    old[..2].copy_from_slice(&4u16.to_be_bytes());
    assert!(matches!(
        decode_payload(&old, &limits),
        Err(CodecError::UnsupportedVersion { received: 4, .. })
    ));
}

#[test]
fn oversized_global_declaration_is_a_scoped_failure_without_object_reservation() {
    let limits = Limits::default();
    let target = ChunkTarget::Request(RequestId::new("b", Epoch(1), 1));
    let encoded = encode_chunk(&frame(&target), &limits).unwrap();
    let mut payload = encoded[HEADER_BYTES..].to_vec();
    payload[17..25].copy_from_slice(&(MAX_CHUNKED_BYTES + 1).to_be_bytes());
    let decoded = decode_chunk(&payload, &limits).expect("bounded envelope is valid");
    let mut assembler = super::super::ChunkAssembler::for_connection(
        1,
        super::super::CHUNK_REASSEMBLY_TIMEOUT,
        &limits,
    );
    assert!(matches!(
        assembler.push(decoded, std::time::Instant::now()),
        Err(super::super::ChunkError::Oversized { total_bytes, limit })
            if total_bytes == MAX_CHUNKED_BYTES + 1 && limit == MAX_CHUNKED_BYTES
    ));
    // No partial object was admitted: a subsequent valid transfer can complete.
    let valid = decode_chunk(&encoded[HEADER_BYTES..], &limits).unwrap();
    let completed = assembler
        .push(valid, std::time::Instant::now())
        .unwrap()
        .unwrap();
    assert_eq!(completed.target, target);
    assert_eq!(completed.bytes, [0, 127, 128, 255]);
}

#[test]
fn binary_chunk_bounds_empty_and_maximum_fields_before_allocation() {
    let limits = Limits::default();
    let target = ChunkTarget::Result(RequestId::new("b".repeat(CHUNK_BACKEND_BYTES), Epoch(0), 0));
    for data in [Vec::new(), vec![255; CHUNK_BYTES]] {
        let fragment = ChunkFrameRef {
            target: &target,
            transfer: 0,
            index: 0,
            total: 1,
            total_bytes: data.len() as u64,
            data: &data,
        };
        let encoded = encode_chunk(&fragment, &limits).unwrap();
        let (_, payload) = decode_payload(&encoded, &limits).unwrap();
        assert_eq!(decode_chunk(payload, &limits).unwrap().data, data);
    }
    let target = ChunkTarget::Request(RequestId::new(
        "b".repeat(CHUNK_BACKEND_BYTES + 1),
        Epoch(0),
        0,
    ));
    assert!(encode_chunk(&frame(&target), &limits).is_err());
    let data = vec![0; CHUNK_BYTES + 1];
    let fragment = ChunkFrameRef {
        data: &data,
        total_bytes: data.len() as u64,
        ..frame(&target)
    };
    assert!(encode_chunk(&fragment, &limits).is_err());
}
