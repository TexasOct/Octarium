//! Subscriptions: snapshot delivery, event polling, resync barriers and the
//! resource filters that decide which subscription receives an event.
//!
//! Each subscription owns one poller thread. The poller never blocks the
//! connection reader, and a lost stream is reported through an explicit resync
//! barrier instead of silently skipping revisions.
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use octarium_api::{ErrorCode, SnapshotSubscription, SubscriptionPoll, events::BackendEvent};
use octarium_protocol::{Limits, OperationRequest, OperationResult, RequestId};
use octarium_wire::{
    error::{WireBackendError, WireErrorCode},
    lifecycle::{
        WireSubscribeReply, WireSubscribeRequest, WireSubscribeResult, WireSubscriptionEvent,
        WireSubscriptionResource, WireUnsubscribeRequest, WireUnsubscribed,
    },
};

#[cfg(test)]
pub(crate) use self::resync::{ResyncDelivery, retry_resync, wait_for_resync};
use self::{
    codec::{backend_event_requested, encode_bootstrap, event_requested, schema_mismatch},
    patch::SubscriptionPatchState,
    resync::resync_or_close,
};
use super::{MAX_SUBSCRIPTIONS, ReserveError, StreamRegistry};
use crate::{
    backend::state::DaemonState,
    ipc::{control::writer::Writer, outcome},
    logging::subscription::{ResyncReason, SubscriptionLog, SubscriptionMode, UpdateKind},
};

/// How long a subscription poller waits between empty polls.
const SUBSCRIPTION_POLL: Duration = Duration::from_millis(15);

mod codec;

mod patch;
mod resync;

#[cfg(test)]
mod logging_tests;
#[cfg(test)]
mod tests;

pub(super) fn subscribe(
    state: &Arc<DaemonState>,
    origin: u64,
    request: OperationRequest,
    writer: &Writer,
    limits: &Limits,
    streams: &StreamRegistry,
) {
    let id = request.id.clone();
    let payload: WireSubscribeRequest = match serde_json::from_value(request.arguments) {
        Ok(payload) => payload,
        Err(error) => {
            return writer.send_failed(
                id,
                WireBackendError::invalid(format!("subscribe request: {error}")),
            );
        }
    };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return writer.send_failed(id, schema_mismatch(payload.schema));
    }
    if payload.subscription == 0 {
        return writer.send_failed(
            id,
            WireBackendError::invalid("subscription ids start at one"),
        );
    }
    match streams.check_available(payload.subscription) {
        Ok(()) => {}
        Err(ReserveError::Capacity | ReserveError::MembersAlreadyOpen) => {
            return writer.send_failed(
                id,
                WireBackendError::new(
                    WireErrorCode::Backpressure,
                    format!("this connection already holds {MAX_SUBSCRIPTIONS} subscriptions"),
                ),
            );
        }
        Err(ReserveError::Duplicate) => {
            return writer.send_failed(
                id,
                WireBackendError::invalid("this subscription id is already open"),
            );
        }
    }
    let workspace = match payload.workspace.to_api() {
        Ok(workspace) => workspace,
        Err(error) => return writer.send_failed(id, error),
    };
    let handle = match state.handle(origin, &workspace) {
        Ok(handle) => handle,
        Err(error) => return writer.send_failed(id, error),
    };
    let subscribed = match handle.snapshot_subscribe(Vec::new(), None) {
        Ok(subscribed) => subscribed,
        Err(error) => return writer.send_failed(id, WireBackendError::from(&error)),
    };
    let observer = SubscriptionLog::new(
        crate::logging::logger().cloned(),
        &subscribed.snapshot.cursor.service,
        &workspace,
        origin,
        payload.subscription,
    );
    start_subscription(subscribed, payload, id, observer, writer, limits, streams);
}

/// Deliver an acquired bootstrap before registering its event poller. Keeping
/// this boundary separate from workspace acquisition lets transport failures
/// release the original listener without admitting an unseen subscription.
fn start_subscription(
    subscribed: SnapshotSubscription,
    payload: WireSubscribeRequest,
    id: RequestId,
    observer: SubscriptionLog,
    writer: &Writer,
    limits: &Limits,
    streams: &StreamRegistry,
) {
    let filter_resources = payload.resources.clone();
    subscribed
        .subscription
        .set_filter(move |event| backend_event_requested(&filter_resources, event));
    let snapshot = &subscribed.snapshot;
    let (updates, result) = match encode_bootstrap(snapshot, &payload) {
        Ok(encoded) => encoded,
        Err(error) => return writer.send_failed(id, error),
    };
    let mode = SubscriptionMode::from(payload.mode);
    let revision = snapshot.cursor.revision;
    // Report the sessions actually encoded in the reply, not every backend
    // session the filters removed from a metadata or workspace control snapshot.
    let session_count = match &result {
        WireSubscribeResult::MetadataSnapshot { snapshot } => snapshot.sessions.len(),
        WireSubscribeResult::Snapshot { snapshot } => snapshot.sessions.len(),
        WireSubscribeResult::Failed { .. } => {
            unreachable!("subscribe only builds snapshot replies")
        }
    };
    // The wire DTO owns its data. Do not pin the original snapshot collection
    // throughout serialization or a slow client's chunk/queue waits.
    drop(subscribed.snapshot);
    let subscription_id = payload.subscription;
    // The backend subscription already retains events after the snapshot cursor.
    // Do not spawn/register its poller until the initial snapshot is deliverable:
    // otherwise an oversized reply leaks an unseen subscription and keeps
    // serializing/rejecting every subsequent session event.
    if !writer.deliver_completed(
        id,
        WireSubscribeReply {
            subscription: subscription_id,
            result,
        },
    ) {
        observer.snapshot_failed();
        return;
    }
    observer.opened(mode, revision, session_count);
    let stop = Arc::new(AtomicBool::new(false));
    streams.insert_subscription(payload.subscription, stop.clone());
    let poller_writer = writer.clone();
    let poller_limits = *limits;
    let resources = payload.resources.clone();
    let subscription = subscribed.subscription;
    thread::Builder::new()
        .name(format!("octarium-daemon-subscription-{subscription_id}"))
        .spawn(move || {
            poll_subscription_updates(
                subscription,
                subscription_id,
                observer,
                stop,
                poller_writer,
                poller_limits,
                resources,
                updates,
            );
        })
        .expect("spawning a subscription poller");
}

pub(super) fn unsubscribe(request: OperationRequest, writer: &Writer, streams: &StreamRegistry) {
    let id = request.id.clone();
    let payload: WireUnsubscribeRequest = match serde_json::from_value(request.arguments) {
        Ok(payload) => payload,
        Err(error) => {
            return writer.send_failed(
                id,
                WireBackendError::invalid(format!("unsubscribe: {error}")),
            );
        }
    };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return writer.send_failed(id, schema_mismatch(payload.schema));
    }
    let removed = streams.remove(payload.subscription);
    writer.send_result(OperationResult::new(
        id,
        outcome::completed(&WireUnsubscribed {
            subscription: payload.subscription,
            removed,
        }),
    ));
}

#[cfg(test)]
pub(crate) fn poll_subscription(
    subscription: octarium_api::Subscription<BackendEvent>,
    id: u64,
    _workspace: octarium_wire::ids::WireWorkspaceKey,
    stop: Arc<AtomicBool>,
    writer: Writer,
    limits: Limits,
    resources: Vec<WireSubscriptionResource>,
) {
    poll_subscription_updates(
        subscription,
        id,
        SubscriptionLog::disabled(),
        stop,
        writer,
        limits,
        resources,
        SubscriptionPatchState::default(),
    );
}

#[allow(clippy::too_many_arguments)]
fn poll_subscription_updates(
    subscription: octarium_api::Subscription<BackendEvent>,
    id: u64,
    mut observer: SubscriptionLog,
    stop: Arc<AtomicBool>,
    writer: Writer,
    _limits: Limits,
    resources: Vec<WireSubscriptionResource>,
    mut updates: SubscriptionPatchState,
) {
    let mut last_delivered = updates.revision();
    while !stop.load(Ordering::Acquire) {
        if observer.queue_observation_due()
            && let Ok(stats) = subscription.try_queue_stats()
        {
            observer.queue_observed(stats);
        }
        let polled = match subscription.try_poll() {
            Ok(polled) => polled,
            Err(error) if error.code == ErrorCode::Busy => {
                // Listener observation uses a non-blocking lock. Contention is
                // backpressure, not loss: retry without disturbing the lag
                // barrier or ending a healthy subscription.
                thread::sleep(SUBSCRIPTION_POLL);
                continue;
            }
            Err(error) => {
                // A poller that cannot read its subscription must still make
                // the loss explicit. Keep retrying the barrier for the same
                // bounded window as a result write before ending the poller.
                let reason = format!("the subscription cannot be read: {error}");
                resync_or_close(
                    &writer,
                    id,
                    last_delivered,
                    ResyncReason::PollFailed,
                    &reason,
                    &stop,
                    &observer,
                );
                return;
            }
        };
        match polled {
            SubscriptionPoll::Empty => {
                if writer.is_closed() {
                    return;
                }
                thread::sleep(SUBSCRIPTION_POLL);
            }
            SubscriptionPoll::Event(mut event) => {
                let revision = event.cursor.revision;
                event.value = updates.prepare(event.value);
                if !updates.observes(&event.value) {
                    continue;
                }
                let body = match updates.encode(&event.value) {
                    Ok(body) => body,
                    Err(_) => {
                        // Never patch across an unrepresentable state.
                        resync_or_close(
                            &writer,
                            id,
                            last_delivered,
                            ResyncReason::UpdateUnrepresentable,
                            "session update cannot be represented",
                            &stop,
                            &observer,
                        );
                        return;
                    }
                };
                if !event_requested(&resources, &body) {
                    continue;
                }
                let kind = UpdateKind::of(&body);
                let wire = WireSubscriptionEvent {
                    subscription: id,
                    revision,
                    event: body,
                };
                if writer.send_event(wire) {
                    updates.commit(event.value, revision);
                    last_delivered = revision;
                    observer.update_delivered(revision, kind);
                } else {
                    // Never resume a delta stream across a dropped event.
                    resync_or_close(
                        &writer,
                        id,
                        last_delivered,
                        ResyncReason::DeliveryLost,
                        "subscription delivery lost; caller must resnapshot",
                        &stop,
                        &observer,
                    );
                    return;
                }
            }
            SubscriptionPoll::ResyncRequired { cursor } => {
                // Capture a short-lived overflow even if the periodic sample
                // preceded it. Observation failure never changes recovery.
                if observer.queue_observation_enabled()
                    && let Ok(stats) = subscription.try_queue_stats()
                {
                    observer.queue_observed(stats);
                }
                resync_or_close(
                    &writer,
                    id,
                    cursor.revision,
                    ResyncReason::HubLagged,
                    "the daemon subscription lagged; caller must resnapshot",
                    &stop,
                    &observer,
                );
                // Hub overflow is sticky: this subscription cannot deliver
                // events again. One barrier hands recovery to the client's
                // atomic resubscribe; dropping it releases the old listener.
                return;
            }
            SubscriptionPoll::Closed => return,
        }
    }
}
