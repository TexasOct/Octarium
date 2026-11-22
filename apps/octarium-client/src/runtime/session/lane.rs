//! Exact-session runtime foundation. The composition root owns one directory;
//! subscription and transport adapters drive the independent lane endpoints.
//!
//! No workspace feed, transport calls or executor are owned here.
#![allow(
    dead_code,
    reason = "member projection is wired; detail/command adapters are independent"
)]

pub(crate) mod activity;
pub(crate) mod command;
pub(crate) mod detail;
#[cfg(test)]
mod tests;

use std::{
    collections::HashMap,
    future::poll_fn,
    num::NonZeroUsize,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    task::{Poll, Waker},
};

use octarium_api::SessionKey;
use octarium_sync::PoisonExt;

use self::{
    command::Egress,
    detail::{DetailStatus, Ingress},
};

/// Opaque endpoint incarnation, not a service revision or a wire subscription ID.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct LaneGeneration(u64);

pub(crate) struct SessionDirectory<V, P, C, R> {
    lanes: Mutex<HashMap<SessionKey, Arc<SessionLane<V, P, C, R>>>>,
    generations: Arc<AtomicU64>,
    ingress_capacity: NonZeroUsize,
    egress_capacity: NonZeroUsize,
}

impl<V, P, C, R> SessionDirectory<V, P, C, R> {
    pub(crate) fn new(ingress_capacity: NonZeroUsize, egress_capacity: NonZeroUsize) -> Self {
        Self {
            lanes: Mutex::default(),
            generations: Arc::default(),
            ingress_capacity,
            egress_capacity,
        }
    }

    /// The caller has already resolved/authorized the member. Looking up a
    /// summary-only member need not allocate a lane or start any tasks.
    pub(crate) fn lane(&self, key: SessionKey) -> Arc<SessionLane<V, P, C, R>> {
        self.lanes
            .lock_or_recover()
            .entry(key.clone())
            .or_insert_with(|| {
                Arc::new(SessionLane {
                    key,
                    member: Mutex::default(),
                    generations: self.generations.clone(),
                    ingress: Mutex::new(Ingress::new(self.ingress_capacity)),
                    egress: Mutex::new(Egress::new(self.egress_capacity)),
                })
            })
            .clone()
    }

    pub(crate) fn get(&self, key: &SessionKey) -> Option<Arc<SessionLane<V, P, C, R>>> {
        self.lanes.lock_or_recover().get(key).cloned()
    }

    /// Eviction is a cache operation, not a close or a command cancellation.
    /// Detail drivers, watches and command drivers pin the same lane. A
    /// transport must keep its driver until drain or explicit disconnect.
    pub(crate) fn evict_idle(&self, key: &SessionKey) -> bool {
        let retired = {
            let mut lanes = self.lanes.lock_or_recover();
            let Some(lane) = lanes.remove(key) else {
                return false;
            };
            // A weak observer may be upgrading concurrently. Claim sole
            // ownership atomically rather than relying on a count snapshot.
            match Arc::try_unwrap(lane) {
                Ok(lane) => lane,
                Err(lane) => {
                    lanes.insert(key.clone(), lane);
                    return false;
                }
            }
        };
        drop(retired);
        true
    }
}

pub(crate) struct SessionLane<V, P, C, R> {
    key: SessionKey,
    // Only the authorized member stream writes this slot; detail and command
    // attachment cannot manufacture, clear or grant access to sidebar facts.
    member: Mutex<Option<octarium_api::observe::summary::MemberSummary>>,
    generations: Arc<AtomicU64>,
    ingress: Mutex<Ingress<V, P>>,
    egress: Mutex<Egress<C, R>>,
}

impl<V, P, C, R> SessionLane<V, P, C, R> {
    pub(crate) fn key(&self) -> &SessionKey {
        &self.key
    }

    fn new_generation(&self) -> LaneGeneration {
        LaneGeneration(
            self.generations
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                .expect("session lane generation exhausted"),
        )
    }

    pub(crate) fn view(&self) -> SessionView<V> {
        self.ingress.lock_or_recover().view(&self.key)
    }

    /// A passive watch of committed detail. Subscription demand is owned by
    /// the adapter that holds the detail driver, not by these read handles.
    pub(crate) fn watch(self: &Arc<Self>) -> SessionWatch<V, P, C, R> {
        let id = self.ingress.lock_or_recover().register_watch();
        SessionWatch {
            lane: self.clone(),
            id,
            seen: None,
        }
    }
}

pub(crate) struct SessionView<V> {
    pub(crate) key: SessionKey,
    pub(crate) generation: Option<LaneGeneration>,
    pub(crate) status: DetailStatus,
    pub(crate) detail: Option<VersionedDetail<V>>,
}

pub(crate) struct VersionedDetail<V> {
    pub(crate) revision: u64,
    pub(crate) value: Arc<V>,
}

pub(crate) struct SessionWatch<V, P, C, R> {
    lane: Arc<SessionLane<V, P, C, R>>,
    id: u64,
    seen: Option<u64>,
}

impl<V, P, C, R> SessionWatch<V, P, C, R> {
    /// First read returns the current state. Later reads coalesce to the latest
    /// committed revision/status; raw ingress is never coalesced this way.
    pub(crate) async fn changed(&mut self) -> SessionView<V> {
        poll_fn(|cx| {
            let mut ingress = self.lane.ingress.lock_or_recover();
            let version = ingress.view_version();
            if self.seen == Some(version) {
                ingress.park_watch(self.id, cx.waker());
                return Poll::Pending;
            }
            self.seen = Some(version);
            Poll::Ready(ingress.view(self.lane.key()))
        })
        .await
    }
}

impl<V, P, C, R> Drop for SessionWatch<V, P, C, R> {
    fn drop(&mut self) {
        self.lane.ingress.lock_or_recover().remove_watch(self.id);
    }
}

fn park(slot: &mut Option<Waker>, waker: &Waker) {
    if !slot.as_ref().is_some_and(|parked| parked.will_wake(waker)) {
        *slot = Some(waker.clone());
    }
}

fn wake(wakers: impl IntoIterator<Item = Waker>) {
    for waker in wakers {
        waker.wake();
    }
}
