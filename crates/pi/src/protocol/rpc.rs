use serde_json::Value;

use super::{decode::decode_record, event::PiEvent};

pub const MAX_RPC_RECORD_BYTES: usize = 16 * 1024 * 1024;
// Twelve 20 MiB sources occupy about 320 MiB after base64 encoding.
pub(crate) const MAX_IMAGE_RPC_RECORD_BYTES: usize = 384 * 1024 * 1024;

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
        self.push_with(chunk, |frame, _| frame)
    }

    /// Decode while reporting the original wire size of each emitted record.
    ///
    /// The charge is counted before the trailing CR is stripped and excludes
    /// the LF separator, so it is the exact number of source bytes the record
    /// occupied. `Oversized` carries the zero sentinel: the decoder no longer
    /// knows the discarded length, so its reader charges the diagnostic it
    /// emits instead.
    pub(crate) fn push_charged(&mut self, chunk: &[u8]) -> Vec<(FrameResult, usize)> {
        self.push_with(chunk, |frame, source_bytes| (frame, source_bytes))
    }

    fn push_with<T>(
        &mut self,
        chunk: &[u8],
        mut project: impl FnMut(FrameResult, usize) -> T,
    ) -> Vec<T> {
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
                let source_bytes = line.len();
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                if line.is_empty() {
                    continue;
                }
                let raw_bytes = line.len();
                match String::from_utf8(line) {
                    Ok(text) => match serde_json::from_str::<Value>(&text) {
                        Ok(value) => results.push(project(
                            FrameResult::Record(decode_record(value)),
                            source_bytes,
                        )),
                        Err(error) => results.push(project(
                            FrameResult::Malformed {
                                line: text,
                                error: error.to_string(),
                                raw_bytes,
                            },
                            source_bytes,
                        )),
                    },
                    Err(error) => results.push(project(
                        FrameResult::Malformed {
                            line: String::from_utf8_lossy(error.as_bytes()).into_owned(),
                            error: "record is not valid UTF-8".into(),
                            raw_bytes,
                        },
                        source_bytes,
                    )),
                }
            } else if self.buffer.len() == self.max_record_bytes {
                self.buffer = Vec::new();
                self.discarding = true;
                results.push(project(FrameResult::Oversized, 0));
            } else {
                if self.buffer.len() == self.buffer.capacity() {
                    // Clamp the growth request so implicit Vec rounding cannot
                    // reserve past a non-power-of-two record limit.
                    let target = self
                        .buffer
                        .capacity()
                        .saturating_mul(2)
                        .max(8)
                        .min(self.max_record_bytes);
                    self.buffer.reserve_exact(target - self.buffer.len());
                }
                self.buffer.push(byte);
            }
        }
        results
    }
}

#[cfg(test)]
mod tests;
