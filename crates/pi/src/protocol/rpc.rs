use serde_json::Value;

use super::{decode::decode_record, event::PiEvent};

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
    Malformed {
        line: String,
        error: String,
        raw_bytes: usize,
    },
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

    pub(crate) fn buffered_bytes(&self) -> usize {
        self.buffer.len()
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
                let raw_bytes = line.len();
                match String::from_utf8(line) {
                    Ok(text) => match serde_json::from_str::<Value>(&text) {
                        Ok(value) => results.push(FrameResult::Record(decode_record(value))),
                        Err(error) => results.push(FrameResult::Malformed {
                            line: text,
                            error: error.to_string(),
                            raw_bytes,
                        }),
                    },
                    Err(error) => results.push(FrameResult::Malformed {
                        line: String::from_utf8_lossy(error.as_bytes()).into_owned(),
                        error: "record is not valid UTF-8".into(),
                        raw_bytes,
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
mod tests;
