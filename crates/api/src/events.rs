//! Atomic snapshot/listener registration and bounded per-observer delivery.
use std::{
    collections::{BTreeMap, VecDeque},
    num::NonZeroUsize,
    sync::{Arc, Mutex, Weak},
};

use octarium_sync::PoisonExt;

use crate::{
    BackendError, ErrorCode, ServiceId,
    identity::*,
    requests::{failed, lock_error},
    snapshots::*,
};

pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Notifications collected while an adapter commits its state and event queues.
/// Invoke them only after releasing the adapter's own revision barrier.
#[must_use = "notify observers after releasing the adapter state locks"]
pub struct EventWakes(Vec<Wake>);

impl EventWakes {
    pub fn notify(self) {
        for wake in self.0 {
            wake();
        }
    }
}

#[derive(Clone, Debug)]
pub enum BackendEvent {
    TerminalAgentsChanged(crate::terminal_agents::TerminalAgentStates),
    QueueRecoveriesChanged,
    RegistryChanged(RegistrySnapshot),
    SessionChanged(Arc<SessionSnapshot>),
    SessionReleased(RuntimeLease),
    /// Catalog membership removal, including a dormant session without a lease.
    SessionRemoved(SessionKey),
    WorkspaceReleased(WorkspaceKey),
    Diagnostic {
        resource: ResourceKey,
        error: BackendError,
    },
}
#[derive(Clone, Debug)]
pub struct Event<T> {
    pub cursor: EventCursor,
    pub value: T,
    /// Separate from delivery order: a control-only change can retain the same viewport source.
    pub viewport_publication: Option<std::num::NonZeroU64>,
}
#[derive(Clone, Debug)]
pub enum SubscriptionPoll<T> {
    Empty,
    Event(Event<T>),
    ResyncRequired { cursor: EventCursor },
    Closed,
}
type EventFilter<T> = Arc<dyn Fn(&T) -> bool + Send + Sync>;

struct Listener<T> {
    queue: VecDeque<Event<T>>,
    capacity: usize,
    high_water: usize,
    overflows: u64,
    lagged: bool,
    wake: Option<Wake>,
    filter: Option<EventFilter<T>>,
}
impl<T: Clone> Listener<T> {
    fn enqueue(
        &mut self,
        cursor: &EventCursor,
        value: &T,
        viewport_publication: Option<std::num::NonZeroU64>,
    ) -> bool {
        if self.filter.as_ref().is_some_and(|filter| !filter(value)) {
            return false;
        }
        if !self.lagged {
            if self.queue.len() == self.capacity {
                self.queue.clear();
                self.lagged = true;
                self.overflows = self.overflows.saturating_add(1);
            } else {
                self.queue.push_back(Event {
                    cursor: cursor.clone(),
                    value: value.clone(),
                    viewport_publication,
                });
                self.high_water = self.high_water.max(self.queue.len());
            }
        }
        true
    }
}

/// Count-only observation of one listener. Not a payload-byte or heap estimate.
/// High-water and overflow counts cover this listener's lifetime; explicit
/// resync barriers do not count as capacity overflows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubscriptionQueueStats {
    pub depth: usize,
    pub capacity: usize,
    pub high_water: usize,
    pub overflows: u64,
    pub lagged: bool,
}

struct Hub<S, T> {
    snapshot: S,
    cursor: EventCursor,
    next: u64,
    listeners: BTreeMap<u64, Arc<Mutex<Listener<T>>>>,
    closed: bool,
}
impl<T> Subscription<T> {
    /// Apply a resource filter before an event enters this listener's queue.
    ///
    /// Unrelated events do not consume queue capacity, do not advance the
    /// listener's lag state, and do not wake it. The producer still advances
    /// the subscription status cursor; the caller resynchronizes from a fresh
    /// snapshot when it detects a gap.
    pub fn set_filter<F>(&self, filter: F)
    where
        F: Fn(&T) -> bool + Send + Sync + 'static,
    {
        self.listener.lock_or_recover().filter = Some(Arc::new(filter));
    }
}

pub struct EventHub<S, T> {
    inner: Arc<Mutex<Hub<S, T>>>,
}
pub struct Bootstrap<S, T> {
    pub snapshot: S,
    pub cursor: EventCursor,
    pub subscription: Subscription<T>,
}
pub struct Subscription<T> {
    listener: Arc<Mutex<Listener<T>>>,
    status: Arc<dyn Fn() -> Result<(EventCursor, bool), BackendError> + Send + Sync>,
    unregister: Option<Box<dyn FnOnce() + Send + Sync>>,
}
impl<S: Clone + Send + 'static, T: Clone + Send + 'static> EventHub<S, T> {
    pub fn new(service: ServiceId, snapshot: S) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Hub {
                snapshot,
                cursor: EventCursor {
                    service,
                    revision: 0,
                },
                next: 0,
                listeners: BTreeMap::new(),
                closed: false,
            })),
        }
    }
    pub fn snapshot_subscribe(
        &self,
        capacity: NonZeroUsize,
        wake: Option<Wake>,
    ) -> Result<Bootstrap<S, T>, BackendError> {
        self.subscribe_projected(capacity, wake, None, S::clone)
    }

    /// Filter before registration and capture only the requested projection.
    /// Both run inside the publication lock; neither may re-enter the hub.
    pub fn snapshot_subscribe_filtered<P>(
        &self,
        capacity: NonZeroUsize,
        wake: Option<Wake>,
        filter: impl Fn(&T) -> bool + Send + Sync + 'static,
        project: impl FnOnce(&S) -> P,
    ) -> Result<Bootstrap<P, T>, BackendError> {
        self.subscribe_projected(capacity, wake, Some(Arc::new(filter)), project)
    }

    fn subscribe_projected<P>(
        &self,
        capacity: NonZeroUsize,
        wake: Option<Wake>,
        filter: Option<EventFilter<T>>,
        project: impl FnOnce(&S) -> P,
    ) -> Result<Bootstrap<P, T>, BackendError> {
        let mut hub = self.inner.try_lock().map_err(lock_error)?;
        if hub.closed {
            return Err(BackendError::new(
                ErrorCode::Closed,
                "event service is closed",
            ));
        }
        let id = hub.next.checked_add(1).ok_or_else(|| {
            BackendError::new(ErrorCode::Closed, "subscription sequence exhausted")
        })?;
        hub.next = id;
        let listener = Arc::new(Mutex::new(Listener {
            queue: VecDeque::new(),
            capacity: capacity.get(),
            high_water: 0,
            overflows: 0,
            lagged: false,
            wake,
            filter,
        }));
        hub.listeners.insert(id, listener.clone());
        let status_hub = Arc::downgrade(&self.inner);
        let unregister_hub = Arc::downgrade(&self.inner);
        let cursor = hub.cursor.clone();
        let snapshot = project(&hub.snapshot);
        Ok(Bootstrap {
            snapshot,
            cursor: cursor.clone(),
            subscription: Subscription {
                listener,
                status: Arc::new(move || {
                    if let Some(inner) = status_hub.upgrade() {
                        let hub = inner.try_lock().map_err(lock_error)?;
                        Ok((hub.cursor.clone(), hub.closed))
                    } else {
                        Ok((cursor.clone(), true))
                    }
                }),
                unregister: Some(Box::new(move || unregister(unregister_hub, id))),
            },
        })
    }
    /// Read a small projection without cloning state or registering a listener.
    pub fn read_projected<P>(&self, project: impl FnOnce(&S) -> P) -> Result<P, BackendError> {
        let hub = self.inner.try_lock().map_err(lock_error)?;
        if hub.closed {
            return Err(BackendError::new(
                ErrorCode::Closed,
                "event service is closed",
            ));
        }
        Ok(project(&hub.snapshot))
    }

    /// Commit an event with the exact viewport publication it describes.
    pub fn publish_with_viewport(
        &self,
        update: impl FnOnce(&mut S, u64) -> (T, Option<std::num::NonZeroU64>),
    ) -> Result<EventCursor, BackendError> {
        self.publish_projected(|_| true, update)
    }

    /// Worker-only update. State and all observer cursors commit under one lock.
    /// The closure must update authoritative state and return its corresponding event.
    pub fn publish(&self, update: impl FnOnce(&mut S) -> T) -> Result<EventCursor, BackendError> {
        self.publish_if(|_| true, update)
    }
    /// Evaluate the predicate under the publication lock. An unchanged
    /// projection consumes neither a revision nor queue space for listeners.
    pub fn publish_if(
        &self,
        changed: impl FnOnce(&S) -> bool,
        update: impl FnOnce(&mut S) -> T,
    ) -> Result<EventCursor, BackendError> {
        self.publish_projected(changed, |state, _| (update(state), None))
    }

    fn publish_projected(
        &self,
        changed: impl FnOnce(&S) -> bool,
        update: impl FnOnce(&mut S, u64) -> (T, Option<std::num::NonZeroU64>),
    ) -> Result<EventCursor, BackendError> {
        let mut hub = self.inner.lock().map_err(|_| failed())?;
        if hub.closed {
            return Err(BackendError::new(
                ErrorCode::Closed,
                "event service is closed",
            ));
        }
        if !changed(&hub.snapshot) {
            return Ok(hub.cursor.clone());
        }
        let revision = hub
            .cursor
            .revision
            .checked_add(1)
            .ok_or_else(|| BackendError::new(ErrorCode::Closed, "event revision exhausted"))?;
        let (value, viewport_publication) = update(&mut hub.snapshot, revision);
        hub.cursor.revision = revision;
        let cursor = hub.cursor.clone();
        let mut wakes = Vec::new();
        for listener in hub.listeners.values() {
            let mut listener = listener.lock().map_err(|_| failed())?;
            if !listener.enqueue(&cursor, &value, viewport_publication) {
                continue;
            }
            if let Some(wake) = &listener.wake {
                wakes.push(wake.clone());
            }
        }
        drop(hub);
        for wake in wakes {
            wake();
        }
        Ok(cursor)
    }
    /// Worker-only full replacement after the previous event stream lost state.
    ///
    /// The replacement and invalidation of existing listeners commit under one
    /// lock, without fabricating an event. `replace` receives the next committed
    /// cursor so snapshots that embed a cursor can keep it consistent. Like a
    /// publish closure, it must not re-enter this hub.
    ///
    /// Existing subscriptions remain `ResyncRequired` until replaced by a fresh
    /// snapshot/subscription. Wakes run after the hub and listener locks release.
    pub fn replace_snapshot_and_require_resync(
        &self,
        replace: impl FnOnce(&EventCursor) -> S,
    ) -> Result<EventCursor, BackendError> {
        let mut hub = self.inner.lock().map_err(|_| failed())?;
        if hub.closed {
            return Err(BackendError::new(
                ErrorCode::Closed,
                "event service is closed",
            ));
        }
        let revision = hub
            .cursor
            .revision
            .checked_add(1)
            .ok_or_else(|| BackendError::new(ErrorCode::Closed, "event revision exhausted"))?;
        let mut cursor = hub.cursor.clone();
        cursor.revision = revision;
        let snapshot = replace(&cursor);
        hub.snapshot = snapshot;
        hub.cursor = cursor.clone();
        let mut wakes = Vec::new();
        for listener in hub.listeners.values() {
            let mut listener = listener.lock().map_err(|_| failed())?;
            listener.queue.clear();
            listener.lagged = true;
            if let Some(wake) = &listener.wake {
                wakes.push(wake.clone());
            }
        }
        drop(hub);
        for wake in wakes {
            wake();
        }
        Ok(cursor)
    }
    pub fn close(&self) -> Result<(), BackendError> {
        let mut hub = self.inner.lock().map_err(|_| failed())?;
        hub.closed = true;
        let wakes: Vec<_> = hub
            .listeners
            .values()
            .filter_map(|l| l.lock().ok().and_then(|l| l.wake.clone()))
            .collect();
        drop(hub);
        for wake in wakes {
            wake();
        }
        Ok(())
    }
}
fn unregister<S, T>(hub: Weak<Mutex<Hub<S, T>>>, id: u64) {
    if let Some(hub) = hub.upgrade()
        && let Ok(mut hub) = hub.lock()
    {
        hub.listeners.remove(&id);
    }
}
impl<T> Subscription<T> {
    /// Observe counters without blocking or inspecting/cloning queued events.
    /// This takes only the listener lock and never acquires the hub lock.
    pub fn try_queue_stats(&self) -> Result<SubscriptionQueueStats, BackendError> {
        let listener = self.listener.try_lock().map_err(lock_error)?;
        Ok(SubscriptionQueueStats {
            depth: listener.queue.len(),
            capacity: listener.capacity,
            high_water: listener.high_water,
            overflows: listener.overflows,
            lagged: listener.lagged,
        })
    }

    pub fn try_poll(&self) -> Result<SubscriptionPoll<T>, BackendError> {
        // Acquire hub before listener, matching publisher lock order.
        let (cursor, closed) = (self.status)()?;
        let mut listener = self.listener.try_lock().map_err(lock_error)?;
        if listener.lagged {
            return Ok(SubscriptionPoll::ResyncRequired { cursor });
        }
        if let Some(event) = listener.queue.pop_front() {
            return Ok(SubscriptionPoll::Event(event));
        }
        Ok(if closed {
            SubscriptionPoll::Closed
        } else {
            SubscriptionPoll::Empty
        })
    }
}
impl<T> Drop for Subscription<T> {
    fn drop(&mut self) {
        if let Some(unregister) = self.unregister.take() {
            unregister();
        }
    }
}

#[cfg(test)]
mod tests;

struct Source<T> {
    cursor: EventCursor,
    next: u64,
    listeners: BTreeMap<u64, Arc<Mutex<Listener<T>>>>,
    closed: bool,
}

/// Producer half of a [`Subscription`] for adapters that do not own backend
/// state, such as a socket client replaying already committed daemon events.
///
/// The source keeps the same delivery contract as [`EventHub`]: cursors advance
/// monotonically, a full listener queue clears and reports `ResyncRequired`,
/// and drops unregister synchronously.
pub struct SubscriptionSource<T> {
    inner: Arc<Mutex<Source<T>>>,
}

impl<T: Clone + Send + 'static> SubscriptionSource<T> {
    pub fn new(cursor: EventCursor) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Source {
                cursor,
                next: 0,
                listeners: BTreeMap::new(),
                closed: false,
            })),
        }
    }

    pub fn subscribe(
        &self,
        capacity: NonZeroUsize,
        wake: Option<Wake>,
    ) -> Result<Subscription<T>, BackendError> {
        let mut source = self.inner.try_lock().map_err(lock_error)?;
        if source.closed {
            return Err(BackendError::new(
                ErrorCode::Closed,
                "event source is closed",
            ));
        }
        let id = source.next.checked_add(1).ok_or_else(|| {
            BackendError::new(ErrorCode::Closed, "subscription sequence exhausted")
        })?;
        source.next = id;
        let listener = Arc::new(Mutex::new(Listener {
            queue: VecDeque::new(),
            capacity: capacity.get(),
            high_water: 0,
            overflows: 0,
            lagged: false,
            wake,
            filter: None,
        }));
        source.listeners.insert(id, listener.clone());
        let status = Arc::downgrade(&self.inner);
        let unregister = Arc::downgrade(&self.inner);
        let fallback = source.cursor.clone();
        Ok(Subscription {
            listener,
            status: Arc::new(move || {
                if let Some(inner) = status.upgrade() {
                    let source = inner.try_lock().map_err(lock_error)?;
                    Ok((source.cursor.clone(), source.closed))
                } else {
                    Ok((fallback.clone(), true))
                }
            }),
            unregister: Some(Box::new(move || {
                if let Some(inner) = unregister.upgrade()
                    && let Ok(mut source) = inner.lock()
                {
                    source.listeners.remove(&id);
                }
            })),
        })
    }

    /// Deliver one committed event to every listener.
    pub fn publish(&self, cursor: EventCursor, value: T) -> Result<(), BackendError> {
        self.publish_deferred(cursor, value)?.notify();
        Ok(())
    }

    /// Enqueue under the adapter's revision barrier, without invoking callbacks
    /// that could re-enter the adapter while its state is locked.
    pub fn publish_deferred(
        &self,
        cursor: EventCursor,
        value: T,
    ) -> Result<EventWakes, BackendError> {
        let mut source = self.inner.lock().map_err(|_| failed())?;
        if source.closed {
            return Err(BackendError::new(
                ErrorCode::Closed,
                "event source is closed",
            ));
        }
        source.cursor = cursor.clone();
        let mut wakes = Vec::new();
        for listener in source.listeners.values() {
            let mut listener = listener.lock().map_err(|_| failed())?;
            if !listener.enqueue(&cursor, &value, None) {
                continue;
            }
            if let Some(wake) = &listener.wake {
                wakes.push(wake.clone());
            }
        }
        Ok(EventWakes(wakes))
    }

    /// Invalidate every listener at `cursor`: the adapter could not replay a
    /// gap, so consumers must take a fresh snapshot.
    pub fn require_resync(&self, cursor: EventCursor) -> Result<(), BackendError> {
        self.require_resync_deferred(cursor)?.notify();
        Ok(())
    }

    /// Commit a resync barrier together with adapter state, notifying observers
    /// only after the caller releases its state locks.
    pub fn require_resync_deferred(&self, cursor: EventCursor) -> Result<EventWakes, BackendError> {
        let mut source = self.inner.lock().map_err(|_| failed())?;
        source.cursor = cursor;
        let mut wakes = Vec::new();
        for listener in source.listeners.values() {
            let mut listener = listener.lock().map_err(|_| failed())?;
            listener.queue.clear();
            listener.lagged = true;
            if let Some(wake) = &listener.wake {
                wakes.push(wake.clone());
            }
        }
        Ok(EventWakes(wakes))
    }

    pub fn close(&self) -> Result<(), BackendError> {
        let mut source = self.inner.lock().map_err(|_| failed())?;
        source.closed = true;
        let wakes: Vec<_> = source
            .listeners
            .values()
            .filter_map(|l| l.lock().ok().and_then(|l| l.wake.clone()))
            .collect();
        drop(source);
        for wake in wakes {
            wake();
        }
        Ok(())
    }
}
