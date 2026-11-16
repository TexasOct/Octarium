//! Protocol 5 Chunk payload: tag:u8, transfer:u64, index:u32, total:u32,
//! total_bytes:u64, data_len:u32, target, raw bytes (all integers big-endian).
//! Target tags 1/2 carry backend_len:u16, UTF-8 backend, epoch:u128,
//! sequence:u64; tag 3 carries subscription:u64. No trailing bytes are allowed.
use super::{CHUNK_BYTES, ChunkFrame, ChunkFrameRef, ChunkTarget, MAX_CHUNKED_BYTES, MAX_CHUNKS};
use crate::{
    ChannelId, CodecError, Epoch, FrameHeader, FrameKind, HEADER_BYTES, Limits, RequestId,
};

/// Maximum UTF-8 bytes in a chunked request/result's backend identity.
/// This bounds target allocation independently of the negotiated frame limit.
pub const CHUNK_BACKEND_BYTES: usize = 1024;
const PREFIX_BYTES: usize = 29;

fn invalid() -> CodecError {
    CodecError::InvalidChunk
}

fn validate(index: u32, total: u32, total_bytes: u64, data_len: usize) -> Result<(), CodecError> {
    if total == 0
        || total > MAX_CHUNKS
        || index >= total
        || data_len > CHUNK_BYTES
        || data_len as u64 > total_bytes
    {
        return Err(invalid());
    }
    Ok(())
}

/// Encode a borrowed fragment directly into one exactly sized binary frame.
/// The complete business object remains JSON; only its Chunk envelope is binary.
pub fn encode_chunk(chunk: &ChunkFrameRef<'_>, limits: &Limits) -> Result<Vec<u8>, CodecError> {
    validate(
        chunk.index,
        chunk.total,
        chunk.total_bytes,
        chunk.data.len(),
    )?;
    if chunk.total_bytes > MAX_CHUNKED_BYTES.min(u64::from(limits.max_chunked_bytes)) {
        return Err(invalid());
    }
    let (tag, id, target_len) = match chunk.target {
        ChunkTarget::Request(id) | ChunkTarget::Result(id) => {
            if id.backend.len() > CHUNK_BACKEND_BYTES {
                return Err(invalid());
            }
            let tag = if matches!(chunk.target, ChunkTarget::Request(_)) {
                1
            } else {
                2
            };
            (tag, Some(id), 2 + id.backend.len() + 16 + 8)
        }
        ChunkTarget::Event(_) => (3, None, 8),
    };
    // Both variable fields have already been bounded, before allocating.
    let length = (PREFIX_BYTES + target_len + chunk.data.len()) as u32;
    let header = FrameHeader::new(FrameKind::Chunk, ChannelId::CONTROL, length);
    header.check_length(limits)?;
    let mut frame = Vec::with_capacity(HEADER_BYTES + length as usize);
    frame.extend_from_slice(&header.encode());
    frame.push(tag);
    frame.extend_from_slice(&chunk.transfer.to_be_bytes());
    frame.extend_from_slice(&chunk.index.to_be_bytes());
    frame.extend_from_slice(&chunk.total.to_be_bytes());
    frame.extend_from_slice(&chunk.total_bytes.to_be_bytes());
    frame.extend_from_slice(&(chunk.data.len() as u32).to_be_bytes());
    if let Some(id) = id {
        frame.extend_from_slice(&(id.backend.len() as u16).to_be_bytes());
        frame.extend_from_slice(id.backend.as_bytes());
        frame.extend_from_slice(&id.epoch.0.to_be_bytes());
        frame.extend_from_slice(&id.sequence.to_be_bytes());
    } else if let ChunkTarget::Event(subscription) = chunk.target {
        frame.extend_from_slice(&subscription.to_be_bytes());
    }
    frame.extend_from_slice(chunk.data);
    Ok(frame)
}

struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], CodecError> {
        let bytes = self.0.get(..len).ok_or_else(invalid)?;
        self.0 = &self.0[len..];
        Ok(bytes)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], CodecError> {
        self.take(N)?.try_into().map_err(|_| invalid())
    }
}

/// Decode an already frame-validated Chunk payload. All lengths, UTF-8 and
/// fragment bounds are checked before allocating either owned field. Object
/// ceilings remain the assembler's target-scoped check (before reserving the
/// object), preserving typed Oversized refusals rather than closing the lane.
/// Callers must first validate framing, version and frame length with
/// `decode_payload`, then dispatch only `FrameKind::Chunk` payloads here.
pub fn decode_chunk(payload: &[u8], limits: &Limits) -> Result<ChunkFrame, CodecError> {
    if payload.len() > limits.max_control_frame as usize {
        return Err(CodecError::FrameTooLarge {
            length: u32::try_from(payload.len()).map_err(|_| CodecError::PayloadTooLong {
                length: payload.len(),
            })?,
            limit: limits.max_control_frame,
        });
    }
    let mut cursor = Cursor(payload);
    let tag = cursor.array::<1>()?[0];
    let transfer = u64::from_be_bytes(cursor.array()?);
    let index = u32::from_be_bytes(cursor.array()?);
    let total = u32::from_be_bytes(cursor.array()?);
    let total_bytes = u64::from_be_bytes(cursor.array()?);
    let data_len = u32::from_be_bytes(cursor.array()?) as usize;
    validate(index, total, total_bytes, data_len)?;
    // Borrow target fields until the entire envelope has passed validation.
    let mut request = None;
    let mut subscription = 0;
    match tag {
        1 | 2 => {
            let backend_len = u16::from_be_bytes(cursor.array()?) as usize;
            if backend_len > CHUNK_BACKEND_BYTES {
                return Err(invalid());
            }
            let backend = std::str::from_utf8(cursor.take(backend_len)?).map_err(|_| invalid())?;
            let epoch = u128::from_be_bytes(cursor.array()?);
            let sequence = u64::from_be_bytes(cursor.array()?);
            request = Some((backend, epoch, sequence));
        }
        3 => subscription = u64::from_be_bytes(cursor.array()?),
        _ => return Err(invalid()),
    }
    let data = cursor.take(data_len)?;
    if !cursor.0.is_empty() {
        return Err(invalid());
    }
    let target = if let Some((backend, epoch, sequence)) = request {
        let id = RequestId::new(backend, Epoch(epoch), sequence);
        if tag == 1 {
            ChunkTarget::Request(id)
        } else {
            ChunkTarget::Result(id)
        }
    } else {
        ChunkTarget::Event(subscription)
    };
    Ok(ChunkFrame {
        target,
        transfer,
        index,
        total,
        total_bytes,
        data: data.to_vec(),
    })
}

#[cfg(test)]
mod tests;
