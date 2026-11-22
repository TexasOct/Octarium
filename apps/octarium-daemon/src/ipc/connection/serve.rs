//! The connection loop: accept one lane, read frames, route requests and own
//! the terminal close reason.
//!
//! Writes never happen on this thread; they go through `connection::writer`.
use std::{
    collections::HashMap,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use anyhow::{Context, Result};
use octarium_protocol::{
    CHUNK_REASSEMBLY_TIMEOUT, ChannelId, ChunkAssembler, FrameKind, Limits, OperationRequest,
    OperationResult, Outcome, decode_payload, deserialize, encode_payload,
};
use octarium_transport::{FrameLane, Session, TransportError};
use octarium_wire::{
    catalog::{OPERATION_COMMAND, OPERATION_QUERY},
    error::{WireBackendError, WireErrorCode},
    lifecycle::{OPERATION_SUBSCRIBE, OPERATION_UNSUBSCRIBE},
};

use super::{
    ATTACH_WAITERS, MAX_ATTACH_WAITERS, NEXT_ORIGIN,
    subscription::{Subscriptions, subscribe, unsubscribe},
    upload,
    writer::{CloseReason, PriorityFrames, WRITER_QUEUE, Writer, writer_loop},
};
use crate::{
    backend::state::DaemonState,
    ipc::{
        dispatch,
        ledger::{ATTACH_TIMEOUT, Admission, WorkKind},
    },
};

/// Serve one completed handshake until the peer closes the lane.
pub fn serve(lane: FrameLane, session: Session, state: Arc<DaemonState>) -> Result<()> {
    let mut owned = false;
    let result = serve_inner(lane, session, state, &mut owned);
    if result.is_err() && !owned {
        crate::logging::connection_failed(crate::logging::Lane::Business, "setup", None);
    }
    result
}

fn serve_inner(
    lane: FrameLane,
    session: Session,
    state: Arc<DaemonState>,
    owned: &mut bool,
) -> Result<()> {
    let origin = NEXT_ORIGIN.fetch_add(1, Ordering::Relaxed);
    let FrameLane {
        reader: lane,
        writer: writer_lane,
        cancel: shutdown_lane,
    } = lane;
    let (sender, receiver) = mpsc::sync_channel::<Vec<u8>>(WRITER_QUEUE);
    let closed = Arc::new(AtomicBool::new(false));
    let shutdown = Arc::new(Mutex::new(Some(shutdown_lane)));
    let queued_bytes = Arc::new(AtomicUsize::new(0));
    let priority = Arc::new(PriorityFrames::default());
    let writer = Writer {
        sender,
        priority: priority.clone(),
        channel: ChannelId::CONTROL,
        limits: session.limits,
        closed: closed.clone(),
        shutdown: shutdown.clone(),
        queued_bytes: queued_bytes.clone(),
        next_transfer: Arc::new(AtomicU64::new(1)),
    };
    thread::Builder::new()
        .name("octarium-daemon-writer".to_owned())
        .spawn(move || {
            writer_loop(
                writer_lane,
                receiver,
                closed,
                shutdown,
                queued_bytes,
                priority,
            )
        })
        .inspect_err(|_| {
            writer.close(CloseReason::WriteTransport);
        })
        .context("spawning the connection writer")?;
    *owned = true;
    let subscriptions: Subscriptions = Arc::new(Mutex::new(HashMap::new()));

    state.register_close_owner(origin);
    state.files.register_origin(origin);
    let served = (|| -> Result<()> {
        let mut lane = lane;
        let mut chunks =
            ChunkAssembler::for_connection(8, CHUNK_REASSEMBLY_TIMEOUT, &session.limits);
        loop {
            upload::expire_uploads(&mut chunks, &writer);
            let frame = match lane.receive_timeout(Duration::from_millis(200)) {
                Ok(frame) => frame,
                Err(TransportError::Timeout) => continue,
                Err(TransportError::Closed) => return Ok(()),
                Err(error) => {
                    writer.close_with(CloseReason::ReadTransport, Some(&error));
                    return Err(error).context("receiving a frame");
                }
            };
            let (header, payload) = decode_payload(&frame, &session.limits)?;
            match header.kind {
                FrameKind::Ping => {
                    let reply =
                        encode_payload(FrameKind::Pong, header.channel, payload, &session.limits)?;
                    if !writer.enqueue_pong(reply) && !writer.is_closed() {
                        crate::logging::heartbeat_delayed();
                    }
                }
                FrameKind::Request => {
                    let request: OperationRequest = deserialize(payload)?;
                    route_request(
                        &state,
                        origin,
                        request,
                        &writer,
                        &session.limits,
                        &subscriptions,
                        &mut chunks,
                    );
                }
                FrameKind::Chunk => {
                    if let Some(request) =
                        upload::handle_chunk(payload, &mut chunks, &session.limits, &writer)?
                    {
                        route_request(
                            &state,
                            origin,
                            request,
                            &writer,
                            &session.limits,
                            &subscriptions,
                            &mut chunks,
                        );
                    }
                }
                FrameKind::Cancel => upload::handle_cancel(payload, &mut chunks)?,
                kind => eprintln!(
                    "ignoring {kind:?} from {} on channel {}",
                    session.server.backend_id,
                    header.channel.get()
                ),
            }
        }
    })();

    state.release_origin(origin);
    if let Ok(mut subscriptions) = subscriptions.lock() {
        for (_, handle) in subscriptions.drain() {
            handle.stop.store(true, Ordering::Release);
        }
    }
    writer.close(if served.is_ok() {
        CloseReason::EndOfStream
    } else {
        CloseReason::Protocol
    });
    served
}

fn route_request(
    state: &Arc<DaemonState>,
    origin: u64,
    request: OperationRequest,
    writer: &Writer,
    limits: &Limits,
    subscriptions: &Subscriptions,
    chunks: &mut ChunkAssembler,
) {
    upload::discard_cancelled_upload(&request, chunks);
    match request.name.as_str() {
        OPERATION_SUBSCRIBE => subscribe(state, origin, request, writer, limits, subscriptions),
        OPERATION_UNSUBSCRIBE => {
            if request.id.backend != state.info().backend_id
                || request.id.epoch != state.info().epoch
            {
                return writer.send_failed(
                    request.id,
                    WireBackendError::new(
                        WireErrorCode::StaleEpoch,
                        "unsubscribe names a different daemon service",
                    ),
                );
            }
            unsubscribe(request, writer, subscriptions);
        }
        octarium_wire::observe::OPERATION_OBSERVE_SESSION_DETAIL => {
            super::session_detail::open(state, origin, request, writer, subscriptions)
        }
        octarium_wire::observe::OPERATION_OBSERVE_MEMBERS => {
            super::member_summaries::open(state, request, writer, subscriptions)
        }
        octarium_wire::files::OPERATION_FILES_TREE => {
            super::files_tree::route(state, origin, request, writer, subscriptions)
        }
        _ => admit(state, origin, request, writer.clone()),
    }
}

fn work_kind(name: &str) -> WorkKind {
    match name {
        OPERATION_QUERY => WorkKind::Query,
        OPERATION_COMMAND | octarium_wire::catalog::OPERATION_REGISTRY_COMMAND => WorkKind::Command,
        _ => WorkKind::Control,
    }
}

fn admit(state: &Arc<DaemonState>, origin: u64, request: OperationRequest, writer: Writer) {
    let id = request.id.clone();
    if id.backend != state.info().backend_id || id.epoch != state.info().epoch {
        writer.send_result(OperationResult::new(
            id,
            dispatch::failed(WireBackendError::new(
                WireErrorCode::StaleEpoch,
                "this request names another backend or daemon epoch; reconnect before retrying",
            )),
        ));
        return;
    }
    if request.name.as_str() == octarium_wire::pty::OPERATION_PTY_OUTPUT_ATTACH {
        let outcome = match serde_json::from_value::<octarium_wire::pty::WirePtyOutputAttach>(
            request.arguments,
        ) {
            Ok(payload) => match state.attach_pty_output(origin, &id, payload) {
                Ok(grant) => Outcome::completed(
                    serde_json::to_value(grant).expect("output grant serializes"),
                ),
                Err(error) => dispatch::failed(error),
            },
            Err(_) => dispatch::failed(WireBackendError::invalid("invalid PTY output attach")),
        };
        // The original response is the only serialization of this secret.
        writer.send_receipt(OperationResult::new(id, outcome));
        return;
    }
    // Independent mutation acknowledgements can overtake large query results.
    // Subscription and workspace bootstrap ordering stays on the normal FIFO.
    let deliver: fn(&Writer, OperationResult) = match request.name.as_str() {
        OPERATION_COMMAND | octarium_wire::git::OPERATION_GIT_CANCEL => Writer::send_receipt,
        _ => Writer::send_result,
    };
    let history = dispatch::is_history_query(&request);
    let verify_viewport =
        request.name.as_str() == octarium_wire::observe::OPERATION_VERIFY_VIEWPORT_SOURCE;
    let kind = if history {
        WorkKind::HistoryPage
    } else if verify_viewport {
        WorkKind::ViewportVerification
    } else {
        work_kind(request.name.as_str())
    };
    match state.ledger().begin(origin, &id, kind) {
        Admission::HistoryInProgress => {
            // One reply on this lane settles the sequence. An attached reply
            // with the same ID could otherwise preempt the page in progress.
        }
        Admission::TransientCompleted => writer.send_failed(
            id,
            WireBackendError::new(
                WireErrorCode::ResultNotRetained,
                "transient result is not retained",
            ),
        ),
        Admission::Completed(outcome) => {
            deliver(&writer, replay(id, outcome));
        }
        Admission::Attached(receiver) => {
            if ATTACH_WAITERS.fetch_add(1, Ordering::AcqRel) >= MAX_ATTACH_WAITERS {
                ATTACH_WAITERS.fetch_sub(1, Ordering::AcqRel);
                writer.send_result(OperationResult::new(
                    id,
                    Outcome::unknown("too many duplicate waiters; retry after the operation ends"),
                ));
                return;
            }
            thread::spawn(move || {
                let result = match receiver.recv_timeout(ATTACH_TIMEOUT) {
                    Ok(outcome) => replay(id, outcome),
                    Err(_) => OperationResult::new(
                        id,
                        Outcome::unknown(
                            "the original operation is still running; its outcome is not yet known",
                        ),
                    ),
                };
                ATTACH_WAITERS.fetch_sub(1, Ordering::AcqRel);
                deliver(&writer, result);
            });
        }
        Admission::Full => {
            writer.send_failed(
                id,
                WireBackendError::new(
                    WireErrorCode::QueueFull,
                    "the daemon request ledger is full; retry after retained outcomes expire",
                ),
            );
        }
        Admission::Fresh if request.name.as_str() == octarium_wire::git::OPERATION_GIT_CANCEL => {
            // This is a bounded in-memory flag update. Keep it out of the
            // process executor so a saturated set of Git jobs can be stopped.
            let outcome = dispatch::answer(state, origin, &request);
            let retained =
                serde_json::to_value(&outcome).expect("serializable Git cancellation outcome");
            state.ledger().finish(origin, &id, retained);
            deliver(&writer, OperationResult::new(id, outcome));
        }
        Admission::Fresh if verify_viewport => {
            // The check is bounded metadata only. Never retain or replay a
            // positive result after the authorities used to issue it change.
            super::session_detail::verify_viewport(state, origin, request, &writer);
            let unavailable = dispatch::failed(WireBackendError::new(
                WireErrorCode::ResultNotRetained,
                "viewport verification is not replayable",
            ));
            state.ledger().finish(
                origin,
                &id,
                serde_json::to_value(unavailable).expect("serializable result"),
            );
        }
        Admission::Fresh => {
            let job_state = state.clone();
            let job_id = id.clone();
            let job_writer = writer.clone();
            let job = Box::new(move || {
                let outcome = match catch_unwind(AssertUnwindSafe(|| {
                    if history {
                        dispatch::history_query(&job_state, origin, &request)
                    } else {
                        Err(dispatch::answer(&job_state, origin, &request))
                    }
                })) {
                    Ok(Ok(page)) => {
                        job_writer.send_history_page(&job_id, &page);
                        let unavailable = dispatch::failed(WireBackendError::new(
                            WireErrorCode::ResultNotRetained,
                            "history pages are delivered only to the original query",
                        ));
                        job_state.ledger().finish(
                            origin,
                            &job_id,
                            serde_json::to_value(unavailable)
                                .expect("serializable history receipt"),
                        );
                        job_state.finish_one();
                        return;
                    }
                    Ok(Err(outcome)) => outcome,
                    Err(_) => {
                        eprintln!(
                            "operation {} panicked; reporting an unknown outcome",
                            job_id.sequence
                        );
                        Outcome::unknown("the daemon operation panicked; its effects are unknown")
                    }
                };
                let retained = match serde_json::to_value(&outcome) {
                    Ok(value) => value,
                    Err(error) => {
                        eprintln!("retaining outcome for {}: {error}", job_id.sequence);
                        serde_json::to_value(Outcome::unknown(format!(
                            "the daemon could not encode its outcome: {error}"
                        )))
                        .unwrap_or(serde_json::Value::Null)
                    }
                };
                job_state.ledger().finish(origin, &job_id, retained);
                job_state.finish_one();
                deliver(&job_writer, OperationResult::new(job_id, outcome));
            });
            if let Err(error) = state.execute(job) {
                state.ledger().abandon(origin, &id);
                writer.send_failed(id, error);
            }
        }
    }
}

fn replay(id: octarium_protocol::RequestId, outcome: serde_json::Value) -> OperationResult {
    match serde_json::from_value::<Outcome>(outcome) {
        Ok(outcome) => OperationResult::new(id, outcome),
        Err(error) => OperationResult::new(
            id,
            Outcome::failed(octarium_protocol::ErrorBody::new(
                "decode_failed",
                format!("the retained outcome could not be decoded: {error}"),
            )),
        ),
    }
}
