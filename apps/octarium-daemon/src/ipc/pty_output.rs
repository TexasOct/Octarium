//! Authorized PTY output: raw bytes, bounded credit and event-driven wake.
//! Native I/O and connection admission are supplied by the composition edge.
use std::{
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use anyhow::{Result, anyhow};
use octarium_api::events::SubscriptionPoll;
use octarium_protocol::{InputResult, OUTPUT_WINDOW_BYTES, OutputErrorCode, OutputMessage};
use octarium_sync::PoisonExt;
use octarium_transport::{
    FRAME_WRITE_TIMEOUT, FrameLane, Transport, TransportError, send_frame_interruptible,
};
use octarium_wire::{
    WIRE_SCHEMA_VERSION,
    pty::{WirePtyOutputMetadata, WirePtyStatus},
};

use crate::backend::state::{DaemonState, pty_output::OutputLease};

struct Progress {
    generation: u64,
    sent: u64,
    consumed: u64,
    closed: bool,
    invalid: bool,
    input_sequence: u64,
    input_pending: bool,
    input_result: Option<(u64, InputResult)>,
}

pub(crate) fn serve(
    lane: FrameLane,
    lease: Arc<OutputLease>,
    state: Arc<DaemonState>,
) -> Result<()> {
    let FrameLane {
        reader,
        writer,
        mut cancel,
    } = lane;
    let result = serve_inner(reader, writer, cancel.as_mut(), lease, state);
    // Setup failures must cancel native I/O too, not merely drop handle wrappers.
    let _ = cancel.shutdown();
    result
}

fn serve_inner(
    mut reader: Box<dyn Transport>,
    mut writer: Box<dyn Transport>,
    cancel: &mut dyn Transport,
    lease: Arc<OutputLease>,
    state: Arc<DaemonState>,
) -> Result<()> {
    let signal = lease.signal.clone();
    state
        .pty
        .watch(&lease.workspace, &lease.service, lease.terminal, &signal)
        .map_err(|_| anyhow!("PTY output source unavailable"))?;
    let until = std::time::Instant::now() + Duration::from_secs(2);
    let mut events = loop {
        if lease.revoked() {
            return Err(anyhow!("PTY output revoked before Ready"));
        }
        let wake = signal.clone();
        match lease
            .backend
            .snapshot_subscribe(Vec::new(), Some(Arc::new(move || wake.notify())))
        {
            Ok(events) => break events,
            Err(error)
                if error.code == octarium_api::ErrorCode::Busy
                    && std::time::Instant::now() < until =>
            {
                signal.wait(Some(std::time::Instant::now() + Duration::from_millis(1)));
            }
            Err(_) => return Err(anyhow!("PTY metadata subscription unavailable")),
        }
    };
    let initial = state
        .pty
        .read_limit(
            &lease.workspace,
            &lease.service,
            lease.terminal,
            lease.cursor,
            0,
        )
        .map_err(|_| anyhow!("PTY output source unavailable"))?;
    let cursor = lease.cursor.max(initial.first);
    let progress = Arc::new(Mutex::new(Progress {
        generation: 1,
        sent: cursor,
        consumed: cursor,
        closed: false,
        invalid: false,
        input_sequence: 0,
        input_pending: false,
        input_result: None,
    }));
    let shared = progress.clone();
    let receiver_signal = signal.clone();
    let input_state = state.clone();
    let input_lease = lease.clone();
    let receiver = thread::Builder::new()
        .name("pty-output-credit".into())
        .spawn(move || {
            while let Ok(frame) = reader.receive() {
                let message = OutputMessage::decode(&frame);
                if let Ok(OutputMessage::InputData { sequence, bytes }) = message {
                    {
                        let mut p = shared.lock_or_recover();
                        if p.input_pending || p.input_sequence.checked_add(1) != Some(sequence) {
                            p.invalid = true;
                            p.closed = true;
                            break;
                        }
                        p.input_sequence = sequence;
                        p.input_pending = true;
                    }
                    let completed = shared.clone();
                    let wake = receiver_signal.clone();
                    let mut completion =
                        Some(crate::backend::pty::WriteCompletion::new(move |result| {
                            completed.lock_or_recover().input_result = Some((sequence, result));
                            wake.notify();
                        }));
                    if !input_state.outputs.admit_input(&input_lease, || {
                        input_state.pty.write_observed(
                            &input_lease.workspace,
                            &input_lease.service,
                            input_lease.terminal,
                            bytes,
                            completion.take().expect("original input completion"),
                        );
                    }) {
                        completion
                            .expect("refused input completion")
                            .finish(InputResult::NotAdmitted);
                    }
                    continue;
                }
                let mut p = shared.lock_or_recover();
                match message {
                    Ok(OutputMessage::Consumed {
                        generation,
                        next: _,
                    }) if generation < p.generation => {}
                    Ok(OutputMessage::Consumed { generation, next })
                        if generation == p.generation && next >= p.consumed && next <= p.sent =>
                    {
                        p.consumed = next
                    }
                    _ => {
                        p.invalid = true;
                        p.closed = true;
                        break;
                    }
                }
                drop(p);
                receiver_signal.notify();
            }
            shared.lock_or_recover().closed = true;
            receiver_signal.notify();
        })?;
    crate::logging::client_connected(crate::logging::Lane::PtyOutput);
    let result = pump(
        writer.as_mut(),
        &state,
        &lease,
        &progress,
        &mut events,
        initial,
        cursor,
    );
    let _ = cancel.shutdown();
    let _ = receiver.join();
    let result = match result {
        Err(error)
            if lease.revoked() && matches!(error.downcast_ref(), Some(TransportError::Closed)) =>
        {
            Ok(())
        }
        result => result,
    };
    if result.is_ok() {
        crate::logging::client_disconnected(crate::logging::Lane::PtyOutput, "end_of_stream");
    }
    result
}
fn pump(
    lane: &mut dyn Transport,
    state: &DaemonState,
    lease: &OutputLease,
    progress: &Mutex<Progress>,
    events: &mut octarium_api::SnapshotSubscription,
    initial: octarium_wire::pty::WirePtyOutput,
    mut cursor: u64,
) -> Result<()> {
    if lease.revoked() {
        send(lane, lease, OutputMessage::Error(OutputErrorCode::Revoked))?;
        return Ok(());
    }
    let mapping = state
        .pty
        .mapping(&lease.workspace, &lease.service, lease.terminal)
        .map_err(|_| anyhow!("PTY unavailable"))?;
    send(
        lane,
        lease,
        OutputMessage::Ready {
            stream: lease.terminal,
            generation: 1,
            first: initial.first,
            next: mapping.next,
            cursor,
            window: OUTPUT_WINDOW_BYTES,
            prelude: if cursor == initial.first {
                initial.replay_prelude
            } else {
                Vec::new()
            },
        },
    )?;
    let mut metadata = Vec::new();
    let mut ended = false;
    let mut metadata_closed = false;
    loop {
        if lease.revoked() {
            send(lane, lease, OutputMessage::Error(OutputErrorCode::Revoked))?;
            return Ok(());
        }
        let (generation, available, input_result) = {
            let mut p = progress.lock_or_recover();
            if p.closed {
                let invalid = p.invalid;
                drop(p);
                if invalid {
                    send(
                        lane,
                        lease,
                        OutputMessage::Error(OutputErrorCode::InvalidCursor),
                    )?;
                }
                return Ok(());
            }
            let result = p.input_result.take();
            if result.is_some() {
                p.input_pending = false;
            }
            (
                p.generation,
                (OUTPUT_WINDOW_BYTES as u64).saturating_sub(p.sent - p.consumed) as usize,
                result,
            )
        };
        // Input completion is never gated by parser-consumed output credit.
        if let Some((sequence, result)) = input_result {
            send(lane, lease, OutputMessage::InputResult { sequence, result })?;
        }
        let mut retry_metadata = false;
        while !metadata_closed {
            match events.subscription.try_poll() {
                Ok(SubscriptionPoll::Event(_)) => {}
                Ok(SubscriptionPoll::Empty) => break,
                Ok(SubscriptionPoll::ResyncRequired { .. }) => {
                    let wake = lease.signal.clone();
                    match lease
                        .backend
                        .snapshot_subscribe(Vec::new(), Some(Arc::new(move || wake.notify())))
                    {
                        Ok(subscription) => *events = subscription,
                        Err(error) if error.code == octarium_api::ErrorCode::Busy => {
                            retry_metadata = true
                        }
                        Err(_) => return Err(anyhow!("PTY metadata resync unavailable")),
                    }
                    break;
                }
                Ok(SubscriptionPoll::Closed) => {
                    metadata_closed = true;
                    break;
                }
                Err(error) if error.code == octarium_api::ErrorCode::Busy => {
                    retry_metadata = true;
                    break;
                }
                Err(_) => return Err(anyhow!("PTY metadata subscription unavailable")),
            }
        }
        let output = state
            .pty
            .read_limit(
                &lease.workspace,
                &lease.service,
                lease.terminal,
                cursor,
                available.min(16 << 10),
            )
            .map_err(|_| anyhow!("PTY output source unavailable"))?;
        let new_metadata = serde_json::to_vec(&WirePtyOutputMetadata {
            schema: WIRE_SCHEMA_VERSION,
            status: output.status.clone(),
            agent: output.agent,
        })?;
        if new_metadata != metadata {
            send(lane, lease, OutputMessage::Metadata(new_metadata.clone()))?;
            metadata = new_metadata;
        }
        if output.gap {
            let generation = generation
                .checked_add(1)
                .ok_or_else(|| anyhow!("output generation exhausted"))?;
            let from = cursor;
            cursor = output.first;
            {
                let mut p = progress.lock_or_recover();
                p.generation = generation;
                p.sent = cursor;
                p.consumed = cursor;
            }
            send(
                lane,
                lease,
                OutputMessage::Gap {
                    generation,
                    from,
                    next: cursor,
                    prelude: output.replay_prelude,
                },
            )?;
            continue;
        }
        if !ended && !output.bytes.is_empty() {
            let offset = cursor;
            cursor = output.next;
            // Publish before send: a fast parsed ACK must see its sent bound.
            progress.lock_or_recover().sent = cursor;
            send(
                lane,
                lease,
                OutputMessage::Data {
                    generation,
                    offset,
                    bytes: output.bytes,
                },
            )?;
            continue;
        }
        if !ended
            && matches!(
                output.status,
                WirePtyStatus::Exited { .. } | WirePtyStatus::Failed { .. }
            )
        {
            let mapping = state
                .pty
                .mapping(&lease.workspace, &lease.service, lease.terminal)
                .map_err(|_| anyhow!("PTY unavailable"))?;
            if cursor == mapping.next {
                send(
                    lane,
                    lease,
                    OutputMessage::End {
                        generation,
                        next: cursor,
                    },
                )?;
                ended = true;
            }
        }
        // Append, credit, service reducer and revocation all use this coalesced
        // signal. Registering precedes snapshots, so no byte/status wake is lost.
        lease
            .signal
            .wait(retry_metadata.then(|| std::time::Instant::now() + Duration::from_millis(1)));
    }
}
fn send(lane: &mut dyn Transport, lease: &OutputLease, message: OutputMessage) -> Result<()> {
    let frame = message
        .encode()
        .map_err(|_| anyhow!("invalid PTY output message"))?;
    send_frame_interruptible(lane, &frame, FRAME_WRITE_TIMEOUT, || lease.revoked())?;
    Ok(())
}
