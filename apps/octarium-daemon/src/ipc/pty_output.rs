//! Dedicated output connection: raw bytes, bounded credit and event-driven wake.
use std::{
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use anyhow::{Result, anyhow};
use octarium_api::events::SubscriptionPoll;
use octarium_protocol::{OUTPUT_WINDOW_BYTES, OutputErrorCode, OutputMessage};
use octarium_sync::PoisonExt;
use octarium_transport::{Transport, UnixTransport};
use octarium_wire::{WIRE_SCHEMA_VERSION, WirePtyOutputMetadata, WirePtyStatus};

use crate::backend::state::{DaemonState, pty_output::OutputLease};

struct Progress {
    generation: u64,
    sent: u64,
    consumed: u64,
    closed: bool,
    invalid: bool,
}

pub(crate) fn serve(
    mut lane: UnixTransport,
    first: &[u8],
    expected: &str,
    state: Arc<DaemonState>,
) -> Result<()> {
    lane.set_write_timeout(Some(Duration::from_secs(2)))?;
    let lease = match authorize(first, expected, &state) {
        Ok(lease) => lease,
        Err(code) => {
            crate::logging::output_refused(code);
            send(&mut lane, OutputMessage::Error(code))?;
            return Ok(());
        }
    };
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
    }));
    let mut reader = lane
        .try_clone()
        .ok_or_else(|| anyhow!("output lane cannot split"))?;
    let mut cancel = lane
        .try_clone()
        .ok_or_else(|| anyhow!("output lane cannot cancel"))?;
    let shared = progress.clone();
    let receiver_signal = signal.clone();
    let receiver = thread::Builder::new()
        .name("pty-output-credit".into())
        .spawn(move || {
            while let Ok(frame) = reader.receive() {
                let mut p = shared.lock_or_recover();
                match OutputMessage::decode(&frame) {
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
        &mut lane,
        &state,
        &lease,
        &progress,
        &mut events,
        initial,
        cursor,
    );
    let _ = cancel.shutdown();
    let _ = receiver.join();
    if result.is_ok() {
        crate::logging::client_disconnected(crate::logging::Lane::PtyOutput, "end_of_stream");
    }
    result
}
fn authorize(
    first: &[u8],
    expected: &str,
    state: &DaemonState,
) -> Result<Arc<OutputLease>, OutputErrorCode> {
    let OutputMessage::Bind { grant, credential } =
        OutputMessage::decode(first).map_err(|_| OutputErrorCode::InvalidMessage)?
    else {
        return Err(OutputErrorCode::InvalidMessage);
    };
    let credential = std::str::from_utf8(&credential).map_err(|_| OutputErrorCode::Unauthorized)?;
    super::security::authorize(expected, Some(credential))
        .map_err(|_| OutputErrorCode::Unauthorized)?;
    state.outputs.redeem(&grant)
}
fn pump(
    lane: &mut dyn Transport,
    state: &DaemonState,
    lease: &OutputLease,
    progress: &Mutex<Progress>,
    events: &mut octarium_api::SnapshotSubscription,
    initial: octarium_wire::WirePtyOutput,
    mut cursor: u64,
) -> Result<()> {
    if lease.revoked() {
        send(lane, OutputMessage::Error(OutputErrorCode::Revoked))?;
        return Ok(());
    }
    let mapping = state
        .pty
        .mapping(&lease.workspace, &lease.service, lease.terminal)
        .map_err(|_| anyhow!("PTY unavailable"))?;
    send(
        lane,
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
            send(lane, OutputMessage::Error(OutputErrorCode::Revoked))?;
            return Ok(());
        }
        let (generation, available) = {
            let p = progress.lock_or_recover();
            if p.closed {
                if p.invalid {
                    send(lane, OutputMessage::Error(OutputErrorCode::InvalidCursor))?;
                }
                return Ok(());
            }
            (
                p.generation,
                (OUTPUT_WINDOW_BYTES as u64).saturating_sub(p.sent - p.consumed) as usize,
            )
        };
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
            send(lane, OutputMessage::Metadata(new_metadata.clone()))?;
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
fn send(lane: &mut dyn Transport, message: OutputMessage) -> Result<()> {
    lane.send(
        &message
            .encode()
            .map_err(|_| anyhow!("invalid PTY output message"))?,
    )?;
    Ok(())
}
