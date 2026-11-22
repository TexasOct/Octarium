//! Resync barrier delivery and bounded close semantics for workspace subscriptions.
use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use octarium_protocol::FrameKind;
use octarium_wire::lifecycle::WireResync;

use crate::{
    ipc::control::writer::{CloseReason, RESULT_DELIVERY_TIMEOUT, Writer},
    logging::subscription::{ResyncReason, SubscriptionLog},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ResyncDelivery {
    Delivered,
    Cancelled,
    Failed,
}

/// Start the bounded window in which a dropped subscription must publish its
/// resync barrier. A lane that cannot accept the barrier is closed when the
/// window expires, so a consumer never mistakes the silence for a live stream.
#[cfg(test)]
fn describe_resync_wait(deadline: &mut Option<Instant>) {
    deadline.get_or_insert_with(|| Instant::now() + RESULT_DELIVERY_TIMEOUT);
}

#[cfg(test)]
pub(crate) fn retry_resync(
    writer: &Writer,
    id: u64,
    revision: u64,
    deadline: &mut Option<Instant>,
    stop: &AtomicBool,
) -> bool {
    if stop.load(Ordering::Acquire) {
        return false;
    }
    describe_resync_wait(deadline);
    if send_resync(writer, id, revision) {
        *deadline = None;
        return true;
    }
    if !stop.load(Ordering::Acquire) && deadline.is_some_and(|deadline| Instant::now() >= deadline)
    {
        writer.close(CloseReason::ResyncBarrier);
    }
    false
}

#[cfg(test)]
fn send_resync(writer: &Writer, id: u64, revision: u64) -> bool {
    writer.try_frame(
        FrameKind::Resync,
        &WireResync {
            subscription: id,
            revision,
            reason: "the client fell behind and lost subscription events".to_owned(),
        },
    )
}

pub(crate) fn wait_for_resync(
    writer: &Writer,
    id: u64,
    revision: u64,
    reason: &str,
    stop: &AtomicBool,
) -> ResyncDelivery {
    let deadline = Instant::now() + RESULT_DELIVERY_TIMEOUT;
    loop {
        if stop.load(Ordering::Acquire) {
            return ResyncDelivery::Cancelled;
        }
        if writer.try_frame(
            FrameKind::Resync,
            &WireResync {
                subscription: id,
                revision,
                reason: reason.to_owned(),
            },
        ) {
            return ResyncDelivery::Delivered;
        }
        if stop.load(Ordering::Acquire) {
            return ResyncDelivery::Cancelled;
        }
        if writer.is_closed() || Instant::now() >= deadline {
            return ResyncDelivery::Failed;
        }
        thread::sleep(Duration::from_millis(2));
    }
}

pub(super) fn resync_or_close(
    writer: &Writer,
    id: u64,
    revision: u64,
    reason: ResyncReason,
    wire_reason: &str,
    stop: &AtomicBool,
    observer: &SubscriptionLog,
) {
    observer.resync_requested(revision, reason);
    match wait_for_resync(writer, id, revision, wire_reason, stop) {
        ResyncDelivery::Delivered => observer.resync_delivered(revision, reason),
        ResyncDelivery::Cancelled => observer.resync_cancelled(revision, reason),
        ResyncDelivery::Failed => {
            observer.resync_failed(revision, reason);
            writer.close(CloseReason::SubscriptionLoss);
        }
    }
}
