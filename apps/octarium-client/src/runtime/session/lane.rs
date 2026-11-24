//! Exact-session lane directory. One lane holds the authenticated member facts
//! for one session; it is a cache entry, not membership authority, a transport
//! handle or a detail endpoint. Detail and command observation are driven by the
//! transport adapters that own those streams.
//!
//! No workspace feed, transport calls or executor are owned here.

pub(crate) mod activity;
#[cfg(test)]
mod tests;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use octarium_api::{SessionKey, observe::summary::MemberSummary};
use octarium_sync::PoisonExt;

/// Lanes are allocated on demand and evicted only when idle. A caller that has
/// already resolved and authorized the member may look up a lane; allocation
/// grants nothing.
#[derive(Default)]
pub(crate) struct SessionDirectory {
    lanes: Mutex<HashMap<SessionKey, Arc<SessionLane>>>,
}

impl SessionDirectory {
    /// The caller has already resolved/authorized the member. Looking up a
    /// summary-only member need not allocate a lane or start any tasks.
    pub(crate) fn lane(&self, key: SessionKey) -> Arc<SessionLane> {
        self.lanes
            .lock_or_recover()
            .entry(key)
            .or_insert_with(|| Arc::new(SessionLane::default()))
            .clone()
    }

    pub(crate) fn get(&self, key: &SessionKey) -> Option<Arc<SessionLane>> {
        self.lanes.lock_or_recover().get(key).cloned()
    }

    /// Eviction is a cache operation, not a close or a membership withdrawal.
    /// Anything still holding the lane keeps it allocated.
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

#[derive(Default)]
pub(crate) struct SessionLane {
    // Only the authorized member stream writes this slot; it cannot manufacture,
    // clear or grant access to sidebar facts.
    pub(crate) member: Mutex<Option<MemberSummary>>,
}
