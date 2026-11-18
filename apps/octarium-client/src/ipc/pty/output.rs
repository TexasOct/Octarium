//! Bounded output inbox and asynchronous, cumulative parser-consumed credit.
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use octarium_api::{BackendError, ErrorCode};
use octarium_protocol::{OUTPUT_WINDOW_BYTES, OutputGrant, OutputMessage};
use octarium_sync::PoisonExt;
use octarium_transport::{OutputSignal, Transport};
use octarium_wire::{
    WIRE_SCHEMA_VERSION,
    pty::{
        OPERATION_PTY_OUTPUT_ATTACH, WirePtyOutputAttach, WirePtyOutputGrant,
        WirePtyOutputMetadata, WirePtyStatus,
    },
    schema_is_supported,
};

use super::{PtyOutput, RemoteClient};

mod input;
pub(super) use input::InputWriter;
mod scopes;
pub(crate) use scopes::{OutputScope, OutputScopes};
#[cfg(test)]
pub(crate) mod fixture;

type Wake = Arc<dyn Fn() + Send + Sync>;
struct Inbox {
    queue: VecDeque<OutputMessage>,
    error: Option<String>,
    wake: Option<Wake>,
    ack: Option<(u64, u64)>,
    consumer_generation: u64,
    received_generation: u64,
    parsed_next: u64,
    outstanding: usize,
    cursor: u64,
    metadata: WirePtyOutputMetadata,
    ended: bool,
    clean_eof: bool,
    received_end: bool,
    stopping: bool,
}
struct Shared {
    inbox: Mutex<Inbox>,
    credit: OutputSignal,
    cancel: Mutex<Box<dyn Transport>>,
    input: input::InputFlow,
}
impl Shared {
    fn revoke(&self, error: String) {
        if let Some(wake) = self.revoke_deferred(error) {
            wake();
        }
    }

    fn revoke_deferred(&self, error: String) -> Option<Wake> {
        let wake = {
            let mut inbox = self.inbox.lock_or_recover();
            if inbox.stopping {
                return None;
            }
            inbox.stopping = true;
            inbox.queue.clear();
            inbox.ack = None;
            inbox.outstanding = 0;
            inbox.error = Some(error);
            inbox.wake.clone()
        };
        self.input.stop();
        self.credit.notify();
        let _ = self.cancel.lock_or_recover().shutdown();
        wake
    }
}
/// Drop the oldest contiguous data run and replace it with one gap.
///
/// Returns the number of bytes no longer queued. Metadata and End are never
/// dropped, and the replacement preserves the byte cursor for later chunks.
fn collapse_oldest_data(queue: &mut VecDeque<OutputMessage>) -> Option<usize> {
    let (generation, from, mut next) = match queue.front()? {
        OutputMessage::Data {
            generation, offset, ..
        } => (*generation, *offset, *offset),
        _ => return None,
    };
    let mut dropped = 0;
    while let Some(OutputMessage::Data {
        generation: current,
        offset,
        bytes,
    }) = queue.front()
    {
        if *current != generation || *offset != next {
            break;
        }
        dropped += bytes.len();
        next += bytes.len() as u64;
        queue.pop_front();
    }
    queue.push_front(OutputMessage::Gap {
        generation,
        from,
        next,
        prelude: Vec::new(),
    });
    Some(dropped)
}

pub(super) struct OutputStream {
    shared: Arc<Shared>,
}
struct CancelOnDrop(Option<Box<dyn Transport>>);
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        if let Some(cancel) = &mut self.0 {
            let _ = cancel.shutdown();
        }
    }
}
impl OutputStream {
    pub(super) fn open(
        client: &RemoteClient,
        scope: &OutputScope,
        request: WirePtyOutputAttach,
    ) -> Result<Self, BackendError> {
        scope
            .check()
            .map_err(|error| BackendError::new(ErrorCode::Closed, error))?;
        let connector = client.output_connector.as_ref().ok_or_else(|| {
            BackendError::new(
                ErrorCode::Unsupported,
                "PTY binary output endpoint is unavailable",
            )
        })?;
        // QUIC does not order independent streams; keep attach issuance serial
        // through its original response. Never replay a lost grant response.
        let mut seq = client.output_sequence.lock_or_recover();
        *seq = seq
            .checked_add(1)
            .ok_or_else(|| BackendError::new(ErrorCode::Closed, "PTY attach sequence exhausted"))?;
        let request = WirePtyOutputAttach {
            attach_seq: *seq,
            ..request
        };
        let grant: WirePtyOutputGrant = client
            .call(
                OPERATION_PTY_OUTPUT_ATTACH,
                serde_json::to_value(request).map_err(|_| {
                    BackendError::new(ErrorCode::InvalidInput, "invalid PTY attach")
                })?,
            )
            .map_err(super::super::backend::remote_failed)?;
        drop(seq);
        if !schema_is_supported(grant.schema) {
            return Err(BackendError::new(
                ErrorCode::Unsupported,
                "PTY output schema mismatch",
            ));
        }
        let lane = connector
            .connect(OutputGrant(grant.grant))
            .map_err(|_| BackendError::new(ErrorCode::Closed, "PTY output connect failed"))?;
        let octarium_transport::OutputLane {
            mut reader,
            mut writer,
            cancel,
        } = lane;
        let mut cancel = CancelOnDrop(Some(cancel));
        // A stalled/malicious server cannot block launch indefinitely.
        let ready = reader
            .receive_timeout(Duration::from_secs(5))
            .map_err(|_| BackendError::new(ErrorCode::Closed, "PTY output Ready timed out"))?;
        let message = OutputMessage::decode(&ready)
            .map_err(|_| BackendError::new(ErrorCode::InvalidInput, "invalid PTY output Ready"))?;
        let OutputMessage::Ready {
            generation,
            cursor,
            window,
            ..
        } = &message
        else {
            return Err(BackendError::new(
                ErrorCode::Closed,
                "PTY output attach refused",
            ));
        };
        if *generation != 1 || *window != OUTPUT_WINDOW_BYTES {
            return Err(BackendError::new(
                ErrorCode::Unsupported,
                "unsupported PTY output window",
            ));
        }
        let mut next = *cursor;
        let mut generation = *generation;
        let shared = Arc::new(Shared {
            inbox: Mutex::new(Inbox {
                queue: VecDeque::from([message]),
                error: None,
                wake: None,
                ack: None,
                consumer_generation: 1,
                received_generation: 1,
                parsed_next: next,
                outstanding: 0,
                cursor: next,
                ended: false,
                clean_eof: false,
                received_end: false,
                stopping: false,
                metadata: WirePtyOutputMetadata {
                    schema: WIRE_SCHEMA_VERSION,
                    status: WirePtyStatus::Starting,
                    agent: None,
                },
            }),
            credit: OutputSignal::default(),
            cancel: Mutex::new(cancel.0.take().expect("output cancellation handle")),
            input: input::InputFlow::new(grant.binary_input),
        });
        if let Err(error) = scope.register(&shared) {
            shared.revoke(error.clone());
            return Err(BackendError::new(ErrorCode::Closed, error));
        }
        let receive = shared.clone();
        thread::Builder::new()
            .name("pty-output-reader".into())
            .spawn(move || {
                let result = (|| -> Result<(), String> {
                    let mut ended = false;
                    loop {
                        let bytes = match reader.receive() {
                            Ok(bytes) => bytes,
                            Err(octarium_transport::TransportError::Closed) if ended => {
                                // End seals the byte stream. Preserve queued tail and
                                // End on a clean EOF; control/scope revocation still
                                // clears them immediately through Shared::revoke.
                                let wake = {
                                    let mut inbox = receive.inbox.lock_or_recover();
                                    inbox.clean_eof = true;
                                    inbox.wake.clone()
                                };
                                receive.input.stop();
                                receive.credit.notify();
                                if let Some(wake) = wake {
                                    wake();
                                }
                                return Ok(());
                            }
                            Err(_) => return Err("PTY output disconnected".into()),
                        };
                        let message = OutputMessage::decode(&bytes)
                            .map_err(|_| "invalid PTY output frame")?;
                        if let OutputMessage::InputResult { sequence, result } = message {
                            receive.input.settle(sequence, result)?;
                            continue;
                        }
                        match &message {
                            OutputMessage::Data {
                                generation: g,
                                offset,
                                bytes,
                            } if !ended && *g == generation && *offset == next => {
                                next += bytes.len() as u64
                            }
                            OutputMessage::Gap {
                                generation: g,
                                from,
                                next: start,
                                ..
                            } if !ended
                                && *g == generation + 1
                                && *from == next
                                && *start >= next =>
                            {
                                generation = *g;
                                next = *start;
                            }
                            OutputMessage::Metadata(bytes) => {
                                let metadata: WirePtyOutputMetadata = serde_json::from_slice(bytes)
                                    .map_err(|_| "invalid PTY output metadata")?;
                                if !schema_is_supported(metadata.schema) {
                                    return Err("PTY output metadata schema mismatch".into());
                                }
                            }
                            OutputMessage::End {
                                generation: g,
                                next: end,
                            } if !ended && *g == generation && *end == next => ended = true,
                            OutputMessage::Error(code) => {
                                return Err(format!("PTY output refused: {code:?}"));
                            }
                            _ => return Err("PTY output cursor or message order violation".into()),
                        }
                        let wake = {
                            let mut inbox = receive.inbox.lock_or_recover();
                            if inbox.stopping {
                                return Ok(());
                            }
                            if matches!(message, OutputMessage::End { .. }) {
                                inbox.received_end = true;
                            }
                            if let OutputMessage::Data { bytes, .. } = &message {
                                if inbox.outstanding + bytes.len() > OUTPUT_WINDOW_BYTES as usize {
                                    return Err("PTY output receive window exceeded".into());
                                }
                                inbox.outstanding += bytes.len();
                            }
                            // A gap deliberately discards old-generation queued bytes.
                            // A parser-owned batch is released when the gap is pulled.
                            if let OutputMessage::Gap { .. } = &message {
                                // Retain the latest semantic metadata even when the
                                // byte history is explicitly skipped.
                                let metadata = inbox
                                    .queue
                                    .iter()
                                    .rev()
                                    .find(|event| matches!(event, OutputMessage::Metadata(_)))
                                    .cloned();
                                inbox.queue.clear();
                                if let Some(metadata) = metadata {
                                    inbox.queue.push_back(metadata);
                                }
                                inbox.received_generation = generation;
                                inbox.outstanding = 0;
                            }
                            if matches!(message, OutputMessage::Metadata(_))
                                && matches!(inbox.queue.back(), Some(OutputMessage::Metadata(_)))
                            {
                                inbox.queue.pop_back();
                            }
                            // Bytes remain charged by daemon credit until parsed, even
                            // after dequeue. This cap additionally bounds zero-byte events.
                            // PTY reads may be only a few bytes. Coalesce adjacent
                            // chunks without adding credit or changing stream order.
                            let merged = if let (
                                Some(OutputMessage::Data {
                                    generation: old,
                                    offset,
                                    bytes: pending,
                                }),
                                OutputMessage::Data {
                                    generation,
                                    offset: next,
                                    bytes,
                                },
                            ) = (inbox.queue.back_mut(), &message)
                            {
                                if old == generation
                                    && *offset + pending.len() as u64 == *next
                                    && pending.len() + bytes.len()
                                        <= octarium_protocol::OUTPUT_DATA_BYTES
                                {
                                    pending.extend_from_slice(bytes);
                                    true
                                } else {
                                    false
                                }
                            } else {
                                false
                            };
                            if !merged {
                                if inbox.queue.len() >= 128 {
                                    // The parser is behind. Drop the oldest contiguous
                                    // data run into a gap instead of revoking the lane:
                                    // the terminal resets and catches up from the next
                                    // complete chunk, while Metadata/End stay queued.
                                    let dropped = collapse_oldest_data(&mut inbox.queue)
                                        .ok_or_else(|| "PTY output event budget exhausted")?;
                                    inbox.outstanding = inbox.outstanding.saturating_sub(dropped);
                                }
                                inbox.queue.push_back(message);
                            }
                            inbox.wake.clone()
                        };
                        if let Some(wake) = wake {
                            wake();
                        }
                    }
                })();
                if let Err(error) = result {
                    fail(&receive, error);
                }
            })
            .map_err(|_| {
                shared.revoke("starting PTY output reader failed".into());
                BackendError::new(ErrorCode::Closed, "starting PTY output reader failed")
            })?;
        let credit = shared.clone();
        if thread::Builder::new()
            .name("pty-output-consumed".into())
            .spawn(move || {
                loop {
                    credit.credit.wait(None);
                    let ack = {
                        let mut inbox = credit.inbox.lock_or_recover();
                        if inbox.stopping || inbox.clean_eof {
                            return;
                        }
                        inbox.ack.take()
                    };
                    let ack =
                        ack.map(|(generation, next)| OutputMessage::Consumed { generation, next });
                    // Credit cannot wait behind a PTY write; input is separately
                    // bounded to one original operation and shares no JSON RPC.
                    for message in [ack, credit.input.take()].into_iter().flatten() {
                        let result = message
                            .encode()
                            .map_err(|_| ())
                            .and_then(|frame| writer.send(&frame).map_err(|_| ()));
                        if result.is_err() {
                            // A sealed byte stream must not lose its queued tail
                            // merely because its final credit raced a clean EOF.
                            // The reader still handles Error/revocation/reset.
                            if !credit.inbox.lock_or_recover().received_end {
                                fail(&credit, "PTY output credit disconnected".into());
                            } else {
                                // Keep a sealed output tail, but never strand an
                                // input receipt after its only writer has exited.
                                credit.input.stop();
                            }
                            return;
                        }
                    }
                }
            })
            .is_err()
        {
            shared.revoke("starting PTY credit writer failed".into());
            return Err(BackendError::new(
                ErrorCode::Closed,
                "starting PTY credit writer failed",
            ));
        }
        Ok(Self { shared })
    }
    pub(super) fn input_writer(&self) -> InputWriter {
        InputWriter::new(self.shared.clone())
    }
    pub(super) fn set_wake(&self, wake: Wake) {
        {
            self.shared.inbox.lock_or_recover().wake = Some(wake.clone());
        }
        wake();
    }
    pub(super) fn try_pull(&self) -> Result<Option<PtyOutput>, BackendError> {
        let mut inbox = self.shared.inbox.lock_or_recover();
        if inbox.stopping {
            return Err(BackendError::new(
                ErrorCode::Closed,
                inbox
                    .error
                    .clone()
                    .unwrap_or_else(|| "PTY output revoked".into()),
            ));
        }
        let message = match inbox.queue.pop_front() {
            Some(message) => message,
            None => {
                if let Some(error) = &inbox.error {
                    return Err(BackendError::new(ErrorCode::Closed, error.clone()));
                }
                return Ok(None);
            }
        };
        let mut output = PtyOutput {
            schema: WIRE_SCHEMA_VERSION,
            first: inbox.cursor,
            next: inbox.cursor,
            gap: false,
            bytes: Vec::new(),
            replay_prelude: Vec::new(),
            status: WirePtyStatus::Running,
            agent: None,
        };
        match message {
            OutputMessage::Ready {
                generation,
                first,
                cursor,
                prelude,
                ..
            } => {
                inbox.consumer_generation = generation;
                inbox.parsed_next = cursor;
                output.first = first;
                output.next = cursor;
                output.replay_prelude = prelude;
            }
            OutputMessage::Gap {
                generation,
                next,
                prelude,
                ..
            } => {
                inbox.consumer_generation = generation;
                inbox.parsed_next = next;
                output.first = next;
                output.next = next;
                output.gap = true;
                output.replay_prelude = prelude;
            }
            OutputMessage::Data { offset, bytes, .. } => {
                output.next = offset + bytes.len() as u64;
                output.bytes = bytes;
            }
            OutputMessage::Metadata(bytes) => {
                inbox.metadata = serde_json::from_slice(&bytes).map_err(|_| {
                    BackendError::new(ErrorCode::InvalidInput, "invalid PTY metadata")
                })?
            }
            OutputMessage::End { .. } => inbox.ended = true,
            _ => {
                return Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "unexpected PTY output event",
                ));
            }
        }
        inbox.cursor = output.next;
        output.agent = inbox.metadata.agent.clone();
        // Status can precede the output tail. Only End settles the VT parser.
        if inbox.ended {
            output.status = inbox.metadata.status.clone();
        }
        Ok(Some(output))
    }
    pub(super) fn parsed(&self, next: u64) -> Result<(), String> {
        let mut inbox = self.shared.inbox.lock_or_recover();
        if inbox.stopping {
            return Err(inbox
                .error
                .clone()
                .unwrap_or_else(|| "PTY output revoked".into()));
        }
        if next > inbox.cursor || next < inbox.parsed_next {
            return Err("PTY parsed cursor outside current generation".into());
        }
        let generation = inbox.consumer_generation;
        let released = (next - inbox.parsed_next) as usize;
        // Queued gaps may already have revoked old-generation reservations.
        if inbox.received_generation == generation {
            inbox.outstanding = inbox
                .outstanding
                .checked_sub(released)
                .ok_or("PTY output reservation underflow")?;
        }
        inbox.parsed_next = next;
        if next == inbox.cursor || released > 0 {
            inbox.ack = Some((generation, next));
        }
        drop(inbox);
        self.shared.credit.notify();
        Ok(())
    }
}
impl Drop for OutputStream {
    fn drop(&mut self) {
        self.shared.revoke("PTY output observer detached".into());
    }
}
#[cfg(test)]
mod tests;

fn fail(shared: &Shared, error: String) {
    shared.revoke(error);
}
