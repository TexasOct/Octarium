use super::{DecodedRecord, FrameResult, JsonlDecoder, MAX_RPC_RECORD_BYTES, PiEvent};

#[test]
fn image_budget_retains_a_record_larger_than_the_plain_session_limit() {
    let data = "a".repeat(MAX_RPC_RECORD_BYTES + 1024);
    let mut record = serde_json::to_vec(&serde_json::json!({"type":"message_start", "message":{
        "role":"user", "content":[{"type":"image", "mimeType":"image/png", "data":data}]
    }}))
    .unwrap();
    record.push(b'\n');
    let mut plain = JsonlDecoder::default();
    assert_eq!(plain.max_record_bytes(), 16 * 1024 * 1024);
    assert_eq!(plain.push(&record), vec![FrameResult::Oversized]);
    let mut images = JsonlDecoder::default();
    images.permit_image_records();
    assert_eq!(images.max_record_bytes(), 384 * 1024 * 1024);
    let frames: Vec<_> = record
        .chunks(8192)
        .flat_map(|chunk| images.push(chunk))
        .collect();
    assert_eq!(frames.len(), 1);
    let FrameResult::Record(DecodedRecord::Event(event)) = &frames[0] else {
        panic!("image record missing");
    };
    let PiEvent::MessageStart { message } = event.as_ref() else {
        panic!("wrong image event");
    };
    assert_eq!(
        message.raw["content"][0]["data"].as_str().unwrap().len(),
        MAX_RPC_RECORD_BYTES + 1024
    );
}

#[test]
fn malformed_raw_byte_count_precedes_lossy_utf8_and_preserves_transcript_line() {
    let mut decoder = JsonlDecoder::default();
    let records = decoder.push(b"\xffPRIVATE_WIRE_SENTINEL\r\n");
    let FrameResult::Malformed {
        line,
        error,
        raw_bytes,
    } = &records[0]
    else {
        panic!("malformed expected")
    };
    assert_eq!(*raw_bytes, b"\xffPRIVATE_WIRE_SENTINEL".len());
    assert_eq!(line, "\u{fffd}PRIVATE_WIRE_SENTINEL");
    assert_eq!(error, "record is not valid UTF-8");
    assert!(line.len() > *raw_bytes);
}
