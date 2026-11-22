//! Exact retained-session observation on a leased workspace lane.
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use octarium_api::{
    BackendHandle, SessionKey, SubscriptionPoll,
    events::BackendEvent,
    observe::{CloseReason as StreamClose, Control, Cursor, Interest, Open, ResyncReason},
    snapshots::{SessionDetailSubscription, SessionSnapshot, ViewportSource},
};
use octarium_protocol::{FrameKind, OperationRequest};
use octarium_store::workspaces::WorkspaceRegistryAdapter;
use octarium_sync::PoisonExt;
use octarium_wire::{
    error::{WireBackendError, WireErrorCode},
    lifecycle::{WireResync, WireSubscriptionEvent, WireSubscriptionEventBody},
    observe::{
        WireBaseline, WireChange, WireControl, WireDelivery, WireEvent, WireVerifyViewportSource,
    },
    session::{WireSessionSnapshot, WireSessionUpdate},
};

use super::{
    subscription::{MAX_SUBSCRIPTIONS, SubscriptionHandle, Subscriptions},
    writer::{CloseReason, Writer},
};
use crate::backend::state::DaemonState;

const POLL: Duration = Duration::from_millis(15);

const DETAIL_TIMELINE_ITEMS: usize = 300;

/// A positive reply is queued under the same lease, membership and published
/// source checks. No lock spans encoding, retry, or waiting for writer space.
pub(super) fn verify_viewport(
    state: &DaemonState,
    origin: u64,
    request: OperationRequest,
    writer: &Writer,
) {
    let id = request.id;
    let result = (|| {
        let check: WireVerifyViewportSource = serde_json::from_value(request.arguments)
            .map_err(|_| WireBackendError::invalid("invalid viewport source verification"))?;
        let key = check.session.to_api()?;
        let source = ViewportSource {
            service: check.service.to_api()?,
            publication: check.publication,
        };
        let mut positive = Some(writer.prepare_metadata_result(id.clone(), true)?);
        let registry = state.member_registry();
        let matched = {
            let _admission = state.workspace_operation()?;
            state.with_leased_workspace(origin, &key.workspace, |backend| {
                registry
                    .with_active_member_epoch(&key, |membership| {
                        let Some(membership) = membership else {
                            return Ok(false);
                        };
                        let mut queued = false;
                        let matched = backend
                            .with_viewport_source(&key, membership, &source, &mut || {
                                queued = writer.try_enqueue_guarded(
                                    positive.take().expect("single verified reply"),
                                );
                            })
                            .map_err(|error| WireBackendError::from(&error))?;
                        if matched && !queued {
                            return Err(WireBackendError::new(
                                WireErrorCode::Backpressure,
                                "viewport verification could not be queued",
                            ));
                        }
                        Ok(matched)
                    })
                    .map_err(|error| WireBackendError::from(&error))?
            })?
        };
        Ok::<_, WireBackendError>(matched)
    })();
    match result {
        Ok(true) => {} // The original positive reply is already queued.
        Ok(false) => {
            writer.deliver_completed(id, false);
        }
        Err(error) => writer.send_failed(id, error),
    }
}

pub(super) fn open(
    state: &Arc<DaemonState>,
    origin: u64,
    request: OperationRequest,
    writer: &Writer,
    subscriptions: &Subscriptions,
) {
    let id = request.id;
    if id.backend != state.info().backend_id || id.epoch != state.info().epoch {
        return writer.send_failed(
            id,
            WireBackendError::new(
                WireErrorCode::StaleEpoch,
                "detail request names a different daemon",
            ),
        );
    }
    let admitted = (|| {
        let wire: WireControl = serde_json::from_value(request.arguments)
            .map_err(|_| WireBackendError::invalid("invalid detail control"))?;
        let Control::Open(open) = Control::try_from(wire)? else {
            return Err(WireBackendError::invalid("expected session detail Open"));
        };
        let Interest::SessionDetail {
            session,
            timeline_limit,
        } = &open.interest
        else {
            return Err(WireBackendError::invalid(
                "expected session detail interest",
            ));
        };
        let limit = timeline_limit.get() as usize; // validated by Control conversion
        if limit > DETAIL_TIMELINE_ITEMS || open.request.sequence != id.sequence {
            return Err(WireBackendError::invalid(
                "detail window or request identity is invalid",
            ));
        }
        let _admission = state.workspace_operation()?;
        let (backend, grant) =
            state.with_detail_source(origin, &session.workspace, None, |backend, grant| {
                Ok((backend.clone(), grant))
            })?;
        if backend.identity() != open.stream.service {
            return Err(WireBackendError::new(
                WireErrorCode::StaleEpoch,
                "detail names a different workspace service",
            ));
        }
        let registry = state.member_registry();
        let membership = registry
            .try_active_member_epoch(session)
            .map_err(|e| WireBackendError::from(&e))?
            .ok_or_else(|| {
                WireBackendError::new(WireErrorCode::NotFound, "session is not an active member")
            })?;
        let feed = backend
            .session_detail(session, membership, None)
            .map_err(|e| WireBackendError::from(&e))?;
        Ok((
            open,
            Scope {
                origin,
                grant,
                membership,
                backend,
                registry,
            },
            limit,
            feed,
        ))
    })();
    let (open, scope, limit, feed) = match admitted {
        Ok(value) => value,
        Err(error) => return writer.send_failed(id, error),
    };
    let subscription = open.stream.subscription.0.get();
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut slots = subscriptions.lock_or_recover();
        if slots.len() >= MAX_SUBSCRIPTIONS || slots.contains_key(&subscription) {
            return writer.send_failed(
                id,
                WireBackendError::new(
                    WireErrorCode::Backpressure,
                    "session detail slot unavailable",
                ),
            );
        }
        slots.insert(
            subscription,
            SubscriptionHandle {
                stop: stop.clone(),
                files: None,
                members: false,
            },
        );
    }
    let (start, accepted) = mpsc::channel();
    let slots = Arc::downgrade(subscriptions);
    let worker_writer = writer.clone();
    let state = state.clone();
    let spawned = thread::Builder::new()
        .name("octarium-session-detail".into())
        .spawn(move || {
            if accepted.recv().is_ok() {
                Producer {
                    state,
                    writer: worker_writer,
                    open,
                    scope,
                    limit,
                    stop: stop.clone(),
                }
                .run(feed);
            }
            if let Some(slots) = slots.upgrade() {
                let mut slots = slots.lock_or_recover();
                if slots
                    .get(&subscription)
                    .is_some_and(|slot| Arc::ptr_eq(&slot.stop, &stop))
                {
                    slots.remove(&subscription);
                }
            }
        });
    if spawned.is_err() {
        subscriptions.lock_or_recover().remove(&subscription);
        return writer.send_failed(
            id,
            WireBackendError::new(
                WireErrorCode::WorkerFailed,
                "cannot start session detail observer",
            ),
        );
    }
    if writer.deliver_completed(id, subscription) {
        let _ = start.send(());
    }
}

struct Scope {
    origin: u64,
    grant: u64,
    membership: u64,
    backend: BackendHandle,
    registry: WorkspaceRegistryAdapter,
}

impl Scope {
    fn with_current<T>(
        &self,
        state: &DaemonState,
        key: &SessionKey,
        run: impl FnOnce() -> Result<T, WireBackendError>,
    ) -> Result<T, WireBackendError> {
        let _admission = state.workspace_operation()?;
        state.with_detail_source(
            self.origin,
            &key.workspace,
            Some(self.grant),
            |backend, _| {
                let revoked = || {
                    WireBackendError::new(WireErrorCode::Denied, "session detail grant was revoked")
                };
                if !Arc::ptr_eq(backend, &self.backend) {
                    return Err(revoked());
                }
                self.registry
                    .with_active_member_epoch(key, |epoch| {
                        if epoch != Some(self.membership) {
                            return Err(revoked());
                        }
                        run()
                    })
                    .map_err(|e| WireBackendError::from(&e))?
            },
        )
    }
}

struct Producer {
    state: Arc<DaemonState>,
    writer: Writer,
    open: Open,
    scope: Scope,
    limit: usize,
    stop: Arc<AtomicBool>,
}

impl Producer {
    fn key(&self) -> &SessionKey {
        let Interest::SessionDetail { session, .. } = &self.open.interest else {
            unreachable!()
        };
        session
    }

    fn running(&self) -> bool {
        !self.stop.load(Ordering::Acquire) && !self.writer.is_closed()
    }

    fn event(
        &self,
        revision: u64,
        publication: Option<std::num::NonZeroU64>,
        delivery: WireDelivery,
    ) -> WireSubscriptionEvent {
        WireSubscriptionEvent {
            subscription: self.open.stream.subscription.0.get(),
            revision,
            event: WireSubscriptionEventBody::SessionDetailObservation {
                publication,
                observation: Box::new(WireEvent {
                    stream: (&self.open.stream).into(),
                    interest: (&self.open.interest).try_into().expect("admitted interest"),
                    delivery,
                }),
            },
        }
    }

    fn enqueue(&self, frame: Vec<u8>) -> Result<(), WireBackendError> {
        let deadline = Instant::now() + Duration::from_secs(1);
        let mut frame = Some(frame);
        loop {
            let result = self.scope.with_current(&self.state, self.key(), || {
                if self.running()
                    && self
                        .writer
                        .try_enqueue_guarded(frame.take().expect("unattempted enqueue"))
                {
                    Ok(())
                } else {
                    Err(WireBackendError::new(
                        WireErrorCode::Backpressure,
                        "detail frame could not be queued",
                    ))
                }
            });
            // A contended registry read never attempted the enqueue. Retry
            // the same fragment off-lock, rechecking the grant before sending.
            if result
                .as_ref()
                .is_err_and(|e| e.code == WireErrorCode::Busy)
                && self.running()
                && Instant::now() < deadline
            {
                thread::sleep(Duration::from_millis(2));
                continue;
            }
            return result;
        }
    }

    fn run(self, feed: SessionDetailSubscription) {
        let (revision, terminal) = self.observe(feed);
        if !self.running() {
            return;
        }
        // Loss barriers also discard unfinished chunks before retiring this ID.
        if matches!(terminal, WireDelivery::Closed { .. })
            && self.writer.send_event(self.event(revision, None, terminal))
        {
            return;
        }
        if !self.writer.try_frame(
            FrameKind::Resync,
            &WireResync {
                subscription: self.open.stream.subscription.0.get(),
                revision,
                reason: "session detail unavailable".into(),
            },
        ) {
            self.writer.close(CloseReason::SubscriptionLoss);
        }
    }

    fn observe(&self, feed: SessionDetailSubscription) -> (u64, WireDelivery) {
        let mut revision = feed.cursor.revision;
        let mut sent: Option<SessionSnapshot> = None;
        let mut pending = Some((revision, feed.publication, feed.snapshot));
        let resync = |revision, reason| (revision, WireDelivery::Resync { reason });
        let closed = |revision, reason| (revision, WireDelivery::Closed { reason });
        while self.running() {
            if pending.is_none() {
                match feed.subscription.try_poll() {
                    Ok(SubscriptionPoll::Event(event)) => match event.value {
                        BackendEvent::SessionChanged(next) => {
                            let Some(publication) = event.viewport_publication else {
                                return resync(revision, ResyncReason::SourceReset);
                            };
                            pending = Some((event.cursor.revision, publication, next))
                        }
                        // Runtime release is distinct from losing observation. The
                        // canonical snapshot publishes runtime/lease changes.
                        BackendEvent::SessionReleased(_) => continue,
                        BackendEvent::SessionRemoved(_) | BackendEvent::WorkspaceReleased(_) => {
                            return closed(revision, StreamClose::Revoked);
                        }
                        _ => unreachable!("exact listener filter"),
                    },
                    Ok(SubscriptionPoll::ResyncRequired { .. }) => {
                        return resync(revision, ResyncReason::Overflow);
                    }
                    Ok(SubscriptionPoll::Closed) => {
                        return closed(revision, StreamClose::Unavailable);
                    }
                    Ok(SubscriptionPoll::Empty) => {}
                    Err(error) if error.code == octarium_api::ErrorCode::Busy => {}
                    Err(_) => return resync(revision, ResyncReason::SourceReset),
                }
            }
            if let Some((next_revision, publication, next)) = pending.take() {
                let encoded = (|| {
                    // Normalize both ends through the exact same window codec.
                    let wire = WireSessionSnapshot::windowed(&next, self.limit)?;
                    let view = SessionSnapshot::try_from(wire.clone())?;
                    let delivery = match &sent {
                        None => WireDelivery::Baseline {
                            opened: (&self.open.request).into(),
                            cursor: Cursor(next_revision),
                            value: Box::new(WireBaseline::SessionDetail(Box::new(wire))),
                        },
                        Some(before) => WireDelivery::Change {
                            base: Cursor(revision),
                            cursor: Cursor(next_revision),
                            value: Box::new(WireChange::SessionDetail(Box::new(
                                WireSessionUpdate::between(before, &view, revision)?,
                            ))),
                        },
                    };
                    Ok::<_, WireBackendError>((view, delivery))
                })();
                let Ok((view, delivery)) = encoded else {
                    return resync(revision, ResyncReason::SourceReset);
                };
                let send = self.writer.send_guarded_event(
                    self.event(next_revision, Some(publication), delivery),
                    |frame| self.enqueue(frame),
                );
                if send.is_err() {
                    return resync(revision, ResyncReason::SourceReset);
                }
                revision = next_revision;
                sent = Some(view);
            } else {
                match self.scope.with_current(&self.state, self.key(), || Ok(())) {
                    Ok(()) => {}
                    Err(error) if error.code == WireErrorCode::Busy => {}
                    Err(_) => return closed(revision, StreamClose::Revoked),
                }
                thread::sleep(POLL);
            }
        }
        closed(revision, StreamClose::Released)
    }
}
