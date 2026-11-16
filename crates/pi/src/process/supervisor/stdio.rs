use std::{
    io::{self, Read},
    process::{ChildStderr, ChildStdin, ChildStdout},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{Receiver, RecvTimeoutError},
    },
    thread::{self, JoinHandle},
    time::Instant,
};

use serde_json::Value;

use super::{
    super::transport::{
        count_decoder_tail, count_stderr_records, send_until_reaped, write_command,
    },
    EventSender, RuntimeEvent, RuntimeEventKind, WORKER_POLL_INTERVAL,
};
use crate::{
    domain::SessionId,
    pi::protocol::{FrameResult, JsonlDecoder},
};

pub(super) fn command_has_images(command: &Value) -> bool {
    matches!(
        command.get("type").and_then(Value::as_str),
        Some("prompt" | "steer" | "follow_up")
    ) && command
        .get("images")
        .and_then(Value::as_array)
        .is_some_and(|images| !images.is_empty())
}

/// Identity and queue handles shared by a runtime's pipe threads.
#[derive(Clone)]
pub(super) struct PipeContext {
    pub(super) reaped: Arc<AtomicBool>,
    pub(super) events: EventSender,
    pub(super) session_id: SessionId,
    pub(super) generation: u64,
    pub(super) image_records: Arc<AtomicBool>,
    pub(super) dropped_output: Arc<AtomicUsize>,
}

/// Serialize commands onto Pi's stdin until the sender closes or the process is
/// reaped.
pub(super) fn spawn_writer(
    mut stdin: ChildStdin,
    command_rx: Receiver<Value>,
    context: PipeContext,
) -> JoinHandle<()> {
    let PipeContext {
        reaped,
        events,
        session_id,
        generation,
        image_records,
        ..
    } = context;
    thread::spawn(move || {
        loop {
            let command = match command_rx.recv_timeout(WORKER_POLL_INTERVAL) {
                Ok(command) => command,
                Err(RecvTimeoutError::Timeout) if !reaped.load(Ordering::Acquire) => {
                    continue;
                }
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
            };
            if reaped.load(Ordering::Acquire) {
                break;
            }
            if command_has_images(&command) {
                image_records.store(true, Ordering::Release);
            }
            let write_started = Instant::now();
            let safe_kind = crate::instrumentation::command_kind(
                command
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown"),
            );
            let write_context = events.logger.as_ref().map(|logger| {
                let mut context = events.producer.context(logger, &session_id.0, generation);
                let parent = logger
                    .reference(
                        octarium_logging::IdentityKind::RuntimeOwner,
                        None,
                        &events.producer.owner_key(),
                    )
                    .expect("bounded owner");
                if let Some(id) = command.get("id").and_then(Value::as_str).and_then(|id| {
                    logger.reference(
                        octarium_logging::IdentityKind::RpcRequest,
                        Some(&parent),
                        id,
                    )
                }) {
                    context =
                        context.with_reference(octarium_logging::IdentityKind::RpcRequest, id);
                }
                context
            });
            let result = serde_json::to_vec(&command).and_then(|mut bytes| {
                bytes.push(b'\n');
                write_command(&mut stdin, &bytes, &reaped).map_err(serde_json::Error::io)
            });
            if let (Some(logger), Some(context)) = (&events.logger, &write_context) {
                logger.emit(
                    if result.is_ok() {
                        &crate::instrumentation::COMMAND_WRITTEN
                    } else {
                        &crate::instrumentation::COMMAND_WRITE_FAILED
                    },
                    context,
                    |f| {
                        f.label("kind", safe_kind);
                        f.label("reason", if result.is_ok() { "none" } else { "io" });
                        f.unsigned(
                            "duration_ms",
                            write_started.elapsed().as_millis().min(u64::MAX as u128) as u64,
                        );
                    },
                );
            }
            if let Err(error) = result {
                let observation = events
                    .producer
                    .observe(octarium_agent_protocol::ObservationOrigin::Synthetic);
                observation.trace(
                    events.logger.as_ref(),
                    &session_id.0,
                    generation,
                    "created",
                    "received",
                    ("unknown", "unknown"),
                );
                let _ = events.try_send(RuntimeEvent {
                    observation,
                    session_id: session_id.clone(),
                    generation,
                    kind: RuntimeEventKind::Stderr(format!(
                        "failed to write Pi RPC command: {error}"
                    )),
                });
                break;
            }
        }
    })
}

/// Decode Pi's stdout JSONL frames into runtime events.
pub(super) fn spawn_stdout_reader(mut stdout: ChildStdout, context: PipeContext) -> JoinHandle<()> {
    let PipeContext {
        reaped,
        events,
        session_id,
        generation,
        image_records,
        dropped_output,
    } = context;
    thread::spawn(move || {
        let mut buffer = [0_u8; 8192];
        let mut decoder = JsonlDecoder::default();
        loop {
            match stdout.read(&mut buffer) {
                Ok(0) => break,
                #[cfg(unix)]
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    if reaped.load(Ordering::Acquire)
                        && !events.protects_generation(&session_id, generation)
                    {
                        break;
                    }
                    thread::sleep(WORKER_POLL_INTERVAL);
                }
                Ok(read) => {
                    if image_records.load(Ordering::Acquire) {
                        decoder.permit_image_records();
                    }
                    let frames = decoder.push(&buffer[..read]);
                    let frame_count = frames.len();
                    for (index, frame) in frames.into_iter().enumerate() {
                        if let Some(logger) = &events.logger {
                            let invalid = match &frame {
                                FrameResult::Malformed { .. } => Some("malformed"),
                                FrameResult::Oversized => Some("oversized"),
                                _ => None,
                            };
                            if let Some(kind) = invalid {
                                let context =
                                    events.producer.context(logger, &session_id.0, generation);
                                let outcome = logger.emit(
                                    &crate::instrumentation::PROTOCOL_INVALID,
                                    &context,
                                    |f| {
                                        f.label("kind", kind);
                                        f.unsigned("count", 1);
                                        match &frame {
                                            FrameResult::Malformed { raw_bytes, .. } => {
                                                f.unsigned("size_bytes", *raw_bytes as u64);
                                            }
                                            FrameResult::Oversized => {
                                                f.unsigned(
                                                    "size_lower_bound_bytes",
                                                    decoder.max_record_bytes().saturating_add(1)
                                                        as u64,
                                                );
                                            }
                                            _ => {}
                                        }
                                    },
                                );
                                #[cfg(test)]
                                events.observe_emission(
                                    "runtime.protocol.invalid",
                                    context,
                                    outcome,
                                );
                                #[cfg(not(test))]
                                let _ = outcome;
                            }
                        }
                        let kind = match frame {
                            FrameResult::Record(record) => RuntimeEventKind::Record(record),
                            FrameResult::Malformed { line, error, .. } => {
                                RuntimeEventKind::MalformedRecord { line, error }
                            }
                            FrameResult::Oversized => RuntimeEventKind::Stderr(format!(
                                "Pi RPC record exceeded the {} MiB limit",
                                decoder.max_record_bytes() / (1024 * 1024)
                            )),
                        };
                        if !send_until_reaped(
                            &events,
                            &reaped,
                            RuntimeEvent {
                                observation: events
                                    .producer
                                    .observe(octarium_agent_protocol::ObservationOrigin::Stdout),
                                session_id: session_id.clone(),
                                generation,
                                kind,
                            },
                        ) {
                            if events.protects_generation(&session_id, generation) {
                                // A dropped non-response must not discard a
                                // following response in this decoded chunk.
                                // Protected responses themselves backpressure.
                                dropped_output.fetch_add(1, Ordering::Relaxed);
                                continue;
                            }
                            dropped_output.fetch_add(
                                frame_count - index + count_decoder_tail(&mut decoder),
                                Ordering::Relaxed,
                            );
                            return;
                        }
                    }
                }
                Err(error) => {
                    if !send_until_reaped(
                        &events,
                        &reaped,
                        RuntimeEvent {
                            observation: events
                                .producer
                                .observe(octarium_agent_protocol::ObservationOrigin::Stdout),
                            session_id: session_id.clone(),
                            generation,
                            kind: RuntimeEventKind::Stderr(format!(
                                "failed to read Pi RPC stdout: {error}"
                            )),
                        },
                    ) {
                        dropped_output.fetch_add(1, Ordering::Relaxed);
                    }
                    break;
                }
            }
        }
        // Only a valid JSON value may become an event without its final
        // LF. Invalid/partial input is accounted for, never synthesized
        // into a malformed protocol frame.
        let tail_size = decoder.buffered_bytes();
        if let Some(frame) = decoder.push(b"\n").pop() {
            let delivered = match frame {
                FrameResult::Record(record) => send_until_reaped(
                    &events,
                    &reaped,
                    RuntimeEvent {
                        observation: events
                            .producer
                            .observe(octarium_agent_protocol::ObservationOrigin::Stdout),
                        session_id: session_id,
                        generation,
                        kind: RuntimeEventKind::Record(record),
                    },
                ),
                FrameResult::Malformed { .. } | FrameResult::Oversized => {
                    if let Some(logger) = &events.logger {
                        let context = events.producer.context(logger, &session_id.0, generation);
                        let outcome =
                            logger.emit(&crate::instrumentation::PROTOCOL_INVALID, &context, |f| {
                                f.label("kind", "unterminated");
                                f.unsigned("count", 1);
                                f.unsigned("size_bytes", tail_size as u64);
                            });
                        #[cfg(test)]
                        events.observe_emission("runtime.protocol.invalid", context, outcome);
                        #[cfg(not(test))]
                        let _ = outcome;
                    }
                    false
                }
            };
            if !delivered {
                dropped_output.fetch_add(1, Ordering::Relaxed);
            }
        }
    })
}

/// Forward Pi's stderr lines as diagnostic events.
pub(super) fn spawn_stderr_reader(mut stderr: ChildStderr, context: PipeContext) -> JoinHandle<()> {
    let PipeContext {
        reaped,
        events,
        session_id,
        generation,
        dropped_output,
        ..
    } = context;
    thread::spawn(move || {
        let mut buffer = [0_u8; 8192];
        let mut partial = Vec::new();
        loop {
            match stderr.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    for (index, &byte) in buffer[..n].iter().enumerate() {
                        if byte == b'\n' {
                            let line = String::from_utf8_lossy(&partial)
                                .trim_end_matches('\r')
                                .to_owned();
                            partial.clear();
                            if !send_until_reaped(
                                &events,
                                &reaped,
                                RuntimeEvent {
                                    observation: events.producer.observe(
                                        octarium_agent_protocol::ObservationOrigin::Synthetic,
                                    ),
                                    session_id: session_id.clone(),
                                    generation,
                                    kind: RuntimeEventKind::Stderr(line),
                                },
                            ) {
                                let remaining = count_stderr_records(&buffer[index + 1..n]);
                                dropped_output.fetch_add(1 + remaining, Ordering::Relaxed);
                                return;
                            }
                        } else {
                            partial.push(byte);
                        }
                    }
                }
                #[cfg(unix)]
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    if reaped.load(Ordering::Acquire) {
                        if !partial.is_empty() {
                            let line = String::from_utf8_lossy(&partial).to_string();
                            if !send_until_reaped(
                                &events,
                                &reaped,
                                RuntimeEvent {
                                    observation: events.producer.observe(
                                        octarium_agent_protocol::ObservationOrigin::Synthetic,
                                    ),
                                    session_id: session_id.clone(),
                                    generation,
                                    kind: RuntimeEventKind::Stderr(line),
                                },
                            ) {
                                dropped_output.fetch_add(1, Ordering::Relaxed);
                            }
                            partial.clear();
                        }
                        break;
                    }
                    thread::sleep(WORKER_POLL_INTERVAL);
                }
                Err(error) => {
                    partial.extend_from_slice(
                        format!("failed to read Pi RPC stderr: {error}").as_bytes(),
                    );
                    break;
                }
            }
        }
        if !partial.is_empty()
            && !send_until_reaped(
                &events,
                &reaped,
                RuntimeEvent {
                    observation: events
                        .producer
                        .observe(octarium_agent_protocol::ObservationOrigin::Synthetic),
                    session_id: session_id,
                    generation,
                    kind: RuntimeEventKind::Stderr(String::from_utf8_lossy(&partial).to_string()),
                },
            )
        {
            dropped_output.fetch_add(1, Ordering::Relaxed);
        }
    })
}
