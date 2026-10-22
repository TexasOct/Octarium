use super::decode::decode_record;
use super::event::PiEvent;
use serde_json::Value;

pub const MAX_RPC_RECORD_BYTES: usize = 16 * 1024 * 1024;
// Twelve 20 MiB sources occupy about 320 MiB after base64 encoding.
const MAX_IMAGE_RPC_RECORD_BYTES: usize = 384 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum DecodedRecord {
    Response(RpcResponse),
    Event(Box<PiEvent>),
    Unknown(Value),
}

#[derive(Clone, Debug, PartialEq)]
pub struct RpcResponse {
    pub id: Option<String>,
    pub command: Option<String>,
    pub success: bool,
    pub data: Option<Value>,
    pub error: Option<String>,
    pub raw: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FrameResult {
    Record(DecodedRecord),
    Malformed { line: String, error: String },
    Oversized,
}

#[derive(Debug)]
pub struct JsonlDecoder {
    buffer: Vec<u8>,
    max_record_bytes: usize,
    discarding: bool,
}

impl Default for JsonlDecoder {
    fn default() -> Self {
        Self::new(MAX_RPC_RECORD_BYTES)
    }
}

impl JsonlDecoder {
    pub fn new(max_record_bytes: usize) -> Self {
        Self {
            buffer: Vec::new(),
            max_record_bytes,
            discarding: false,
        }
    }

    pub(crate) fn permit_image_records(&mut self) {
        self.max_record_bytes = self.max_record_bytes.max(MAX_IMAGE_RPC_RECORD_BYTES);
    }

    pub(crate) fn max_record_bytes(&self) -> usize {
        self.max_record_bytes
    }

    pub fn push(&mut self, chunk: &[u8]) -> Vec<FrameResult> {
        let mut results = Vec::new();
        for &byte in chunk {
            if self.discarding {
                if byte == b'\n' {
                    self.discarding = false;
                }
                continue;
            }

            if byte == b'\n' {
                let mut line = std::mem::take(&mut self.buffer);
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                if line.is_empty() {
                    continue;
                }
                match String::from_utf8(line) {
                    Ok(text) => match serde_json::from_str::<Value>(&text) {
                        Ok(value) => results.push(FrameResult::Record(decode_record(value))),
                        Err(error) => results.push(FrameResult::Malformed {
                            line: text,
                            error: error.to_string(),
                        }),
                    },
                    Err(error) => results.push(FrameResult::Malformed {
                        line: String::from_utf8_lossy(error.as_bytes()).into_owned(),
                        error: "record is not valid UTF-8".into(),
                    }),
                }
            } else {
                self.buffer.push(byte);
                if self.buffer.len() > self.max_record_bytes {
                    self.buffer.clear();
                    self.discarding = true;
                    results.push(FrameResult::Oversized);
                }
            }
        }
        results
    }
}

#[cfg(test)]
mod image_tests {
    use super::{DecodedRecord, FrameResult, JsonlDecoder, MAX_RPC_RECORD_BYTES, PiEvent};

    #[test]
    fn image_budget_retains_a_record_larger_than_the_plain_session_limit() {
        let data = "a".repeat(MAX_RPC_RECORD_BYTES + 1024);
        let mut record =
            serde_json::to_vec(&serde_json::json!({"type":"message_start", "message":{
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
}
