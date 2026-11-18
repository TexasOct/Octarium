//! Subscriptions: snapshot delivery, event polling, resync barriers and the
//! resource filters that decide which subscription receives an event.
//!
//! Each subscription owns one poller thread. The poller never blocks the
//! connection reader, and a lost stream is reported through an explicit resync
//! barrier instead of silently skipping revisions.
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use octarium_api::{ErrorCode, SubscriptionPoll, events::BackendEvent};
use octarium_protocol::{FrameKind, Limits, OperationRequest, OperationResult};
use octarium_sync::PoisonExt;
use octarium_wire::{
    MIN_WIRE_SCHEMA_VERSION, WIRE_SCHEMA_VERSION,
    catalog::WireRegistrySnapshot,
    error::{WireBackendError, WireErrorCode},
    ids::{WireServiceId, WireSessionKey, WireTerminalAgentSnapshot, WireWorkspaceKey},
    lifecycle::{
        WireResync, WireSubscribeReply, WireSubscribeRequest, WireSubscribeResult,
        WireSubscriptionEvent, WireSubscriptionEventBody, WireSubscriptionResource,
        WireSubscriptionSnapshot, WireUnsubscribeRequest, WireUnsubscribed,
        WireSubscriptionMode, WireMetadataSubscriptionSnapshot,
    },
};

use super::{
    subscription_patch::{OBSERVER_TIMELINE_ITEMS, SubscriptionPatchState},
    writer::{CloseReason, RESULT_DELIVERY_TIMEOUT, Writer},
};
use crate::{backend::state::DaemonState, ipc::dispatch};

/// How long a subscription poller waits between empty polls.
const SUBSCRIPTION_POLL: Duration = Duration::from_millis(15);
/// Subscriptions one lane may hold before the daemon reports backpressure.
const MAX_SUBSCRIPTIONS: usize = 16;
pub(super) struct SubscriptionHandle {
    pub(super) stop: Arc<AtomicBool>,
}

pub(super) type Subscriptions = Arc<Mutex<HashMap<u64, SubscriptionHandle>>>;

pub(super) fn subscribe(
    state: &Arc<DaemonState>,
    origin: u64,
    request: OperationRequest,
    writer: &Writer,
    limits: &Limits,
    subscriptions: &Subscriptions,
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
    {
        let subscriptions = subscriptions.lock_or_recover();
        if subscriptions.len() >= MAX_SUBSCRIPTIONS {
            return writer.send_failed(
                id,
                WireBackendError::new(
                    WireErrorCode::Backpressure,
                    format!("this connection already holds {MAX_SUBSCRIPTIONS} subscriptions"),
                ),
            );
        }
        if subscriptions.contains_key(&payload.subscription) {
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
    let filter_resources = payload.resources.clone();
    subscribed
        .subscription
        .set_filter(move |event| backend_event_requested(&filter_resources, event));
    let mut scoped_snapshot;
    let snapshot = if payload.mode == WireSubscriptionMode::Windowed {
        scoped_snapshot = subscribed.snapshot.clone();
        scoped_snapshot.sessions.retain(|session| backend_event_requested(
            &payload.resources, &BackendEvent::SessionChanged(session.clone())));
        &scoped_snapshot
    } else { &subscribed.snapshot };
    let (updates, result) = if payload.mode == WireSubscriptionMode::Metadata {
        let sessions = snapshot.sessions.iter().filter(|session| {
            backend_event_requested(&payload.resources, &BackendEvent::SessionChanged((*session).clone()))
        }).map(|session| octarium_wire::session::WireSessionMetadata::from(session.as_ref())).collect();
        (SubscriptionPatchState::metadata(snapshot.cursor.revision), WireSubscribeResult::MetadataSnapshot {
            snapshot: Box::new(WireMetadataSubscriptionSnapshot {
                subscription: payload.subscription,
                workspace: payload.workspace.clone(),
                service: WireServiceId::from(&snapshot.cursor.service),
                revision: snapshot.cursor.revision,
                sessions,
            }),
        })
    } else {
    let updates = if payload.mode == WireSubscriptionMode::Windowed {
        match SubscriptionPatchState::windowed(snapshot) {
            Ok(state) => state,
            Err(error) => return writer.send_failed(id, error),
        }
    } else { SubscriptionPatchState::new(snapshot) };
    let terminal_agents = match snapshot
        .terminal_agents
        .iter()
        .map(|agent| WireTerminalAgentSnapshot::from_api(agent))
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(agents) => agents,
        Err(error) => return writer.send_failed(id, error),
    };
    let snapshot = WireSubscriptionSnapshot {
        subscription: payload.subscription,
        workspace: payload.workspace.clone(),
        service: WireServiceId::from(&snapshot.cursor.service),
        revision: snapshot.cursor.revision,
        registry: WireRegistrySnapshot::from(&snapshot.registry),
        terminal_agents,
        queue_recoveries: {
            let mut encoded = Vec::with_capacity(snapshot.queue_recoveries.len());
            for recovery in &snapshot.queue_recoveries {
                match octarium_wire::session::WireQueueRecoverySnapshot::try_from(recovery) {
                    Ok(recovery) => encoded.push(recovery),
                    Err(error) => return writer.send_failed(id, error),
                }
            }
            encoded
        },
        sessions: {
            let mut encoded = Vec::with_capacity(snapshot.sessions.len());
            for session in &snapshot.sessions {
                let encoded_session = if payload.mode == WireSubscriptionMode::Windowed {
                    octarium_wire::session::WireSessionSnapshot::windowed(
                        session,
                        OBSERVER_TIMELINE_ITEMS,
                    )
                } else { octarium_wire::session::WireSessionSnapshot::try_from(session.as_ref()) };
                match encoded_session {
                    Ok(session) => encoded.push(session),
                    Err(error) => return writer.send_failed(id, error),
                }
            }
            encoded
        },
    };
    (updates, WireSubscribeResult::Snapshot { snapshot: Box::new(snapshot) })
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
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    subscriptions.lock_or_recover().insert(
        payload.subscription,
        SubscriptionHandle { stop: stop.clone() },
    );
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
                payload.workspace.clone(),
                stop,
                poller_writer,
                poller_limits,
                resources,
                updates,
            );
        })
        .expect("spawning a subscription poller");
}

pub(super) fn unsubscribe(
    request: OperationRequest,
    writer: &Writer,
    subscriptions: &Subscriptions,
) {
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
    let removed = subscriptions
        .lock_or_recover()
        .remove(&payload.subscription)
        .map(|handle| handle.stop.store(true, Ordering::Release))
        .is_some();
    writer.send_result(OperationResult::new(
        id,
        dispatch::completed(&WireUnsubscribed {
            subscription: payload.subscription,
            removed,
        }),
    ));
}

#[cfg(test)]
pub(super) fn poll_subscription(
    subscription: octarium_api::Subscription<BackendEvent>,
    id: u64,
    workspace: WireWorkspaceKey,
    stop: Arc<AtomicBool>,
    writer: Writer,
    limits: Limits,
    resources: Vec<WireSubscriptionResource>,
) {
    poll_subscription_updates(
        subscription,
        id,
        workspace,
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
    _workspace: WireWorkspaceKey,
    stop: Arc<AtomicBool>,
    writer: Writer,
    _limits: Limits,
    resources: Vec<WireSubscriptionResource>,
    mut updates: SubscriptionPatchState,
) {
    let mut last_delivered = updates.revision();
    while !stop.load(Ordering::Acquire) {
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
                if wait_for_resync(&writer, id, last_delivered, &reason, &stop)
                    == ResyncDelivery::Failed
                {
                    writer.close(CloseReason::SubscriptionLoss);
                }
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
                event.value = match updates.prepare(event.value) {
                    Ok(value) => value,
                    Err(_) => {
                        if wait_for_resync(&writer, id, last_delivered, "reading window cannot be represented", &stop) == ResyncDelivery::Failed {
                            writer.close(CloseReason::SubscriptionLoss);
                        }
                        return;
                    }
                };
                if !updates.observes(&event.value) {
                    continue;
                }
                let body = match updates.encode(&event.value) {
                    Ok(body) => body,
                    Err(_) => {
                        // Never patch across an unrepresentable state.
                        if wait_for_resync(
                            &writer,
                            id,
                            last_delivered,
                            "session update cannot be represented",
                            &stop,
                        ) == ResyncDelivery::Failed
                        {
                            writer.close(CloseReason::SubscriptionLoss);
                        }
                        return;
                    }
                };
                if !event_requested(&resources, &body) {
                    continue;
                }
                let wire = WireSubscriptionEvent {
                    subscription: id,
                    revision,
                    event: body,
                };
                if writer.send_event(wire) {
                    updates.commit(event.value, revision);
                    last_delivered = revision;
                } else {
                    // Never resume a delta stream across a dropped event.
                    if wait_for_resync(
                        &writer,
                        id,
                        last_delivered,
                        "subscription delivery lost; caller must resnapshot",
                        &stop,
                    ) == ResyncDelivery::Failed
                    {
                        writer.close(CloseReason::SubscriptionLoss);
                    }
                    return;
                }
            }
            SubscriptionPoll::ResyncRequired { cursor } => {
                let reason = "the daemon subscription lagged; caller must resnapshot";
                if wait_for_resync(&writer, id, cursor.revision, reason, &stop)
                    == ResyncDelivery::Failed
                {
                    writer.close(CloseReason::SubscriptionLoss);
                }
                // Hub overflow is sticky: this subscription cannot deliver
                // events again. One barrier hands recovery to the client's
                // atomic resubscribe; dropping it releases the old listener.
                return;
            }
            SubscriptionPoll::Closed => return,
        }
    }
}

/// Start the bounded window in which a dropped subscription must publish its
/// resync barrier. A lane that cannot accept the barrier is closed when the
/// window expires, so a consumer never mistakes the silence for a live stream.
#[cfg(test)]
fn describe_resync_wait(deadline: &mut Option<Instant>) {
    deadline.get_or_insert_with(|| Instant::now() + RESULT_DELIVERY_TIMEOUT);
}

#[cfg(test)]
pub(super) fn retry_resync(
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ResyncDelivery {
    Delivered,
    Cancelled,
    Failed,
}

pub(super) fn wait_for_resync(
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

pub(super) fn event_requested(
    resources: &[WireSubscriptionResource],
    body: &WireSubscriptionEventBody,
) -> bool {
    match body {
        WireSubscriptionEventBody::RegistryChanged { .. } => {
            resources.contains(&WireSubscriptionResource::Registry)
        }
        WireSubscriptionEventBody::TerminalAgentsChanged { .. } => {
            resources.contains(&WireSubscriptionResource::TerminalAgents)
        }
        WireSubscriptionEventBody::QueueRecoveriesChanged => {
            resources.contains(&WireSubscriptionResource::QueueRecoveries)
        }
        WireSubscriptionEventBody::SessionMetadataChanged { session } => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(workspace) => workspace == &session.key.workspace,
                WireSubscriptionResource::Session(key) => key == &session.key,
                _ => false,
            })
        }
        WireSubscriptionEventBody::SessionChanged { session } => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(workspace) => {
                    workspace == &session.key.workspace
                }
                WireSubscriptionResource::Session(key) => key == &session.key,
                _ => false,
            })
        }
        WireSubscriptionEventBody::SessionUpdated { update } => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(workspace) => {
                    workspace == &update.key.workspace
                }
                WireSubscriptionResource::Session(key) => key == &update.key,
                _ => false,
            })
        }
        WireSubscriptionEventBody::SessionRemoved { session } => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(workspace) => workspace == &session.workspace,
                WireSubscriptionResource::Session(key) => key == session,
                _ => false,
            })
        }
        WireSubscriptionEventBody::SessionReleased { lease } => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(workspace) => {
                    workspace == &lease.session.workspace
                }
                WireSubscriptionResource::Session(key) => key == &lease.session,
                _ => false,
            })
        }
        WireSubscriptionEventBody::WorkspaceReleased { workspace } => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(key) => key == workspace,
                WireSubscriptionResource::Session(key) => &key.workspace == workspace,
                _ => false,
            })
        }
        WireSubscriptionEventBody::Diagnostic { resource, .. } => {
            diagnostic_requested(resources, resource)
        }
    }
}

/// A diagnostic follows the resource it names: a backend-wide failure reaches
/// every subscription, while workspace, session and file failures reach only
/// the subscriptions whose scope contains that resource.
pub(super) fn diagnostic_requested(
    resources: &[WireSubscriptionResource],
    resource: &octarium_wire::ids::WireResourceKey,
) -> bool {
    match resource {
        octarium_wire::ids::WireResourceKey::Backend { .. } => true,
        octarium_wire::ids::WireResourceKey::Workspace { workspace } => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(key) => key == workspace,
                WireSubscriptionResource::Session(key) => &key.workspace == workspace,
                _ => false,
            })
        }
        octarium_wire::ids::WireResourceKey::Session { session } => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(key) => key == &session.workspace,
                WireSubscriptionResource::Session(key) => key == session,
                _ => false,
            })
        }
        octarium_wire::ids::WireResourceKey::File { file } => {
            let workspace = octarium_wire::ids::WireResourceKey::Workspace {
                workspace: file.workspace.clone(),
            };
            diagnostic_requested(resources, &workspace)
        }
    }
}

/// The same policy applied before the API event hub enqueues a subscriber's
/// event. A filtered listener never accumulates unrelated churn.
pub(super) fn backend_event_requested(
    resources: &[WireSubscriptionResource],
    event: &BackendEvent,
) -> bool {
    match event {
        BackendEvent::RegistryChanged(_) => resources.contains(&WireSubscriptionResource::Registry),
        BackendEvent::TerminalAgentsChanged(_) => {
            resources.contains(&WireSubscriptionResource::TerminalAgents)
        }
        BackendEvent::QueueRecoveriesChanged => {
            resources.contains(&WireSubscriptionResource::QueueRecoveries)
        }
        BackendEvent::SessionChanged(snapshot) => resources.iter().any(|resource| match resource {
            WireSubscriptionResource::Workspace(workspace) => {
                workspace == &WireWorkspaceKey::from(&snapshot.key.workspace)
            }
            WireSubscriptionResource::Session(key) => key == &WireSessionKey::from(&snapshot.key),
            _ => false,
        }),
        BackendEvent::SessionRemoved(session) => resources.iter().any(|resource| match resource {
            WireSubscriptionResource::Workspace(workspace) => {
                workspace == &WireWorkspaceKey::from(&session.workspace)
            }
            WireSubscriptionResource::Session(key) => key == &WireSessionKey::from(session),
            _ => false,
        }),
        BackendEvent::SessionReleased(lease) => resources.iter().any(|resource| match resource {
            WireSubscriptionResource::Workspace(workspace) => {
                workspace == &WireWorkspaceKey::from(&lease.session.workspace)
            }
            WireSubscriptionResource::Session(key) => key == &WireSessionKey::from(&lease.session),
            _ => false,
        }),
        BackendEvent::WorkspaceReleased(workspace) => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(key) => {
                    key == &WireWorkspaceKey::from(workspace)
                }
                WireSubscriptionResource::Session(key) => {
                    key.workspace == WireWorkspaceKey::from(workspace)
                }
                _ => false,
            })
        }
        BackendEvent::Diagnostic { resource, .. } => diagnostic_requested(
            resources,
            &octarium_wire::ids::WireResourceKey::from(resource),
        ),
    }
}

pub(super) fn wire_event(
    event: BackendEvent,
) -> Result<WireSubscriptionEventBody, WireBackendError> {
    Ok(match event {
        BackendEvent::RegistryChanged(registry) => WireSubscriptionEventBody::RegistryChanged {
            registry: WireRegistrySnapshot::from(&registry),
        },
        BackendEvent::TerminalAgentsChanged(agents) => {
            WireSubscriptionEventBody::TerminalAgentsChanged {
                agents: agents
                    .iter()
                    .map(|agent| WireTerminalAgentSnapshot::from_api(agent))
                    .collect::<Result<Vec<_>, _>>()?,
            }
        }
        BackendEvent::QueueRecoveriesChanged => WireSubscriptionEventBody::QueueRecoveriesChanged,
        BackendEvent::SessionChanged(snapshot) => WireSubscriptionEventBody::SessionChanged {
            session: Box::new(octarium_wire::session::WireSessionSnapshot::try_from(
                snapshot.as_ref(),
            )?),
        },
        BackendEvent::SessionRemoved(session) => WireSubscriptionEventBody::SessionRemoved {
            session: WireSessionKey::from(&session),
        },
        BackendEvent::SessionReleased(lease) => WireSubscriptionEventBody::SessionReleased {
            lease: octarium_wire::lifecycle::WireRuntimeLease::from(&lease),
        },
        BackendEvent::WorkspaceReleased(workspace) => {
            WireSubscriptionEventBody::WorkspaceReleased {
                workspace: octarium_wire::ids::WireWorkspaceKey::from(&workspace),
            }
        }
        BackendEvent::Diagnostic { resource, error } => WireSubscriptionEventBody::Diagnostic {
            resource: octarium_wire::ids::WireResourceKey::from(&resource),
            error: octarium_wire::error::WireBackendError::from(&error),
        },
    })
}

fn schema_mismatch(schema: u32) -> WireBackendError {
    WireBackendError::new(
        WireErrorCode::Unsupported,
        format!(
            "wire schema {schema} is not served; this daemon speaks {MIN_WIRE_SCHEMA_VERSION}..={WIRE_SCHEMA_VERSION}"
        ),
    )
}
