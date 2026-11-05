//! Atomic snapshot/listener registration and bounded per-observer delivery.
use std::{
    collections::{BTreeMap, VecDeque},
    num::NonZeroUsize,
    sync::{Arc, Mutex, Weak},
};

use crate::{
    BackendError, ErrorCode, ServiceId,
    identity::*,
    requests::{failed, lock_error},
    snapshots::*,
};

pub type Wake = Arc<dyn Fn() + Send + Sync>;
#[derive(Clone, Debug)]
pub enum BackendEvent {
    TerminalAgentsChanged(crate::terminal_agents::TerminalAgentStates),
    QueueRecoveriesChanged,
    RegistryChanged(RegistrySnapshot),
    SessionChanged(Arc<SessionSnapshot>),
    SessionReleased(RuntimeLease),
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
}
#[derive(Clone, Debug)]
pub enum SubscriptionPoll<T> {
    Empty,
    Event(Event<T>),
    ResyncRequired { cursor: EventCursor },
    Closed,
}
struct Listener<T> {
    queue: VecDeque<Event<T>>,
    capacity: usize,
    lagged: bool,
    wake: Option<Wake>,
}
struct Hub<S, T> {
    snapshot: S,
    cursor: EventCursor,
    next: u64,
    listeners: BTreeMap<u64, Arc<Mutex<Listener<T>>>>,
    closed: bool,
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
            lagged: false,
            wake,
        }));
        hub.listeners.insert(id, listener.clone());
        let status_hub = Arc::downgrade(&self.inner);
        let unregister_hub = Arc::downgrade(&self.inner);
        let cursor = hub.cursor.clone();
        let snapshot = hub.snapshot.clone();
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
    /// Worker-only update. State and all observer cursors commit under one lock.
    /// The closure must update authoritative state and return its corresponding event.
    pub fn publish(&self, update: impl FnOnce(&mut S) -> T) -> Result<EventCursor, BackendError> {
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
        let value = update(&mut hub.snapshot);
        hub.cursor.revision = revision;
        let cursor = hub.cursor.clone();
        let mut wakes = Vec::new();
        for listener in hub.listeners.values() {
            let mut listener = listener.lock().map_err(|_| failed())?;
            if !listener.lagged {
                if listener.queue.len() == listener.capacity {
                    listener.queue.clear();
                    listener.lagged = true;
                } else {
                    listener.queue.push_back(Event {
                        cursor: cursor.clone(),
                        value: value.clone(),
                    });
                }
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
